//! Draws the flat worlds: the ground with its patches, painted on a texture, and the obstacles.
//! What there is and where comes from the file of the world, which the physics reads too. What has a mass
//! follows the simulation.

use bevy::{
    asset::{embedded_asset, embedded_path},
    mesh::VertexAttributeValues,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use triphibian_sim::{Environment, FlatWorld, Obstacle, ObstacleShape, Solid, SurfaceKind};

use super::{terrain::under_water, textures::mipmapped};
use crate::files::world_look::WorldLook;
use crate::physics::Physics;
use crate::scene::{Origin, Scene};
use crate::session::NewSession;

pub struct FlatPlugin;

impl Plugin for FlatPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "flat.wesl");
        app.add_plugins(MaterialPlugin::<GroundMaterial>::default());
        app.add_systems(NewSession, build)
            .add_systems(Update, move_things);
    }
}

/// The standard material, with lines on the asphalt so that speed can be seen, and with ground all
/// round the part that has patches.
type GroundMaterial = ExtendedMaterial<StandardMaterial, Around>;

/// Bindings start at 100: Bevy keeps the lower ones for the standard material.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
struct Around {
    /// The ground without patches, which repeats for ever.
    #[texture(100)]
    #[sampler(101)]
    texture: Handle<Image>,
}

/// Where the shader is, as embedded in the program.
fn shader_path() -> String {
    format!("embedded://{}", embedded_path!("flat.wesl").display())
}

impl MaterialExtension for Around {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(shader_path().into())
    }
}

/// Something that moves, with its number in the simulation.
#[derive(Component)]
struct Thing(usize);

fn move_things(
    physics: Res<Physics>,
    origin: Res<Origin>,
    fixed: Res<Time<Fixed>>,
    mut things: Query<(&Thing, &mut Transform)>,
) {
    let poses: Vec<_> = physics
        .drawn_things(&origin, fixed.overstep_fraction())
        .collect();
    for (thing, mut transform) in &mut things {
        let Some(&(translation, rotation)) = poses.get(thing.0) else {
            continue;
        };
        // Most are at rest: what is not touched is not sent to the graphics card again.
        transform.set_if_neq(Transform {
            translation,
            rotation,
            ..default()
        });
    }
}

fn build(
    mut commands: Commands,
    scene: Res<Scene>,
    look: Res<WorldLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut grounds: ResMut<Assets<GroundMaterial>>,
) {
    let Scene::Flat(world) = &*scene else {
        return;
    };
    let texture = images.add(ground_texture(world, &look));
    let around = images.add(texture_around(world, world.config().base, &look));
    commands.spawn((
        Mesh3d(meshes.add(ground_mesh())),
        MeshMaterial3d(grounds.add(GroundMaterial {
            base: StandardMaterial {
                base_color_texture: Some(texture),
                perceptual_roughness: 0.95,
                reflectance: 0.2,
                ..default()
            },
            extension: Around { texture: around },
        })),
        Transform::from_xyz(0.0, world.height(0.0, 0.0) as f32, 0.0),
    ));
    let mut paint = |colour| {
        materials.add(StandardMaterial {
            base_color: colour,
            perceptual_roughness: 0.7,
            ..default()
        })
    };
    let stripe = paint(Color::srgb(0.9, 0.72, 0.08));
    // Numbered as the simulation numbers them, which reads the same list.
    let mut things = 0;
    for described in &world.config().obstacles {
        let colour = look.obstacle(&described.name);
        let material = paint(match described.shape {
            // Its colours are in its mesh.
            ObstacleShape::Ball { .. } => Color::WHITE,
            _ => colour,
        });
        let surface = world.surface_of(described);
        for post in Obstacle::posts(described, surface, world.height(0.0, 0.0)) {
            commands.spawn((
                Mesh3d(meshes.add(mesh_of(post.shape, colour))),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(post.position.as_vec3())
                    .with_rotation(post.rotation.as_quat()),
            ));
        }
        // All of a row are alike.
        let mut mesh = None;
        for obstacle in Obstacle::row(described, surface) {
            let mesh = mesh.get_or_insert_with(|| meshes.add(mesh_of(obstacle.shape, colour)));
            let mut solid = commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(obstacle.position.as_vec3())
                    .with_rotation(obstacle.rotation.as_quat()),
            ));
            if described.mass > 0.0 {
                solid.insert(Thing(things));
                things += 1;
            }
            if !matches!(described.shape, ObstacleShape::Ramp { .. }) {
                continue;
            }
            let solid = solid.id();
            let size = (obstacle.shape.half_extents() * 2.0).as_vec3();
            // Stripes across a ramp, so that its slope can be read from behind.
            let mut along = -size.x / 2.0 + 0.5;
            while along < size.x / 2.0 {
                commands.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.25, 0.02, size.z - 0.3))),
                    MeshMaterial3d(stripe.clone()),
                    Transform::from_xyz(along, size.y / 2.0, 0.0),
                    ChildOf(solid),
                ));
                along += 1.6;
            }
        }
    }
}

