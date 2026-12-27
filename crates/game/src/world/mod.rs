//! The world as drawn: ground, sea, sky and clouds, or the ground and obstacles of a flat course.

mod clouds;
mod flat;
pub mod sky;
pub mod terrain;
mod terrain_material;
pub mod textures;
mod water;

use bevy::prelude::*;

pub(crate) use water::without_depth_bias;

pub struct WorldPlugin {
    /// Time of day at the start, in hours.
    pub hour: f32,
}

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            sky::SkyPlugin { hour: self.hour },
            clouds::CloudsPlugin,
            flat::FlatPlugin,
            terrain::TerrainPlugin,
            water::WaterPlugin,
        ));
    }
}
