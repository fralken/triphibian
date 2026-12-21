//! The car: boxes for the body, four wheels, and lights that work.

use bevy::prelude::*;
use triphibian_sim::VehicleConfig;

use super::{Hull, Wheels, paint, tyre_width};
use crate::physics::Physics;

pub struct CarViewPlugin;

impl Plugin for CarViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, build)
            .add_systems(Update, switch_lights);
    }
}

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
    let VehicleConfig::Car(config) = &physics.config else {
        return;
    };
    let body = paint(&mut materials, Color::srgb(0.75, 0.08, 0.06), 0.3, 0.3);
    let trim = paint(&mut materials, Color::srgb(0.08, 0.08, 0.09), 0.6, 0.0);
    let glass = paint(&mut materials, Color::srgb(0.12, 0.18, 0.24), 0.1, 0.6);
    let headlight = paint(&mut materials, Color::srgb(0.95, 0.93, 0.8), 0.2, 0.0);
    let brake = paint(&mut materials, Color::srgb(0.25, 0.02, 0.02), 0.3, 0.0);
    let reverse = paint(&mut materials, Color::srgb(0.5, 0.5, 0.5), 0.3, 0.0);

    let half = Vec3::from_array(config.body.half_extents.map(|v| v as f32));
    let (width, length) = (half.x * 2.0, half.z * 2.0);
    let car = commands
        .spawn((Hull, Transform::default(), Visibility::default()))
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

    let wheels = Wheels::new(
        &mut meshes,
        &mut materials,
        config.wheel.radius as f32,
        tyre_width(&physics.config),
    );
    // Two on each axle.
    for index in 0..2 * config.axles.len() {
        wheels.spawn(&mut commands, car, index);
    }
    commands.insert_resource(Lights { brake, reverse });
}

fn switch_lights(
    physics: Res<Physics>,
    lights: Option<Res<Lights>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shown: Local<Option<(bool, bool)>>,
) {
    let Some(lights) = lights else {
        return;
    };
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
