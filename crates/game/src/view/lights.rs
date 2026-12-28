//! Lights that work: paints that glow only while braking, reversing or in the dark, or with the
//! power of a jet engine, and headlights, which come on by themselves when it gets dark.

use std::f32::consts::PI;

use bevy::prelude::*;

use crate::files::vehicle_look::{Beam, Lit};
use crate::physics::Physics;
use crate::session::Kept;
use crate::world::sky::{TimeOfDay, is_dark};

/// The materials to switch, when each is lit, and how brightly.
#[derive(Resource, Default)]
pub(super) struct Lights(pub Vec<(Handle<StandardMaterial>, Lit, LinearRgba)>);

/// What is left of the glow of a jet engine at idle.
const AT_IDLE: f32 = 0.1;
/// Brake lights are also tail lights: what they give in the dark while not braking.
const TAIL: f32 = 0.12;
/// Light on a surface that faces a headlight at the end of its reach, in lux: that of the moon here.
const AT_REACH: f32 = 200.0;
/// Colour of the headlights.
const WARM: Color = Color::srgb(1.0, 0.93, 0.8);
/// Steps in which that glow changes.
const STEPS: f32 = 64.0;

/// What the lights go by.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Shown {
    braking: bool,
    reversing: bool,
    dark: bool,
    /// Power of a jet engine, from 0 to `STEPS`.
    power: f32,
}

/// How bright a light is, from 0 to 1.
fn brightness(lit: Lit, shown: Shown) -> f32 {
    let on = |on: bool| f32::from(u8::from(on));
    match lit {
        Lit::Always => 1.0,
        Lit::Braking => on(shown.braking).max(TAIL * on(shown.dark)),
        Lit::Reversing => on(shown.reversing),
        Lit::Dark => on(shown.dark),
        Lit::Power => AT_IDLE + (1.0 - AT_IDLE) * shown.power / STEPS,
    }
}

#[derive(Component)]
pub(super) struct Headlight;

/// The light of a headlight at `at`, in the coordinates of what it is mounted on.
///
/// It throws no shadows: they would cost another drawing of the scene for each lamp.
pub(super) fn headlight(beam: &Beam, at: Vec3) -> impl Bundle {
    let outer = beam.spread.to_radians() / 2.0;
    (
        Headlight,
        SpotLight {
            color: WARM,
            // Bevy spreads the lumens of a spot light over the whole sphere, whatever its cone.
            intensity: 4.0 * PI * AT_REACH * beam.reach * beam.reach,
            // Past its reach it fades to nothing.
            range: 2.0 * beam.reach,
            outer_angle: outer,
            inner_angle: 0.4 * outer,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_x(-beam.down.to_radians())),
        Visibility::Hidden,
    )
}

pub(super) fn switch(
    physics: Res<Physics>,
    hour: Res<TimeOfDay>,
    lights: Res<Lights>,
    mut headlights: Query<&mut Visibility, With<Headlight>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut last: Kept<Option<Shown>>,
) {
    let shown = Shown {
        braking: physics.telemetry().braking,
        reversing: physics.engine().is_some_and(|e| e.gear < 0),
        dark: is_dark(hour.0),
        power: (physics.jet_power() * STEPS).round(),
    };
    // Writing to a material uploads it again, so only when a light changes.
    if *last.get() == Some(shown) {
        return;
    }
    *last.get() = Some(shown);
    for mut visibility in &mut headlights {
        *visibility = if shown.dark {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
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
                dark: false,
                power: power * STEPS,
            };
            brightness(lit, shown)
        };
        assert!((at(0.0, Lit::Power) - AT_IDLE).abs() < 1e-6);
        assert!((at(1.0, Lit::Power) - 1.0).abs() < 1e-6);
        assert!(at(0.5, Lit::Power) > at(0.2, Lit::Power));
        assert_eq!(at(1.0, Lit::Braking), 0.0);
    }

    #[test]
    fn in_the_dark_headlights_are_on_and_brake_lights_are_dim_until_braking() {
        let at = |dark, braking, lit| {
            let shown = Shown {
                braking,
                reversing: false,
                dark,
                power: 0.0,
            };
            brightness(lit, shown)
        };
        assert_eq!(at(true, false, Lit::Dark), 1.0);
        assert_eq!(at(false, true, Lit::Dark), 0.0);
        assert_eq!(at(true, false, Lit::Braking), TAIL);
        assert_eq!(at(true, true, Lit::Braking), 1.0);
        assert_eq!(at(true, false, Lit::Reversing), 0.0);
    }

    #[test]
    fn a_headlight_points_ahead_and_a_little_down() {
        let beam = Beam {
            reach: 60.0,
            spread: 50.0,
            down: 3.0,
        };
        let mut world = World::new();
        let lamp = world.spawn(headlight(&beam, Vec3::ZERO)).id();
        let forward = *world.get::<Transform>(lamp).expect("placed").forward();
        assert!(forward.z < -0.99 && forward.x.abs() < 1e-6);
        assert!((forward.y + 3.0_f32.to_radians().sin()).abs() < 1e-6);
    }
}
