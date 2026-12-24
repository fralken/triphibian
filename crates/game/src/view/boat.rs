//! The motorboat: a white hull with a low cabin and an open cockpit aft, and an outboard engine
//! that turns with the helm, its propeller spinning when it pushes. Everything but the engine stays inside the box the physics collides with.

use std::f32::consts::TAU;

use bevy::prelude::*;
use triphibian_sim::{BowConfig, VehicleConfig};

use super::shape;
use super::{Hull, paint};
use crate::physics::Physics;

pub struct BoatViewPlugin;

impl Plugin for BoatViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, build)
            .add_systems(Update, (turn_engine, spin_propeller));
    }
}

/// Heights in hull coordinates, in metres, whose origin is the middle of the hull box: the floor
/// of the cockpit, well above the water line so that the sea is never seen inside the boat, and
/// the top of its sides.
const FLOOR: f32 = -0.08;
const RAIL: f32 = 0.22;
/// How far the sides of the bottom rise above the keel: its V.
pub(crate) const RISE: f32 = 0.15;
/// Thickness of the sides of the cockpit and of the transom.
const WALL: f32 = 0.1;
/// Where the foredeck ends and the cabin begins, and where the cabin ends and the open cockpit
/// begins, along the boat.
const DECK_END: f32 = -0.7;
const CABIN_END: f32 = 1.2;
/// How far the windscreen, the rear window and the side windows lean in over their height.
const WINDSCREEN: f32 = 0.35;
const REAR_WINDOW: f32 = 0.15;
const SIDE_WINDOW: f32 = 0.1;
/// Thickness of the roof of the cabin, whose top is the top of the hull box.
const ROOF: f32 = 0.05;
/// Height of the bottom of the glass, a little inside the trim on top of the sides.
const GLASS_BASE: f32 = RAIL + 0.02;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Paint {
    Hull,
    Trim,
    Floor,
    Glass,
}

/// The outboard engine, turned about its pivot by the helm.
#[derive(Component)]
struct Engine;

/// Turns of the propeller as drawn at full revs, per second. Much slower than the real one, so
/// that at 60 frames a second its four arms are seen to turn and not to stand or go backwards.
const FULL_TURNS: f32 = 5.0;

/// The blades of the propeller, which spin about their shaft.
#[derive(Component)]
struct Blades;

/// Half the width of the hull at `z`, following the plan shape the physics floats.
fn half_width(half: Vec3, bow: Option<BowConfig>, z: f32) -> f32 {
    let share = bow.map_or(1.0, |bow| {
        bow.breadth(f64::from(half.z), f64::from(z)) as f32
    });
    half.x * share
}

/// Places along the boat from `from` to `to`, close together enough for the curve of the bow.
fn stations(from: f32, to: f32) -> Vec<f32> {
    let count = ((to - from) / 0.25).ceil().max(1.0) as usize;
    (0..=count)
        .map(|k| from + (to - from) * k as f32 / count as f32)
        .collect()
}

/// A piece of the boat from `from` to `to`, between `low` and `high`, spanning at each station
/// what `across` gives from the half width of the hull there.
fn slab(
    half: Vec3,
    bow: Option<BowConfig>,
    (from, to): (f32, f32),
    (low, high): (f32, f32),
    across: impl Fn(f32) -> (f32, f32),
) -> Mesh {
    let rings: Vec<Vec<Vec3>> = stations(from, to)
        .into_iter()
        .map(|z| {
            let (left, right) = across(half_width(half, bow, z));
            vec![
                Vec3::new(right, low, z),
                Vec3::new(right, high, z),
                Vec3::new(left, high, z),
                Vec3::new(left, low, z),
            ]
        })
        .collect();
    shape::skin(&rings)
}

