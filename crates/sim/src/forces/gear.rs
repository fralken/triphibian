//! Landing gear: the wheels of the car on their own legs, with brakes and a steered nose wheel.

use glam::DVec3;
use serde::Deserialize;

use super::model::same;
use super::wheel::{Torques, Wheel};
use crate::error::{finite, not_negative, positive, require};
use crate::{
    Body, ConfigError, ForceModel, MountId, Step, SuspensionConfig, TyreConfig, WheelConfig,
};

/// Torque that slows a wheel spinning in the air, in N m: bearings and air.
const BEARINGS: f64 = 1.5;
/// Speeds, as multiples of that of the stall, above which wheels fold and below which they come out.
/// The second is well above a sensible landing.
const FOLD_ABOVE: f64 = 1.6;
const UNFOLD_BELOW: f64 = 1.4;
/// Seconds the wheels take to fold, and seconds without ground under them before they begin: a
/// bounce on a fast run must not take them away.
const FOLDING: f64 = 3.0;
const CLEAR_FOR: f64 = 1.0;

/// One leg with its wheel.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegConfig {
    /// Top of the strut, in hull coordinates.
    pub position: [f64; 3],
    /// Whether the rudder pedals steer this wheel.
    pub steered: bool,
    /// Torque at full brake pedal, in N m.
    pub brake_torque: f64,
    /// Torque with the parking brake on, in N m.
    pub handbrake_torque: f64,
    /// Where the centre of the wheel is when it is folded away, in hull coordinates. Without it the
    /// leg stays out.
    #[serde(default)]
    pub folded: Option<[f64; 3]>,
    /// Spring and damper of the leg.
    pub suspension: SuspensionConfig,
}

impl LegConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        self.suspension.check()?;
        require(&[(
            finite(&self.position)
                && finite(&self.folded.unwrap_or_default())
                && not_negative(&[self.brake_torque, self.handbrake_torque]),
            "a leg of the gear needs a place, and no negative brakes",
        )])
    }
}

/// Steering of the nose wheel.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundSteeringConfig {
    /// Largest angle, in degrees.
    pub max_angle: f64,
    /// How fast it turns, in degrees per second.
    pub rate: f64,
    /// Speed in m/s at which the travel is halved, so that a fast run is not twitchy.
    pub fade_speed: f64,
}

impl GroundSteeringConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        require(&[(
            positive(&[self.rate, self.fade_speed]) && not_negative(&[self.max_angle]),
            "the nose wheel needs a positive rate and fade speed, and no negative angle",
        )])
    }
}

/// Wheels that fold away by themselves in fast flight, and come out again when it slows down.
///
/// Folded, or on its way, a wheel feels no ground. With the ground where the legs should go they
/// stay as they are, or they would throw up an aircraft that lies on its belly.
struct Folding {
    /// Speeds, in m/s, above which the wheels fold and below which they come out.
    speeds: [f64; 2],
    wanted: bool,
    /// How far in they are: 0 out, 1 folded.
    share: f64,
    /// Seconds since there was ground under a leg.
    clear: f64,
}

impl Folding {
    fn new(stall_speed: f64) -> Self {
        Self {
            speeds: [FOLD_ABOVE, UNFOLD_BELOW].map(|k| k * stall_speed),
            wanted: false,
            share: 0.0,
            clear: 0.0,
        }
    }

    fn follow(&mut self, speed: f64, ground_near: bool, dt: f64) {
        if ground_near {
            self.clear = 0.0;
            return;
        }
        self.clear += dt;
        let [fast, slow] = self.speeds;
        if speed < slow {
            self.wanted = false;
        } else if speed > fast && self.clear > CLEAR_FOR {
            self.wanted = true;
        }
        let way = if self.wanted { dt } else { -dt } / FOLDING;
        self.share = (self.share + way).clamp(0.0, 1.0);
    }

    fn reset(&mut self) {
        self.wanted = false;
        self.share = 0.0;
        self.clear = 0.0;
    }
}

/// The wheels under an aircraft.
pub struct Gear {
    legs: Vec<(LegConfig, Wheel)>,
    steering: GroundSteeringConfig,
    steer: f64,
    folding: Folding,
    centre: Option<MountId>,
}

impl Gear {
    /// Builds the legs, with wheels all alike. Each hangs on the attachment of the same number. `stall_speed` of the aircraft, in m/s, is what those
    /// that fold go by.
    pub fn new(
        legs: &[LegConfig],
        steering: GroundSteeringConfig,
        wheel: WheelConfig,
        tyre: TyreConfig,
        stall_speed: f64,
    ) -> Self {
        let legs = legs
            .iter()
            .enumerate()
            .map(|(index, leg)| {
                let top = DVec3::from_array(leg.position);
                let wheel = Wheel::new(top, leg.suspension, wheel, tyre);
                (*leg, wheel.on(index))
            })
            .collect();
        Self {
            legs,
            steering,
            steer: 0.0,
            folding: Folding::new(stall_speed),
            centre: None,
        }
    }
}

impl ForceModel for Gear {
    fn attach(&mut self, body: &mut dyn Body) {
        self.centre = Some(body.attach(DVec3::ZERO));
        for (_, wheel) in &mut self.legs {
            wheel.attach(body);
        }
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let controls = step.controls;
        let centre = step.body.mount(self.centre.expect("attached at spawn"));
        let speed = centre.velocity.dot(centre.rotation * DVec3::NEG_Z);

        let s = self.steering;
        let travel = s.max_angle.to_radians() / (1.0 + (speed / s.fade_speed).powi(2));
        let change = s.rate.to_radians() * step.dt;
        self.steer += (controls.steering * travel - self.steer).clamp(-change, change);

        let ground: Vec<_> = self.legs.iter().map(|(_, w)| w.ground(step)).collect();
        let mut legs = self.legs.iter().zip(&ground);
        let near = legs.any(|((leg, _), hit)| leg.folded.is_some() && hit.is_some());
        self.folding.follow(speed, near, step.dt);
        let share = self.folding.share;

        for ((leg, wheel), hit) in self.legs.iter_mut().zip(ground) {
            let folded = leg.folded.filter(|_| share > 0.0);
            let reading = wheel.sense(step, hit.filter(|_| folded.is_none()));
            let load = wheel.spring_force(&reading);
            let torques = Torques {
                drive: 0.0,
                resist: BEARINGS
                    + controls.brake * leg.brake_torque
                    + controls.handbrake * leg.handbrake_torque,
                inertia: 0.0,
            };
            let steer = if leg.steered { self.steer } else { 0.0 };
            wheel.roll(step, &reading, load, steer, torques);
            if let (Some(place), Some(told)) = (folded, step.telemetry.wheels.last_mut()) {
                // Slow at both ends of the way.
                let eased = share * share * (3.0 - 2.0 * share);
                told.hub = told.hub.lerp(DVec3::from_array(place), eased);
            }
        }
        step.telemetry.braking = controls.brake > 0.0;
    }

    fn reset(&mut self) {
        self.steer = 0.0;
        self.folding.reset();
        for (_, wheel) in &mut self.legs {
            wheel.reset();
        }
    }

    fn take_over(&mut self, before: &dyn ForceModel) {
        if let Some(before) = same::<Self>(before) {
            self.steer = before.steer;
            self.folding = Folding {
                speeds: self.folding.speeds,
                ..before.folding
            };
            for ((_, wheel), (_, old)) in self.legs.iter_mut().zip(&before.legs) {
                wheel.take_over(old);
            }
        }
    }
}
