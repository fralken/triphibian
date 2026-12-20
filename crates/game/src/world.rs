//! The test ground: a flat proving area with patches of different surfaces, a ramp and a few
//! solid obstacles. The physics and the drawing read the same description.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    light::{CascadeShadowConfigBuilder, GlobalAmbientLight},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use triphibian_sim::{DVec3, Environment, Fluid, Obstacle, Surface, SurfaceKind};

/// Colour of the sky and of the haze.
pub const SKY: Color = Color::srgb(0.62, 0.74, 0.86);

const ASPHALT: Surface = surface(1.0, SurfaceKind::Asphalt);
const GRASS: Surface = surface(0.7, SurfaceKind::Grass);
const GRAVEL: Surface = surface(0.65, SurfaceKind::Gravel);
const SAND: Surface = surface(0.55, SurfaceKind::Sand);
const STEEL: Surface = surface(0.8, SurfaceKind::Metal);

const fn surface(friction: f64, kind: SurfaceKind) -> Surface {
    Surface { friction, kind }
}

/// Flat ground: an asphalt area with a strip of gravel and one of sand, in a meadow.
pub struct TestGround;

impl Environment for TestGround {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        0.0
    }

    fn surface(&self, x: f64, z: f64) -> Surface {
        if (14.0..32.0).contains(&x) && (-130.0..-20.0).contains(&z) {
            GRAVEL
        } else if (-36.0..-18.0).contains(&x) && (-120.0..-60.0).contains(&z) {
            SAND
        } else if x.abs() <= 40.0 && (-200.0..=40.0).contains(&z) {
            ASPHALT
        } else {
            GRASS
        }
    }

    fn water_level(&self, _x: f64, _z: f64, _time: f64) -> Option<f64> {
        None
    }

    fn fluid(&self, _point: DVec3, _time: f64) -> Fluid {
        Fluid::STILL_AIR
    }
}

/// Index of the ramp among the obstacles.
const RAMP: usize = 0;

/// The solid things on the test ground, with the colour each is drawn in.
pub fn obstacles() -> Vec<(Obstacle, Color)> {
    let block = |x, y, z, half: DVec3, surface| Obstacle {
        half_extents: half,
        position: DVec3::new(x, y, z),
        rotation: default(),
        surface,
    };
    let steel = Color::srgb(0.42, 0.47, 0.55);
    let orange = Color::srgb(0.95, 0.42, 0.08);
    let yellow = Color::srgb(0.85, 0.68, 0.1);
    let wood = Color::srgb(0.48, 0.32, 0.18);
    let concrete = Color::srgb(0.55, 0.54, 0.5);

    // Straight ahead of the start, rising away from it.
    let foot = DVec3::new(0.0, 0.0, -45.0);
    let ramp =
        Obstacle::ramp(foot, 0.2, 10.0, 6.0, STEEL).turned(foot, std::f64::consts::FRAC_PI_2);
    let mut all = vec![(ramp, steel)];

    // A slalom on the left.
    for i in 0..8 {
        let z = -20.0 - 12.0 * f64::from(i);
        let pylon = block(-10.0, 0.5, z, DVec3::new(0.2, 0.5, 0.2), STEEL);
        all.push((pylon, orange));
    }
    // Speed bumps on the right.
    for i in 0..6 {
        let z = -25.0 - 2.5 * f64::from(i);
        let bump = block(8.0, 0.03, z, DVec3::new(2.0, 0.05, 0.2), ASPHALT);
        all.push((bump, yellow));
    }
    for (x, z, half) in [(9.0, -8.0, 0.6), (11.0, -12.0, 0.9), (-9.0, 6.0, 0.6)] {
        let crate_ = block(
            x,
            half,
            z,
            DVec3::splat(half),
            surface(0.6, SurfaceKind::Metal),
        );
        all.push((crate_, wood));
    }
    let wall = block(0.0, 0.75, -198.0, DVec3::new(20.0, 0.75, 0.5), STEEL);
    all.push((wall, concrete));
    all
}

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(SKY))
            .insert_resource(GlobalAmbientLight {
                brightness: 350.0,
                ..default()
            })
            .add_systems(Startup, build);
    }
}

