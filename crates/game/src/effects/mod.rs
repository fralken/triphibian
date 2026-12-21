//! What the telemetry looks like: skid marks, tyre smoke and dust, and for an aircraft the trails
//! behind the wing tips and the mist over the wing. Effects read the simulation and never write
//! to it.

mod particles;
mod ribbon;
mod skid;
mod trails;
mod vapour;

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
