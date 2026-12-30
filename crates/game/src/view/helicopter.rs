//! What a helicopter has of its own, drawn from the physics: rotors that turn, the main one leaning
//! as it flies, the boom, and the runners it may stand on.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::{light::NotShadowCaster, prelude::*};
use triphibian_sim::{HelicopterConfig, SkidsConfig, VehicleConfig};

use super::Source;
use super::parts::Paints;
use super::shape::{self, Planform, Profile, Section};
use crate::files::vehicle_look::HelicopterLook;
use crate::physics::Physics;

/// How far the tail rotor stands to the left of the fin, in metres.
const BESIDE: f32 = 0.2;
/// Turns of the tail rotor as drawn for each of the main one. A real one makes five or six, too many
/// to be seen at 60 frames a second.
const TAIL_TURNS: f32 = 1.3;
/// Width of the blades of the tail rotor, as a share of its radius.
const TAIL_CHORD: f32 = 0.14;
/// Radius of the tubes of the skids, in metres: half the thickness of what collides.
const TUBE: f32 = 0.05;
/// How thick the boom is at its end, over its beginning.
const TAPER: f32 = 0.6;

/// The main rotor, which leans.
#[derive(Component)]
pub(super) struct Disc;

/// Blades that turn, by so many turns for each of the main rotor.
#[derive(Component)]
pub(super) struct Turning(f32);

/// Width of the blades of the main rotor: together they cover the share of the disc that the
/// physics reckons with.
fn chord(config: &HelicopterConfig, blades: usize) -> f32 {
    let rotor = &config.rotor;
    (rotor.solidity * std::f64::consts::PI * rotor.radius) as f32 / blades as f32
}

/// Where each of `count` blades goes about a vertical shaft: seen from above they turn to the left, with
/// their thick edge in front.
fn blade_places(count: usize, hub: f32, radius: f32, chord: f32) -> Vec<Transform> {
    (0..count)
        .map(|k| {
            Transform::from_rotation(Quat::from_rotation_y(TAU * k as f32 / count as f32))
                * Transform::from_xyz((hub + radius) / 2.0, 0.0, 0.0)
                * Transform::from_rotation(Quat::from_rotation_x(6.0_f32.to_radians()))
                * Transform::from_xyz(0.0, 0.0, -chord / 3.0)
        })
        .collect()
}

/// A rotor to be drawn: its size, in metres, and how it turns.
struct Drawn {
    radius: f32,
    chord: f32,
    blades: usize,
    /// Of the hub.
    hub: Vec2,
    turns: f32,
}

fn spawn_rotor(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    paints: &Paints,
    look: &HelicopterLook,
    blur: Handle<StandardMaterial>,
    drawn: &Drawn,
    shaft: Entity,
) {
    let turning = commands
        .spawn((
            Turning(drawn.turns),
            Transform::default(),
            Visibility::default(),
            ChildOf(shaft),
        ))
        .id();
    let inner = drawn.hub.x * 0.5;
    let blade = meshes.add(shape::wing(
        Planform::straight(drawn.radius - inner, drawn.chord),
        Profile {
            thickness: 0.12,
            camber: 0.0,
        },
        0.0,
        1.0,
        [true; 2],
    ));
    for place in blade_places(drawn.blades, inner, drawn.radius, drawn.chord) {
        commands.spawn((
            Mesh3d(blade.clone()),
            MeshMaterial3d(paints.get(&look.blade)),
            place,
            ChildOf(turning),
        ));
    }
    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(drawn.hub.x, drawn.hub.y))),
        MeshMaterial3d(paints.get(&look.hub)),
        ChildOf(turning),
    ));
    // What the eye makes of the blades as they go by. It would shade the ground like a plate.
    commands.spawn((
        Mesh3d(meshes.add(Circle::new(drawn.radius))),
        MeshMaterial3d(blur),
        Transform::from_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
        NotShadowCaster,
        ChildOf(shaft),
    ));
}

