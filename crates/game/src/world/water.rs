//! The sea as drawn: a disc round the camera, moved by the same waves the hulls float on (see
//! `water.wesl`).

use std::f64::consts::TAU;

use bevy::{
    asset::{RenderAssetUsages, embedded_asset, embedded_path},
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use triphibian_sim::{DVec3, SEA_LEVEL, VehicleConfig, WAVE_COUNT, WaveComponent};

use super::sky::{TimeOfDay, sky_colours};
use crate::camera::CameraPlaced;
use crate::files::vehicle_look::VehicleLook;
use crate::files::world_look::{SeaLook, WorldLook};
use crate::physics::Physics;
use crate::scene::{Origin, Scene};
use crate::session::NewSession;

/// Radius of the disc of water, in metres: past where the haze hides everything.
const RADIUS: f32 = 11_000.0;
/// Sectors round the disc, and the growth of its rings from one to the next.
const ROUND: u32 = 256;
const FIRST_RING: f32 = 0.5;
const GROWTH: f32 = 1.025;

/// Layers of drifting noise drawn on top of the swell, only as slope of the surface.
const LAYERS: usize = 3;
/// The size of a cell of each layer, in metres; how far its lattice is turned, in radians; and the
/// direction it drifts in, in radians.
const CELLS: [f64; LAYERS] = [1.7, 0.73, 0.31];
const TURNS: [f64; LAYERS] = [0.3, 2.1, 4.4];
const DRIFTS: [f64; LAYERS] = [0.9, 0.2, 1.7];
/// The noise repeats every this many cells.
const LATTICE: f64 = 256.0;

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "water.wesl");
        app.add_plugins(MaterialPlugin::<SeaMaterial>::default())
            .add_systems(NewSession, build)
            .add_systems(Update, (follow, ripple).after(CameraPlaced));
    }
}

#[derive(Component)]
struct Sea;

