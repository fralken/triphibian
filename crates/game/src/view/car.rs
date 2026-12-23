//! The car: boxes for the body, four wheels, and lights that work.

use bevy::prelude::*;
use triphibian_sim::VehicleConfig;

use super::shape;
use super::{Hull, Wheels, paint, tyre_width};
use crate::physics::Physics;

pub struct CarViewPlugin;

impl Plugin for CarViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, build)
            .add_systems(Update, switch_lights);
    }
}

/// Length of the base of the cabin, and how far the windscreen and the rear window lean back
/// and forward over its height, in metres.
const CABIN_LENGTH: f32 = 1.7;
const WINDSCREEN: f32 = 0.32;
const REAR_WINDOW: f32 = 0.22;
/// Thickness of the roof, and how far its top edges are set in from the bottom ones at the
/// sides, at the front and at the back, in metres.
const ROOF: f32 = 0.05;
const ROOF_EDGE: Vec3 = Vec3::new(0.05, 0.08, 0.06);
/// Height of the bottom of the glass of the cabin, a little inside the body, whose top is at
/// 0.14 m.
const GLASS_BASE: f32 = 0.13;
/// Position along the car of the centre of the base of the glass.
const CABIN_Z: f32 = 0.35;

/// Heights of the cabin for a hull box `hull_top` high above its centre: the height and the
/// centre of the glass, and the centre of the roof. The top of the roof is the top of the hull
/// box, so that nothing is drawn above what the physics collides with: a car on its roof rests
/// on the roof.
fn cabin_heights(hull_top: f32) -> (f32, f32, f32) {
    let glass = hull_top - ROOF - GLASS_BASE;
    (glass, GLASS_BASE + glass / 2.0, hull_top - ROOF / 2.0)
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
    // Parts as (mesh, centre, material), in hull coordinates.
    let mut part = |mesh: Mesh, centre: Vec3, material: &Handle<StandardMaterial>| {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(centre),
            ChildOf(car),
        ));
    };
    // The body hides the top of the wheels.
    part(
        Cuboid::new(width, 0.4, length).into(),
        Vec3::new(0.0, -0.06, 0.0),
        &body,
    );
    part(
        Cuboid::new(width - 0.55, 0.12, length - 0.2).into(),
        Vec3::new(0.0, -0.31, 0.0),
        &trim,
    );
    // The glass of the cabin is flush with the sides of the body at the bottom and with the
    // roof at the top: the windscreen, the rear window and the side windows lean in between.
    let (glass_height, glass_y, roof_y) = cabin_heights(half.y);
    let (roof_width, roof_length) = (width - 0.2, CABIN_LENGTH - WINDSCREEN - REAR_WINDOW);
    let cabin = shape::frustum(
        Vec2::new(width, CABIN_LENGTH),
        Vec2::new(roof_width, roof_length),
        glass_height,
        (WINDSCREEN - REAR_WINDOW) / 2.0,
    );
    part(cabin, Vec3::new(0.0, glass_y, CABIN_Z), &glass);
    // The roof is crowned: its edges carry on the lean of the glass and round off over the
    // top, so that it is part of the cabin and not a plate laid on it.
    let roof = shape::frustum(
        Vec2::new(roof_width, roof_length),
        Vec2::new(
            roof_width - 2.0 * ROOF_EDGE.x,
            roof_length - ROOF_EDGE.y - ROOF_EDGE.z,
        ),
        ROOF,
        (ROOF_EDGE.y - ROOF_EDGE.z) / 2.0,
    );
    part(
        roof,
        Vec3::new(0.0, roof_y, CABIN_Z + (WINDSCREEN - REAR_WINDOW) / 2.0),
        &body,
    );
    for side in [-1.0, 1.0] {
        let x = side * (half.x - 0.25);
        part(
            Cuboid::new(0.3, 0.1, 0.03).into(),
            Vec3::new(x, 0.0, -half.z - 0.01),
            &headlight,
        );
        part(
            Cuboid::new(0.32, 0.1, 0.03).into(),
            Vec3::new(x, 0.0, half.z + 0.01),
            &brake,
        );
        part(
            Cuboid::new(0.12, 0.08, 0.03).into(),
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

#[cfg(test)]
mod tests {
    use triphibian_sim::CarConfig;

    use super::*;

    /// A car on its roof rests on the hull box the physics collides with, so the roof must be
    /// flush with the top of that box, and the glass must stand between the body and the roof.
    #[test]
    fn nothing_of_the_cabin_is_drawn_above_the_hull_box() {
        let hull_top = CarConfig::standard().body.half_extents[1] as f32;
        let (glass, glass_y, roof_y) = cabin_heights(hull_top);
        assert!(
            (roof_y + ROOF / 2.0 - hull_top).abs() < 1e-6,
            "the roof ends at the top of the hull box"
        );
        assert!(
            (glass_y + glass / 2.0 - (roof_y - ROOF / 2.0)).abs() < 1e-6,
            "the roof starts where the glass ends"
        );
        assert!(
            (glass_y - glass / 2.0 - GLASS_BASE).abs() < 1e-6,
            "the glass starts at its base"
        );
        assert!(glass > 0.1, "there is room left for glass: {glass} m");
    }
}