/// An obstacle as it is drawn, about its centre.
fn mesh_of(shape: Solid, colour: Color) -> Mesh {
    match shape {
        Solid::Box(half) => Cuboid::from_size((half * 2.0).as_vec3()).into(),
        Solid::Cylinder { radius, height } => Cylinder::new(radius as f32, height as f32).into(),
        Solid::Cone { radius, height } => Cone::new(radius as f32, height as f32).into(),
        Solid::Ball(radius) => ball_mesh(radius as f32, colour),
    }
}

/// The second colour of every ball.
const PALE: Color = Color::srgb(0.93, 0.93, 0.92);

/// A ball whose eighths are of this colour and pale in turn, so that it can be seen to roll.
fn ball_mesh(radius: f32, colour: Color) -> Mesh {
    // Triangles that share no corners: each has one colour. 32 and 16 put edges where the eighths meet.
    let mesh = Sphere::new(radius)
        .mesh()
        .uv(32, 16)
        .with_duplicated_vertices();
    let corners: Vec<Vec3> = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(VertexAttributeValues::as_float3)
        .into_iter()
        .flatten()
        .map(|&corner| corner.into())
        .collect();
    let [colour, pale] = [colour, PALE].map(|c| c.to_linear().to_f32_array());
    let colours: Vec<[f32; 4]> = corners
        .chunks(3)
        .flat_map(|triangle| {
            let middle: Vec3 = triangle.iter().sum();
            let odd = (middle.x > 0.0) ^ (middle.y > 0.0) ^ (middle.z > 0.0);
            [if odd { colour } else { pale }; 3]
        })
        .collect();
    mesh.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
}

/// Side of the textured square in metres, and its centre along z. It holds all of `PATCHED`.
const TEXTURED: f32 = 512.0;
const CENTRE_Z: f32 = -80.0;
/// Texels along each side.
const TEXELS: u32 = 1024;
/// Texels along each side of the texture that repeats all round it. `flat.wesl` knows that it is half
/// as large.
const AROUND: u32 = TEXELS / 2;

/// Side of the whole ground in metres.
const GROUND: f32 = 6000.0;
/// It is cut into this many squares along each side, though it is flat. Across a triangle some
/// kilometres long the graphics card loses so much precision that the texture jumps about by more
/// than a pixel from frame to frame when driving fast. Squares of 50 m keep it still.
const SQUARES: u32 = 120;

/// A large square whose texture coordinates run from 0 to 1 over the part with patches.
fn ground_mesh() -> Mesh {
    let mesh = Plane3d::default()
        .mesh()
        .size(GROUND, GROUND)
        .subdivisions(SQUARES - 1)
        .build();
    let uvs: Vec<[f32; 2]> = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(VertexAttributeValues::as_float3)
        .into_iter()
        .flatten()
        .map(|&[x, _, z]| [x / TEXTURED + 0.5, z / TEXTURED + 0.5])
        .collect();
    mesh.with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .translated_by(Vec3::Z * CENTRE_Z)
}

/// A speckle from -1 to 1 that depends only on the texel.
fn speckle(x: u32, y: u32) -> f32 {
    let mut h = x
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(y.wrapping_mul(0x85EB_CA77));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 13;
    (h & 0xFFFF) as f32 / 32767.5 - 1.0
}