fn build(
    mut commands: Commands,
    scene: Res<Scene>,
    look: Res<WorldLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SeaMaterial>>,
) {
    if matches!(*scene, Scene::Flat(_)) {
        return;
    }
    commands.spawn((
        Sea,
        Mesh3d(meshes.add(disc())),
        MeshMaterial3d(materials.add(SeaMaterial {
            base: sea_material(&look.sea),
            extension: SeaSurface::default(),
        })),
        // The waves move the surface away from where the mesh was measured.
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

/// How far behind everything else the sea is put in the order of drawing, in metres.
const SORT_BEHIND: f32 = -1.0e5;

/// The material of the sea: the standard one, moved and coloured by [`SeaSurface`].
type SeaMaterial = ExtendedMaterial<StandardMaterial, SeaSurface>;

/// The waves, the sky to mirror and the hull to leave dry, for `water.wesl`. It also keeps the
/// material's `depth_bias` out of the depth test. Bevy uses `depth_bias` twice: to order blended surfaces, which
/// is what the sea needs, and as the hardware's own bias on the depth of every pixel it draws, in
/// units of the finest step the depth buffer can tell apart. The sea is one sheet that reaches
/// under the camera, where the steps are coarsest, so a bias large enough for the first purpose
/// pushed the sea behind the sea floor over all shallow water. The pipeline is set up again here
/// without the second use.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
struct SeaSurface {
    #[uniform(100)]
    sea: SeaUniform,
}

/// As `Sea` in `water.wesl`.
#[derive(ShaderType, Reflect, Debug, Clone, Default)]
struct SeaUniform {
    waves: [Vec4; WAVE_COUNT],
    ripples: [Vec4; LAYERS],
    cells: Vec4,
    horizon: Vec4,
    zenith: Vec4,
    hull: Mat4,
    plan: Vec4,
    reach: Vec4,
}

/// Where the shader is, as embedded in the program.
fn shader_path() -> String {
    format!("embedded://{}", embedded_path!("water.wesl").display())
}

impl MaterialExtension for SeaSurface {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(shader_path().into())
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(shader_path().into())
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        without_depth_bias(descriptor);
        Ok(())
    }
}

/// Takes the hardware's bias off the depth of what the pipeline draws.
pub(crate) fn without_depth_bias(descriptor: &mut RenderPipelineDescriptor) {
    if let Some(depth_stencil) = descriptor.depth_stencil.as_mut() {
        depth_stencil.bias.constant = 0;
    }
}

fn sea_material(sea: &SeaLook) -> StandardMaterial {
    let [red, green, blue] = sea.colour;
    StandardMaterial {
        // Clear enough to see the floor in the shallows, which carries the colour of the depth
        // (see `terrain.rs`).
        base_color: Color::srgba(red, green, blue, sea.opacity),
        perceptual_roughness: 0.18,
        alpha_mode: AlphaMode::Blend,
        // Blended surfaces are drawn farthest first, judged by the distance of the *middle* of
        // each. The sea and the sheet of clouds are both centred under the camera, so which one
        // is "farther" depends on whether the camera looks up or down, and with a level view
        // from above the clouds the sea was drawn over them. The sea is the lowest thing there
        // is: it goes first, whatever the view.
        depth_bias: SORT_BEHIND,
        ..default()
    }
}

/// A flat disc whose cells grow with the distance from its middle, where the camera is.
fn disc() -> Mesh {
    let mut positions = vec![[0.0_f32, 0.0, 0.0]];
    let mut rings = 0;
    let mut radius = FIRST_RING;
    while radius < RADIUS {
        for sector in 0..ROUND {
            let angle = sector as f32 / ROUND as f32 * std::f32::consts::TAU;
            positions.push([radius * angle.cos(), 0.0, radius * angle.sin()]);
        }
        radius *= GROWTH;
        rings += 1;
    }
    let mut indices: Vec<u32> = Vec::new();
    for sector in 0..ROUND {
        let next = (sector + 1) % ROUND;
        indices.extend([0, 1 + next, 1 + sector]);
        for ring in 0..rings - 1 {
            let (a, b) = (1 + ring * ROUND + sector, 1 + ring * ROUND + next);
            let (c, d) = (a + ROUND, b + ROUND);
            indices.extend([a, b, c, b, d, c]);
        }
    }
    let count = positions.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0_f32, 1.0, 0.0]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0_f32, 0.0]; count])
    .with_inserted_indices(Indices::U32(indices))
}

/// A wave as the shader reads it: its phase at the drawing origin at `time`, worked out here in
/// `f64` because `f32` world coordinates are too coarse far away.
pub(crate) fn at_origin(wave: WaveComponent, origin: DVec3, time: f64) -> Vec4 {
    let angle =
        wave.x_number * origin.x + wave.z_number * origin.z - wave.frequency * time + wave.phase;
    Vec4::new(
        wave.amplitude as f32,
        wave.x_number as f32,
        wave.z_number as f32,
        angle.rem_euclid(TAU) as f32,
    )
}

/// Where each layer of noise is under the drawing origin at `time`, and how it is turned: as the
/// phases of the waves, worked out in `f64`, so that the ripples stay put on the water when the
/// origin moves.
fn uniform_ripples(origin: DVec3, time: f64) -> [Vec4; LAYERS] {
    std::array::from_fn(|k| {
        let (sin, cos) = TURNS[k].sin_cos();
        // A ripple of two cells runs at the speed deep water gives its length.
        let speed = (9.81 * 2.0 * CELLS[k] / TAU).sqrt();
        let (drift_sin, drift_cos) = DRIFTS[k].sin_cos();
        let moved = (
            origin.x - speed * time * drift_cos,
            origin.z - speed * time * drift_sin,
        );
        let lattice = (
            (cos * moved.0 - sin * moved.1) / CELLS[k],
            (sin * moved.0 + cos * moved.1) / CELLS[k],
        );
        Vec4::new(
            lattice.0.rem_euclid(LATTICE) as f32,
            lattice.1.rem_euclid(LATTICE) as f32,
            cos as f32,
            sin as f32,
        )
    })
}

