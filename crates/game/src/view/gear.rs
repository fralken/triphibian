//! The legs of a landing gear, which follow the wheels, and those that hold floats or skids.

use bevy::prelude::*;
use triphibian_sim::{DQuat, DVec3, FloatsConfig, HelicopterConfig, VehicleConfig};

use super::parts::Paints;
use super::{Source, helicopter};
use crate::files::vehicle_look::StrutsLook;
use crate::physics::Physics;

/// Where along the fuselage the legs of the floats are, as a share of its half length.
const AT: f32 = 0.5;
/// Where along the skids their legs are, as a share of their length from the middle.
const SKID_AT: f32 = 0.27;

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
    let mesh = meshes.add(Cuboid::new(look.size[0], 1.0, look.size[1]));
    let mut fixed = |from: Vec3, to: Vec3| {
        commands.spawn((
            Source::Look("struts", None),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(paints.get(&look.paint)),
            between(from, to),
            ChildOf(hull),
        ));
    };
    for (from, to) in fixed_legs(vehicle, look) {
        fixed(from, to);
    }
    let VehicleConfig::Plane(config) = vehicle else {
        return;
    };
    for (wheel, leg) in config.gear.iter().enumerate() {
        let [x, y, z] = leg.position.map(|v| v as f32);
        // The leg leaves the fuselage a little above and inside the point where it is mounted.
        let from = Vec3::new(x.signum() * x.abs().min(look.inset), y + look.rise, z);
        commands.spawn((
            Source::Physics("gear", Some(wheel)),
            Strut { wheel, from },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(paints.get(&look.paint)),
            Transform::default(),
            ChildOf(hull),
        ));
    }
}

/// The legs that hold floats or skids, each from inside the body to what it holds.
fn fixed_legs(vehicle: &VehicleConfig, look: &StrutsLook) -> Vec<(Vec3, Vec3)> {
    if let Some(floats) = vehicle.floats() {
        let half = Vec3::from_array(vehicle.half_extents().map(|v| v as f32));
        let leg = |side: f32, z: f32| {
            let from = Vec3::new(side * look.inset, look.rise - half.y, z);
            (from, deck(floats, f64::from(side), f64::from(z)).as_vec3())
        };
        let (front, back) = (-AT * half.z, AT * half.z);
        return vec![
            leg(1.0, front),
            leg(1.0, back),
            leg(-1.0, front),
            leg(-1.0, back),
        ];
    }
    match vehicle {
        VehicleConfig::Helicopter(config) => skid_legs(config, look),
        _ => Vec::new(),
    }
}

/// The legs of the skids.
fn skid_legs(config: &HelicopterConfig, look: &StrutsLook) -> Vec<(Vec3, Vec3)> {
    let Some(skids) = &config.skids else {
        return Vec::new();
    };
    let bottom = -config.body.half_extents[1] as f32;
    [
        (1.0, -SKID_AT),
        (1.0, SKID_AT),
        (-1.0, -SKID_AT),
        (-1.0, SKID_AT),
    ]
    .into_iter()
    .map(|(side, along)| {
        let z = along * skids.length as f32;
        let from = Vec3::new(side * look.inset, look.rise + bottom, z);
        (from, helicopter::runner_at(skids, side) + Vec3::Z * z)
    })
    .collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::vehicle_look::{Shape, VehicleLook};

    /// The cabin narrows towards its ends: a leg that starts outside it hangs in the air.
    #[test]
    fn the_legs_of_a_helicopter_start_inside_the_cabin() {
        let on_floats = include_str!("../../../../assets/vehicles/seacopter.toml");
        for vehicle in [
            VehicleConfig::Helicopter(HelicopterConfig::standard()),
            VehicleConfig::from_toml(on_floats).expect("a sound file"),
        ] {
            legs_start_inside(&vehicle);
        }
    }

    fn legs_start_inside(vehicle: &VehicleConfig) {
        let look = VehicleLook::standard(vehicle).expect("a sound look");
        // The first part of the file is the body of the cabin.
        let Shape::Loft { sections, .. } = &look.parts[0].shape else {
            panic!("the body is not a loft");
        };
        let struts = look.struts.as_ref().expect("legs");
        let legs = fixed_legs(vehicle, struts);
        assert_eq!(legs.len(), 4);
        for (from, _) in legs {
            let pair = sections
                .windows(2)
                .find(|pair| (pair[0][0]..=pair[1][0]).contains(&from.z))
                .expect("a cabin above the leg");
            let share = (from.z - pair[0][0]) / (pair[1][0] - pair[0][0]);
            let [_, width, height, middle]: [f32; 4] =
                std::array::from_fn(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * share);
            let out = (from.x / width).hypot((from.y - middle) / height);
            assert!(
                out < 0.95,
                "the leg at {from} starts at {out:.2} of the way out"
            );
        }
    }
}
