//! Trails behind the wing tips. Where the wing works hard the air behind the tips twists into
//! vortices, and on a humid day they show as white lines: the harder the lift, the denser the
//! trail. Each tip lays two ribbons across each other, so that the trail can be seen from any
//! side.

use bevy::{camera::visibility::NoFrustumCulling, light::NotShadowCaster, prelude::*};
use triphibian_sim::DVec3;

use super::ribbon::Ribbon;
use crate::physics::Physics;
use crate::scene::{Origin, OriginMoved};
use crate::session::NewVehicle;

/// Two tips, and two ribbons for each.
const TRACKS: usize = 4;
/// Quads shared by the four: a few hundred metres of trail at the speed of a light aircraft.
const CAPACITY: usize = 2400;
/// Distance a tip travels between two edges of its trail, in metres.
const SPACING: f32 = 1.0;
/// Half the width of a trail, in metres.
const HALF_WIDTH: f32 = 0.2;
/// The lift, as a multiple of the weight, at which trails begin and at which they are densest.
const FROM: f64 = 1.25;
const TO: f64 = 2.5;
/// Seconds in which a trail loses most of its opacity.
const LIFE: f32 = 2.5;
/// Opacity of the densest trail.
const DENSEST: f32 = 0.6;

pub struct TrailsPlugin;

impl Plugin for TrailsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(NewVehicle, build).add_systems(Update, lay);
    }
}

#[derive(Resource)]
struct Trails {
    ribbon: Ribbon,
    mesh: Handle<Mesh>,
    /// The two wing tips, at the trailing edge, in hull coordinates, each with its strip: left, then right.
    tips: [(usize, DVec3); 2],
}

fn build(
    mut commands: Commands,
    physics: Res<Physics>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !physics.is_plane() {
        return;
    }
    // The outermost ends of the strips that carry the aircraft: the wing.
    let ends = physics
        .strips
        .iter()
        .enumerate()
        .filter(|(_, strip)| strip.normal.y > 0.5 && strip.position.z < 1.0)
        .flat_map(|(index, strip)| {
            let half = strip.across() * (strip.span / 2.0);
            let back = DVec3::Z * (0.75 * strip.chord);
            [
                (index, strip.position - half + back),
                (index, strip.position + half + back),
            ]
        });
    let (mut left, mut right) = ((0, DVec3::ZERO), (0, DVec3::ZERO));
    for end in ends {
        if end.1.x < left.1.x {
            left = end;
        }
        if end.1.x > right.1.x {
            right = end;
        }
    }
    let ribbon = Ribbon::new(TRACKS, CAPACITY);
    let mesh = meshes.add(ribbon.mesh());
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            // Lit, so that it is dark at night.
            perceptual_roughness: 1.0,
            reflectance: 0.1,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        })),
        // The strips move away from where the mesh was first measured.
        NoFrustumCulling,
        NotShadowCaster,
    ));
    commands.insert_resource(Trails {
        ribbon,
        mesh,
        tips: [left, right],
    });
}

fn lay(
    physics: Res<Physics>,
    origin: Res<Origin>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    mut moved: MessageReader<OriginMoved>,
    trails: Option<ResMut<Trails>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(mut trails) = trails else {
        return;
    };
    for shift in moved.read() {
        trails.ribbon.shift(shift.0);
    }
    trails.ribbon.fade((-time.delta_secs() * 3.0 / LIFE).exp());

    let flight = physics.flight();
    let pull = ((flight.load_factor.abs() - FROM) / (TO - FROM)).clamp(0.0, 1.0);
    let fast = ((flight.airspeed - 20.0) / 15.0).clamp(0.0, 1.0);
    let strength = (pull * fast) as f32;
    let (position, rotation) = physics.drawn_pose(&origin, fixed.overstep_fraction());
    let sideways = [rotation * Vec3::X, rotation * Vec3::Y];
    for side in 0..2 {
        let (strip, tip) = trails.tips[side];
        let at = position + rotation * physics.on_strip(strip, tip).as_vec3();
        for (kind, across) in sideways.into_iter().enumerate() {
            let track = 2 * side + kind;
            if strength < 0.03 || !flight.airborne {
                trails.ribbon.cut(track);
                continue;
            }
            if let Some([a, b]) = trails.ribbon.open_edge(track) {
                let travelled = at.distance(a.midpoint(b));
                if travelled < SPACING {
                    continue;
                }
                // The aircraft was moved: do not join the two places.
                if travelled > 30.0 {
                    trails.ribbon.cut(track);
                }
            }
            let colour = Color::srgba(0.96, 0.98, 1.0, DENSEST * strength);
            trails.ribbon.extend(
                track,
                [at - across * HALF_WIDTH, at + across * HALF_WIDTH],
                colour.to_linear(),
            );
        }
    }

    if trails.ribbon.changed() {
        let handle = trails.mesh.clone();
        if let Some(mut mesh) = meshes.get_mut(&handle) {
            trails.ribbon.write(&mut mesh);
        }
    }
}

pub(super) fn forget(world: &mut World) {
    world.remove_resource::<Trails>();
}
