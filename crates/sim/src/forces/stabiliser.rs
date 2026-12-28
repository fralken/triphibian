//! An aid that makes a fast aircraft answer alike at every speed.
//!
//! The force on a control surface grows with the square of the speed: a stick that moves the
//! surfaces directly does little when slow and breaks the aircraft when fast. With this aid the
//! stick asks for a rate of turning instead, and the surfaces are moved to get it. It pushes
//! nothing itself: it changes the controls that the models after it see. See `docs/airplane.md`.

use glam::DVec3;
use serde::Deserialize;

use super::model::same;
use crate::error::{finite, positive, require};
use crate::{Body, ConfigError, ForceModel, GRAVITY, MountId, Step};

/// Below this airspeed, in m/s, the surfaces do next to nothing and the stick moves them directly.
const SLOWEST: f64 = 30.0;
/// Airspeed at which the gains below hold; they change with the pressure of the air.
const REFERENCE: f64 = 100.0;
/// Most by which the gains grow at low speed.
const MOST_GAIN: f64 = 4.0;
/// Travel of the elevator for each rad/s missing.
const NOW: f64 = 1.5;
/// Travel of the elevator, each second, for each rad/s missing.
const BUILT_UP: f64 = 3.0;
/// Rate asked, in rad/s, for each radian left to the greatest angle of attack.
const ANGLE_GAIN: f64 = 6.0;
/// The angle of attack is held this far below the stall, in radians.
const MARGIN: f64 = 2.0 * std::f64::consts::PI / 180.0;

/// How the aid turns the stick into motion.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StabiliserConfig {
    /// Least and most load that the stick asks for, in g.
    pub load: [f64; 2],
    /// Fastest that the stick raises or lowers the nose, in degrees per second.
    pub pitch_rate: f64,
    /// Up to this airspeed, in m/s, the ailerons move all the way; faster, less, so that the
    /// aircraft rolls as fast.
    pub roll_full_to: f64,
    /// How strongly the elevator is moved: 1 is usual.
    pub strength: f64,
}

impl StabiliserConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        let [least, most] = self.load;
        require(&[(
            finite(&self.load)
                && least < 1.0
                && most > 1.0
                && positive(&[self.pitch_rate, self.roll_full_to, self.strength]),
            "a stabiliser needs a load from under 1 g to over 1 g and positive rates and strength",
        )])
    }

    /// The rate of pitch, nose up, in rad/s, that a stick from -1 to 1 asks for at an airspeed.
    fn asked(&self, stick: f64, speed: f64) -> f64 {
        let [least, most] = self.load;
        // Turning at a rate w at a speed v takes v w of acceleration, on top of the weight.
        let load = if stick > 0.0 { most - 1.0 } else { 1.0 - least };
        stick * (load * GRAVITY / speed).min(self.pitch_rate.to_radians())
    }
}

/// The aid. It must come before the models that read the controls.
pub struct Stabiliser {
    config: StabiliserConfig,
    /// Greatest angle of attack it allows, in radians.
    greatest_angle: f64,
    at: DVec3,
    mount: Option<MountId>,
    /// Travel of the elevator built up so far, which trims the aircraft.
    built_up: f64,
}

impl Stabiliser {
    /// The aid for an aircraft whose wing stalls at `stall` radians and whose centre of mass is
    /// `at`, in hull coordinates.
    pub fn new(config: StabiliserConfig, stall: f64, at: DVec3) -> Self {
        Self {
            config,
            greatest_angle: stall - MARGIN,
            at,
            mount: None,
            built_up: 0.0,
        }
    }
}

impl ForceModel for Stabiliser {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach(self.at));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let state = step.body.mount(self.mount.expect("attached at spawn"));
        let air = step.environment.fluid(state.position, step.time);
        let velocity = state.velocity - air.flow;
        let speed = velocity.length();
        let c = &self.config;
        step.controls.roll *= (c.roll_full_to / speed.max(1.0)).min(1.0);
        if speed < SLOWEST {
            self.built_up = 0.0;
            return;
        }

        let nose = state.rotation * DVec3::NEG_Z;
        let up = state.rotation * DVec3::Y;
        let angle_of_attack = (-velocity.dot(up)).atan2(velocity.dot(nose));
        // How fast a point ahead moves up, seen from the hull.
        let rate = (step.body.velocity_at(state.position + nose) - state.velocity).dot(up);
        let asked = c
            .asked(step.controls.pitch, speed)
            .min(ANGLE_GAIN * (self.greatest_angle - angle_of_attack));

        let missing = asked - rate;
        let gain = c.strength * (REFERENCE / speed).powi(2).min(MOST_GAIN);
        let travel = |built_up: f64| gain * (NOW * missing + built_up);
        // With the elevator at its end, pushing further would only have to be undone later.
        let wanted = travel(self.built_up);
        if wanted.abs() < 1.0 || wanted * missing < 0.0 {
            self.built_up += BUILT_UP * missing * step.dt;
        }
        step.controls.pitch = travel(self.built_up).clamp(-1.0, 1.0);
    }

    fn reset(&mut self) {
        self.built_up = 0.0;
    }

    fn take_over(&mut self, before: &dyn ForceModel) {
        if let Some(before) = same::<Self>(before) {
            self.built_up = before.built_up;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: StabiliserConfig = StabiliserConfig {
        load: [-3.0, 7.0],
        pitch_rate: 35.0,
        roll_full_to: 110.0,
        strength: 1.0,
    };

    #[test]
    fn the_stick_asks_for_a_rate_when_slow_and_for_a_load_when_fast() {
        let g = |stick: f64, speed: f64| 1.0 + CONFIG.asked(stick, speed) * speed / GRAVITY;
        assert!((CONFIG.asked(1.0, 60.0) - 35.0_f64.to_radians()).abs() < 1e-12);
        assert!((g(1.0, 200.0) - 7.0).abs() < 1e-9);
        assert!((g(-1.0, 200.0) + 3.0).abs() < 1e-9);
        assert!((g(0.5, 200.0) - 4.0).abs() < 1e-9);
        assert_eq!(CONFIG.asked(0.0, 200.0), 0.0);
    }

    #[test]
    fn loads_that_leave_no_level_flight_are_refused() {
        assert!(CONFIG.check().is_ok());
        for load in [[1.5, 7.0], [-3.0, 0.5], [f64::NAN, 7.0]] {
            assert!(StabiliserConfig { load, ..CONFIG }.check().is_err());
        }
    }
}
