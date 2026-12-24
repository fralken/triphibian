//! Open sea with a flat bed: the world for tests and scenarios of things that float.

use glam::DVec3;

use crate::{Environment, Fluid, SEA_LEVEL, Surface, SurfaceKind, Waves};

/// Sea everywhere, with a flat bed of sand and no wind.
#[derive(Clone, Copy, Debug)]
pub struct SeaWorld {
    /// Depth of the bed below [`SEA_LEVEL`], in metres.
    pub depth: f64,
    /// The waves on the surface; [`Waves::CALM`] for a flat sea.
    pub waves: Waves,
}

impl Environment for SeaWorld {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        SEA_LEVEL - self.depth
    }

    fn surface(&self, _x: f64, _z: f64) -> Surface {
        Surface {
            friction: 0.6,
            kind: SurfaceKind::Sand,
        }
    }

    fn water_level(&self, x: f64, z: f64, time: f64) -> Option<f64> {
        let level = SEA_LEVEL + self.waves.height(x, z, time);
        (self.height(x, z) < level).then_some(level)
    }

    fn highest_water(&self) -> f64 {
        SEA_LEVEL + self.waves.highest()
    }

    fn fluid(&self, point: DVec3, time: f64) -> Fluid {
        match self.water_level(point.x, point.z, time) {
            Some(level) if point.y < level => {
                let depth = point - DVec3::Y * SEA_LEVEL;
                Fluid::water(self.waves.velocity(depth, time))
            }
            _ => Fluid::STILL_AIR,
        }
    }
}
