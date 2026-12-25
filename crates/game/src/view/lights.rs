//! Lights that work: paints that glow only while braking or reversing.

use bevy::prelude::*;

use crate::files::vehicle_look::Lit;
use crate::physics::Physics;

/// The materials to switch, when each is lit, and how brightly.
#[derive(Resource, Default)]
pub(super) struct Lights(pub Vec<(Handle<StandardMaterial>, Lit, LinearRgba)>);

pub(super) fn switch(
    physics: Res<Physics>,
    lights: Res<Lights>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shown: Local<Option<(bool, bool)>>,
) {
    let telemetry = physics.telemetry();
    let reversing = telemetry.engines.first().is_some_and(|e| e.gear < 0);
    let wanted = (telemetry.braking, reversing);
    // Writing to a material uploads it again, so only when a light changes.
    if *shown == Some(wanted) {
        return;
    }
    *shown = Some(wanted);
    for (light, lit, glow) in &lights.0 {
        let on = match lit {
            Lit::Always => true,
            Lit::Braking => wanted.0,
            Lit::Reversing => wanted.1,
        };
        if let Some(mut material) = materials.get_mut(light) {
            material.emissive = if on { *glow } else { LinearRgba::BLACK };
        }
    }
}
