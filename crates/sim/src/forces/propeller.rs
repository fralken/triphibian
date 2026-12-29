//! An engine turning a propeller: thrust that falls as the air already comes in fast.

use std::f64::consts::TAU;

use glam::DVec3;
use serde::Deserialize;
use triphibian_environment::AIR_DENSITY;

use super::model::same;
use crate::error::{finite, not_negative, positive, require};
use crate::{Body, ConfigError, EngineTelemetry, ForceModel, Medium, MountId, Step};

/// How fast the engine speed changes, in revolutions per minute per second.
const SPOOL: f64 = 2500.0;

/// An engine and its propeller.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropellerConfig {
    /// Shaft power at full throttle, in watts.
    pub power: f64,
    /// Thrust at full throttle with the aircraft standing still, in newtons.
    pub static_thrust: f64,
    /// Share of the shaft power that pushes, at speed.
    pub efficiency: f64,
    /// Engine speed with the throttle closed.
    pub idle_rpm: f64,
    /// Engine speed at full throttle.
    pub max_rpm: f64,
    /// Where the propeller is, in hull coordinates.
    pub position: [f64; 3],
    /// Area of the flat plate that would drag as much as the propeller does when the air turns
    /// it with the throttle closed, in m². None for 0, as for a propeller that is stopped.
    #[serde(default)]
    pub idle_drag_area: f64,
    /// Radius of the blades, in metres. Without it they touch nothing.
    #[serde(default)]
    pub radius: Option<f64>,
}

impl PropellerConfig {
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
                && self.radius.is_none_or(|radius| positive(&[radius]))
                && not_negative(&[self.idle_drag_area]),
            "the engine needs positive power, thrust and radius, 0 < efficiency <= 1 and no negative drag",
        )])
    }

    /// Thrust in newtons at a throttle from 0 to 1 and `speed` m/s of air coming from ahead.
    ///
    /// Standing still it is the static thrust; fast, it tends to `efficiency · power / speed`.
    pub fn thrust(&self, throttle: f64, speed: f64) -> f64 {
        let useful = self.efficiency * self.power;
        thrust_at(self.static_thrust, useful, throttle, speed)
    }
}

/// Thrust of a propeller giving `static_thrust` standing still and, fast, `useful` watts of push:
/// at a throttle from 0 to 1 and `speed` m/s of the fluid coming from ahead.
pub(crate) fn thrust_at(static_thrust: f64, useful: f64, throttle: f64, speed: f64) -> f64 {
    throttle * static_thrust / (1.0 + speed.max(0.0) * static_thrust / useful)
}

/// An engine and propeller pushing along the nose.
pub struct Propeller {
    config: PropellerConfig,
    mount: Option<MountId>,
    rpm: f64,
}

impl Propeller {
    /// Builds the engine described by `config`, idling.
    pub fn new(config: PropellerConfig) -> Self {
        Self {
            config,
            mount: None,
            rpm: config.idle_rpm,
        }
    }
}

impl ForceModel for Propeller {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach(DVec3::from_array(self.config.position)));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let mount = self.mount.expect("attached at spawn");
        let state = step.body.mount(mount);
        let fluid = step.environment.fluid(state.position, step.time);
        let nose = state.rotation * DVec3::NEG_Z;
        let ahead = (state.velocity - fluid.flow).dot(nose);
        let throttle = step.controls.throttle;
        let c = &self.config;
        // Thinner air gives less push.
        let thickness = (fluid.density / AIR_DENSITY).min(1.0);
        // With the throttle closed the air turns the propeller and the engine, and that takes
        // energy from the aircraft. It fades as the throttle opens, as the engine takes over.
        let windmill = 0.5
            * fluid.density
            * c.idle_drag_area
            * ahead
            * ahead.abs()
            * (1.0 - throttle).clamp(0.0, 1.0).powi(2);
        // A propeller made for air does nothing in water; the engine goes on turning.
        let thrust = if fluid.medium == Medium::Air {
            c.thrust(throttle, ahead) * thickness - windmill
        } else {
            0.0
        };
        step.body.apply_force(mount, nose * thrust);

        // The revs follow the throttle, and the air turns the propeller a little.
        let drive = 0.85 * throttle.sqrt() + 0.15 * (ahead / 60.0).clamp(0.0, 1.0);
        let wanted = c.idle_rpm + (c.max_rpm - c.idle_rpm) * drive;
        let change = SPOOL * step.dt;
        self.rpm += (wanted - self.rpm).clamp(-change, change);

        step.telemetry.engines.push(EngineTelemetry {
            speed: self.rpm * TAU / 60.0,
            thrust,
            gear: 0,
            throttle,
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
