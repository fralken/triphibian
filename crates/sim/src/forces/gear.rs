//! Landing gear: the wheels of the car on their own legs, with brakes and a steered nose wheel.

use glam::DVec3;
use serde::Deserialize;

use super::wheel::{Torques, Wheel};
use crate::error::{finite, not_negative, positive, require};
use crate::{
    Body, ConfigError, ForceModel, MountId, Step, SuspensionConfig, TyreConfig, WheelConfig,
};

/// Torque that slows a wheel spinning in the air, in N m: bearings and air.
const BEARINGS: f64 = 1.5;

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
    /// Spring and damper of the leg.
    pub suspension: SuspensionConfig,
}

impl LegConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        self.suspension.check()?;
        require(&[(
            finite(&self.position) && not_negative(&[self.brake_torque, self.handbrake_torque]),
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

/// The wheels under an aircraft.
pub struct Gear {
    legs: Vec<(LegConfig, Wheel)>,
    steering: GroundSteeringConfig,
    steer: f64,
    centre: Option<MountId>,
}

impl Gear {
    /// Builds the legs, with wheels all alike.
    pub fn new(
        legs: &[LegConfig],
        steering: GroundSteeringConfig,
        wheel: WheelConfig,
        tyre: TyreConfig,
    ) -> Self {
        let legs = legs
            .iter()
            .map(|leg| {
                let top = DVec3::from_array(leg.position);
                (*leg, Wheel::new(top, leg.suspension, wheel, tyre))
            })
            .collect();
        Self {
            legs,
            steering,
            steer: 0.0,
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

        for (leg, wheel) in &mut self.legs {
            let reading = wheel.sense(step);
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
        }
        step.telemetry.braking = controls.brake > 0.0;
    }

    fn reset(&mut self) {
        self.steer = 0.0;
        for (_, wheel) in &mut self.legs {
            wheel.reset();
        }
    }
}
