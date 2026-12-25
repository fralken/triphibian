//! The legs of a landing gear, which follow the wheels, and those that hold the floats.

use bevy::prelude::*;
use triphibian_sim::{DQuat, DVec3, FloatsConfig, VehicleConfig};

use super::parts::Paints;
use crate::files::vehicle_look::StrutsLook;
use crate::physics::Physics;

/// Where along the fuselage the legs of the floats are, as a share of its half length.
const AT: f32 = 0.5;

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
    let Some(floats) = &config.floats else {
        return;
    };
    let half = Vec3::from_array(config.body.half_extents.map(|v| v as f32));
    for side in [1.0, -1.0] {
        for z in [-AT * half.z, AT * half.z] {
            let from = Vec3::new(side * look.inset, look.rise - half.y, z);
            let to = deck(floats, f64::from(side), f64::from(z)).as_vec3();
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(paints.get(&look.paint)),
                between(from, to),
                ChildOf(hull),
            ));
        }
    }
}

/// The top of the float on one side at `z`, just under its skin.
fn deck(floats: &FloatsConfig, side: f64, z: f64) -> DVec3 {
    let pieces = floats.pieces();
    let of_this_side = pieces.iter().filter(|p| p.centre.x * side > 0.0);
    let away = |centre: DVec3, half: DVec3| (z - centre.z).abs() - half.z;
    of_this_side
        .min_by(|a, b| away(a.centre, a.half_extents).total_cmp(&away(b.centre, b.half_extents)))
        .map_or(DVec3::ZERO, |piece| {
            let along = (z - piece.centre.z).clamp(-piece.half_extents.z, piece.half_extents.z);
            let top = DVec3::new(0.0, piece.half_extents.y - 0.02, along);
            piece.centre + DQuat::from_rotation_x(piece.tilt) * top
        })
}

/// A bar one metre high, stretched and turned to join two points.
fn between(from: Vec3, to: Vec3) -> Transform {
    let line = to - from;
    let length = line.length().max(0.01);
    Transform {
        translation: from + line / 2.0,
        rotation: Quat::from_rotation_arc(Vec3::Y, line / length),
        scale: Vec3::new(1.0, length, 1.0),
    }
}

pub(super) fn move_struts(physics: Res<Physics>, mut struts: Query<(&Strut, &mut Transform)>) {
    let wheels = &physics.telemetry().wheels;
    for (strut, mut transform) in &mut struts {
        let Some(wheel) = wheels.get(strut.wheel) else {
            continue;
        };
        *transform = between(strut.from, wheel.hub.as_vec3());
    }
}