/// The colour of a texel of the ground, speckled between the two of its surface. The alpha is 1 on
/// asphalt and 0 elsewhere: it tells the shader where to draw the lines. Below the level of the sea, at a
/// `height` less than 0, it is as seen through the water.
fn painted(kind: SurfaceKind, i: u32, j: u32, look: &WorldLook, height: f64) -> [u8; 4] {
    let [light, dark] = look.pair(kind, height).map(|colour| {
        let dry = Color::srgb_from_array(colour).to_linear().to_f32_array();
        let [red, green, blue, _] = under_water(&look.sea, dry, height);
        Color::linear_rgb(red, green, blue)
            .to_srgba()
            .to_f32_array_no_alpha()
    });
    // From 0 to 1: single texels, and patches of 4 m.
    let share = 0.5 + (speckle(i, j) + speckle(i / 8, j / 8) * 0.5) / 3.0;
    let channel = |c: usize| {
        let mixed = dark[c] + (light[c] - dark[c]) * share;
        (mixed * 255.0).clamp(0.0, 255.0) as u8
    };
    let asphalt = if kind == SurfaceKind::Asphalt { 255 } else { 0 };
    [channel(0), channel(1), channel(2), asphalt]
}

/// Paints the surfaces of the part with patches. Includes the smaller versions used at a distance.
fn ground_texture(world: &FlatWorld, look: &WorldLook) -> Image {
    let texel = TEXTURED / TEXELS as f32;
    let level: Vec<[u8; 4]> = (0..TEXELS * TEXELS)
        .map(|k| {
            let (i, j) = (k % TEXELS, k / TEXELS);
            let x = (i as f32 + 0.5) * texel - TEXTURED / 2.0;
            let z = (j as f32 + 0.5) * texel - TEXTURED / 2.0 + CENTRE_Z;
            painted(
                world.under_roads(x.into(), z.into()),
                i,
                j,
                look,
                world.height(0.0, 0.0),
            )
        })
        .collect();
    mipmapped(TEXELS, level, false)
}

/// Side in metres of the ground in the texture that repeats.
pub(super) const REPEATS: f32 = TEXTURED / 2.0;

