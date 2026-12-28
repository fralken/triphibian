//! The wake behind a hull: two bright lines that open in a V and churned water between them. A
//! vehicle on two floats leaves two.
//!
//! A hull under way drops a point behind itself every half metre. Each point ages, spreads and
//! fades, and the strip through them is built again every frame, with its height read from the
//! waves as they are then: a strip that kept the height it was laid at would sink into the next
//! crest. The points are kept in world coordinates, so a move of the drawing origin needs nothing.

use std::collections::VecDeque;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use triphibian_sim::{DVec3, HullShape, SEA_LEVEL};

use crate::files::vehicle_look::VehicleLook;
use crate::physics::Physics;
use crate::scene::{Origin, Scene};
use crate::session::NewVehicle;
use crate::world::textures::{mipmapped, noise};

/// Metres travelled between two points.
const SPACING: f64 = 0.5;
/// Points kept at most, and seconds each of them lasts.
const POINTS: usize = 300;
const LIFE: f64 = 8.0;
/// Seconds the churned water between the arms of the V takes to vanish.
const CHURN_LIFE: f64 = 4.0;
/// How fast each arm of the V runs out sideways, as a share of the speed of the hull.
const OPENING: f64 = 0.15;
/// Slower than this, in m/s, a hull leaves no wake.
const SLOWEST: f64 = 1.5;
/// A hull that is further than this from its last point was moved there.
const JUMP: f64 = 5.0;
/// The wake lies this far above the water, in metres.
const ABOVE: f64 = 0.03;
/// Corners across the strip: outer edge, arm, inner edge of the arm, middle, and mirrored.
const ACROSS: usize = 7;
/// Opacity of a new arm and of new churned water, at full strength.
const ARM: f32 = 0.55;
const CHURN: f32 = 0.45;
/// Metres of water that one repeat of the foam covers.
const FOAM: f32 = 2.5;

/// What the hull throws behind itself at one moment.
#[derive(Clone, Copy, Debug)]
struct Stern {
    /// Where it is, in the world.
    at: DVec3,
    /// Level unit vector across the way it travels.
    across: DVec3,
    /// Speed over the water, in m/s.
    speed: f64,
    /// Half the width of the churned water there, in metres.
    half: f64,
}

#[derive(Clone, Copy, Debug)]
struct Point {
    stern: Stern,
    born: f64,
    /// Metres of wake laid before this point, so that the foam does not stretch or jump.
    along: f64,
    /// Not joined to the point before.
    start: bool,
}

/// The strip through the points, in world coordinates.
#[derive(Default)]
struct Strip {
    positions: Vec<DVec3>,
    opacities: Vec<f32>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

#[derive(Default)]
struct Wake {
    points: VecDeque<Point>,
    /// Whether the last frame was throwing a wake.
    laying: bool,
}

impl Wake {
    /// Ages the wake to `now` and, if the hull throws one now, adds to it.
    fn advance(&mut self, now: f64, stern: Option<Stern>) {
        // Time that runs backwards is a new run.
        if self.points.back().is_some_and(|p| p.born > now) {
            self.points.clear();
        }
        while self.points.front().is_some_and(|p| now - p.born > LIFE) {
            self.points.pop_front();
        }
        let Some(stern) = stern else {
            self.laying = false;
            return;
        };
        let last = self.points.back().filter(|_| self.laying);
        let step = last.map(|p| stern.at.with_y(0.0).distance(p.stern.at.with_y(0.0)));
        self.laying = true;
        if step.is_some_and(|step| step < SPACING) {
            return;
        }
        let start = step.is_none_or(|step| step > JUMP);
        let along = self.points.back().map_or(0.0, |p| {
            p.along + if start { 0.0 } else { step.unwrap_or(0.0) }
        });
        self.points.push_back(Point {
            stern,
            born: now,
            along,
            start,
        });
        if self.points.len() > POINTS {
            self.points.pop_front();
        }
    }

