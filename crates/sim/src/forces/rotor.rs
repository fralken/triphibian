//! The rotors of a helicopter, each as a disc that pushes air.
//!
//! The blades themselves are not followed: they would turn some ten degrees in a step. A disc whose
//! push comes from the pitch of its blades and from the air drawn through it still behaves as a
//! rotor does: it lifts more near the ground and with some speed, leans back as it moves forwards,
//! and goes on turning by itself on the way down without an engine. See `docs/helicopter.md`.

use std::f64::consts::{PI, TAU};

use glam::DVec3;
use serde::Deserialize;
use triphibian_environment::AIR_DENSITY;

use super::model::same;
use crate::error::{finite, not_negative, positive, require};
use crate::{
    Body, ConfigError, EngineTelemetry, ForceModel, GRAVITY, Medium, MountId, RotorTelemetry, Step,
};

/// Lift of a blade for each radian of its angle to the air.
const SLOPE: f64 = 5.7;
/// Drag coefficient of a blade.
const DRAG: f64 = 0.011;
/// How strongly the air holds a blade that flaps, against its inertia. Light blades have more.
const LOCK: f64 = 8.0;
/// Power that drawing the air down really takes, over the least it could.
const LOSS: f64 = 1.15;
/// Least and most push of the blades before they stall, for each unit of solidity.
const PUSH: [f64; 2] = [-0.06, 0.16];
/// Seconds the air takes to follow a change of the push.
const AIR_LAG: f64 = 0.1;
/// Seconds the engine takes to follow the governor.
const ENGINE_LAG: f64 = 0.15;
/// Shares of the usual speed between which the governor gives the blades back their pitch, when the
/// engine could not keep them turning.
const DROOP: [f64; 2] = [0.93, 0.98];
/// Power that the governor asks for a rotor slower than usual, for each unit of its energy.
const GOVERNOR: f64 = 8.0;
/// Fastest that the rotor turns, over its usual speed.
const FASTEST: f64 = 1.3;
/// Most that the disc leans against its mast, in radians.
const MOST_TILT: f64 = 0.35;
/// Sideways speed at which the air stops the whole push of the tail rotor, in m/s.
const TAIL_WASH: f64 = 45.0;

/// The main rotor and its engine.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RotorConfig {
    /// Middle of the disc, in hull coordinates.
    pub position: [f64; 3],
    /// Length of a blade from the mast, in metres.
    pub radius: f64,
    /// Share of the disc that the blades cover.
    pub solidity: f64,
    /// Speed that the governor holds, in revolutions per minute.
    pub rpm: f64,
    /// Moment of inertia of the blades about the mast, in kg m².
    pub inertia: f64,
    /// Greatest power of the engine, in watts.
    pub power: f64,
    /// Pitch of the blades with the lever down and up, in degrees.
    pub collective: [f64; 2],
    /// Greatest tilt that the stick gives the disc, in degrees.
    pub cyclic: f64,
    /// Moment on the hull for each radian that the disc leans against the mast, in N m. With none,
    /// as in a rotor that hangs free, the stick does nothing when the rotor does not lift.
    pub stiffness: f64,
}

