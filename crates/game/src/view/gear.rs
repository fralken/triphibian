//! The legs of a landing gear, which follow the wheels.

use bevy::prelude::*;
use triphibian_sim::VehicleConfig;

use super::parts::Paints;
use crate::files::vehicle_look::StrutsLook;
use crate::physics::Physics;

/// A landing gear leg, from the fuselage to the hub of a wheel.
#[derive(Component)]
pub(super) struct Strut {
    wheel: usize,
    from: Vec3,
}

pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    paints: &Paints,
    look: &StrutsLook,
    vehicle: &VehicleConfig,
    hull: Entity,
) {
    let VehicleConfig::Plane(config) = vehicle else {
        return;
    };
    let mesh = meshes.add(Cuboid::new(look.size[0], 1.0, look.size[1]));
    for (wheel, leg) in config.gear.iter().enumerate() {
        let [x, y, z] = leg.position.map(|v| v as f32);
        // The leg leaves the fuselage a little above and inside the point where it is mounted.
        let from = Vec3::new(x.signum() * x.abs().min(look.inset), y + look.rise, z);
        commands.spawn((
            Strut { wheel, from },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(paints.get(&look.paint)),
            Transform::default(),
            ChildOf(hull),
        ));
    }
}

pub(super) fn move_struts(physics: Res<Physics>, mut struts: Query<(&Strut, &mut Transform)>) {
    let wheels = &physics.telemetry().wheels;
    for (strut, mut transform) in &mut struts {
        let Some(wheel) = wheels.get(strut.wheel) else {
            continue;
        };
        let to = wheel.hub.as_vec3() - strut.from;
        let length = to.length().max(0.01);
        transform.translation = strut.from + to / 2.0;
        transform.rotation = Quat::from_rotation_arc(Vec3::Y, to / length);
        transform.scale = Vec3::new(1.0, length, 1.0);
    }
}