/// Paints ground of one kind, to be repeated, with texels of the same size. It is what there is where there are no
/// patches, and what roads are made of.
pub(super) fn texture_around(world: &FlatWorld, base: SurfaceKind, look: &WorldLook) -> Image {
    let level = (0..AROUND * AROUND)
        .map(|k| painted(base, k % AROUND, k / AROUND, look, world.height(0.0, 0.0)))
        .collect();
    mipmapped(AROUND, level, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use triphibian_sim::PATCHED;

    #[test]
    fn every_patch_there_can_be_lies_inside_the_texture() {
        // The texels at the edge mix with the ground around, so they too must be free of patches.
        let half = f64::from(TEXTURED / 2.0) - f64::from(TEXTURED) / f64::from(TEXELS);
        for (range, centre) in PATCHED.iter().zip([0.0, f64::from(CENTRE_Z)]) {
            assert!(*range.start() >= centre - half && *range.end() <= centre + half);
        }
    }

    /// Large triangles make the texture tremble: see `SQUARES`.
    #[test]
    fn the_ground_is_made_of_small_triangles_that_face_up() {
        let mesh = ground_mesh();
        let (mut area, mut longest) = (0.0, 0.0_f32);
        for triangle in mesh.triangles().expect("a list of triangles") {
            let [a, b, c] = triangle.vertices;
            area += (b - a).cross(c - a).y / 2.0;
            longest = longest
                .max(a.distance(b))
                .max(b.distance(c))
                .max(c.distance(a));
        }
        assert!((area / GROUND.powi(2) - 1.0).abs() < 1e-3, "{area}");
        assert!(longest < 100.0, "{longest}");
    }

    #[test]
    fn what_has_a_mass_is_drawn_where_the_simulation_has_it() {
        use bevy::ecs::system::RunSystemOnce;
        use std::sync::Arc;
        use triphibian_sim::{CarConfig, FlatConfig, VehicleConfig};

        let yard = include_str!("../../../../assets/worlds/yard.toml");
        // Something fixed among what moves must not upset the count.
        let yard = yard.replacen("mass = 3.0\n", "", 1);
        let world = FlatWorld::new(FlatConfig::from_toml(&yard).unwrap());
        let scene = Scene::Flat(Arc::new(world));
        let car = VehicleConfig::Car(CarConfig::standard());
        let physics = Physics::new(car, &scene, None, None);
        let poses: Vec<_> = physics.drawn_things(&Origin::default(), 1.0).collect();
        assert!(poses.len() > 50);

        let mut game = World::new();
        game.insert_resource(scene);
        game.init_resource::<WorldLook>();
        game.init_resource::<Assets<Mesh>>();
        game.init_resource::<Assets<Image>>();
        game.init_resource::<Assets<StandardMaterial>>();
        game.init_resource::<Assets<GroundMaterial>>();
        game.run_system_once(build).unwrap();
        let mut drawn = vec![false; poses.len()];
        for (thing, transform) in game.query::<(&Thing, &Transform)>().iter(&game) {
            let (position, rotation) = poses[thing.0];
            assert!(transform.translation.distance(position) < 1e-5);
            assert!(transform.rotation.angle_between(rotation) < 1e-3);
            assert!(!std::mem::replace(&mut drawn[thing.0], true));
        }
        assert!(drawn.into_iter().all(|there| there));
    }

    #[test]
    fn half_of_a_ball_is_pale_and_none_of_its_triangles_is_of_two_colours() {
        let mesh = ball_mesh(0.5, Color::srgb(0.8, 0.1, 0.1));
        let Some(VertexAttributeValues::Float32x4(colours)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("no colours");
        };
        assert_eq!(colours.len(), mesh.count_vertices());
        assert!(colours.chunks(3).all(|t| t[0] == t[1] && t[1] == t[2]));
        let pale = colours.iter().filter(|c| c[1] > 0.5).count();
        assert_eq!(2 * pale, colours.len());
    }

    #[test]
    fn the_shader_is_found_where_the_material_looks_for_it() {
        assert_eq!(shader_path(), "embedded://triphibian_game/world/flat.wesl");
    }

    #[test]
    fn the_texture_says_where_there_is_asphalt() {
        let proving = include_str!("../../../../assets/worlds/proving.toml");
        let world = FlatWorld::new(triphibian_sim::FlatConfig::from_toml(proving).unwrap());
        let data = ground_texture(&world, &WorldLook::default()).data.unwrap();
        let texel = TEXTURED / TEXELS as f32;
        let mut both = [false; 2];
        for (k, colour) in (0..TEXELS * TEXELS).zip(data.chunks(4)).step_by(97) {
            let x = ((k % TEXELS) as f32 + 0.5) * texel - TEXTURED / 2.0;
            let z = ((k / TEXELS) as f32 + 0.5) * texel - TEXTURED / 2.0 + CENTRE_Z;
            let asphalt = world.surface(x.into(), z.into()).kind == SurfaceKind::Asphalt;
            assert_eq!(colour[3], if asphalt { 255 } else { 0 }, "at {x} {z}");
            both[usize::from(asphalt)] = true;
        }
        assert_eq!(both, [true; 2]);
    }

    #[test]
    fn the_ground_around_is_that_without_patches() {
        let world = FlatWorld::default();
        let look = WorldLook::default();
        let around = texture_around(&world, world.config().base, &look);
        let around = around.data.unwrap();
        let whole = ground_texture(&world, &look).data.unwrap();
        // A world without patches is the same inside and around.
        for row in 0..AROUND as usize {
            let (a, b) = (row * AROUND as usize * 4, row * TEXELS as usize * 4);
            let width = AROUND as usize * 4;
            assert_eq!(around[a..a + width], whole[b..b + width], "row {row}");
        }
    }

    #[test]
    fn the_ground_texture_has_every_smaller_level() {
        let image = ground_texture(&FlatWorld::default(), &WorldLook::default());
        assert_eq!(image.texture_descriptor.mip_level_count, 11);
        let texels: u32 = (0..11).map(|level| (TEXELS >> level).pow(2)).sum();
        assert_eq!(image.data.unwrap().len(), texels as usize * 4);
    }
}
