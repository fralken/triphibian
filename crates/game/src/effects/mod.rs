//! What the telemetry looks like: skid marks, tyre smoke and dust, and for an aircraft the trails
//! behind the wing tips and the mist over the wing, the wake and spray of a hull, and the sparks and
//! dust of one that scrapes. Effects read the simulation and never write to it.

mod particles;
mod ribbon;
mod skid;
mod sparks;
mod spray;
mod trails;
mod vapour;
mod wake;

use bevy::prelude::*;
use triphibian_sim::SurfaceKind;

pub struct EffectsPlugin;

impl Plugin for EffectsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            skid::SkidPlugin,
            particles::ParticlesPlugin,
            trails::TrailsPlugin,
            vapour::VapourPlugin,
            wake::WakePlugin,
            spray::SprayPlugin,
            sparks::SparksPlugin,
        ));
    }
}

/// Whether a surface gives way under a tyre, throwing dust instead of smoke.
pub fn is_loose(kind: SurfaceKind) -> bool {
    matches!(
        kind,
        SurfaceKind::Grass | SurfaceKind::Gravel | SurfaceKind::Sand | SurfaceKind::Snow
    )
}

/// Forgets the effects of the session that ends.
pub fn forget(world: &mut bevy::prelude::World) {
    trails::forget(world);
}
