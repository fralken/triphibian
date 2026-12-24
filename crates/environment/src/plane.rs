//! The simplest world: one endless plane, used by tests and scenarios.

use glam::DVec3;

use crate::{Environment, Fluid, Surface};

/// An endless level or inclined plane, with still air and no water.
#[derive(Clone, Copy, Debug)]
pub struct PlaneWorld {
    /// Rise in metres per metre travelled towards +x.
    pub gradient: f64,
    /// The same surface everywhere.
    pub surface: Surface,
}

impl PlaneWorld {
    /// Level ground at height zero.
    pub fn flat(surface: Surface) -> Self {
        Self::sloped(0.0, surface)
    }

    /// Ground through the origin rising towards +x. The gradient is the tangent of the slope angle.
    pub fn sloped(gradient: f64, surface: Surface) -> Self {
        Self { gradient, surface }
    }
}

impl Environment for PlaneWorld {
    fn height(&self, x: f64, _z: f64) -> f64 {
        self.gradient * x
    }

    fn surface(&self, _x: f64, _z: f64) -> Surface {
        self.surface
    }

    fn water_level(&self, _x: f64, _z: f64, _time: f64) -> Option<f64> {
        None
    }

    fn highest_water(&self) -> f64 {
        f64::NEG_INFINITY
    }

    fn fluid(&self, _point: DVec3, _time: f64) -> Fluid {
        Fluid::STILL_AIR
    }
}
