//! The world as drawn: ground, sea, sky and clouds, or the ground and obstacles of a flat course.

mod clouds;
mod flat;
mod road;
pub mod sky;
pub mod terrain;
mod terrain_material;
pub mod textures;
mod water;

use bevy::prelude::*;

pub(crate) use water::without_depth_bias;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            sky::SkyPlugin,
            clouds::CloudsPlugin,
            flat::FlatPlugin,
            road::RoadPlugin,
            terrain::TerrainPlugin,
            water::WaterPlugin,
        ));
    }
}

/// Forgets the ground of the session that ends.
pub fn forget(world: &mut World) {
    terrain::forget(world);
}
