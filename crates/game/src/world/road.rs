//! Draws the roads of flat worlds as ribbons that lie on the ground, with white lines and kerbs on asphalt. Where a
//! road goes is worked out by the world, for the physics as well.
//!
//! See docs/graphics-notes.md.

use bevy::{
    asset::{RenderAssetUsages, embedded_asset, embedded_path},
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use triphibian_sim::{Environment, Road, SurfaceKind};

use super::flat::{REPEATS, texture_around};
use crate::files::world_look::WorldLook;
use crate::scene::Scene;
use crate::session::NewSession;

pub struct RoadPlugin;

impl Plugin for RoadPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "road.wesl");
        app.add_plugins(MaterialPlugin::<RoadMaterial>::default())
            .add_systems(NewSession, build);
    }
}

/// The standard material, with the ground of a road, its lines and its kerbs.
type RoadMaterial = ExtendedMaterial<StandardMaterial, OnRoad>;

/// Bindings start at 100: Bevy keeps the lower ones for the standard material.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
struct OnRoad {
    /// What it is made of, which repeats for ever.
    #[texture(100)]
    #[sampler(101)]
    texture: Handle<Image>,
    /// Half its width in metres, 1 if it is painted and 0 if not, and the metres of ground in the texture.
    #[uniform(102)]
    shape: Vec4,
}

/// Where the shader is, as embedded in the program.
fn shader_path() -> String {
    format!("embedded://{}", embedded_path!("road.wesl").display())
}

impl MaterialExtension for OnRoad {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(shader_path().into())
    }
}

/// Bends with a smaller radius than this have kerbs, which begin before them and end after them by so much, in
/// metres.
const KERBED: f64 = 90.0;
const KERB_BEYOND: f64 = 8.0;
/// Metres from one edge of the ribbon to the next, at most: large triangles make a texture tremble.
const EVERY: f64 = 4.0;
/// How high over the ground roads lie, in metres: the end of the last one and the beginning of the first. Where
/// they cross, what comes first is seen. The marks of tyres are higher than all of them.
const HEIGHTS: [f64; 2] = [0.003, 0.009];

/// The heights of the end and of the beginning of a road.
fn heights(road: usize, roads: usize) -> [f64; 2] {
    let [low, high] = HEIGHTS;
    [road + 1, road].map(|k| high - (high - low) * k as f64 / roads as f64)
}

fn build(
    mut commands: Commands,
    scene: Res<Scene>,
    look: Res<WorldLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<RoadMaterial>>,
) {
    let Scene::Flat(world) = &*scene else {
        return;
    };
    let roads = world.roads();
    let mut textures: Vec<(SurfaceKind, Handle<Image>)> = Vec::new();
    for (i, road) in roads.iter().enumerate() {
        let kind = road.kind();
        let known = textures.iter().find(|(known, _)| *known == kind);
        let texture = known.map(|(_, texture)| texture.clone());
        let texture = texture.unwrap_or_else(|| {
            let new = images.add(texture_around(world, kind, &look));
            textures.push((kind, new.clone()));
            new
        });
        let painted = if kind == SurfaceKind::Asphalt {
            1.0
        } else {
            0.0
        };
        commands.spawn((
            Mesh3d(meshes.add(ribbon(road, heights(i, roads.len())))),
            MeshMaterial3d(materials.add(RoadMaterial {
                // As the ground beside it.
                base: StandardMaterial {
                    perceptual_roughness: 0.95,
                    reflectance: 0.2,
                    ..default()
                },
                extension: OnRoad {
                    texture,
                    shape: Vec4::new(road.half_width() as f32, painted, REPEATS, 0.0),
                },
            })),
            Transform::from_xyz(0.0, world.height(0.0, 0.0) as f32, 0.0),
        ));
    }
}