/// The boom, from inside the cabin to the tail rotor: as thick as what collides where it begins.
fn boom(config: &HelicopterConfig) -> Mesh {
    let from = config.body.half_extents[2] as f32;
    let to = config.tail_rotor.position[2] as f32;
    let [y, width, depth] =
        [config.boom.height, config.boom.width, config.boom.depth].map(|v| v as f32);
    let section = |z: f32, share: f32| Section::new(z, width / 2.0 * share, depth / 2.0 * share, y);
    let sections = [
        section(from - 0.4, 1.0),
        section(from, 1.0),
        section(to, TAPER),
    ];
    shape::loft(&sections, 1.0, 16)
}

/// A runner about its own middle, its tips rounded off.
fn runner(skids: &SkidsConfig) -> Mesh {
    let half = skids.length as f32 / 2.0;
    let sections = [
        Section::new(-half, 0.4 * TUBE, 0.4 * TUBE, 0.0),
        Section::new(TUBE - half, TUBE, TUBE, 0.0),
        Section::new(half - TUBE, TUBE, TUBE, 0.0),
        Section::new(half, 0.4 * TUBE, 0.4 * TUBE, 0.0),
    ];
    shape::loft(&sections, 1.0, 12)
}

/// Middle of the runner on one side.
pub(super) fn runner_at(skids: &SkidsConfig, side: f32) -> Vec3 {
    Vec3::new(side * skids.track as f32, skids.bottom as f32 + TUBE, 0.0)
}

pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    paints: &Paints,
    look: &HelicopterLook,
    vehicle: &VehicleConfig,
    hull: Entity,
) {
    let VehicleConfig::Helicopter(config) = vehicle else {
        return;
    };
    let blur = materials.add(StandardMaterial {
        base_color: Color::srgba(0.12, 0.12, 0.13, 0.13),
        perceptual_roughness: 1.0,
        reflectance: 0.1,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    let place = |[x, y, z]: [f64; 3]| Vec3::new(x as f32, y as f32, z as f32);
    let mast = commands
        .spawn((
            Source::Physics("rotor", None),
            Disc,
            Transform::from_translation(place(config.rotor.position)),
            Visibility::default(),
            ChildOf(hull),
        ))
        .id();
    let main = Drawn {
        radius: config.rotor.radius as f32,
        chord: chord(config, look.blades),
        blades: look.blades,
        hub: Vec2::new(0.17, 0.12),
        turns: 1.0,
    };
    spawn_rotor(commands, meshes, paints, look, blur.clone(), &main, mast);
    // Its shaft points to the left.
    let tail_at = place(config.tail_rotor.position) - Vec3::X * BESIDE;
    let shaft = commands
        .spawn((
            Source::Physics("tail_rotor", None),
            Transform::from_translation(tail_at).with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
            Visibility::default(),
            ChildOf(hull),
        ))
        .id();
    let tail = Drawn {
        radius: look.tail_radius,
        chord: look.tail_radius * TAIL_CHORD,
        blades: 2,
        hub: Vec2::new(0.06, 2.0 * BESIDE),
        turns: TAIL_TURNS,
    };
    spawn_rotor(commands, meshes, paints, look, blur, &tail, shaft);

    commands.spawn((
        Source::Physics("boom", None),
        Mesh3d(meshes.add(boom(config))),
        MeshMaterial3d(paints.get(&look.boom)),
        ChildOf(hull),
    ));
    let (Some(skids), Some(paint)) = (&config.skids, &look.skids) else {
        return;
    };
    let runner = meshes.add(runner(skids));
    for side in [1.0, -1.0] {
        commands.spawn((
            Source::Physics("skids", None),
            Mesh3d(runner.clone()),
            MeshMaterial3d(paints.get(paint)),
            Transform::from_translation(runner_at(skids, side)),
            ChildOf(hull),
        ));
    }
}

/// How the rotor is turned when its disc leans ahead and to the right by so many radians.
fn leaning([ahead, aside]: [f64; 2]) -> Quat {
    let up = Vec3::new(aside as f32, 1.0, -ahead as f32).normalize();
    Quat::from_rotation_arc(Vec3::Y, up)
}

pub(super) fn turn_rotors(
    physics: Res<Physics>,
    time: Res<Time>,
    mut disc: Query<&mut Transform, With<Disc>>,
    mut blades: Query<(&Turning, &mut Transform), Without<Disc>>,
) {
    let telemetry = physics.telemetry();
    let (Some(rotor), Some(engine)) = (telemetry.rotor, physics.engine()) else {
        return;
    };
    for mut transform in &mut disc {
        transform.rotation = leaning(rotor.tilt);
    }
    let turned = engine.speed as f32 * time.delta_secs();
    for (turning, mut transform) in &mut blades {
        transform.rotate_local_y((turned * turning.0) % TAU);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corners(mesh: &Mesh) -> Vec<Vec3> {
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
            .expect("positions")
            .iter()
            .map(|p| Vec3::from_array(*p))
            .collect()
    }

    #[test]
    fn the_blades_reach_the_edge_of_the_disc_of_the_physics_and_cover_its_share() {
        let config = HelicopterConfig::standard();
        let radius = config.rotor.radius as f32;
        for count in [2, 4] {
            let chord = chord(&config, count);
            let covered = chord * radius * count as f32 / (std::f32::consts::PI * radius * radius);
            assert!((covered - config.rotor.solidity as f32).abs() < 1e-4);
            let blade = shape::wing(
                Planform::straight(radius - 0.1, chord),
                Profile {
                    thickness: 0.12,
                    camber: 0.0,
                },
                0.0,
                1.0,
                [true; 2],
            );
            for place in blade_places(count, 0.1, radius, chord) {
                let points: Vec<Vec3> = corners(&blade)
                    .into_iter()
                    .map(|p| place.transform_point(p))
                    .collect();
                let far = points.iter().map(|p| p.xz().length()).fold(0.0, f32::max);
                assert!((far - radius).abs() < 0.02, "{far}");
                assert!(points.iter().all(|p| p.y.abs() < 0.1));
            }
        }
    }

    /// The thick edge of a blade goes first, and the front of the blade is its higher side.
    #[test]
    fn the_blades_turn_the_way_the_physics_has_them_turn() {
        let place = blade_places(2, 0.1, 5.0, 0.25)[0];
        let middle = place.transform_point(Vec3::ZERO);
        let front = place.transform_vector(Vec3::NEG_Z);
        // To the left as seen from above, which pushes the hull to the right.
        let going = Quat::from_rotation_y(0.01) * middle - middle;
        assert!(
            front.dot(going.normalize()) > 0.9 && front.y > 0.05,
            "{front}"
        );
    }

    #[test]
    fn the_disc_leans_the_way_the_physics_says() {
        let ahead = leaning([0.2, 0.0]) * Vec3::Y;
        assert!(ahead.z < -0.15 && ahead.x.abs() < 1e-6, "{ahead}");
        let right = leaning([0.0, 0.2]) * Vec3::Y;
        assert!(right.x > 0.15 && right.z.abs() < 1e-6, "{right}");
    }

    #[test]
    fn skids_and_boom_are_drawn_where_they_collide() {
        let config = HelicopterConfig::standard();
        let skids = config.skids.expect("skids");
        let lowest = corners(&runner(&skids))
            .iter()
            .map(|p| (*p + runner_at(&skids, 1.0)).y)
            .fold(f32::MAX, f32::min);
        assert!((lowest - skids.bottom as f32).abs() < 1e-3);
        let boom = corners(&boom(&config));
        let back = boom.iter().map(|p| p.z).fold(f32::MIN, f32::max);
        let wide = boom.iter().map(|p| p.x.abs()).fold(0.0, f32::max);
        assert!((back - config.tail_rotor.position[2] as f32).abs() < 1e-4);
        assert!((wide - config.boom.width as f32 / 2.0).abs() < 1e-3);
    }
}