    /// The strip as it is at `now`, lying on water whose height `level` gives.
    fn strip(&self, now: f64, level: impl Fn(f64, f64) -> f64) -> Strip {
        let mut strip = Strip::default();
        for (number, point) in self.points.iter().enumerate() {
            let Stern {
                at,
                across,
                speed,
                half,
            } = point.stern;
            let age = (now - point.born).max(0.0);
            let out = half + 0.3 + OPENING * speed * age;
            // Faster hulls throw brighter water.
            let strength = ((speed - SLOWEST) / 6.0).clamp(0.0, 1.0) as f32;
            let arm = ARM * strength * (1.0 - (age / LIFE).min(1.0)) as f32;
            let churn = CHURN * strength * (1.0 - (age / CHURN_LIFE).min(1.0)) as f32;
            let offsets = [-out, -0.88 * out, -half, 0.0, half, 0.88 * out, out];
            let opacities = [0.0, arm, 0.0, churn, 0.0, arm, 0.0];
            for (offset, opacity) in offsets.into_iter().zip(opacities) {
                let place = at + across * offset;
                strip
                    .positions
                    .push(place.with_y(level(place.x, place.z) + ABOVE));
                strip.opacities.push(opacity);
                strip
                    .uvs
                    .push([offset as f32 / FOAM, (point.along % 1000.0) as f32 / FOAM]);
            }
            if number == 0 || point.start {
                continue;
            }
            let new = (number * ACROSS) as u32;
            let old = new - ACROSS as u32;
            for k in 0..ACROSS as u32 - 1 {
                let (a, b, c, d) = (old + k, old + k + 1, new + k, new + k + 1);
                strip.indices.extend([a, b, c, c, b, d]);
            }
        }
        strip
    }
}

/// The wake of one hull of the vehicle, on the entity that draws it.
#[derive(Component)]
struct HullWake {
    wake: Wake,
    hull: HullShape,
}

pub struct WakePlugin;

impl Plugin for WakePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(NewVehicle, build).add_systems(Update, lay);
    }
}

/// White, and as opaque as lumps of noise make it.
fn foam() -> Image {
    const SIDE: u32 = 256;
    let texels = (0..SIDE * SIDE)
        .map(|k| {
            let (i, j) = (f64::from(k % SIDE), f64::from(k / SIDE));
            let lumps =
                0.6 * noise(i / 16.0, j / 16.0, Some(16)) + 0.4 * noise(i / 5.0, j / 5.0, None);
            let opacity = ((lumps - 0.25) * 2.0).clamp(0.0, 1.0);
            [255, 255, 255, (255.0 * opacity) as u8]
        })
        .collect();
    mipmapped(SIDE, texels, true)
}

fn build(
    mut commands: Commands,
    scene: Res<Scene>,
    physics: Res<Physics>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if matches!(*scene, Scene::Flat(_)) {
        return;
    }
    // Lit, so that it is dark at night.
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(foam())),
        perceptual_roughness: 1.0,
        reflectance: 0.1,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    for hull in physics.config.hulls() {
        commands.spawn((
            HullWake {
                wake: Wake::default(),
                hull,
            },
            Mesh3d(meshes.add(Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            ))),
            MeshMaterial3d(material.clone()),
            Visibility::Hidden,
            // The strip moves away from where the mesh was first measured.
            NoFrustumCulling,
            NotShadowCaster,
        ));
    }
}

/// What the hull throws behind itself now, if it is in the water and under way.
/// `share` is the width of the wake as a share of that of the hull.
fn stern(physics: &Physics, hull: &HullShape, share: f64) -> Option<Stern> {
    if physics.telemetry().water.is_empty() {
        return None;
    }
    let state = physics.state();
    let going = state.velocity.with_y(0.0);
    let speed = going.length();
    if speed < SLOWEST {
        return None;
    }
    // The end of the hull that is last: the bow when going astern.
    let half = hull.half_extents;
    let end = if physics.forward_speed() < 0.0 {
        -half.z
    } else {
        half.z
    };
    Some(Stern {
        at: state.position + state.rotation * (hull.centre + DVec3::Z * end),
        across: going.cross(DVec3::Y) / speed,
        speed,
        half: share * half.x,
    })
}

fn lay(
    scene: Res<Scene>,
    (physics, look): (Res<Physics>, Res<VehicleLook>),
    origin: Res<Origin>,
    fixed: Res<Time<Fixed>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut wakes: Query<(&mut HullWake, &Mesh3d, &mut Transform, &mut Visibility)>,
) {
    let Scene::Endless(world) = &*scene else {
        return;
    };
    let now = physics.drawn_time(fixed.overstep_fraction());
    let waves = world.waves();
    for (mut wake, mesh, mut transform, mut visibility) in &mut wakes {
        let stern = stern(&physics, &wake.hull, look.wake.width);
        wake.wake.advance(now, stern);
        let strip = wake
            .wake
            .strip(now, |x, z| SEA_LEVEL + waves.height(x, z, now));
        if strip.indices.is_empty() {
            *visibility = Visibility::Hidden;
            continue;
        }
        *visibility = Visibility::Inherited;
        // The mesh sits at its newest point, which is also what its order of drawing is judged by.
        let middle = strip.positions[strip.positions.len() - ACROSS + ACROSS / 2];
        transform.translation = origin.drawn(middle);
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            write(&mut mesh, strip, middle);
        }
    }
}

