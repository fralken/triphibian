//! Marks left on the ground by sliding tyres.

use bevy::{camera::visibility::NoFrustumCulling, prelude::*};
use triphibian_sim::SurfaceKind;

use super::ribbon::Ribbon;
use crate::files::vehicle_look::VehicleLook;
use crate::files::world_look::WorldLook;
use crate::physics::Physics;
use crate::scene::{Origin, OriginMoved};

const WHEELS: usize = 4;
/// Quads shared by the four wheels: some hundreds of metres of marks.
const CAPACITY: usize = 6000;
/// Distance a wheel travels between two edges of its mark, in metres.
const SPACING: f32 = 0.15;
/// Weakest slide that leaves a mark.
const FAINTEST: f64 = 0.05;

pub struct SkidPlugin;

impl Plugin for SkidPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, build).add_systems(Update, lay);
    }
}

#[derive(Resource)]
struct Skids {
    ribbon: Ribbon,
    mesh: Handle<Mesh>,
}

fn build(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let ribbon = Ribbon::new(WHEELS, CAPACITY);
    let mesh = meshes.add(ribbon.mesh());
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        })),
        // The strips move away from where the mesh was first measured.
        NoFrustumCulling,
    ));
    commands.insert_resource(Skids { ribbon, mesh });
}

fn lay(
    physics: Res<Physics>,
    origin: Res<Origin>,
    mut moved: MessageReader<OriginMoved>,
    mut skids: ResMut<Skids>,
    (look, world_look): (Res<VehicleLook>, Res<WorldLook>),
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for shift in moved.read() {
        skids.ribbon.shift(shift.0);
    }
    let state = physics.state();
    let travel = state.velocity.as_vec3();
    let right = (state.rotation * triphibian_sim::DVec3::X).as_vec3();
    for (track, wheel) in physics.telemetry().wheels.iter().take(WHEELS).enumerate() {
        let strength = wheel.skid_intensity();
        let Some(contact) = wheel
            .contact
            .filter(|contact| strength > FAINTEST && !physics.under_water(contact.point))
        else {
            skids.ribbon.cut(track);
            continue;
        };
        let normal = contact.normal.as_vec3();
        let point = origin.drawn(contact.point) + normal * 0.012;
        let previous = skids.ribbon.open_edge(track);
        if let Some([a, b]) = previous {
            let moved = point.distance(a.midpoint(b));
            if moved < SPACING {
                continue;
            }
            // The car was moved: do not join the two places.
            if moved > 3.0 {
                skids.ribbon.cut(track);
            }
        }
        // As wide as the tyre, across the direction of travel.
        let mut across = normal.cross(travel).normalize_or(right) * (look.tyre_width() / 2.0);
        if previous.is_some_and(|[a, b]| (b - a).dot(across) < 0.0) {
            across = -across;
        }
        let alpha = 0.3 + 0.5 * strength as f32;
        let colour = match contact.surface.kind {
            SurfaceKind::Grass => [0.16, 0.11, 0.05],
            SurfaceKind::Gravel => [0.27, 0.23, 0.18],
            SurfaceKind::Sand => [0.45, 0.36, 0.22],
            SurfaceKind::Snow => [0.42, 0.48, 0.58],
            _ => [0.015, 0.015, 0.015],
        };
        let [red, green, blue] = world_look.tinted(contact.surface.kind, colour);
        let colour = Color::srgba(red, green, blue, alpha);
        skids
            .ribbon
            .extend(track, [point - across, point + across], colour.to_linear());
    }

    if skids.ribbon.changed() {
        let handle = skids.mesh.clone();
        if let Some(mut mesh) = meshes.get_mut(&handle) {
            skids.ribbon.write(&mut mesh);
        }
    }
}