impl RotorConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        let [down, up] = self.collective;
        require(&[
            (
                positive(&[
                    self.radius,
                    self.solidity,
                    self.rpm,
                    self.inertia,
                    self.power,
                    self.cyclic,
                ]) && finite(&self.position)
                    && self.solidity < 1.0
                    && not_negative(&[self.stiffness]),
                "a rotor needs a positive size, speed, inertia, power and tilt, and a solidity below 1",
            ),
            (
                finite(&self.collective) && down < up && up <= 30.0,
                "the pitch of the blades must grow from the lever down to the lever up, to 30 degrees at most",
            ),
        ])
    }

    /// Usual speed, in rad/s.
    pub(crate) fn speed(&self) -> f64 {
        self.rpm * TAU / 60.0
    }

    fn area(&self) -> f64 {
        PI * self.radius * self.radius
    }

    /// Pitch of the blades for a lever from 0 to 1, in radians.
    fn pitch(&self, lever: f64) -> f64 {
        let [down, up] = self.collective;
        (down + (up - down) * lever).to_radians()
    }

    /// The push along the axis of the disc, in newtons.
    fn thrust(&self, pitch: f64, inflow: f64, air: &Air) -> f64 {
        let blades = pitch * (1.0 / 3.0 + air.advance.powi(2) / 2.0)
            - (inflow + air.through) / air.tip / 2.0;
        let share = SLOPE / 2.0 * blades;
        let [least, most] = PUSH;
        self.solidity * share.clamp(least, most) * air.density * self.area() * air.tip.powi(2)
    }

    /// Speed that a push of `thrust` newtons gives, in time, to the air it draws down, by the
    /// momentum the air must get. `inflow` is the speed it has now.
    fn drawn(&self, thrust: f64, inflow: f64, air: &Air) -> f64 {
        if air.density <= 0.0 {
            return 0.0;
        }
        let square = thrust.abs() / (2.0 * air.density * self.area());
        let along = air.advance * air.tip;
        let passing = along.hypot(air.through + inflow);
        // Sinking into its own wash a rotor leaves this simple picture, which would give the air
        // any speed: it is held to twice that of standing still.
        thrust.signum() * square / passing.max(0.55 * square.sqrt()).max(1.0) * air.near_ground
    }

    /// Speed of the air drawn down once push and air agree.
    fn settled(&self, pitch: f64, air: &Air) -> f64 {
        (0..60).fold(5.0, |inflow, _| {
            let next = self.drawn(self.thrust(pitch, inflow, air), inflow, air);
            inflow + 0.3 * (next - inflow)
        })
    }

    /// Drag of the blades, as the power that turning them takes, in watts.
    fn blade_drag(&self, air: &Air) -> f64 {
        self.solidity * DRAG / 8.0 * air.density * self.area() * air.tip.powi(3)
    }

    /// Power that the rotor takes, in watts: to draw the air down, to climb, and to turn the
    /// blades. Below 0 the air turns the rotor.
    fn power_for(&self, thrust: f64, inflow: f64, air: &Air) -> f64 {
        thrust * (LOSS * inflow + air.through)
            + self.blade_drag(air) * (1.0 + 4.65 * air.advance.powi(2))
    }

    /// Where the lever stands, from 0 to 1, to hold `mass` kg still, far from the ground.
    pub(crate) fn hover(&self, mass: f64) -> f64 {
        let weight = mass * GRAVITY;
        let tip = self.speed() * self.radius;
        let full = self.solidity * SLOPE / 2.0 * AIR_DENSITY * self.area() * tip.powi(2);
        let inflow = (weight / (2.0 * AIR_DENSITY * self.area())).sqrt();
        let pitch = 3.0 * (weight / full + inflow / tip / 2.0);
        let [down, up] = self.collective;
        ((pitch.to_degrees() - down) / (up - down)).clamp(0.0, 1.0)
    }
}

/// The rotor on the tail, which keeps the main one from turning the hull and turns it as asked. It
/// is driven by the main one, and turns with it.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TailRotorConfig {
    /// Where it is, in hull coordinates.
    pub position: [f64; 3],
    /// Greatest push to either side, in newtons.
    pub thrust: f64,
    /// Radius of the blades, in metres. Without it they touch nothing.
    #[serde(default)]
    pub radius: Option<f64>,
}

impl TailRotorConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        require(&[(
            finite(&self.position)
                && positive(&[self.thrust])
                && self.radius.is_none_or(|radius| positive(&[radius])),
            "a tail rotor needs a place, a positive push and no negative radius",
        )])
    }
}

/// The air that a disc meets.
#[derive(Clone, Copy, Debug)]
struct Air {
    /// In kg/m³: 0 in water, where blades made for air do nothing.
    density: f64,
    /// Speed of the tips of the blades, in m/s.
    tip: f64,
    /// Speed along the disc, as a share of that of the tips.
    advance: f64,
    /// Speed of the disc along its axis, upwards, in m/s: the air comes down through it.
    through: f64,
    /// Share of the air drawn down that the ground lets through.
    near_ground: f64,
}

/// Both rotors of a helicopter.
///
/// `throttle` is the lever that sets the pitch of the blades, `pitch` and `roll` tilt the disc, and
/// `yaw` changes the push of the tail rotor.
pub struct Rotor {
    config: RotorConfig,
    tail: TailRotorConfig,
    /// The middle of the disc and the tail rotor.
    mounts: Option<[MountId; 2]>,
    /// In rad/s.
    speed: f64,
    /// Speed of the air drawn down, in m/s; not known before the first step.
    inflow: Option<f64>,
    /// How far the disc leans against the mast, ahead and to the right, in radians.
    tilt: [f64; 2],
    /// What the engine gives now, in watts.
    power: f64,
}