/// Puts the strip in the mesh, in coordinates from `middle`.
fn write(mesh: &mut Mesh, strip: Strip, middle: DVec3) {
    let positions: Vec<[f32; 3]> = strip
        .positions
        .iter()
        .map(|&p| (p - middle).as_vec3().to_array())
        .collect();
    let colours: Vec<[f32; 4]> = strip
        .opacities
        .iter()
        .map(|&a| [0.9, 0.93, 0.95, a])
        .collect();
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 1.0, 0.0]; positions.len()],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, strip.uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
    mesh.insert_indices(Indices::U32(strip.indices));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stern_at(x: f64, z: f64) -> Stern {
        Stern {
            at: DVec3::new(x, 0.0, z),
            across: DVec3::X,
            speed: 10.0,
            half: 0.8,
        }
    }

    /// A hull running towards -z at 10 m/s, 60 frames a second, for `seconds`.
    fn run(wake: &mut Wake, seconds: f64) -> f64 {
        let frames = (seconds * 60.0) as u32;
        for frame in 0..=frames {
            let t = f64::from(frame) / 60.0;
            wake.advance(t, Some(stern_at(0.0, -10.0 * t)));
        }
        f64::from(frames) / 60.0
    }

    #[test]
    fn two_floats_leave_two_wakes_as_far_apart_as_they_are() {
        let text = include_str!("../../../../assets/vehicles/seaplane.toml");
        let seaplane = triphibian_sim::VehicleConfig::from_toml(text).expect("sound");
        let world = std::sync::Arc::new(triphibian_sim::EndlessWorld::new(42));
        let mut physics = Physics::new(seaplane, &Scene::Endless(world), None, None);
        let hulls = physics.config.hulls();
        assert!(
            hulls
                .iter()
                .all(|hull| stern(&physics, hull, 0.6).is_none())
        );
        let ahead = physics.state().rotation * DVec3::NEG_Z;
        physics.sim.set_velocity(physics.id, ahead * 8.0);
        physics.sim.step();
        let sterns: Vec<Stern> = hulls
            .iter()
            .map(|hull| stern(&physics, hull, 0.6).expect("under way in the water"))
            .collect();
        let apart = (sterns[0].at - sterns[1].at).dot(sterns[0].across).abs();
        assert_eq!(sterns.len(), 2);
        assert!((apart - 2.2).abs() < 0.05, "{apart}");
        assert!(
            sterns.iter().all(|s| s.half < 0.35),
            "narrower than a float"
        );
    }

    #[test]
    fn old_points_go_and_there_are_never_too_many() {
        let mut wake = Wake::default();
        let now = run(&mut wake, 40.0);
        assert!(wake.points.len() <= POINTS);
        assert!(wake.points.iter().all(|p| now - p.born <= LIFE));
        // Under way no more it fades out altogether.
        wake.advance(now + LIFE + 0.1, None);
        assert!(wake.points.is_empty());
    }

    #[test]
    fn a_slow_hull_lays_one_point_for_each_half_metre() {
        let mut wake = Wake::default();
        for frame in 0..=600 {
            let t = f64::from(frame) / 60.0;
            wake.advance(t * 0.5, Some(stern_at(0.0, -2.0 * t)));
        }
        assert!(
            (35..=41).contains(&wake.points.len()),
            "{}",
            wake.points.len()
        );
    }

    #[test]
    fn the_strip_lies_on_the_water_as_it_is_now() {
        let mut wake = Wake::default();
        let now = run(&mut wake, 2.0);
        let level = |x: f64, z: f64| 0.1 * x - 0.2 * z;
        let strip = wake.strip(now, level);
        assert_eq!(strip.positions.len(), wake.points.len() * ACROSS);
        for p in &strip.positions {
            assert!((p.y - level(p.x, p.z) - ABOVE).abs() < 1e-9);
        }
        assert!(strip.opacities.iter().any(|&a| a > 0.3));
        assert!(
            strip
                .indices
                .iter()
                .all(|&i| (i as usize) < strip.positions.len())
        );
    }

    #[test]
    fn the_v_opens_with_age() {
        let mut wake = Wake::default();
        let now = run(&mut wake, 3.0);
        let strip = wake.strip(now, |_, _| 0.0);
        let width = |row: usize| {
            strip.positions[row * ACROSS + ACROSS - 1].x - strip.positions[row * ACROSS].x
        };
        assert!(width(0) > width(wake.points.len() - 1) + 4.0);
    }

    #[test]
    fn no_strip_joins_two_places_after_a_jump_or_a_stop() {
        for stop in [false, true] {
            let mut wake = Wake::default();
            let mut now = run(&mut wake, 1.0);
            let before = wake.points.len();
            if stop {
                now += 0.1;
                wake.advance(now, None);
            }
            // As after T: somewhere else, or here again after a while.
            let x = if stop { 0.0 } else { 300.0 };
            for frame in 1..=30 {
                let t = f64::from(frame) / 60.0;
                wake.advance(now + t, Some(stern_at(x, -20.0 - 10.0 * t)));
            }
            let strip = wake.strip(now + 0.5, |_, _| 0.0);
            let joins_across = strip.indices.chunks(3).any(|triangle| {
                let rows = triangle.iter().map(|&i| i as usize / ACROSS);
                rows.clone().min().unwrap() < before && rows.max().unwrap() >= before
            });
            assert!(!joins_across, "stopped: {stop}");
        }
    }
}
