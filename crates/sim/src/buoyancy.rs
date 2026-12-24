//! Buoyancy of a hull: the hull box is cut into cells, and each cell is pushed up by the weight of
//! the water it displaces.
//!
//! Only the vertical is modelled: the push of the water, and a damping of the up and down motion
//! relative to the water, without which a hull would bob for ever. Drag along the surface,
//! slamming and the push down the slope of a wave are not here.

use glam::{DMat3, DVec3};
use serde::Deserialize;

use crate::{Body, ConfigError, ForceModel, GRAVITY, MountId, Step, WATER_DENSITY, WaterTelemetry};

/// How a hull floats, as read from a vehicle file.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuoyancyConfig {
    /// Share of the volume of the hull box that keeps water out, above 0 and at most 1. A vehicle
    /// is not a sealed box: at 1 a car would float like a cork. There is no flooding, so the share
    /// never changes.
    pub share: f64,
    /// Number of cells across, up and along the hull box.
    pub cells: [usize; 3],
    /// Damping of the up and down motion, as a ratio of the critical damping of one sealed layer
    /// of cells as deep as half the hull. 0 to 2.
    pub damping: f64,
}

impl BuoyancyConfig {
    /// Refuses values that make no physical sense.
    pub fn check(&self) -> Result<(), ConfigError> {
        let [across, up, along] = self.cells;
        if !(self.share > 0.0 && self.share <= 1.0) {
            return Err(ConfigError::Invalid(
                "the buoyant share is above 0, up to 1",
            ));
        }
        if !((2..=8).contains(&across) && (1..=8).contains(&up) && (2..=8).contains(&along)) {
            return Err(ConfigError::Invalid(
                "buoyancy needs 2 to 8 cells across and along, and 1 to 8 up",
            ));
        }
        if !(0.0..=2.0).contains(&self.damping) {
            return Err(ConfigError::Invalid("the buoyancy damping is from 0 to 2"));
        }
        Ok(())
    }
}

/// The buoyancy of a hull box.
pub struct Buoyancy {
    /// Centres of the cells, in hull coordinates.
    centres: Vec<DVec3>,
    /// Half sizes of one cell.
    half: DVec3,
    /// Weight of water, in newtons, that a whole cell displaces.
    lift: f64,
    /// Vertical damping of a whole cell, in N s/m.
    damping: f64,
    mounts: Vec<MountId>,
}

impl Buoyancy {
    /// Buoyancy of a box of `half_extents` centred on the hull.
    pub fn new(half_extents: DVec3, config: &BuoyancyConfig) -> Self {
        let [across, up, along] = config.cells;
        let count = DVec3::new(across as f64, up as f64, along as f64);
        let half = half_extents / count;
        let mut centres = Vec::with_capacity(across * up * along);
        for i in 0..across {
            for j in 0..up {
                for k in 0..along {
                    let index = DVec3::new(i as f64, j as f64, k as f64);
                    centres.push(half * (2.0 * index + DVec3::ONE) - half_extents);
                }
            }
        }
        let volume = 8.0 * half.x * half.y * half.z;
        let plan = 4.0 * half.x * half.z;
        Self {
            centres,
            half,
            lift: WATER_DENSITY * GRAVITY * volume * config.share,
            damping: 2.0
                * config.damping
                * WATER_DENSITY
                * plan
                * (GRAVITY * half_extents.y).sqrt(),
            mounts: Vec::new(),
        }
    }
}

impl ForceModel for Buoyancy {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mounts = self.centres.iter().map(|&c| body.attach(c)).collect();
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let highest = step.environment.highest_water();
        // No point of a cell is further from its centre than this.
        let reach = self.half.length();
        for &mount in &self.mounts {
            let state = step.body.mount(mount);
            let at = state.position;
            if at.y - reach > highest {
                continue;
            }
            let Some(level) = step.environment.water_level(at.x, at.z, step.time) else {
                continue;
            };
            // Half the height the turned cell takes up in the world.
            let turn = DMat3::from_quat(state.rotation);
            let h = turn.row(1).abs().dot(self.half);
            let wet = ((level - at.y + h) / (2.0 * h)).clamp(0.0, 1.0);
            if wet == 0.0 {
                continue;
            }
            // The centre of the part under water.
            let point = at - DVec3::Y * (h * (1.0 - wet));
            let water = step.environment.fluid(point, step.time);
            let rising = step.body.velocity_at(point).y - water.flow.y;
            let force = DVec3::Y * (wet * (self.lift - self.damping * rising));
            step.body.apply_force_at(point, force);
            step.telemetry
                .water
                .push(WaterTelemetry { point, wet, force });
        }
    }
}
