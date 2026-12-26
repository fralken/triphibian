//! An air brake: plates that open into the flow to slow an aircraft down.

use glam::DVec3;
use serde::Deserialize;

use crate::error::{finite, positive, require};
use crate::{Body, ConfigError, ForceModel, Medium, MountId, Step};

/// Drag coefficient of a flat plate across the flow.
const PLATE_DRAG: f64 = 1.2;

/// Two plates, one on each side, hinged at their front edge. The hand brake opens them.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AirBrakeConfig {
    /// Middle of the front edge of the plate on the right, in hull coordinates.
    pub position: [f64; 3],
    /// Height and length of a plate, in metres.
    pub size: [f64; 2],
    /// How far the plates open, in degrees.
    pub angle: f64,
}

impl AirBrakeConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        require(&[(
            finite(&self.position)
                && positive(&self.size)
                && self.angle > 0.0
                && self.angle <= 90.0,
            "an air brake needs plates of a positive size that open by 0 to 90 degrees",
        )])
    }

    /// Drag coefficient times area of both plates, open, in m².
    pub fn area(&self) -> f64 {
        let [height, length] = self.size;
        PLATE_DRAG * 2.0 * height * length * self.angle.to_radians().sin().powi(2)
    }
}

/// The two plates. They work in air only.
pub struct AirBrake {
    config: AirBrakeConfig,
    /// Right and left.
    mounts: Vec<MountId>,
}

impl AirBrake {
    /// Builds the plates described by `config`, closed.
    pub fn new(config: AirBrakeConfig) -> Self {
        Self {
            config,
            mounts: Vec::new(),
        }
    }
}

impl ForceModel for AirBrake {
    fn attach(&mut self, body: &mut dyn Body) {
        let [x, y, z] = self.config.position;
        self.mounts = [x, -x].map(|x| body.attach(DVec3::new(x, y, z))).to_vec();
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let each = self.config.area() / 2.0 * step.controls.handbrake;
        if each == 0.0 {
            return;
        }
        for &mount in &self.mounts {
            let state = step.body.mount(mount);
            let fluid = step.environment.fluid(state.position, step.time);
            if fluid.medium != Medium::Air {
                continue;
            }
            let relative = state.velocity - fluid.flow;
            let force = -0.5 * fluid.density * each * relative.length() * relative;
            step.body.apply_force(mount, force);
        }
    }
}