fn build(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let texture = images.add(ground_texture());
    commands.spawn((
        Mesh3d(meshes.add(ground_mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(texture),
            perceptual_roughness: 0.95,
            reflectance: 0.2,
            ..default()
        })),
    ));
    let mut paint = |colour| {
        materials.add(StandardMaterial {
            base_color: colour,
            perceptual_roughness: 0.7,
            ..default()
        })
    };
    let stripe = paint(Color::srgb(0.9, 0.72, 0.08));
    for (i, (obstacle, colour)) in obstacles().into_iter().enumerate() {
        let size = (obstacle.half_extents * 2.0).as_vec3();
        let solid = commands
            .spawn((
                Mesh3d(meshes.add(Cuboid::from_size(size))),
                MeshMaterial3d(paint(colour)),
                Transform::from_translation(obstacle.position.as_vec3())
                    .with_rotation(obstacle.rotation.as_quat()),
            ))
            .id();
        // Stripes across the ramp, so that its slope can be read from behind.
        if i == RAMP {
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
    commands.spawn((
        DirectionalLight {
            illuminance: 9000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            first_cascade_far_bound: 15.0,
            maximum_distance: 120.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(30.0, 50.0, 20.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// Side of the textured square in metres, and its centre along z.
const TEXTURED: f32 = 512.0;
const CENTRE_Z: f32 = -80.0;
/// Texels along each side.
const TEXELS: u32 = 1024;

/// A large square whose texture coordinates run from 0 to 1 over the textured part and beyond it
/// repeat the edge.
fn ground_mesh() -> Mesh {
    let half = 3000.0;
    let corners = [(-half, -half), (-half, half), (half, half), (half, -half)];
    let positions: Vec<[f32; 3]> = corners
        .iter()
        .map(|&(x, z)| [x, 0.0, CENTRE_Z + z])
        .collect();
    let uvs: Vec<[f32; 2]> = corners
        .iter()
        .map(|&(x, z)| [x / TEXTURED + 0.5, z / TEXTURED + 0.5])
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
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

/// Paints the surfaces of [`TestGround`], with a line every ten metres on the asphalt so that
/// speed can be seen. Includes the smaller versions used at a distance.
fn ground_texture() -> Image {
    let texel = TEXTURED / TEXELS as f32;
    let mut level: Vec<[u8; 4]> = (0..TEXELS * TEXELS)
        .map(|k| {
            let (i, j) = (k % TEXELS, k / TEXELS);
            let x = (i as f32 + 0.5) * texel - TEXTURED / 2.0;
            let z = (j as f32 + 0.5) * texel - TEXTURED / 2.0 + CENTRE_Z;
            let kind = TestGround.surface(x.into(), z.into()).kind;
            let (base, grain) = match kind {
                SurfaceKind::Asphalt => ([86.0, 88.0, 92.0], 7.0),
                SurfaceKind::Gravel => ([142.0, 132.0, 118.0], 28.0),
                SurfaceKind::Sand => ([196.0, 172.0, 122.0], 10.0),
                _ => ([86.0, 116.0, 58.0], 14.0),
            };
            let line = kind == SurfaceKind::Asphalt
                && (x.rem_euclid(10.0) < texel || z.rem_euclid(10.0) < texel);
            let shade = speckle(i, j) * grain
                + speckle(i / 8, j / 8) * grain * 0.5
                + if line { 40.0 } else { 0.0 };
            let channel = |c: f32| (c + shade).clamp(0.0, 255.0) as u8;
            [channel(base[0]), channel(base[1]), channel(base[2]), 255]
        })
        .collect();

    let mut data: Vec<u8> = level.concat();
    let mut side = TEXELS;
    let mut levels = 1;
    while side > 1 {
        let half = side / 2;
        level = (0..half * half)
            .map(|k| {
                let (i, j) = ((k % half) * 2, (k / half) * 2);
                let at = |i: u32, j: u32| level[(j * side + i) as usize];
                let four = [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)];
                std::array::from_fn(|c| {
                    (four.iter().map(|p| u16::from(p[c])).sum::<u16>() / 4) as u8
                })
            })
            .collect();
        data.extend(level.concat());
        side = half;
        levels += 1;
    }

    let size = Extent3d {
        width: TEXELS,
        height: TEXELS,
        depth_or_array_layers: 1,
    };
    let mut image = Image::new_uninit(
        size,
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(data);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_is_on_asphalt_and_the_edge_of_the_texture_on_grass() {
        assert_eq!(TestGround.surface(0.0, 0.0).kind, SurfaceKind::Asphalt);
        let half = f64::from(TEXTURED / 2.0);
        let centre = f64::from(CENTRE_Z);
        for (x, z) in [
            (half, centre),
            (-half, centre),
            (0.0, centre + half),
            (0.0, centre - half),
        ] {
            assert_eq!(TestGround.surface(x, z).kind, SurfaceKind::Grass);
        }
    }

    #[test]
    fn the_ground_texture_has_every_smaller_level() {
        let image = ground_texture();
        assert_eq!(image.texture_descriptor.mip_level_count, 11);
        let texels: u32 = (0..11).map(|level| (TEXELS >> level).pow(2)).sum();
        assert_eq!(image.data.unwrap().len(), texels as usize * 4);
    }
}
