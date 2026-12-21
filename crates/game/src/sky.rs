//! Sun, sky, haze and clouds, all following the time of day.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    light::{CascadeShadowConfigBuilder, GlobalAmbientLight, NotShadowCaster, NotShadowReceiver},
    math::Affine2,
    mesh::{Indices, PrimitiveTopology},
    pbr::DistanceFog,
    prelude::*,
};

use crate::camera::CameraPlaced;
use crate::scene::{Origin, Scene};
use crate::textures::{mipmapped, noise};

/// Radius of the sky, past everything else.
const DOME: f32 = 9000.0;
/// Height of the clouds above the sea.
const CLOUDS: f32 = 700.0;
/// Side of the sheet of clouds, and the length after which they repeat.
const CLOUD_SHEET: f32 = 20_000.0;
const CLOUD_REPEAT: f64 = 4000.0;
/// Speed of the clouds, in m/s.
const DRIFT: f64 = 6.0;
/// Hours added by each press of the key.
const STEP: f32 = 2.0;

pub struct SkyPlugin {
    /// Hours since midnight.
    pub hour: f32,
}

#[derive(Resource)]
pub struct TimeOfDay(pub f32);

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(TimeOfDay(self.hour.rem_euclid(24.0)))
            .add_systems(Startup, build)
            .add_systems(Update, (advance, light, follow.after(CameraPlaced)));
    }
}

/// How the world is lit at a time of day.
struct Look {
    /// Towards the sun, or the moon at night.
    towards: Vec3,
    sun_up: bool,
    sun: Color,
    illuminance: f32,
    ambient: f32,
    zenith: Vec3,
    horizon: Vec3,
    /// Tint of the clouds.
    cloud: Vec3,
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The sun rises in the east (+x) at six and sets in the west at eighteen.
fn look(hour: f32) -> Look {
    let angle = (hour - 6.0) / 12.0 * PI;
    let sun = Vec3::new(0.8 * angle.cos(), angle.sin(), 0.45 * angle.sin().max(0.2)).normalize();
    // 0 at night, 1 in full day; and how red the low sun paints things.
    let day = smooth(-0.15, 0.25, sun.y);
    let dusk = smooth(-0.15, 0.05, sun.y) * (1.0 - smooth(0.05, 0.45, sun.y));
    // Kept a little below the horizon, so that at six and at eighteen, when the sine is about
    // zero, there is a low sun rather than the moon.
    let sun_up = sun.y > -0.03;
    let warm = Vec3::new(1.0, 0.55, 0.3);
    let colour = Vec3::ONE.lerp(warm, dusk);
    let zenith = Vec3::new(0.02, 0.03, 0.08).lerp(Vec3::new(0.27, 0.47, 0.80), day);
    let horizon = Vec3::new(0.06, 0.08, 0.14)
        .lerp(Vec3::new(0.66, 0.76, 0.87), day)
        .lerp(Vec3::new(0.93, 0.60, 0.40), 0.75 * dusk);
    Look {
        towards: if sun_up {
            sun
        } else {
            Vec3::new(0.3, 0.85, 0.4).normalize()
        },
        sun_up,
        sun: if sun_up {
            Color::srgb(colour.x, colour.y, colour.z)
        } else {
            Color::srgb(0.6, 0.7, 1.0)
        },
        illuminance: if sun_up {
            200.0 + 9000.0 * smooth(0.0, 0.3, sun.y)
        } else {
            200.0
        },
        ambient: 80.0 + 270.0 * day,
        zenith,
        horizon,
        cloud: Vec3::new(0.12, 0.14, 0.2)
            .lerp(Vec3::ONE, day)
            .lerp(Vec3::new(1.0, 0.7, 0.55), dusk),
    }
}

/// Latitudes and longitudes of the dome.
const ROUND: usize = 32;
const UP: usize = 16;

/// Elevation of each ring of the dome, from a little below the horizon to the top.
fn elevation(ring: usize) -> f32 {
    let t = ring as f32 / UP as f32;
    // Rings crowd near the horizon, where the colour changes fastest.
    -0.15 + (FRAC_PI_2 + 0.15) * t * t
}

fn dome_colours(look: &Look) -> Vec<[f32; 4]> {
    (0..=UP)
        .flat_map(|ring| {
            let high = (elevation(ring) / FRAC_PI_2).clamp(0.0, 1.0).powf(0.55);
            let c = look.horizon.lerp(look.zenith, high);
            let linear = Color::srgb(c.x, c.y, c.z).to_linear().to_f32_array();
            std::iter::repeat_n(linear, ROUND + 1)
        })
        .collect()
}

fn dome_mesh() -> Mesh {
    let positions: Vec<[f32; 3]> = (0..=UP)
        .flat_map(|ring| {
            (0..=ROUND).map(move |k| {
                let (round, up) = (k as f32 / ROUND as f32 * TAU, elevation(ring));
                let flat = up.cos() * DOME;
                [flat * round.cos(), up.sin() * DOME, flat * round.sin()]
            })
        })
        .collect();
    let id = |ring: usize, k: usize| (ring * (ROUND + 1) + k) as u32;
    let indices = (0..UP)
        .flat_map(|ring| (0..ROUND).map(move |k| (ring, k)))
        .flat_map(|(ring, k)| {
            [
                id(ring, k),
                id(ring, k + 1),
                id(ring + 1, k),
                id(ring + 1, k),
                id(ring, k + 1),
                id(ring + 1, k + 1),
            ]
        })
        .collect();
    let count = positions.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0_f32; 4]; count])
    .with_inserted_indices(Indices::U32(indices))
}