impl Rotor {
    /// Builds the rotors, turning at their usual speed.
    pub fn new(config: RotorConfig, tail: TailRotorConfig) -> Self {
        Self {
            config,
            tail,
            mounts: None,
            speed: config.speed(),
            inflow: None,
            tilt: [0.0; 2],
            power: 0.0,
        }
    }

    /// How much less air is drawn down with the ground `height` metres under the disc.
    fn near_ground(&self, height: f64) -> f64 {
        let radius = self.config.radius;
        1.0 - (radius / (4.0 * height.max(radius / 2.0))).powi(2)
    }
}

impl ForceModel for Rotor {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mounts = Some(
            [self.config.position, self.tail.position]
                .map(|place| body.attach(DVec3::from_array(place))),
        );
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let c = self.config;
        let usual = c.speed();
        let [hub_mount, tail_mount] = self.mounts.expect("attached at spawn");
        let hub = step.body.mount(hub_mount);
        let fluid = step.environment.fluid(hub.position, step.time);
        let [right, up, nose] = [DVec3::X, DVec3::Y, DVec3::NEG_Z].map(|axis| hub.rotation * axis);
        let velocity = hub.velocity - fluid.flow;
        let mut air = Air {
            density: if fluid.medium == Medium::Air {
                fluid.density
            } else {
                0.0
            },
            tip: self.speed * c.radius,
            advance: 0.0,
            through: velocity.dot(up),
            near_ground: step
                .ground
                .cast(hub.position, DVec3::NEG_Y, 2.5 * c.radius)
                .map_or(1.0, |hit| self.near_ground(hit.distance)),
        };

        // The governor lowers the blades when the engine cannot keep them turning.
        let [low, high] = DROOP;
        let kept = ((self.speed / usual - low) / (high - low)).clamp(0.0, 1.0);
        let pitch = c.pitch(step.controls.throttle * kept);
        let inflow = self.inflow.unwrap_or_else(|| c.settled(pitch, &air));

        // The disc follows the stick, lags behind the hull as it turns, which steadies it, and
        // leans away from where it is going, because there the blades meet the air faster.
        let turning = |ahead: DVec3| step.body.velocity_at(hub.position + ahead) - hub.velocity;
        let (nose_up, right_down) = (turning(nose).dot(up), -turning(right).dot(up));
        let lag = 16.0 / (LOCK * self.speed);
        let away = (8.0 / 3.0 * pitch - 2.0 * (inflow + air.through) / air.tip) / air.tip;
        let stick = c.cyclic.to_radians();
        let wanted = [
            -step.controls.pitch * stick + lag * nose_up - away * velocity.dot(nose),
            step.controls.roll * stick - lag * right_down - away * velocity.dot(right),
        ];
        for (tilt, wanted) in self.tilt.iter_mut().zip(wanted) {
            *tilt += (wanted.clamp(-MOST_TILT, MOST_TILT) - *tilt) * (step.dt / lag).min(1.0);
        }
        let [ahead, aside] = self.tilt;
        let axis = (up + nose * ahead + right * aside).normalize();

        air.through = velocity.dot(axis);
        let along = velocity - axis * air.through;
        air.advance = along.length() / air.tip;
        let thrust = c.thrust(pitch, inflow, &air);
        let drawn = c.drawn(thrust, inflow, &air);
        self.inflow = Some(inflow + (drawn - inflow) * step.dt / AIR_LAG);

        // The engine gives what the governor asks, up to its power; the rest comes from the speed
        // of the rotor, or goes into it.
        let needed = c.power_for(thrust, inflow, &air);
        let asked = needed + GOVERNOR * c.inertia * self.speed * (usual - self.speed);
        self.power += (asked.clamp(0.0, c.power) - self.power) * step.dt / ENGINE_LAG;
        let torque = self.power / self.speed;
        let gained = (torque - needed / self.speed) / c.inertia * step.dt;
        self.speed = (self.speed + gained).clamp(0.3 * usual, FASTEST * usual);

        // The blades also drag along the disc.
        let drag = 2.0 * c.blade_drag(&air) / air.tip.powi(2);
        step.body
            .apply_force(hub_mount, axis * thrust - along * drag);
        let mut twist = |arm: DVec3, push: DVec3| {
            step.body.apply_force_at(hub.position + arm, push / 2.0);
            step.body.apply_force_at(hub.position - arm, -push / 2.0);
        };
        twist(nose, -up * c.stiffness * ahead);
        twist(right, -up * c.stiffness * aside);
        // Seen from above the blades turn to the left, and push the hull to the right.
        twist(nose, right * torque);

