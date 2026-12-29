//! An outboard engine: a propeller under the stern that turns with the helm. It pushes a boat, and a
//! car that goes into the water.

use std::f64::consts::TAU;

use glam::{DQuat, DVec3};
use serde::Deserialize;

use super::model::same;
use super::propeller::thrust_at;
use crate::error::{finite, positive, require};
use crate::{
    Body, ConfigError, EngineTelemetry, Fixing, ForceModel, HullPart, Medium, MountId, Step, Touch,
};

/// Radius of the propeller disc, in metres: the thrust fades as the disc leaves the water.
const DISC: f64 = 0.18;

/// How fast the engine speed changes, in revolutions per minute per second.
const SPOOL: f64 = 6000.0;

/// Share of the thrust that is left when the propeller pushes backwards.
const ASTERN: f64 = 0.5;

/// An outboard engine, as read from a vehicle file.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutboardConfig {
    /// Shaft power at full throttle, in watts.
    pub power: f64,
    /// Thrust at full throttle with the boat standing still, in newtons.
    pub static_thrust: f64,
    /// Share of the shaft power that pushes, at speed.
    pub efficiency: f64,
    /// Engine speed with the throttle closed.
    pub idle_rpm: f64,
    /// Engine speed at full throttle.
    pub max_rpm: f64,
    /// Where the propeller is, in hull coordinates.
    pub position: [f64; 3],
    /// Angle the engine turns through at full helm, to either side, in degrees.
    pub max_angle: f64,
}

impl OutboardConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        require(&[(
            positive(&[
                self.power,
                self.static_thrust,
                self.efficiency,
                self.idle_rpm,
            ]) && self.efficiency <= 1.0
                && self.max_rpm >= self.idle_rpm
                && finite(&self.position)
                && (0.0..=90.0).contains(&self.max_angle),
            "the outboard engine needs positive power and thrust, 0 < efficiency <= 1 and a helm of 0 to 90 degrees",
        )])
    }
}

/// Half width and half length of the leg that carries the propeller, in metres.
const LEG: [f64; 2] = [0.05, 0.12];

impl OutboardConfig {
    /// The leg under a hull whose bottom is at height `bottom`, down to the lowest blade. What pushes it
    /// forwards is left to the stern in front of it.
    pub(crate) fn part(&self, bottom: f64, fixing: Fixing) -> HullPart {
        let [x, y, z] = self.position;
        let (low, high) = (y - DISC, (y + DISC).max(bottom));
        let half_extents = DVec3::new(LEG[0], (high - low) / 2.0, LEG[1]);
        let position = DVec3::new(x, (low + high) / 2.0, z);
        HullPart {
            fixing,
            touch: Touch::Except(DVec3::NEG_Z),
            ..HullPart::solid(half_extents, position, DQuat::IDENTITY)
        }
    }
}

/// An engine and propeller in the water.
pub struct Outboard {
    config: OutboardConfig,
    mount: Option<MountId>,
    rpm: f64,
}

impl Outboard {
    /// Builds the engine described by `config`, idling.
    pub fn new(config: OutboardConfig) -> Self {
        Self {
            config,
            mount: None,
            rpm: config.idle_rpm,
        }
    }
}

impl ForceModel for Outboard {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach(DVec3::from_array(self.config.position)));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let mount = self.mount.expect("attached at spawn");
        let state = step.body.mount(mount);
        let c = self.config;
        let controls = step.controls;
        // The pedals of a car: the throttle drives the way the selector says, the brake against it.
        let way = if controls.reverse { -1.0 } else { 1.0 };
        let mut lever = way * (controls.throttle - controls.brake);
        if lever < 0.0 {
            lever *= ASTERN;
        }

        let at = state.position;
        let level = step.environment.water_level(at.x, at.z, step.time);
        let wet = level.map_or(0.0, |level| {
            ((level - at.y + DISC) / (2.0 * DISC)).clamp(0.0, 1.0)
        });
        let mut thrust = 0.0;
        if let Some(level) = level.filter(|_| wet > 0.0) {
            // With the helm to the right the propeller pushes the stern to the left.
            let (sin, cos) = (controls.steering * c.max_angle.to_radians()).sin_cos();
            let along = state.rotation * DVec3::new(-sin, 0.0, -cos);
            let fluid = step
                .environment
                .fluid(at.with_y(at.y.min(level - 1e-3)), step.time);
            if fluid.medium == Medium::Water {
                let ahead = (state.velocity - fluid.flow).dot(along) * lever.signum();
                thrust = lever.signum()
                    * wet
                    * thrust_at(c.static_thrust, c.efficiency * c.power, lever.abs(), ahead);
                step.body.apply_force(mount, along * thrust);
            }
        }

        let amount = lever.abs();
        let wanted = c.idle_rpm + (c.max_rpm - c.idle_rpm) * amount;
        let change = SPOOL * step.dt;
        self.rpm += (wanted - self.rpm).clamp(-change, change);
        step.telemetry.engines.push(EngineTelemetry {
            speed: self.rpm * TAU / 60.0,
            thrust,
            gear: if controls.reverse { -1 } else { 0 },
            throttle: amount,
        });
    }

    fn reset(&mut self) {
        self.rpm = self.config.idle_rpm;
    }

    fn take_over(&mut self, before: &dyn ForceModel) {
        if let Some(before) = same::<Self>(before) {
            self.rpm = before.rpm;
        }
    }
}
