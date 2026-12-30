//! The vehicle as drawn: parts described by its look, and what the simulation moves: wheels that
//! steer, spin and follow the suspension, control surfaces, propeller, rotors, lights, dents, and
//! what is bent.

mod bent;
mod dents;
mod floats;
mod gear;
mod helicopter;
mod lights;
mod parts;
mod propeller;
pub mod shape;
mod surfaces;

use bevy::prelude::*;

use crate::files::vehicle_look::WheelsLook;
use crate::physics::Physics;
use crate::scene::Origin;
use crate::session::NewVehicle;

pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<lights::Lights>()
            .add_systems(NewVehicle, parts::build)
            .add_systems(
                Update,
                (
                    move_hull,
                    move_wheels,
                    bent::follow,
                    dents::bend,
                    lights::switch,
                    surfaces::move_flaps,
                    surfaces::move_air_brake,
                    gear::move_struts,
                    propeller::blur_propeller,
                    propeller::spin_propeller,
                    propeller::turn_engine,
                    helicopter::turn_rotors,
                ),
            );
    }
}

/// The root of what is drawn: placed and turned like the hull of the vehicle.
#[derive(Component)]
struct Hull;

/// On what is drawn, or on what that hangs from: the table of the files of the vehicle that it comes
/// from, and which one if it is a list.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Physics(&'static str, Option<usize>),
    Look(&'static str, Option<usize>),
}

/// Turns with the steering and moves with the suspension. Indexed like the telemetry.
#[derive(Component)]
struct WheelPivot(usize);

/// Turns about the axle.
#[derive(Component)]
struct WheelSpin(usize);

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
        paints: &parts::Paints,
        look: &WheelsLook,
        radius: f32,
    ) -> Self {
        let width = look.width;
        Self {
            tyre: meshes.add(Cylinder::new(radius, width)),
            cap: meshes.add(Cylinder::new(radius * 0.6, width + 0.01)),
            spoke: meshes.add(Cuboid::new(width + 0.02, radius * 1.1, radius * 0.15)),
            rubber: paints.get(&look.tyre),
            alloy: paints.get(&look.cap),
            dark: paints.get(&look.spokes),
        }
    }

    /// The wheel of index `index` of the telemetry, which also places it.
    fn spawn(&self, commands: &mut Commands, hull: Entity, index: usize, source: Source) {
        let pivot = commands
            .spawn((
                source,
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
            // It steers about its strut, which may be bent.
            transform.rotation = wheel.strut.as_quat() * Quat::from_rotation_y(-wheel.steer as f32);
        }
    }
    for (spin, mut transform) in &mut spins {
        if let Some(wheel) = wheels.get(spin.0) {
            // Rolling forwards, towards -z, is a negative rotation about the axle.
            transform.rotation = Quat::from_rotation_x(-wheel.rotation as f32);
        }
    }
}