/// The parts that do not move, as (mesh, centre, paint) in hull coordinates.
fn parts(half: Vec3, bow: Option<BowConfig>) -> Vec<(Mesh, Vec3, Paint)> {
    let (bow_end, stern) = (-half.z, half.z);
    let inside = stern - WALL;
    let keel = -half.y;
    // The bottom, closed up to the floor of the cockpit.
    let rings: Vec<Vec<Vec3>> = stations(bow_end, stern)
        .into_iter()
        .map(|z| {
            let w = half_width(half, bow, z);
            vec![
                Vec3::new(w, keel + RISE, z),
                Vec3::new(w, FLOOR, z),
                Vec3::new(-w, FLOOR, z),
                Vec3::new(-w, keel + RISE, z),
                Vec3::new(0.0, keel, z),
            ]
        })
        .collect();
    let mut parts = vec![(shape::skin(&rings), Vec3::ZERO, Paint::Hull)];
    for side in [-1.0_f32, 1.0] {
        // At the point of the bow the two sides meet in the middle.
        let wall = move |w: f32| {
            let (inner, outer) = (side * (w - WALL).max(0.0), side * w);
            (inner.min(outer), inner.max(outer))
        };
        let sides = slab(half, bow, (bow_end, stern), (FLOOR, RAIL), wall);
        parts.push((sides, Vec3::ZERO, Paint::Hull));
        let cap = slab(half, bow, (bow_end, stern), (RAIL, RAIL + 0.04), wall);
        parts.push((cap, Vec3::ZERO, Paint::Trim));
    }
    let between = |w: f32| (-(w - WALL).max(0.0), (w - WALL).max(0.0));
    let foredeck = slab(half, bow, (bow_end, DECK_END), (FLOOR, RAIL), between);
    parts.push((foredeck, Vec3::ZERO, Paint::Hull));
    let floor = slab(
        half,
        bow,
        (DECK_END, inside),
        (FLOOR, FLOOR + 0.01),
        between,
    );
    parts.push((floor, Vec3::ZERO, Paint::Floor));
    let transom = slab(half, bow, (inside, stern), (FLOOR, RAIL), between);
    parts.push((transom, Vec3::ZERO, Paint::Hull));

    // The walls under the glass: the bulkhead that shuts the cabin off from the cockpit, and a
    // sill over the foredeck.
    let bulkhead = slab(
        half,
        bow,
        (CABIN_END - WALL, CABIN_END),
        (FLOOR, GLASS_BASE),
        between,
    );
    parts.push((bulkhead, Vec3::ZERO, Paint::Hull));
    let sill = slab(
        half,
        bow,
        (DECK_END, DECK_END + WALL),
        (RAIL, GLASS_BASE),
        between,
    );
    parts.push((sill, Vec3::ZERO, Paint::Hull));
    // The cabin, as that of the car: its glass is flush with the sides of the hull at the bottom
    // and with the roof at the top, and nothing stands above the hull box.
    let (length, middle) = (CABIN_END - DECK_END, (DECK_END + CABIN_END) / 2.0);
    let width = 2.0 * half_width(half, bow, DECK_END);
    let top = Vec2::new(width - 2.0 * SIDE_WINDOW, length - WINDSCREEN - REAR_WINDOW);
    let shift = (WINDSCREEN - REAR_WINDOW) / 2.0;
    let height = half.y - ROOF - GLASS_BASE;
    let glass = shape::frustum(Vec2::new(width, length), top, height, shift);
    let centre = Vec3::new(0.0, GLASS_BASE + height / 2.0, middle);
    parts.push((glass, centre, Paint::Glass));
    // The edges of the roof carry on the lean of the glass, so that it does not look like a
    // plate laid on it.
    let roof = shape::frustum(top, top - Vec2::new(0.1, 0.14), ROOF, 0.01);
    let centre = Vec3::new(0.0, half.y - ROOF / 2.0, middle + shift);
    parts.push((roof, centre, Paint::Trim));
    parts
}

