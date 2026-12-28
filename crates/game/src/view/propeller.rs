//! What turns: the propeller, and an outboard engine with the helm.

use std::f32::consts::TAU;

use bevy::prelude::*;
use triphibian_sim::VehicleConfig;

use crate::physics::Physics;
use crate::session::Kept;
use crate::world::sky::{TimeOfDay, daylight};

/// Revolutions per second above which the blades of an aircraft blur into a disc.
const BLUR: f32 = 15.0;
/// Turns of the propeller of a boat as drawn at full revs, per second. Much slower than the real
/// one, so that at 60 frames a second its arms are seen to turn and not to stand or go backwards.
const FULL_TURNS: f32 = 5.0;

/// What is mounted on the engine.
#[derive(Component)]
pub(super) struct Engine;

/// The blades of the propeller, which spin about their shaft.
#[derive(Component)]
pub(super) struct Blades;

/// What the blades of an aircraft look like at speed.
#[derive(Component)]
pub(super) struct Disc(Handle<StandardMaterial>);

/// Where the engine is in the hull, and the hub of the propeller seen from the engine.
pub(super) fn places(vehicle: &VehicleConfig) -> (Vec3, Vec3) {
    match (vehicle, vehicle.outboard()) {
        (VehicleConfig::Plane(plane), _) => (plane.engine_position().as_vec3(), Vec3::ZERO),
        (_, Some(outboard)) => {
            let [x, y, z] = outboard.position.map(|v| v as f32);
            (Vec3::new(x, 0.0, z), Vec3::new(0.0, y, 0.0))
        }
        (_, None) => (Vec3::ZERO, Vec3::ZERO),
    }
}

/// The disc into which the blades of an aircraft blur: it grows more visible with the revs.
pub(super) fn spawn_disc(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    radius: f32,
    engine: Entity,
) {
    let blur = materials.add(StandardMaterial {
        base_color: Color::srgba(0.8, 0.8, 0.85, 0.0),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Disc(blur.clone()),
        Mesh3d(meshes.add(Circle::new(radius))),
        MeshMaterial3d(blur),
        Transform::default(),
        Visibility::Hidden,
        ChildOf(engine),
    ));
}

pub(super) fn blur_propeller(
    physics: Res<Physics>,
    (time, hour): (Res<Time>, Res<TimeOfDay>),
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut blades: Query<(&mut Transform, &mut Visibility), With<Blades>>,
    mut disc: Query<(&Disc, &mut Visibility), Without<Blades>>,
    mut angle: Local<f32>,
    mut shown: Kept<u32>,
) {
    if !physics.is_plane() {
        return;
    }
    let Some(engine) = physics.telemetry().engines.first() else {
        return;
    };
    let turns = engine.speed as f32 / TAU;
    // Slowed down so that it can be seen at a frame rate of 60.
    *angle = (*angle + turns.min(BLUR) * TAU * time.delta_secs()) % TAU;
    let blurred = turns > BLUR;
    for (mut transform, mut visibility) in &mut blades {
        transform.rotation = Quat::from_rotation_z(*angle);
        *visibility = if blurred {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    let shown = shown.get();
    let alpha = (0.25 * ((turns - 8.0) / 25.0).clamp(0.0, 1.0) * 100.0).round() as u32;
    for (disc, mut visibility) in &mut disc {
        *visibility = if alpha > 0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        // Writing to a material uploads it again, so only when it changes.
        if alpha != *shown || hour.is_changed() {
            *shown = alpha;
            if let Some(mut material) = materials.get_mut(&disc.0) {
                // Not lit: it stands on edge to the sun, which would leave it dark by day.
                let colour = Color::srgb(0.8, 0.8, 0.85).to_linear() * daylight(hour.0);
                material.base_color = colour.with_alpha(alpha as f32 / 100.0).into();
            }
        }
    }
}

/// Turns per second of the propeller as drawn: none with the engine idling, when it does not
/// push, up to [`FULL_TURNS`] at full revs, and the other way astern.
fn drawn_turns(rpm: f64, idle_rpm: f64, max_rpm: f64, astern: bool) -> f32 {
    let share = ((rpm - idle_rpm) / (max_rpm - idle_rpm).max(1.0)).clamp(0.0, 1.0) as f32;
    share * FULL_TURNS * if astern { -1.0 } else { 1.0 }
}

pub(super) fn spin_propeller(
    physics: Res<Physics>,
    time: Res<Time<Virtual>>,
    mut blades: Query<&mut Transform, With<Blades>>,
    mut angle: Local<f32>,
) {
    let Some(outboard) = physics.config.outboard() else {
        return;
    };
    let telemetry = physics.telemetry();
    let Some(engine) = telemetry.engines.last() else {
        return;
    };
    // On the road the propeller of a car is not geared to anything.
    if physics.config.has_wheels() && telemetry.water.is_empty() {
        return;
    }
    let turns = drawn_turns(
        engine.speed * 60.0 / std::f64::consts::TAU,
        outboard.idle_rpm,
        outboard.max_rpm,
        engine.gear < 0,
    );
    *angle = (*angle + turns * TAU * time.delta_secs()) % TAU;
    for mut transform in &mut blades {
        transform.rotation = Quat::from_rotation_z(*angle);
    }
}

/// How far the engine is turned about the vertical for this much helm: with the helm to the
/// right, its nose goes to the left, as the thrust does in the physics.
fn engine_angle(steering: f64, max_angle: f64) -> f32 {
    (steering * max_angle.to_radians()) as f32
}

pub(super) fn turn_engine(physics: Res<Physics>, mut engine: Query<&mut Transform, With<Engine>>) {
    let Some(outboard) = physics.config.outboard() else {
        return;
    };
    let steering = physics.sim.controls(physics.id).steering;
    for mut transform in &mut engine {
        transform.rotation = Quat::from_rotation_y(engine_angle(steering, outboard.max_angle));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_propeller_spins_only_with_the_throttle_open_and_the_other_way_astern() {
        assert_eq!(drawn_turns(800.0, 800.0, 5500.0, false), 0.0);
        let ahead = drawn_turns(5500.0, 800.0, 5500.0, false);
        assert_eq!(ahead, FULL_TURNS);
        assert_eq!(drawn_turns(5500.0, 800.0, 5500.0, true), -ahead);
        // Less than an eighth of a turn a frame, or the four arms would seem to go backwards.
        const { assert!(FULL_TURNS / 60.0 < 0.125) };
    }

    #[test]
    fn the_engine_turns_with_the_helm_as_its_thrust_does() {
        let nose = Quat::from_rotation_y(engine_angle(1.0, 35.0)) * Vec3::NEG_Z;
        assert!(nose.x < -0.5 && nose.z < 0.0, "{nose}");
        assert_eq!(engine_angle(0.0, 35.0), 0.0);
    }
}
