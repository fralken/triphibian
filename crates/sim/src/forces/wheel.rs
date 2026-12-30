//! One wheel: a suspension that finds the ground with a ray, a tyre and a spinning mass.
//!
//! It serves cars and the landing gear of aircraft.

use glam::{DQuat, DVec3};
use serde::Deserialize;

use super::tyre::{Deflection, Patch, TyreConfig};
use crate::error::{not_negative, positive, require};
use crate::{Body, ConfigError, Contact, GroundHit, MountId, Step, WheelTelemetry};

/// Spring and damper of one wheel.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuspensionConfig {
    /// Length from the top of the strut to the wheel centre with no load, in metres.
    pub rest_length: f64,
    /// Compression at which the bump stop takes over, in metres.
    pub travel: f64,
    /// Spring rate in N/m.
    pub stiffness: f64,
    /// Damping while compressing, in N s/m.
    pub damping_bump: f64,
    /// Damping while extending, in N s/m.
    pub damping_rebound: f64,
    /// Added spring rate past the travel, in N/m.
    pub bump_stop: f64,
}

impl SuspensionConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        require(&[
            (
                positive(&[self.rest_length, self.stiffness]),
                "a suspension needs a positive length and stiffness",
            ),
            (
                not_negative(&[
                    self.travel,
                    self.damping_bump,
                    self.damping_rebound,
                    self.bump_stop,
                ]),
                "the travel, damping and bump stop of a suspension cannot be negative",
            ),
        ])
    }
}

/// Size and inertia of a wheel.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WheelConfig {
    /// Radius in metres.
    pub radius: f64,
    /// Moment of inertia about the axle, in kg m².
    pub inertia: f64,
    /// Width in metres, for what it hits. The tyre does not depend on it.
    #[serde(default = "usual_width")]
    pub width: f64,
}

fn usual_width() -> f64 {
    0.2
}

impl WheelConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        require(&[(
            positive(&[self.radius, self.inertia, self.width]),
            "wheels need a positive radius, width and inertia",
        )])
    }
}

/// What the suspension found under the wheel.
#[derive(Clone, Copy)]
pub(crate) struct Reading {
    hit: Option<GroundHit>,
    /// How much the spring is squeezed, in metres.
    pub compression: f64,
    /// Speed at which it is being squeezed.
    rate: f64,
    /// How straight the strut stands on the ground: 1 unless it is bent.
    stand: f64,
}

/// Torques on the axle during one step.
#[derive(Clone, Copy)]
pub(crate) struct Torques {
    /// From the engine, in N m, positive forwards.
    pub drive: f64,
    /// Opposing the rotation, whatever its direction: brakes and engine braking.
    pub resist: f64,
    /// Inertia added by what is geared to the wheel, in kg m².
    pub inertia: f64,
}

/// The least cosine of the angle between the way a strut reaches and a surface that a wheel can stand on. A
/// strut that is bent reaches the ground at a slant: there its place on the hull before the bend is what counts.
const EDGE_ON: f64 = 0.3;
/// The same for the strut itself once it is bent.
const SLANTING: f64 = 0.1;

pub(crate) struct Wheel {
    /// Top of the strut, in hull coordinates.
    top: DVec3,
    suspension: SuspensionConfig,
    wheel: WheelConfig,
    tyre: TyreConfig,
    /// The attachment it hangs on.
    on: Option<usize>,
    mount: Option<MountId>,
    deflection: Deflection,
    /// `None` until the first step, when the wheel takes the speed of the ground.
    spin: Option<f64>,
    angle: f64,
}

impl Wheel {
    pub fn new(
        top: DVec3,
        suspension: SuspensionConfig,
        wheel: WheelConfig,
        tyre: TyreConfig,
    ) -> Self {
        Self {
            top,
            suspension,
            wheel,
            tyre,
            on: None,
            mount: None,
            deflection: Deflection::default(),
            spin: None,
            angle: 0.0,
        }
    }

    /// The same wheel hanging on an attachment of the vehicle, counted from 0.
    pub fn on(self, attachment: usize) -> Self {
        Self {
            on: Some(attachment),
            ..self
        }
    }