fn build(
    mut commands: Commands,
    physics: Res<Physics>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let VehicleConfig::Boat(config) = &physics.config else {
        return;
    };
    let hull = paint(&mut materials, Color::srgb(0.9, 0.9, 0.87), 0.35, 0.1);
    let trim = paint(&mut materials, Color::srgb(0.75, 0.08, 0.06), 0.3, 0.3);
    let floor = paint(&mut materials, Color::srgb(0.35, 0.36, 0.38), 0.8, 0.0);
    let glass = paint(&mut materials, Color::srgb(0.12, 0.18, 0.24), 0.1, 0.6);
    let dark = paint(&mut materials, Color::srgb(0.08, 0.08, 0.09), 0.5, 0.2);
    let alloy = paint(&mut materials, Color::srgb(0.75, 0.76, 0.78), 0.35, 0.8);

    let half = Vec3::from_array(config.body.half_extents.map(|v| v as f32));
    let boat = commands
        .spawn((Hull, Transform::default(), Visibility::default()))
        .id();
    for (mesh, centre, colour) in parts(half, config.buoyancy.bow) {
        let material = match colour {
            Paint::Hull => &hull,
            Paint::Trim => &trim,
            Paint::Floor => &floor,
            Paint::Glass => &glass,
        };
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(centre),
            ChildOf(boat),
        ));
    }

    let [x, propeller, z] = config.outboard.position.map(|v| v as f32);
    let engine = commands
        .spawn((
            Engine,
            Transform::from_xyz(x, 0.0, z),
            Visibility::default(),
            ChildOf(boat),
        ))
        .id();
    // Cowling, leg and gear case, behind the pivot.
    let leg = 0.1 - propeller;
    let pieces = [
        (Vec3::new(0.36, 0.34, 0.42), Vec3::new(0.0, 0.27, 0.18)),
        (
            Vec3::new(0.08, leg, 0.16),
            Vec3::new(0.0, propeller + leg / 2.0, 0.12),
        ),
        (Vec3::new(0.12, 0.12, 0.3), Vec3::new(0.0, propeller, 0.15)),
    ];
    for (size, centre) in pieces {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::from_size(size))),
            MeshMaterial3d(dark.clone()),
            Transform::from_translation(centre),
            ChildOf(engine),
        ));
    }
    let blades = commands
        .spawn((
            Blades,
            Transform::from_xyz(0.0, propeller, 0.32),
            Visibility::default(),
            ChildOf(engine),
        ))
        .id();
    for size in [Vec3::new(0.36, 0.06, 0.03), Vec3::new(0.06, 0.36, 0.03)] {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::from_size(size))),
            MeshMaterial3d(alloy.clone()),
            ChildOf(blades),
        ));
    }
}

/// Turns per second of the propeller as drawn: none with the engine idling, when it does not
/// push, up to [`FULL_TURNS`] at full revs, and the other way astern.
fn drawn_turns(rpm: f64, idle_rpm: f64, max_rpm: f64, astern: bool) -> f32 {
    let share = ((rpm - idle_rpm) / (max_rpm - idle_rpm).max(1.0)).clamp(0.0, 1.0) as f32;
    share * FULL_TURNS * if astern { -1.0 } else { 1.0 }
}

fn spin_propeller(
    physics: Res<Physics>,
    time: Res<Time<Virtual>>,
    mut blades: Query<&mut Transform, With<Blades>>,
    mut angle: Local<f32>,
) {
    let VehicleConfig::Boat(config) = &physics.config else {
        return;
    };
    let Some(engine) = physics.telemetry().engines.first() else {
        return;
    };
    let turns = drawn_turns(
        engine.speed * 60.0 / std::f64::consts::TAU,
        config.outboard.idle_rpm,
        config.outboard.max_rpm,
        engine.gear < 0,
    );
    *angle = (*angle + turns * TAU * time.delta_secs()) % TAU;
    for mut transform in &mut blades {
        transform.rotation = Quat::from_rotation_z(*angle);
    }
}

/// How far the engine is turned about the vertical for this much helm: with the helm to the
/// right, its nose goes to the left, as the thrust does in the physics.
fn engine_angle(steering: f64, max_angle: f64) -> f32 {
    (steering * max_angle.to_radians()) as f32
}

