//! What the world is made of: ground, water and air. Independent of physics and graphics.
#![warn(missing_docs)]

mod config;
mod endless;
mod flat;
mod noise;
mod plane;
mod road;
mod sea;
mod shore;
mod tile;
mod waves;
mod wind;

use std::sync::Arc;

use glam::DVec3;
use serde::Deserialize;

pub use config::{
    AirstripsConfig, BumpsConfig, ConditionsConfig, FrictionConfig, GroundConfig, HillsConfig,
    Kind, LandConfig, MountainsConfig, WorldConfig, WorldError, WorldFile,
};
pub use endless::{Airstrip, EndlessWorld, GENERATOR_VERSION, SEA_LEVEL, Start};
pub use flat::{
    FlatConfig, FlatWorld, ObstacleConfig, ObstacleShape, PATCHED, Patch, StartConfig, WaterConfig,
};
pub use plane::PlaneWorld;
pub use road::{Along, Road, RoadConfig};
pub use sea::SeaWorld;
pub use shore::{dry_land, nearest, open_water};
pub use tile::{
    COARSE_CELLS, Coarse, LEVELS, TILE_SIDE, Tile, TileKey, grid_triangles, morph, morph_band,
    select_tiles,
};
pub use waves::{COUNT as WAVE_COUNT, WaveComponent, Waves};

/// Density of air at sea level, in kg/m³.
pub const AIR_DENSITY: f64 = 1.225;

/// Density of sea water, in kg/m³.
pub const WATER_DENSITY: f64 = 1025.0;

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
    ///
    /// Near a shore the surface can lie below the ground around it: the depth of the water is
    /// this level minus the height of the ground.
    fn water_level(&self, x: f64, z: f64, time: f64) -> Option<f64>;

    /// A height that no water surface of this world ever passes, at any place and time; minus
    /// infinity in a world without water. Anything above it can skip asking about the water.
    ///
    /// It has no default, so that a world which wraps another cannot forget to pass it on.
    fn highest_water(&self) -> f64;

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

    fn highest_water(&self) -> f64 {
        (**self).highest_water()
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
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
    /// Crates and planks.
    Wood,
    /// Cones and balls.
    Rubber,
}

/// What a point is in: models that are made for air or for water ask this, and the others use
/// the density.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Medium {
    /// Air, above the water and over the land.
    Air,
    /// Water, below its surface.
    Water,
}

/// The fluid around a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fluid {
    /// Air or water.
    pub medium: Medium,
    /// Density in kg/m³.
    pub density: f64,
    /// Velocity of the fluid (wind or current) in m/s.
    pub flow: DVec3,
}

impl Fluid {
    /// Air at sea level with no wind.
    pub const STILL_AIR: Self = Self::air(DVec3::ZERO);

    /// Water with no current.
    pub const STILL_WATER: Self = Self::water(DVec3::ZERO);

    /// Air at sea level moving at `flow`.
    pub const fn air(flow: DVec3) -> Self {
        Self {
            medium: Medium::Air,
            density: AIR_DENSITY,
            flow,
        }
    }

    /// Water moving at `flow`.
    pub const fn water(flow: DVec3) -> Self {
        Self {
            medium: Medium::Water,
            density: WATER_DENSITY,
            flow,
        }
    }
}