/// Patches of white of every size, that repeat without a seam.
fn cloud_texture() -> Image {
    const SIDE: u32 = 512;
    let texels = (0..SIDE * SIDE)
        .map(|k| {
            let (i, j) = (k % SIDE, k / SIDE);
            let (mut sum, mut weight) = (0.0, 0.5);
            for octave in 0..5 {
                let period = 4_i64 << octave;
                let scale = period as f64 / f64::from(SIDE);
                sum += weight * noise(f64::from(i) * scale, f64::from(j) * scale, Some(period));
                weight *= 0.5;
            }
            let cover = smooth(0.5, 0.72, sum / 0.97);
            [255, 255, 255, (cover * 215.0) as u8]
        })
        .collect();
    mipmapped(SIDE, texels, true)
}

#[derive(Component)]
struct Sun;

#[derive(Component)]
struct SunDisc;

#[derive(Component)]
struct Dome;

#[derive(Component)]
struct Clouds;

fn build(
    mut commands: Commands,
    scene: Res<Scene>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Sun,
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            first_cascade_far_bound: 15.0,
            maximum_distance: 150.0,
            ..default()
        }
        .build(),
    ));

    let glow = StandardMaterial {
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    };
    commands.spawn((
        Dome,
        Mesh3d(meshes.add(dome_mesh())),
        MeshMaterial3d(materials.add(glow.clone())),
        NotShadowCaster,
        NotShadowReceiver,
    ));
    commands.spawn((
        SunDisc,
        Mesh3d(meshes.add(Sphere::new(0.022 * DOME))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.96, 0.82),
            ..glow.clone()
        })),
        NotShadowCaster,
    ));
    // The proving ground is small and keeps a clear sky.
    if matches!(*scene, Scene::Proving) {
        return;
    }
    let repeats = CLOUD_SHEET / CLOUD_REPEAT as f32;
    let sheet = Plane3d::default()
        .mesh()
        .size(CLOUD_SHEET, CLOUD_SHEET)
        .build();
    let mut sheet = sheet;
    let half = CLOUD_SHEET / 2.0;
    let uvs: Vec<[f32; 2]> = sheet
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(|a| a.as_float3())
        .into_iter()
        .flatten()
        .map(|p| {
            [
                (p[0] + half) / CLOUD_SHEET * repeats,
                (p[2] + half) / CLOUD_SHEET * repeats,
            ]
        })
        .collect();
    sheet.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    commands.spawn((
        Clouds,
        Mesh3d(meshes.add(sheet)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(images.add(cloud_texture())),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            // The haze would wipe them out: they are far above it.
            fog_enabled: false,
            ..default()
        })),
        NotShadowCaster,
        NotShadowReceiver,
    ));
}