/// Half width, half length, length of the bow and width of the bow of a hull the sea must not be
/// seen inside, and its half height. Only a boat is open to the water.
fn dry_hull(config: &VehicleConfig) -> (Vec4, f32) {
    let VehicleConfig::Boat(boat) = config else {
        return (Vec4::ZERO, 0.0);
    };
    let half = boat.body.half_extents;
    let (length, width) = boat
        .buoyancy
        .bow
        .map_or((1.0, 1.0), |bow| (bow.length, bow.width));
    (
        Vec4::new(half[0] as f32, half[2] as f32, length as f32, width as f32),
        half[1] as f32,
    )
}

/// Brings the waves, the sky and the dry hull up to date.
fn ripple(
    scene: Res<Scene>,
    (physics, look): (Res<Physics>, Res<VehicleLook>),
    origin: Res<Origin>,
    fixed: Res<Time<Fixed>>,
    hour: Res<TimeOfDay>,
    sea: Query<&MeshMaterial3d<SeaMaterial>, With<Sea>>,
    mut materials: ResMut<Assets<SeaMaterial>>,
) {
    let (Scene::Endless(world), Ok(handle)) = (&*scene, sea.single()) else {
        return;
    };
    let Some(mut material) = materials.get_mut(&handle.0) else {
        return;
    };
    let fraction = fixed.overstep_fraction();
    let uniform = &mut material.extension.sea;
    let time = physics.drawn_time(fraction);
    uniform.waves = world
        .waves()
        .components()
        .map(|wave| at_origin(wave, origin.0, time));
    uniform.ripples = uniform_ripples(origin.0, time);
    let [a, b, c] = CELLS.map(|cell| cell as f32);
    uniform.cells = Vec4::new(a, b, c, 0.0);
    let (horizon, zenith) = sky_colours(hour.0);
    uniform.horizon = horizon.to_vec4();
    uniform.zenith = zenith.to_vec4();
    let (position, rotation) = physics.drawn_pose(&origin, fraction);
    uniform.hull = Mat4::from_rotation_translation(rotation, position).inverse();
    let (plan, height) = dry_hull(&physics.config);
    uniform.plan = plan;
    uniform.reach = Vec4::new(height, look.rise(), 0.0, 0.0);
}