        // The tail rotor pushes to the right to turn the nose to the left.
        let tail = step.body.mount(tail_mount);
        let fluid = step.environment.fluid(tail.position, step.time);
        if fluid.medium == Medium::Air {
            let sideways = (tail.velocity - fluid.flow).dot(right);
            let push = self.tail.thrust
                * (-step.controls.yaw - sideways / TAIL_WASH)
                * (self.speed / usual).powi(2)
                * (fluid.density / AIR_DENSITY);
            step.body.apply_force(tail_mount, right * push);
        }

        step.telemetry.engines.push(EngineTelemetry {
            speed: self.speed,
            thrust,
            gear: 0,
            throttle: self.power / c.power,
        });
        step.telemetry.rotor = Some(RotorTelemetry {
            speed: self.speed / usual,
            tilt: self.tilt,
            thrust,
        });
    }

    fn reset(&mut self) {
        *self = Self {
            mounts: self.mounts,
            ..Self::new(self.config, self.tail)
        };
    }

    fn take_over(&mut self, before: &dyn ForceModel) {
        if let Some(before) = same::<Self>(before) {
            self.speed = before.speed;
            self.inflow = before.inflow;
            self.tilt = before.tilt;
            self.power = before.power;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: RotorConfig = RotorConfig {
        position: [0.0, 1.45, 0.0],
        radius: 5.0,
        solidity: 0.032,
        rpm: 400.0,
        inertia: 450.0,
        power: 220_000.0,
        collective: [0.0, 16.0],
        cyclic: 12.0,
        stiffness: 30_000.0,
    };
    const STILL: Air = Air {
        density: AIR_DENSITY,
        tip: 209.44,
        advance: 0.0,
        through: 0.0,
        near_ground: 1.0,
    };

    fn lift(lever: f64, air: &Air) -> f64 {
        let pitch = CONFIG.pitch(lever);
        CONFIG.thrust(pitch, CONFIG.settled(pitch, air), air)
    }

    #[test]
    fn the_lever_found_for_a_mass_lifts_it() {
        for mass in [700.0, 1100.0, 1400.0] {
            let share = lift(CONFIG.hover(mass), &STILL) / (mass * GRAVITY);
            assert!((share - 1.0).abs() < 0.01, "{mass} kg: {share}");
        }
    }

    #[test]
    fn hovering_takes_the_power_worked_out_by_hand() {
        // The air of a disc of 78.5 m² that holds 1100 kg comes down at √(W / 2ρA) = 7.49 m/s:
        // 10 791 N · 7.49 m/s · 1.15 = 92.9 kW. The blades take 0.032 · 0.011 / 8 · 1.225 · 78.5 ·
        // 209.4³ = 38.9 kW.
        let pitch = CONFIG.pitch(CONFIG.hover(1100.0));
        let inflow = CONFIG.settled(pitch, &STILL);
        let power = CONFIG.power_for(CONFIG.thrust(pitch, inflow, &STILL), inflow, &STILL);
        assert!((inflow - 7.49).abs() < 0.05, "{inflow} m/s");
        assert!((power / 131_800.0 - 1.0).abs() < 0.01, "{power} W");
    }

    #[test]
    fn a_rotor_lifts_more_near_the_ground_and_with_some_speed() {
        let still = lift(0.5, &STILL);
        let near = lift(
            0.5,
            &Air {
                near_ground: 0.8,
                ..STILL
            },
        );
        let moving = lift(
            0.5,
            &Air {
                advance: 0.1,
                ..STILL
            },
        );
        assert!(near > 1.05 * still, "{near} {still}");
        assert!(moving > 1.2 * still, "{moving} {still}");
    }

    #[test]
    fn blades_do_nothing_in_water() {
        let water = Air {
            density: 0.0,
            ..STILL
        };
        assert_eq!(lift(1.0, &water), 0.0);
        assert_eq!(CONFIG.power_for(0.0, 0.0, &water), 0.0);
    }

    #[test]
    fn wrong_rotors_are_refused() {
        assert!(CONFIG.check().is_ok());
        for wrong in [
            RotorConfig {
                radius: 0.0,
                ..CONFIG
            },
            RotorConfig {
                solidity: 1.0,
                ..CONFIG
            },
            RotorConfig {
                collective: [5.0, 5.0],
                ..CONFIG
            },
            RotorConfig {
                collective: [0.0, 60.0],
                ..CONFIG
            },
            RotorConfig {
                stiffness: -1.0,
                ..CONFIG
            },
        ] {
            assert!(wrong.check().is_err(), "{wrong:?}");
        }
    }
}
