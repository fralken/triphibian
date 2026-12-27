//! Lights that work: paints that glow only while braking or reversing, or with the power of a
//! jet engine.

use bevy::prelude::*;

use crate::files::vehicle_look::Lit;
use crate::physics::Physics;

/// The materials to switch, when each is lit, and how brightly.
#[derive(Resource, Default)]
pub(super) struct Lights(pub Vec<(Handle<StandardMaterial>, Lit, LinearRgba)>);

/// What is left of the glow of a jet engine at idle.
const AT_IDLE: f32 = 0.1;
/// Steps in which that glow changes.
const STEPS: f32 = 64.0;

/// What the lights go by.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Shown {
    braking: bool,
    reversing: bool,
    /// Power of a jet engine, from 0 to `STEPS`.
    power: f32,
}

/// How bright a light is, from 0 to 1.
fn brightness(lit: Lit, shown: Shown) -> f32 {
    let on = |on: bool| f32::from(u8::from(on));
    match lit {
        Lit::Always => 1.0,
        Lit::Braking => on(shown.braking),
        Lit::Reversing => on(shown.reversing),
        Lit::Power => AT_IDLE + (1.0 - AT_IDLE) * shown.power / STEPS,
    }
}

pub(super) fn switch(
    physics: Res<Physics>,
    lights: Res<Lights>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut last: Local<Option<Shown>>,
) {
    let shown = Shown {
        braking: physics.telemetry().braking,
        reversing: physics.engine().is_some_and(|e| e.gear < 0),
        power: (physics.jet_power() * STEPS).round(),
    };
    // Writing to a material uploads it again, so only when a light changes.
    if *last == Some(shown) {
        return;
    }
    *last = Some(shown);
    for (light, lit, glow) in &lights.0 {
        if let Some(mut material) = materials.get_mut(light) {
            material.emissive = *glow * brightness(*lit, shown);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nozzle_glows_with_the_power_and_a_brake_light_does_not() {
        let at = |power: f32, lit| {
            let shown = Shown {
                braking: false,
                reversing: false,
                power: power * STEPS,
            };
            brightness(lit, shown)
        };
        assert!((at(0.0, Lit::Power) - AT_IDLE).abs() < 1e-6);
        assert!((at(1.0, Lit::Power) - 1.0).abs() < 1e-6);
        assert!(at(0.5, Lit::Power) > at(0.2, Lit::Power));
        assert_eq!(at(1.0, Lit::Braking), 0.0);
    }
}
