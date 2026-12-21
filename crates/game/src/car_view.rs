//! The car as drawn: body, wheels that steer, spin and follow the suspension, and lights.

use bevy::prelude::*;

use crate::physics::Physics;
use crate::scene::Origin;

/// Width of a tyre, in metres.
pub const TYRE_WIDTH: f32 = 0.22;

pub struct CarViewPlugin;

impl Plugin for CarViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, build)
            .add_systems(Update, (move_car, move_wheels, switch_lights));
    }
}

#[derive(Component)]
struct CarBody;

/// Turns with the steering and moves with the suspension. Indexed like the telemetry.
#[derive(Component)]
struct WheelPivot(usize);

/// Turns about the axle.
#[derive(Component)]
struct WheelSpin(usize);

#[derive(Resource)]
struct Lights {
    brake: Handle<StandardMaterial>,
    reverse: Handle<StandardMaterial>,
}

fn build(
    mut commands: Commands,
    physics: Res<Physics>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut paint = |colour: Color, rough: f32, metallic: f32| {
        materials.add(StandardMaterial {
            base_color: colour,
            perceptual_roughness: rough,
            metallic,
            ..default()
        })
    };
    let body = paint(Color::srgb(0.75, 0.08, 0.06), 0.3, 0.3);
    let trim = paint(Color::srgb(0.08, 0.08, 0.09), 0.6, 0.0);
    let glass = paint(Color::srgb(0.12, 0.18, 0.24), 0.1, 0.6);
    let rubber = paint(Color::srgb(0.035, 0.035, 0.035), 0.9, 0.0);
    let alloy = paint(Color::srgb(0.75, 0.76, 0.78), 0.35, 0.8);
    let headlight = paint(Color::srgb(0.95, 0.93, 0.8), 0.2, 0.0);
    let brake = paint(Color::srgb(0.25, 0.02, 0.02), 0.3, 0.0);
    let reverse = paint(Color::srgb(0.5, 0.5, 0.5), 0.3, 0.0);

    let half = Vec3::from_array(physics.config.body.half_extents.map(|v| v as f32));
    let (width, length) = (half.x * 2.0, half.z * 2.0);
    let car = commands
        .spawn((CarBody, Transform::default(), Visibility::default()))
        .id();
    // Boxes as (size, centre, material), in hull coordinates.
    let mut part = |size: Vec3, centre: Vec3, material: &Handle<StandardMaterial>| {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::from_size(size))),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(centre),
            ChildOf(car),
        ));
    };
    // The body hides the top of the wheels.
    part(
        Vec3::new(width, 0.4, length),
        Vec3::new(0.0, -0.06, 0.0),
        &body,
    );
    part(
        Vec3::new(width - 0.55, 0.12, length - 0.2),
        Vec3::new(0.0, -0.31, 0.0),
        &trim,
    );
    part(
        Vec3::new(width - 0.25, 0.34, 1.7),
        Vec3::new(0.0, 0.3, 0.35),
        &glass,
    );
    part(
        Vec3::new(width - 0.2, 0.07, 1.35),
        Vec3::new(0.0, 0.5, 0.4),
        &body,
    );
    for side in [-1.0, 1.0] {
        let x = side * (half.x - 0.25);
        part(
            Vec3::new(0.3, 0.1, 0.03),
            Vec3::new(x, 0.0, -half.z - 0.01),
            &headlight,
        );
        part(
            Vec3::new(0.32, 0.1, 0.03),
            Vec3::new(x, 0.0, half.z + 0.01),
            &brake,
        );
        part(
            Vec3::new(0.12, 0.08, 0.03),
            Vec3::new(x - side * 0.3, 0.0, half.z + 0.01),
            &reverse,
        );
    }

    let mut index = 0;
    for axle in &physics.config.axles {
        for side in [-1.0, 1.0] {
            let hub = Vec3::new(
                side * axle.half_track as f32,
                (axle.height - axle.suspension.rest_length) as f32,
                axle.position as f32,
            );
            let radius = physics.config.wheel.radius as f32;
            let pivot = commands
                .spawn((
                    WheelPivot(index),
                    Transform::from_translation(hub),
                    Visibility::default(),
                    ChildOf(car),
                ))
                .id();
            let spin = commands
                .spawn((
                    WheelSpin(index),
                    Transform::default(),
                    Visibility::default(),
                    ChildOf(pivot),
                ))
                .id();
            let across =
                Transform::from_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
            commands.spawn((
                Mesh3d(meshes.add(Cylinder::new(radius, TYRE_WIDTH))),
                MeshMaterial3d(rubber.clone()),
                across,
                ChildOf(spin),
            ));
            commands.spawn((
                Mesh3d(meshes.add(Cylinder::new(radius * 0.6, TYRE_WIDTH + 0.01))),
                MeshMaterial3d(alloy.clone()),
                across,
                ChildOf(spin),
            ));
            // Two dark spokes, so that the rotation can be seen.
            for turn in [0.0, std::f32::consts::FRAC_PI_2] {
                commands.spawn((
                    Mesh3d(meshes.add(Cuboid::new(TYRE_WIDTH + 0.02, radius * 1.1, 0.05))),
                    MeshMaterial3d(trim.clone()),
                    Transform::from_rotation(Quat::from_rotation_x(turn)),
                    ChildOf(spin),
                ));
            }
            index += 1;
        }
    }
    commands.insert_resource(Lights { brake, reverse });
}

fn move_car(
    physics: Res<Physics>,
    time: Res<Time<Fixed>>,
    origin: Res<Origin>,
    mut car: Single<&mut Transform, With<CarBody>>,
) {
    let (position, rotation) = physics.drawn_pose(&origin, time.overstep_fraction());
    car.translation = position;
    car.rotation = rotation;
}

fn move_wheels(
    physics: Res<Physics>,
    mut pivots: Query<(&WheelPivot, &mut Transform), Without<WheelSpin>>,
    mut spins: Query<(&WheelSpin, &mut Transform), Without<WheelPivot>>,
) {
    let wheels = &physics.telemetry().wheels;
    for (pivot, mut transform) in &mut pivots {
        if let Some(wheel) = wheels.get(pivot.0) {
            transform.translation = wheel.hub.as_vec3();
            transform.rotation = Quat::from_rotation_y(-wheel.steer as f32);
        }
    }
    for (spin, mut transform) in &mut spins {
        if let Some(wheel) = wheels.get(spin.0) {
            // Rolling forwards, towards -z, is a negative rotation about the axle.
            transform.rotation = Quat::from_rotation_x(-wheel.rotation as f32);
        }
    }
}

fn switch_lights(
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
    if let Some(mut material) = materials.get_mut(&lights.brake) {
        material.emissive = if wanted.0 {
            LinearRgba::rgb(8.0, 0.1, 0.05)
        } else {
            LinearRgba::BLACK
        };
    }
    if let Some(mut material) = materials.get_mut(&lights.reverse) {
        material.emissive = if wanted.1 {
            LinearRgba::rgb(3.0, 3.0, 3.0)
        } else {
            LinearRgba::BLACK
        };
    }
}
