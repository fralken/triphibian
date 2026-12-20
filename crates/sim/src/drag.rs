//! Drag of a body moving through air or water.

use glam::DVec3;

use crate::{Body, ForceModel, MountId, Step};

/// Drag against the flow at one point: `½ ρ Cd A v²`, in whatever fluid surrounds it.
pub struct Drag {
    /// Drag coefficient times frontal area, in m².
    area: f64,
    at: DVec3,
    mount: Option<MountId>,
}

impl Drag {
    /// Drag of `area` m² (coefficient included) acting at a point in hull coordinates.
    pub fn new(area: f64, at: DVec3) -> Self {
        Self {
            area,
            at,
            mount: None,
        }
    }
}

impl ForceModel for Drag {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach(self.at));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let mount = self.mount.expect("attached at spawn");
        let state = step.body.mount(mount);
        let fluid = step.environment.fluid(state.position, step.time);
        let relative = state.velocity - fluid.flow;
        let force = -0.5 * fluid.density * self.area * relative.length() * relative;
        step.body.apply_force(mount, force);
    }
}
