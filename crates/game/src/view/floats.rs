//! The floats of a seaplane or a helicopter, drawn from the shape the simulation gives them.

use bevy::prelude::*;
use triphibian_sim::{FloatPiece, VehicleConfig};

use super::Source;
use super::parts::Paints;
use super::shape::{self, Plan};
use crate::files::vehicle_look::FloatsLook;

/// The front or back half of a float: closed, with a V bottom and the bow it floats with. Where the
/// two halves meet, the higher bottom of the back one leaves the step to be seen.
fn half(piece: &FloatPiece) -> (Mesh, Transform) {
    let half = piece.half_extents.as_vec3();
    let plan = Plan {
        half,
        bow: piece.config.bow,
    };
    // The sides of the V, no higher than leaves some of the side of the float upright.
    let rise = (half.x * piece.config.deadrise.to_radians().tan() as f32).min(half.y);
    let placed = Transform::from_translation(piece.centre.as_vec3())
        .with_rotation(Quat::from_rotation_x(piece.tilt as f32));
    (shape::keel(plan, half.y, rise), placed)
}

pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    paints: &Paints,
    look: &FloatsLook,
    vehicle: &VehicleConfig,
    hull: Entity,
) {
    for piece in vehicle.floats().iter().flat_map(|floats| floats.pieces()) {
        let (mesh, placed) = half(&piece);
        commands.spawn((
            Source::Physics("floats", None),
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(paints.get(&look.paint)),
            placed,
            ChildOf(hull),
        ));
    }
}

#[cfg(test)]
mod tests {
    use triphibian_sim::FloatsConfig;

    use super::*;

    #[test]
    fn a_float_is_drawn_where_it_collides_and_its_bottom_is_that_of_the_physics() {
        for text in [
            include_str!("../../../../assets/vehicles/seaplane.toml"),
            include_str!("../../../../assets/vehicles/seacopter.toml"),
        ] {
            let vehicle = VehicleConfig::from_toml(text).expect("a sound file");
            drawn_as_it_collides(vehicle.floats().expect("floats"));
        }
    }

    fn drawn_as_it_collides(floats: &FloatsConfig) {
        let mut lowest = f32::MAX;
        for piece in floats.pieces() {
            let (mesh, placed) = half(&piece);
            let corners = mesh.attribute(Mesh::ATTRIBUTE_POSITION);
            let corners = corners.and_then(|a| a.as_float3()).expect("positions");
            let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
            for corner in corners {
                let corner = Vec3::from_array(*corner);
                low = low.min(corner);
                high = high.max(corner);
                lowest = lowest.min(placed.transform_point(corner).y);
            }
            // In its own coordinates, the box it collides with.
            let half = piece.half_extents.as_vec3();
            assert!(high.distance(half) < 0.02, "{high} against {half}");
            assert!(low.distance(-half) < 0.02, "{low} against {half}");
        }
        assert!((lowest - floats.bottom as f32).abs() < 1e-4, "{lowest}");
    }
}
