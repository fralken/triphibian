//! The vehicle as drawn: a hull, and wheels that steer, spin and follow the suspension. Each
//! kind of vehicle adds its own shapes to the hull.

pub(crate) mod boat;
mod car;
mod plane;
mod shape;

use bevy::prelude::*;
use triphibian_sim::VehicleConfig;

use crate::physics::Physics;
use crate::scene::Origin;

pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            boat::BoatViewPlugin,
            car::CarViewPlugin,
            plane::PlaneViewPlugin,
        ))
        .add_systems(Update, (move_hull, move_wheels));
    }
}

/// Width of a tyre of this vehicle, in metres.
pub fn tyre_width(vehicle: &VehicleConfig) -> f32 {
    match vehicle {
        VehicleConfig::Car(_) => 0.22,
        VehicleConfig::Plane(_) => 0.16,
        // No wheels.
        VehicleConfig::Boat(_) => 0.0,
    }
}

/// The root of what is drawn: placed and turned like the hull of the vehicle.
#[derive(Component)]
struct Hull;

/// Turns with the steering and moves with the suspension. Indexed like the telemetry.
#[derive(Component)]
struct WheelPivot(usize);

/// Turns about the axle.
#[derive(Component)]
struct WheelSpin(usize);

fn paint(
    materials: &mut Assets<StandardMaterial>,
    colour: Color,
    rough: f32,
    metallic: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: colour,
        perceptual_roughness: rough,
        metallic,
        ..default()
    })
}

/// What the wheels of a vehicle share.
struct Wheels {
    tyre: Handle<Mesh>,
    cap: Handle<Mesh>,
    spoke: Handle<Mesh>,
    rubber: Handle<StandardMaterial>,
    alloy: Handle<StandardMaterial>,
    dark: Handle<StandardMaterial>,
}

impl Wheels {
    fn new(
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        radius: f32,
        width: f32,
    ) -> Self {
        Self {
            tyre: meshes.add(Cylinder::new(radius, width)),
            cap: meshes.add(Cylinder::new(radius * 0.6, width + 0.01)),
            spoke: meshes.add(Cuboid::new(width + 0.02, radius * 1.1, radius * 0.15)),
            rubber: paint(materials, Color::srgb(0.035, 0.035, 0.035), 0.9, 0.0),
            alloy: paint(materials, Color::srgb(0.75, 0.76, 0.78), 0.35, 0.8),
            dark: paint(materials, Color::srgb(0.08, 0.08, 0.09), 0.6, 0.0),
        }
    }

    /// The wheel of index `index` of the telemetry, which also places it.
    fn spawn(&self, commands: &mut Commands, hull: Entity, index: usize) {
        let pivot = commands
            .spawn((
                WheelPivot(index),
                Transform::default(),
                Visibility::default(),
                ChildOf(hull),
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
        let across = Transform::from_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
        for (mesh, material) in [(&self.tyre, &self.rubber), (&self.cap, &self.alloy)] {
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                across,
                ChildOf(spin),
            ));
        }
        // Two dark spokes, so that the rotation can be seen.
        for turn in [0.0, std::f32::consts::FRAC_PI_2] {
            commands.spawn((
                Mesh3d(self.spoke.clone()),
                MeshMaterial3d(self.dark.clone()),
                Transform::from_rotation(Quat::from_rotation_x(turn)),
                ChildOf(spin),
            ));
        }
    }
}

fn move_hull(
    physics: Res<Physics>,
    time: Res<Time<Fixed>>,
    origin: Res<Origin>,
    mut hull: Single<&mut Transform, With<Hull>>,
) {
    let (position, rotation) = physics.drawn_pose(&origin, time.overstep_fraction());
    hull.translation = position;
    hull.rotation = rotation;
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