fn turn_engine(physics: Res<Physics>, mut engine: Query<&mut Transform, With<Engine>>) {
    let VehicleConfig::Boat(config) = &physics.config else {
        return;
    };
    let steering = physics.sim.controls(physics.id).steering;
    for mut transform in &mut engine {
        transform.rotation =
            Quat::from_rotation_y(engine_angle(steering, config.outboard.max_angle));
    }
}

#[cfg(test)]
mod tests {
    use triphibian_sim::BoatConfig;

    use super::*;

    fn standard() -> (BoatConfig, Vec3, Vec<(Mesh, Vec3, Paint)>) {
        let config = BoatConfig::standard();
        let half = Vec3::from_array(config.body.half_extents.map(|v| v as f32));
        let parts = parts(half, config.buoyancy.bow);
        (config, half, parts)
    }

    fn corners(mesh: &Mesh, centre: Vec3) -> Vec<Vec3> {
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
            .expect("positions")
            .iter()
            .map(|p| Vec3::from_array(*p) + centre)
            .collect()
    }

    #[test]
    fn the_boat_is_drawn_inside_its_box_and_narrows_like_the_one_that_floats() {
        let (config, half, parts) = standard();
        let all: Vec<Vec3> = parts.iter().flat_map(|(m, c, _)| corners(m, *c)).collect();
        for p in &all {
            assert!((p.abs() - half).max_element() < 1e-4, "{p} outside {half}");
        }
        let tip = all
            .iter()
            .filter(|p| p.z < -half.z + 1e-3)
            .map(|p| p.x.abs())
            .fold(0.0, f32::max);
        let width = config.buoyancy.bow.expect("a bow").width as f32;
        assert!((tip - half.x * width).abs() < 1e-4, "{tip}");
    }

    #[test]
    fn the_roof_of_the_cabin_is_the_top_of_the_box() {
        let (_, half, parts) = standard();
        let top = parts
            .iter()
            .flat_map(|(m, c, _)| corners(m, *c))
            .map(|p| p.y)
            .fold(f32::MIN, f32::max);
        assert!((top - half.y).abs() < 1e-4, "{top} against {}", half.y);
    }

    #[test]
    fn the_cabin_is_closed_towards_the_cockpit() {
        let (_, _, parts) = standard();
        assert!(parts.iter().any(|(mesh, centre, _)| {
            let all = corners(mesh, *centre);
            let low = all.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            let high = all.iter().map(|p| p.y).fold(f32::MIN, f32::max);
            let aft = all.iter().map(|p| p.z).fold(f32::MIN, f32::max);
            (low - FLOOR).abs() < 1e-4
                && (high - GLASS_BASE).abs() < 1e-4
                && (aft - CABIN_END).abs() < 1e-4
        }));
    }

    #[test]
    fn the_floor_of_the_cockpit_is_well_above_the_water() {
        let (config, _, _) = standard();
        let water_line = -(config.ride_height() as f32);
        assert!(FLOOR > water_line + 0.1, "{FLOOR} against {water_line}");
    }

    #[test]
    fn the_propeller_spins_only_with_the_throttle_open_and_the_other_way_astern() {
        assert_eq!(drawn_turns(800.0, 800.0, 5500.0, false), 0.0);
        let ahead = drawn_turns(5500.0, 800.0, 5500.0, false);
        assert_eq!(ahead, FULL_TURNS);
        assert_eq!(drawn_turns(5500.0, 800.0, 5500.0, true), -ahead);
        // Less than an eighth of a turn a frame, or the four arms would seem to go backwards.
        const { assert!(FULL_TURNS / 60.0 < 0.125) };
    }

    #[test]
    fn the_engine_turns_with_the_helm_as_its_thrust_does() {
        let nose = Quat::from_rotation_y(engine_angle(1.0, 35.0)) * Vec3::NEG_Z;
        assert!(nose.x < -0.5 && nose.z < 0.0, "{nose}");
        assert_eq!(engine_angle(0.0, 35.0), 0.0);
    }
}
