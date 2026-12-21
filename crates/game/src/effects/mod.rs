//! What the telemetry looks like: skid marks, tyre smoke and dust. Effects read the simulation and
//! never write to it.

mod particles;
mod ribbon;
mod skid;

use bevy::prelude::*;
use triphibian_sim::SurfaceKind;

pub struct EffectsPlugin;

impl Plugin for EffectsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((skid::SkidPlugin, particles::ParticlesPlugin));
    }
}

/// Whether a surface gives way under a tyre, throwing dust instead of smoke.
pub fn is_loose(kind: SurfaceKind) -> bool {
    matches!(
        kind,
        SurfaceKind::Grass | SurfaceKind::Gravel | SurfaceKind::Sand | SurfaceKind::Snow
    )
}