/// N makes it later in the day.
fn advance(keys: Res<ButtonInput<KeyCode>>, mut time: ResMut<TimeOfDay>) {
    if keys.just_pressed(KeyCode::KeyN) {
        time.0 = (time.0 + STEP).rem_euclid(24.0);
    }
}

/// Applies the time of day whenever it changes.
#[allow(clippy::too_many_arguments)]
fn light(
    time: Res<TimeOfDay>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clear: ResMut<ClearColor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    mut fog: Single<&mut DistanceFog>,
    dome: Single<&Mesh3d, With<Dome>>,
    clouds: Query<&MeshMaterial3d<StandardMaterial>, With<Clouds>>,
) {
    if !time.is_changed() {
        return;
    }
    let look = look(time.0);
    let horizon = Color::srgb(look.horizon.x, look.horizon.y, look.horizon.z);
    let (lamp, transform) = &mut *sun;
    lamp.color = look.sun;
    lamp.illuminance = look.illuminance;
    **transform = Transform::default().looking_to(-look.towards, Vec3::Y);
    ambient.brightness = look.ambient;
    clear.0 = horizon;
    fog.color = horizon;
    if let Some(mut mesh) = meshes.get_mut(&dome.0) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, dome_colours(&look));
    }
    for handle in &clouds {
        if let Some(mut material) = materials.get_mut(&handle.0) {
            material.base_color = Color::srgb(look.cloud.x, look.cloud.y, look.cloud.z);
        }
    }
}

/// The sky goes wherever the camera goes, and the clouds drift over the ground.
#[allow(clippy::type_complexity)]
fn follow(
    time: Res<TimeOfDay>,
    clock: Res<Time>,
    origin: Res<Origin>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Single<&Transform, With<Camera3d>>,
    mut sky: Query<
        (
            &mut Transform,
            &mut Visibility,
            Has<SunDisc>,
            Option<&MeshMaterial3d<StandardMaterial>>,
            Has<Clouds>,
        ),
        (
            Or<(With<Dome>, With<SunDisc>, With<Clouds>)>,
            Without<Camera3d>,
        ),
    >,
) {
    let eye = camera.translation;
    let look = look(time.0);
    for (mut transform, mut visibility, disc, material, clouds) in &mut sky {
        if disc {
            transform.translation = eye + look.towards * DOME * 0.95;
            *visibility = if look.sun_up {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        } else if clouds {
            transform.translation = eye.with_y(CLOUDS);
            // The sheet moves with the camera; the pattern is slid back to stay over the ground.
            let slide = |at: f64| ((at / CLOUD_REPEAT).rem_euclid(1.0)) as f32;
            let offset = Vec2::new(
                slide(origin.0.x + f64::from(eye.x) - DRIFT * clock.elapsed_secs_f64()),
                slide(origin.0.z + f64::from(eye.z)),
            );
            if let Some(mut material) = material.and_then(|m| materials.get_mut(&m.0)) {
                material.uv_transform = Affine2::from_translation(offset);
            }
        } else {
            transform.translation = eye;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_is_high_at_noon_and_gone_at_midnight() {
        let (noon, midnight, evening) = (look(12.0), look(0.0), look(17.7));
        assert!(noon.sun_up && noon.towards.y > 0.8);
        for hour in [6.0, 18.0] {
            assert!(look(hour).sun_up, "no sun at {hour}");
        }
        assert!(!midnight.sun_up && midnight.illuminance < 0.1 * noon.illuminance);
        assert!(midnight.horizon.length() < 0.3 * noon.horizon.length());
        // Low sun, red sky.
        assert!(evening.horizon.x > evening.horizon.z);
        assert!(noon.horizon.x < noon.horizon.z);
    }
}
