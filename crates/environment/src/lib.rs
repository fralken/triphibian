//! What the world is made of: ground, water and air. Independent of physics and graphics.
#![warn(missing_docs)]

mod endless;
mod noise;
mod plane;
mod tile;
mod wind;

use std::sync::Arc;

use glam::DVec3;

pub use endless::{Airstrip, EndlessWorld, GENERATOR_VERSION, SEA_LEVEL, Start};
pub use plane::PlaneWorld;
pub use tile::{
    COARSE_CELLS, Coarse, LEVELS, TILE_SIDE, Tile, TileKey, grid_triangles, morph, morph_band,
    select_tiles,
};

/// Density of air at sea level, in kg/m³.
pub const AIR_DENSITY: f64 = 1.225;

/// The world seen by the simulation and by the terrain drawing.
///
/// Coordinates are in metres, with Y up. Every method must be a pure function of its arguments,
/// so that the same world can be rebuilt at any time and replays stay exact.
pub trait Environment: Send + Sync {
    /// Height of the ground at (x, z).
    fn height(&self, x: f64, z: f64) -> f64;

    /// What the ground at (x, z) is made of.
    fn surface(&self, x: f64, z: f64) -> Surface;

    /// Height of the water surface at (x, z) and `time`, or `None` where there is no water.
    fn water_level(&self, x: f64, z: f64, time: f64) -> Option<f64>;

    /// The fluid at a point: air or water, and how it moves.
    fn fluid(&self, point: DVec3, time: f64) -> Fluid;
}

/// A world can be shared, for instance between the simulation and the drawing of the terrain.
impl<T: Environment + ?Sized> Environment for Arc<T> {
    fn height(&self, x: f64, z: f64) -> f64 {
        (**self).height(x, z)
    }

    fn surface(&self, x: f64, z: f64) -> Surface {
        (**self).surface(x, z)
    }

    fn water_level(&self, x: f64, z: f64, time: f64) -> Option<f64> {
        (**self).water_level(x, z, time)
    }

    fn fluid(&self, point: DVec3, time: f64) -> Fluid {
        (**self).fluid(point, time)
    }
}

/// A patch of solid surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// Coulomb friction coefficient.
    pub friction: f64,
    /// Material, used to choose sounds and visual effects.
    pub kind: SurfaceKind,
}

/// The material of a [`Surface`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SurfaceKind {
    /// Paved road or runway.
    Asphalt,
    /// Meadow.
    Grass,
    /// Loose stones.
    Gravel,
    /// Beach or desert.
    Sand,
    /// Bare rock.
    Rock,
    /// Frozen ground.
    Ice,
    /// Lying snow.
    Snow,
    /// Built objects and vehicles.
    Metal,
}

/// The fluid around a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fluid {
    /// Density in kg/m³.
    pub density: f64,
    /// Velocity of the fluid (wind or current) in m/s.
    pub flow: DVec3,
}

impl Fluid {
    /// Air at sea level with no wind.
    pub const STILL_AIR: Self = Self {
        density: AIR_DENSITY,
        flow: DVec3::ZERO,
    };
}