/// A road as a mesh, at the heights of its end and of its beginning. The first texture coordinates are metres across,
/// positive to the right, and along; the second say whether there are kerbs.
fn ribbon(road: &Road, [end, beginning]: [f64; 2]) -> Mesh {
    let (whole, half) = (road.length(), road.half_width());
    let line = road.line(EVERY);
    let bends: Vec<f64> = line
        .iter()
        .filter(|place| place.curve.abs() > 1.0 / KERBED)
        .map(|place| place.gone)
        .collect();
    let kerbs = |gone: f64| {
        bends.iter().any(|bend| {
            let away = (gone - bend).abs();
            // The other way round, where there is one.
            let round = if road.is_closed() { whole - away } else { away };
            away.min(round) <= KERB_BEYOND
        })
    };
    let (mut corners, mut metres, mut kerbed) = (Vec::new(), Vec::new(), Vec::new());
    let mut faces = Vec::new();
    for (k, place) in line.iter().enumerate() {
        let height = beginning + (end - beginning) * place.gone / whole;
        for across in [-half, half] {
            let at = place.at + place.way.perp() * across;
            corners.push([at.x as f32, height as f32, at.y as f32]);
            metres.push([across as f32, place.gone as f32]);
            kerbed.push([if kerbs(place.gone) { 1.0_f32 } else { 0.0 }, 0.0]);
        }
        // Between the end of a piece and the beginning of the next there is nothing but rounding.
        if line
            .get(k + 1)
            .is_some_and(|next| next.gone - place.gone > 1e-6)
        {
            let first = 2 * k as u32;
            faces.extend([0, 1, 2, 2, 1, 3].map(|corner| first + corner));
        }
    }
    let up = vec![[0.0_f32, 1.0, 0.0]; corners.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, corners)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, up)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, metres)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, kerbed)
    .with_inserted_indices(Indices::U32(faces))
}

#[cfg(test)]
mod tests {
    use bevy::mesh::VertexAttributeValues;
    use triphibian_sim::{FlatConfig, FlatWorld};

    use super::*;

    fn circuit() -> FlatWorld {
        let text = include_str!("../../../../assets/worlds/circuit.toml");
        FlatWorld::new(FlatConfig::from_toml(text).unwrap())
    }

    #[test]
    fn a_road_is_drawn_where_the_physics_has_it_and_faces_up() {
        for road in circuit().roads() {
            let mut area = 0.0;
            for triangle in ribbon(road, [0.0, 0.0]).triangles().unwrap() {
                let [a, b, c] = triangle.vertices;
                let up = (b - a).cross(c - a).y / 2.0;
                assert!(up > 0.0, "{a} {b} {c}");
                area += f64::from(up);
                // A little inside its corners, as those are on the edge.
                let middle = (a + b + c) / 3.0;
                for corner in [a, b, c] {
                    let at = corner.lerp(middle, 0.05);
                    assert!(road.holds(at.x.into(), at.z.into()), "{at}");
                }
            }
            // A bend is as long outside its middle as it is short inside.
            let whole = road.length() * 2.0 * road.half_width();
            assert!((area / whole - 1.0).abs() < 1e-3, "{area} m2 of {whole}");
        }
    }

    #[test]
    fn there_are_kerbs_in_bends_and_not_on_straights() {
        let world = circuit();
        let road = &world.roads()[0];
        let mesh = ribbon(road, [0.0, 0.0]);
        let Some(VertexAttributeValues::Float32x2(kerbs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1)
        else {
            panic!("nothing about kerbs");
        };
        let line = road.line(EVERY);
        for (place, kerbs) in line.iter().zip(kerbs.chunks(2)) {
            assert_eq!(kerbs[0], kerbs[1]);
            assert!(place.curve == 0.0 || kerbs[0][0] == 1.0, "{place:?}");
        }
        let without = kerbs.iter().filter(|kerb| kerb[0] == 0.0).count();
        assert!(without > kerbs.len() / 4, "{without} of {}", kerbs.len());
    }

    #[test]
    fn what_comes_first_lies_higher_and_all_under_the_marks_of_tyres() {
        let all: Vec<[f64; 2]> = (0..4).map(|road| heights(road, 4)).collect();
        assert!(all.iter().all(|[end, beginning]| end < beginning));
        assert!(all.windows(2).all(|pair| pair[1][1] <= pair[0][0]));
        assert!(all[3][0] > 0.001 && all[0][1] < 0.012);
    }

    #[test]
    fn the_shader_is_found_where_the_material_looks_for_it() {
        assert_eq!(shader_path(), "embedded://triphibian_game/world/road.wesl");
    }
}