    pub fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach_on(self.top, self.on));
    }

    pub fn reset(&mut self) {
        self.deflection = Deflection::default();
        self.spin = None;
        self.angle = 0.0;
    }

    /// Goes on rolling as the one before, as fast over the ground if it has another size.
    pub fn take_over(&mut self, before: &Self) {
        self.deflection = before.deflection;
        self.spin = before
            .spin
            .map(|spin| spin * before.wheel.radius / self.wheel.radius);
        self.angle = before.angle;
    }

    /// Angular speed, in rad/s.
    pub fn spin(&self) -> f64 {
        self.spin.unwrap_or(0.0)
    }

    pub fn slip_ratio(&self) -> f64 {
        self.tyre.slip_ratio(self.deflection)
    }

    /// Combined slip relative to the best: 1 is the edge of grip.
    pub fn saturation(&self) -> f64 {
        self.tyre.saturation(self.deflection)
    }

    pub fn radius(&self) -> f64 {
        self.wheel.radius
    }

    /// The ground within reach of the strut at its full length, as far down the strut as if the wheel were
    /// right at the end of it.
    pub fn ground(&self, step: &Step<'_>) -> Option<GroundHit> {
        let mount = self.mount.expect("attached at spawn");
        let state = step.body.mount(mount);
        let (_, strut) = step.body.on_hull(mount);
        let down = state.rotation * DVec3::NEG_Y;
        let length = self.suspension.rest_length;
        let radius = self.wheel.radius;
        // A strut that is bent meets the ground at a slant, and the wheel reaches further along it.
        let upright = (strut * DVec3::Y).y;
        let hit = step
            .ground
            .cast(
                state.position,
                down,
                length + radius / upright.max(SLANTING),
            )
            .filter(|hit| hit.distance > 0.0)?;
        // A wheel cannot stand on a surface seen nearly edge on, nor on the inside of a wall
        // that its strut has gone into because the bodywork in front of it was crushed.
        let below = state.rotation * strut.inverse() * DVec3::NEG_Y;
        let facing = -down.dot(hit.normal);
        if strut == DQuat::IDENTITY {
            return (facing > EDGE_ON).then_some(hit);
        }
        if -below.dot(hit.normal) <= EDGE_ON || facing <= SLANTING {
            return None;
        }
        // From the hub to the plane of the ground: less than the radius if the wheel leans to a side.
        let lean = (state.rotation * DVec3::X).dot(hit.normal).abs().min(1.0);
        let height = radius * (1.0 - lean * lean).sqrt() + self.wheel.width / 2.0 * lean;
        let to_hub = hit.distance - height / facing;
        let hub = state.position + down * to_hub;
        (to_hub < length).then_some(GroundHit {
            distance: (to_hub + radius).max(f64::MIN_POSITIVE),
            point: hub - hit.normal * height,
            ..hit
        })
    }

    /// How the strut is squeezed by the ground that was found under it, if any.
    pub fn sense(&self, step: &Step<'_>, hit: Option<GroundHit>) -> Reading {
        let mount = self.mount.expect("attached at spawn");
        let state = step.body.mount(mount);
        let down = state.rotation * DVec3::NEG_Y;
        let bent = step.body.on_hull(mount).1 != DQuat::IDENTITY;
        let stand = match &hit {
            Some(hit) if bent => -down.dot(hit.normal),
            _ => 1.0,
        };
        let (compression, rate) = match &hit {
            Some(hit) => {
                let length = (hit.distance - self.wheel.radius).max(0.0);
                let closing = (state.velocity - hit.velocity).dot(hit.normal);
                (
                    self.suspension.rest_length - length,
                    closing / down.dot(hit.normal),
                )
            }
            None => (0.0, 0.0),
        };
        Reading {
            hit,
            compression: compression.max(0.0),
            rate,
            stand,
        }
    }

    /// Force of spring, damper and bump stop. The ground can push but not pull. A bent strut lies down
    /// more than it is squeezed when the hull sinks: what counts is how far the hull does.
    pub fn spring_force(&self, reading: &Reading) -> f64 {
        if reading.hit.is_none() {
            return 0.0;
        }
        let s = &self.suspension;
        let compression = reading.compression * reading.stand;
        let rate = reading.rate * reading.stand;
        let damping = if rate > 0.0 {
            s.damping_bump
        } else {
            s.damping_rebound
        };
        let stop = s.bump_stop * (compression - s.travel).max(0.0);
        (s.stiffness * compression + damping * rate + stop).max(0.0)
    }

    /// Spins the wheel, pushes the hull and reports.
    pub fn roll(
        &mut self,
        step: &mut Step<'_>,
        reading: &Reading,
        load: f64,
        steer: f64,
        torques: Torques,
    ) {
        let dt = step.dt;
        let radius = self.wheel.radius;
        let mount = self.mount.expect("attached at spawn");
        let state = step.body.mount(mount);
        let heading = state.rotation * (DQuat::from_rotation_y(-steer) * DVec3::NEG_Z);
        let inertia = self.wheel.inertia + torques.inertia;
        let spin = *self
            .spin
            .get_or_insert_with(|| state.velocity.dot(heading) / radius);

        let grounded = reading.hit.filter(|_| load > 0.0);
        let mut contact = None;
        let mut force = DVec3::ZERO;
        let mut slide_speed = 0.0;
        let new_spin = match grounded {
            None => {
                // In the air only the engine and the brakes act on the wheel.
                self.deflection = Deflection::default();
                resist(
                    spin + dt * torques.drive / inertia,
                    dt * torques.resist / inertia,
                )
            }
            Some(hit) => {
                let forward = (heading - hit.normal * heading.dot(hit.normal)).normalize_or_zero();
                let right = forward.cross(hit.normal);
                let velocity = step.body.velocity_at(hit.point) - hit.velocity;
                let patch = Patch {
                    speed_long: velocity.dot(forward),
                    speed_lat: velocity.dot(right),
                    load,
                    friction: hit.surface.friction,
                };
                let solver = self.tyre.solver(self.deflection, patch, dt);
                let rolling = self.tyre.rolling_resistance * load * radius;
                let resisting = torques.resist + rolling;

                // Implicit step: the tyre force at the new spin, as a line in the slip speed.
                let (base, gain) = solver.line(self.deflection, dt);
                let weight = inertia + dt * radius * radius * gain;
                let free = (inertia * spin
                    + dt * (torques.drive - radius * base + radius * gain * patch.speed_long))
                    / weight;
                let mut new_spin = resist(free, dt * resisting / weight);
                let grip = self.tyre.finish(
                    &solver,
                    &mut self.deflection,
                    new_spin * radius - patch.speed_long,
                    dt,
                );
                if grip.clipped {
                    // Past the friction limit the force no longer depends on the spin.
                    new_spin = resist(
                        spin + dt * (torques.drive - radius * grip.long) / inertia,
                        dt * resisting / inertia,
                    );
                }

                force = hit.normal * load + forward * grip.long + right * grip.lat;
                step.body.apply_force_at(hit.point, force);
                step.push_back(&hit, -force);
                slide_speed = (new_spin * radius - patch.speed_long).hypot(patch.speed_lat);
                contact = Some(Contact {
                    point: hit.point,
                    normal: hit.normal,
                    surface: hit.surface,
                    loose: hit.thing.is_some() || hit.vehicle.is_some(),
                });
                new_spin
            }
        };
        self.spin = Some(new_spin);
        self.angle = (self.angle + new_spin * dt) % std::f64::consts::TAU;

        let length = self.suspension.rest_length - reading.compression;
        let (top, strut) = step.body.on_hull(mount);
        step.telemetry.wheels.push(WheelTelemetry {
            contact,
            load: if contact.is_some() { load } else { 0.0 },
            force,
            slip_ratio: self.slip_ratio(),
            slip_angle: self.tyre.slip_angle(self.deflection),
            saturation: self.tyre.saturation(self.deflection),
            slide_speed,
            spin: new_spin,
            rotation: self.angle,
            steer,
            hub: top - strut * DVec3::Y * length,
            strut,
            radius,
        });
    }
}

/// Takes `amount` off the speed of a rotation without ever reversing it: friction can stop a
/// wheel and hold it, but not drive it.
fn resist(spin: f64, amount: f64) -> f64 {
    if spin.abs() <= amount {
        0.0
    } else {
        spin - amount.copysign(spin)
    }
}
