//! Sun, sky and haze, all following the time of day.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    light::{CascadeShadowConfigBuilder, GlobalAmbientLight, NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    pbr::DistanceFog,
    prelude::*,
};

use crate::camera::CameraPlaced;
use crate::menu::menu_closed;
use crate::session::NewSession;

/// How far from the camera the sun throws shadows, in metres. The ground slides to its coarser
/// shape only beyond this: the shadow pass draws it as it is.
pub const SHADOW_DISTANCE: f32 = 150.0;
/// Radius of the sky, past everything else.
const DOME: f32 = 18_000.0;
/// Hours added by each press of the key.
const STEP: f32 = 2.0;

pub struct SkyPlugin;

#[derive(Resource)]
pub struct TimeOfDay(pub f32);

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(NewSession, build).add_systems(
            Update,
            (
                advance.run_if(menu_closed),
                light,
                follow.after(CameraPlaced),
            ),
        );
    }
}

/// How the world is lit at a time of day.
pub(crate) struct Look {
    /// Towards the sun, or the moon at night.
    pub towards: Vec3,
    pub sun_up: bool,
    sun: Color,
    illuminance: f32,
    ambient: f32,
    pub zenith: Vec3,
    horizon: Vec3,
    /// Tint of the clouds.
    pub cloud: Vec3,
    /// How red the low sun paints things, from 0 to 1.
    pub dusk: f32,
}

pub(crate) fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The sun rises in the east (+x) at six and sets in the west at eighteen.
pub(crate) fn look(hour: f32) -> Look {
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
        dusk,
    }
}

/// Whether it is dark enough for lights: at night, and while the sun is very low.
pub(crate) fn is_dark(hour: f32) -> bool {
    let look = look(hour);
    !look.sun_up || look.towards.y < 0.12
}

/// Smallest [`daylight`]: smoke darker than the ground at night would look like soot.
const DIMMEST: f32 = 0.08;

/// How much light there is at an hour, as a share of that at noon, for what is drawn without being
/// lit: particles have a colour and no more, and would glow in the dark with that of the day.
pub(crate) fn daylight(hour: f32) -> f32 {
    let light = |hour| sky_colours(hour).0.luminance();
    (light(hour) / light(12.0)).clamp(DIMMEST, 1.0)
}

/// The colours of the sky at the horizon and overhead at an hour, in linear light, for the sea to
/// mirror.
pub(crate) fn sky_colours(hour: f32) -> (LinearRgba, LinearRgba) {
    let look = look(hour);
    let linear = |c: Vec3| Color::srgb(c.x, c.y, c.z).to_linear();
    (linear(look.horizon), linear(look.zenith))
}

/// The dome is a mesh like a globe: slices all the way round, and bands from straight below to
/// straight above.
const ROUND: usize = 32;
const UP: usize = 17;

/// Elevation of each ring of the dome. The first is straight below: from high up there is sky under
/// the horizon, past the end of the drawn ground, and it has the colour of the haze.
fn elevation(ring: usize) -> f32 {
    if ring == 0 {
        return -FRAC_PI_2;
    }
    let t = (ring - 1) as f32 / (UP - 1) as f32;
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

#[derive(Component)]
pub(crate) struct Sun;

#[derive(Component)]
struct SunDisc;

#[derive(Component)]
pub(crate) struct Dome;

pub(crate) fn build(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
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
            maximum_distance: SHADOW_DISTANCE,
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
}

/// N makes it later in the day.
fn advance(keys: Res<ButtonInput<KeyCode>>, mut time: ResMut<TimeOfDay>) {
    if keys.just_pressed(KeyCode::KeyN) {
        time.0 = (time.0 + STEP).rem_euclid(24.0);
    }
}

/// Applies the time of day whenever it changes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn light(
    time: Res<TimeOfDay>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clear: ResMut<ClearColor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    mut fog: Single<&mut DistanceFog>,
    dome: Single<&Mesh3d, With<Dome>>,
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
}

/// The sky goes wherever the camera goes.
#[allow(clippy::type_complexity)]
fn follow(
    time: Res<TimeOfDay>,
    camera: Single<&Transform, With<Camera3d>>,
    mut sky: Query<
        (&mut Transform, &mut Visibility, Has<SunDisc>),
        (Or<(With<Dome>, With<SunDisc>)>, Without<Camera3d>),
    >,
) {
    let eye = camera.translation;
    let look = look(time.0);
    for (mut transform, mut visibility, disc) in &mut sky {
        if disc {
            transform.translation = eye + look.towards * DOME * 0.95;
            *visibility = if look.sun_up {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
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

    #[test]
    fn it_is_dark_at_night_and_at_dusk_but_not_by_day() {
        for hour in [0.0, 4.0, 6.0, 18.0, 18.6, 22.0] {
            assert!(is_dark(hour), "light at {hour}");
        }
        for hour in [8.0, 12.0, 16.0] {
            assert!(!is_dark(hour), "dark at {hour}");
        }
    }

    #[test]
    fn what_is_not_lit_is_as_bright_as_the_day_at_noon_and_dim_at_night() {
        assert_eq!(daylight(12.0), 1.0);
        assert_eq!(daylight(0.0), DIMMEST);
        let dusk = daylight(18.0);
        assert!((0.2..0.8).contains(&dusk), "{dusk} at dusk");
    }

    #[test]
    fn below_the_horizon_the_dome_is_closed_and_has_the_colour_of_the_haze() {
        assert_eq!(elevation(0), -FRAC_PI_2);
        assert!((elevation(UP) - FRAC_PI_2).abs() < 1e-5);
        let look = look(12.0);
        let horizon = Color::srgb(look.horizon.x, look.horizon.y, look.horizon.z);
        let colours = dome_colours(&look);
        for ring in (0..=UP).filter(|&ring| elevation(ring) < 0.0) {
            let colour = colours[ring * (ROUND + 1)];
            assert_eq!(colour, horizon.to_linear().to_f32_array(), "ring {ring}");
        }
    }
}