/// The sheet goes along with the camera, so that it never ends.
fn follow(
    origin: Res<Origin>,
    camera: Single<&Transform, (With<Camera3d>, Without<Sea>)>,
    mut sea: Query<&mut Transform, With<Sea>>,
) {
    let level = origin.drawn(DVec3::new(0.0, SEA_LEVEL, 0.0)).y;
    for mut transform in &mut sea {
        transform.translation = camera.translation.with_y(level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use triphibian_sim::Waves;

    #[test]
    fn the_hardware_depth_bias_is_taken_off_the_pipeline_but_the_sort_bias_stays() {
        use bevy::render::render_resource::{
            CompareFunction, DepthBiasState, DepthStencilState, StencilState, TextureFormat,
        };
        // What the standard material makes of its `depth_bias`: the same number, as the bias of
        // the depth test.
        let material = sea_material(&SeaLook::default());
        let mut descriptor = RenderPipelineDescriptor {
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::Greater),
                stencil: StencilState::default(),
                bias: DepthBiasState {
                    constant: material.depth_bias as i32,
                    slope_scale: 0.0,
                    clamp: 0.0,
                },
            }),
            ..default()
        };
        assert_ne!(descriptor.depth_stencil.as_ref().unwrap().bias.constant, 0);
        without_depth_bias(&mut descriptor);
        assert_eq!(descriptor.depth_stencil.unwrap().bias.constant, 0);
        // The order of drawing, which reads the material and not the pipeline, is not touched.
        assert!(material.depth_bias <= -4.0 * RADIUS);
    }

    /// The height the shader gives the sea at a drawn point, with every swell wave kept.
    fn swell_height(waves: &[Vec4; WAVE_COUNT], point: Vec2) -> f32 {
        waves
            .iter()
            .map(|w| w.x * (w.y * point.x + w.z * point.y + w.w).sin())
            .sum()
    }

    #[test]
    fn the_drawn_waves_are_those_the_hulls_float_on() {
        let waves = Waves::new(42, 1.0, DVec3::new(1.0, 0.0, -1.0));
        let components = waves.components();
        // At the start, far away, and either side of a move of the origin.
        for origin in [
            DVec3::ZERO,
            DVec3::new(1_000_448.0, 0.0, -999_936.0),
            DVec3::new(1024.0, 0.0, 0.0),
            DVec3::new(1536.0, 0.0, -512.0),
        ] {
            for time in [0.0, 17.3, 3600.0] {
                let uniform = components.map(|wave| at_origin(wave, origin, time));
                for point in [Vec2::ZERO, Vec2::new(35.0, -80.0), Vec2::new(-700.0, 900.0)] {
                    let real = waves.height(
                        origin.x + f64::from(point.x),
                        origin.z + f64::from(point.y),
                        time,
                    );
                    let drawn = f64::from(swell_height(&uniform, point));
                    assert!(
                        (drawn - real).abs() < 0.01,
                        "{origin} {time} {point}: {drawn} {real}"
                    );
                }
            }
        }
    }

    /// The lattice point the shader reads the noise at, for a drawn point.
    fn lattice(layer: Vec4, cell: f64, point: DVec3) -> (f64, f64) {
        let (cos, sin) = (f64::from(layer.z), f64::from(layer.w));
        (
            (cos * point.x - sin * point.z) / cell + f64::from(layer.x),
            (sin * point.x + cos * point.z) / cell + f64::from(layer.y),
        )
    }

    #[test]
    fn ripples_do_not_jump_when_the_origin_moves() {
        let place = DVec3::new(1_000_300.0, 0.0, -999_800.0);
        let origins = [
            DVec3::new(1_000_448.0, 0.0, -999_936.0),
            DVec3::new(999_936.0, 0.0, -999_424.0),
        ];
        let [here, there] = origins.map(|origin| {
            let layers = uniform_ripples(origin, 50.0);
            std::array::from_fn::<_, LAYERS, _>(|k| lattice(layers[k], CELLS[k], place - origin))
        });
        for (a, b) in here.iter().zip(there) {
            for d in [a.0 - b.0, a.1 - b.1] {
                let apart = d.rem_euclid(LATTICE);
                assert!(apart.min(LATTICE - apart) < 0.01, "{d}");
            }
        }
    }

    #[test]
    fn the_disc_faces_up_and_has_no_gaps() {
        let mesh = disc();
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
            .expect("positions");
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("indices");
        };
        let mut edges = std::collections::HashMap::new();
        for triangle in indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(positions[triangle[k] as usize]));
            assert!((b - a).cross(c - a).y > 0.0);
            for k in 0..3 {
                let edge = (triangle[k], triangle[(k + 1) % 3]);
                assert!(edges.insert(edge, ()).is_none(), "an edge twice over");
            }
        }
        // Every edge but those of the rim is shared with the triangle on its other side.
        let open = edges
            .keys()
            .filter(|(a, b)| !edges.contains_key(&(*b, *a)))
            .count();
        assert_eq!(open, ROUND as usize);
    }

    #[test]
    fn the_shader_is_found_where_the_material_looks_for_it() {
        assert_eq!(shader_path(), "embedded://triphibian_game/world/water.wesl");
    }

    #[test]
    fn the_sea_is_drawn_before_anything_that_is_blended_over_it() {
        // The middle of a blended sheet is at most a few kilometres from the camera.
        let material = sea_material(&SeaLook::default());
        assert!(matches!(material.alpha_mode, AlphaMode::Blend));
        assert!(material.depth_bias <= -4.0 * RADIUS);
    }
}
