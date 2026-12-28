//! The sheet of clouds: how it is lit, how it drifts, and the shadows it throws.

use bevy::{
    asset::{embedded_asset, embedded_path},
    light::{DirectionalLightTexture, NotShadowCaster, NotShadowReceiver},
    math::{Affine2, DVec2},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType, TextureFormat},
    shader::ShaderRef,
};

use super::sky::{self, Look, Sun, TimeOfDay, look, smooth};
use super::textures::{mipmapped, noise};
use crate::camera::CameraPlaced;
use crate::scene::{Origin, Scene};
use crate::session::NewSession;

/// Height of the clouds above the sea.
const CLOUDS: f32 = 700.0;
/// Side of the sheet of clouds, and the length after which they repeat.
const CLOUD_SHEET: f32 = 20_000.0;
const CLOUD_REPEAT: f64 = 4000.0;
/// Speed of the clouds, in m/s.
const DRIFT: f64 = 6.0;
/// How much of the sun's light the thickest cloud takes away from the ground below it.
const SHADE: f32 = 0.7;
/// The sine of the sun's elevation is not allowed below this when laying out the cloud shadows: a
/// sun on the horizon would stretch them without end, and the clouds drawn with them.
const LOW_SUN: f32 = 0.08;

pub struct CloudsPlugin;

impl Plugin for CloudsPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "clouds.wesl");
        app.add_plugins(MaterialPlugin::<CloudMaterial>::default())
            .add_systems(NewSession, build.after(sky::build))
            .add_systems(Update, drift.after(sky::light).after(CameraPlaced));
    }
}

/// The colour of cloud in the sun and out of it, in linear light.
fn cloud_colours(look: &Look) -> (LinearRgba, LinearRgba) {
    let linear = |c: Vec3| Color::srgb(c.x, c.y, c.z).to_linear();
    let lit = look.cloud.lerp(Vec3::new(1.0, 0.66, 0.42), look.dusk);
    // What the sun does not reach is lit by the rest of the sky.
    let shade = (look.cloud * 0.62).lerp(look.zenith, 0.3);
    (linear(lit), linear(shade))
}

/// The material of the sheet of clouds: the standard one, coloured by [`CloudLight`].
type CloudMaterial = ExtendedMaterial<StandardMaterial, CloudLight>;

/// What `clouds.wesl` needs to light the sheet.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct CloudLight {
    #[uniform(100)]
    sky: CloudUniform,
    #[texture(101)]
    #[sampler(102)]
    cover: Handle<Image>,
}

/// As `Sky` in `clouds.wesl`.
#[derive(ShaderType, Reflect, Debug, Clone, Default)]
struct CloudUniform {
    turn: Vec4,
    shift: Vec4,
    sun: Vec4,
    lit: Vec4,
    shade: Vec4,
}

impl CloudUniform {
    fn new(look: &Look, sheet: Affine2) -> Self {
        let (lit, shade) = cloud_colours(look);
        let (x, y) = (sheet.matrix2.x_axis, sheet.matrix2.y_axis);
        // The moon does little of what the sun does.
        let strength = if look.sun_up { 1.0 } else { 0.25 };
        Self {
            turn: Vec4::new(x.x, x.y, y.x, y.y),
            shift: Vec4::new(sheet.translation.x, sheet.translation.y, 0.0, 0.0),
            sun: look.towards.extend(strength),
            lit: lit.to_vec4(),
            shade: shade.to_vec4(),
        }
    }
}

impl MaterialExtension for CloudLight {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(format!("embedded://{}", embedded_path!("clouds.wesl").display()).into())
    }
}

/// Side of the cloud textures, in texels.
const CLOUD_SIDE: u32 = 512;

/// How much each texel of the pattern of clouds is covered, from 0 to 1. The pattern repeats
/// without a seam.
fn cloud_cover() -> Vec<f32> {
    (0..CLOUD_SIDE * CLOUD_SIDE)
        .map(|k| {
            let (i, j) = (k % CLOUD_SIDE, k / CLOUD_SIDE);
            let (mut sum, mut weight) = (0.0, 0.5);
            for octave in 0..5 {
                let period = 4_i64 << octave;
                let scale = period as f64 / f64::from(CLOUD_SIDE);
                sum += weight * noise(f64::from(i) * scale, f64::from(j) * scale, Some(period));
                weight *= 0.5;
            }
            smooth(0.5, 0.72, sum / 0.97)
        })
        .collect()
}

/// Patches of white of every size, that repeat without a seam.
fn cloud_texture(cover: &[f32]) -> Image {
    let texels = cover
        .iter()
        .map(|c| [255, 255, 255, (c * 215.0) as u8])
        .collect();
    mipmapped(CLOUD_SIDE, texels, true)
}

/// The same patches as the light they let through, for the sun to be cut by: only the red
/// channel is read, and as it is, not as a colour.
fn cloud_shade(cover: &[f32]) -> Image {
    let texels = cover
        .iter()
        .map(|c| {
            let light = ((1.0 - SHADE * c) * 255.0) as u8;
            [light, light, light, 255]
        })
        .collect();
    let mut image = mipmapped(CLOUD_SIDE, texels, true);
    image.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    image
}

#[derive(Component)]
struct Clouds;

fn build(
    mut commands: Commands,
    scene: Res<Scene>,
    sun: Single<Entity, With<Sun>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<CloudMaterial>>,
) {
    // The flat worlds are small and keep a clear sky.
    if matches!(*scene, Scene::Flat(_)) {
        return;
    }
    let cover = cloud_cover();
    // The clouds cut the sun: the light is projected along the sun's rays through the same
    // pattern. See `drift`.
    commands.entity(*sun).insert((
        DirectionalLightTexture {
            image: images.add(cloud_shade(&cover)),
            tiled: true,
        },
        Visibility::Visible,
    ));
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
        MeshMaterial3d(materials.add(CloudMaterial {
            base: StandardMaterial {
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                cull_mode: None,
                // The haze would wipe them out: they are far above it.
                fog_enabled: false,
                ..default()
            },
            extension: CloudLight {
                sky: CloudUniform::default(),
                cover: images.add(cloud_texture(&cover)),
            },
        })),
        NotShadowCaster,
        NotShadowReceiver,
    ));
}

/// Lets the clouds drift over the ground and cut the light of the sun, with shadows that fall
/// where the sun's rays put them.
///
/// See [`cloud_light`] for how.
#[allow(clippy::type_complexity)]
fn drift(
    time: Res<TimeOfDay>,
    clock: Res<Time>,
    origin: Res<Origin>,
    mut materials: ResMut<Assets<CloudMaterial>>,
    camera: Single<&Transform, With<Camera3d>>,
    clouds: Single<
        (&mut Transform, &MeshMaterial3d<CloudMaterial>),
        (With<Clouds>, Without<Camera3d>),
    >,
    mut sun: Single<&mut Transform, (With<Sun>, Without<Clouds>, Without<Camera3d>)>,
) {
    let (mut place, material) = clouds.into_inner();
    place.translation = camera.translation.with_y(CLOUDS);
    let eye = Vec2::new(camera.translation.x, camera.translation.z);
    let eye_in_world = DVec2::new(origin.0.x + f64::from(eye.x), origin.0.z + f64::from(eye.y));
    let look = look(time.0);
    let (light, sheet) = cloud_light(look.towards, eye, eye_in_world, clock.elapsed_secs_f64());
    **sun = light;
    if let Some(mut material) = materials.get_mut(&material.0) {
        material.extension.sky = CloudUniform::new(&look, sheet);
    }
}

/// Where to put the sun's light, and how to turn the pattern of the sheet of clouds, for the
/// shadows to lie under the clouds that cast them.
///
/// The sun's light is given the pattern of the clouds as a texture, which Bevy projects along the
/// rays, over a plane across them. A point of the ground is lit through the pattern where the ray
/// through it meets the clouds: that is the shadow of that cloud. The projection takes its axes
/// from the light, which turn with the sun, so the sheet of clouds that is drawn takes the same
/// axes: its pattern is turned to match, as the sun moves from hour to hour.
///
/// Along the rays the plane is the sheet seen from the sun: shorter by the sine of the elevation,
/// which is why the light is scaled by it.
///
/// `eye` is the camera as drawn, `eye_in_world` as it is in the world, and the sheet is centred
/// under the camera. Returns the transform of the light and the one of the sheet's texture.
fn cloud_light(
    towards: Vec3,
    eye: Vec2,
    eye_in_world: DVec2,
    seconds: f64,
) -> (Transform, Affine2) {
    // A lower sun is taken to be at LOW_SUN, by the light and the sheet alike: clamping one of the
    // two only would draw the clouds out into streaks towards the sun.
    let flat = towards.with_y(0.0).normalize_or(Vec3::X);
    let towards = if towards.y < LOW_SUN {
        flat * (1.0 - LOW_SUN * LOW_SUN).sqrt() + Vec3::Y * LOW_SUN
    } else {
        towards
    };
    let rotation = Transform::default().looking_to(-towards, Vec3::Y).rotation;
    // The horizontal parts of the light's right and up: the pattern runs along the first, and
    // along the direction to the sun, shortened, with the second.
    let (right, up) = (rotation * Vec3::X, rotation * Vec3::Y);
    let (ax, ay) = (Vec2::new(right.x, right.z), Vec2::new(up.x, up.z));
    let slope = ay.length();
    let towards_sun = ay.try_normalize().unwrap_or(Vec2::Y);
    let (repeat, sheet) = (CLOUD_REPEAT as f32, CLOUD_SHEET);

    // The pattern drifts: it is tied to a point that does. Of all the points that hold the same
    // pattern, the one nearest the camera is taken, to keep the numbers small.
    let tied_to = DVec2::new(DRIFT * seconds, 0.0) - eye_in_world;
    let (along, to_sun) = (ax.as_dvec2(), towards_sun.as_dvec2());
    let periods = [CLOUD_REPEAT, CLOUD_REPEAT];
    let nearest = |value: f64, period: f64| value - period * (value / period).round();
    let offset = (nearest(tied_to.dot(along), periods[0]) * along
        + nearest(tied_to.dot(to_sun), periods[1]) * to_sun)
        .as_vec2();

    let at = eye + offset;
    let light = Transform {
        translation: Vec3::new(at.x, CLOUDS, at.y),
        rotation,
        scale: Vec3::new(repeat / 2.0, repeat / 2.0 * slope, 1.0),
    };

    // The same projection, for the sheet that is drawn: from a point of the sheet (as the mesh
    // numbers it, in repeats from a corner) to the place in the pattern.
    let shifted = -offset - Vec2::splat(sheet / 2.0);
    let translation = Vec2::new(
        0.5 - shifted.dot(ax) / repeat,
        0.5 + shifted.dot(ay) / (repeat * slope),
    );
    let matrix = Mat2::from_cols(
        Vec2::new(-ax.x, ay.x / slope),
        Vec2::new(-ax.y, ay.y / slope),
    );
    (
        light,
        Affine2::from_mat2_translation(
            matrix,
            Vec2::new(translation.x.rem_euclid(1.0), translation.y.rem_euclid(1.0)),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clouds_are_brighter_in_the_sun_and_warm_when_it_is_low() {
        for hour in [0.0, 6.5, 12.0, 17.5] {
            let (lit, shade) = cloud_colours(&look(hour));
            assert!(lit.luminance() > shade.luminance(), "at {hour} h");
        }
        let (noon, _) = cloud_colours(&look(12.0));
        let (evening, _) = cloud_colours(&look(17.5));
        assert!((noon.red - noon.blue).abs() < 0.05);
        assert!(evening.red > 2.0 * evening.blue);
    }

    #[test]
    fn a_low_sun_does_not_draw_the_clouds_into_streaks() {
        for tenth in 0..240 {
            let hour = tenth as f32 / 10.0;
            let (_, sheet) = cloud_light(look(hour).towards, Vec2::ZERO, DVec2::ZERO, 0.0);
            // The pattern may be turned on the sheet, never stretched or sheared.
            let (x, y) = (sheet.matrix2.x_axis, sheet.matrix2.y_axis);
            assert!(
                (x.length() - 1.0).abs() < 1e-3
                    && (y.length() - 1.0).abs() < 1e-3
                    && x.dot(y).abs() < 1e-3,
                "at {hour} h the sheet is drawn with {x} and {y}"
            );
        }
    }

    /// The offset between two places in a tiled pattern, which is nothing when they are the
    /// same place of it.
    fn apart(a: Vec2, b: Vec2) -> f32 {
        let d = a - b;
        (d - d.round()).abs().max_element()
    }

    #[test]
    fn a_shadow_lies_under_the_cloud_that_casts_it() {
        // A point of the ground is lit through the pattern where the ray from the sun meets the
        // clouds. The sheet that is drawn must show the same place of the pattern there.
        for hour in [7.0, 9.5, 12.0, 15.0, 17.5] {
            let towards = look(hour).towards;
            for (eye, eye_in_world, seconds) in [
                (Vec2::ZERO, DVec2::ZERO, 0.0),
                (
                    Vec2::new(120.0, -80.0),
                    DVec2::new(5_000.0, 31_000.0),
                    1_234.5,
                ),
                (
                    Vec2::new(-3_000.0, 500.0),
                    DVec2::new(-250_000.0, 9_000.0),
                    86_400.0,
                ),
            ] {
                let (light, sheet) = cloud_light(towards, eye, eye_in_world, seconds);
                let to_cookie = Mat4::from_scale_rotation_translation(
                    light.scale,
                    light.rotation,
                    light.translation,
                )
                .inverse();
                for ground in [
                    Vec3::new(eye.x, 0.0, eye.y),
                    Vec3::new(eye.x + 900.0, 40.0, eye.y - 350.0),
                    Vec3::new(eye.x - 2_500.0, 300.0, eye.y + 1_700.0),
                ] {
                    let local = to_cookie.transform_point3(ground);
                    let lit_through = Vec2::new(local.x * -0.5 + 0.5, local.y * 0.5 + 0.5);
                    let cloud = ground + towards * ((CLOUDS - ground.y) / towards.y);
                    let on_the_mesh = (Vec2::new(cloud.x - eye.x, cloud.z - eye.y)
                        + Vec2::splat(CLOUD_SHEET / 2.0))
                        / CLOUD_REPEAT as f32;
                    let drawn = sheet.transform_point2(on_the_mesh);
                    assert!(
                        apart(lit_through, drawn) < 0.01,
                        "hour {hour}, eye {eye}: lit through {lit_through}, drawn {drawn}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_pattern_is_tied_to_the_world_and_drifts() {
        // Moving the camera must not move the clouds: the same place of the pattern stays at the
        // same place of the world, at the speed of the wind.
        let towards = look(11.0).towards;
        let place = |eye: Vec2, eye_in_world: DVec2, seconds: f64, ground: Vec2| {
            let (_, sheet) = cloud_light(towards, eye, eye_in_world, seconds);
            let cloud = Vec3::new(ground.x, 0.0, ground.y) + towards * (CLOUDS / towards.y);
            let mesh = (Vec2::new(cloud.x - eye.x, cloud.z - eye.y)
                + Vec2::splat(CLOUD_SHEET / 2.0))
                / CLOUD_REPEAT as f32;
            sheet.transform_point2(mesh)
        };
        // The camera moves by (700, 300) in the world; its drawn position follows.
        let before = place(
            Vec2::ZERO,
            DVec2::new(1_000.0, 2_000.0),
            10.0,
            Vec2::new(400.0, 100.0),
        );
        let after = place(
            Vec2::new(700.0, 300.0),
            DVec2::new(1_700.0, 2_300.0),
            10.0,
            Vec2::new(400.0, 100.0),
        );
        assert!(apart(before, after) < 0.01, "{before} against {after}");
        // The wind carries the pattern: later, the same ground sees what was upwind of it.
        let (_, early) = cloud_light(towards, Vec2::ZERO, DVec2::ZERO, 0.0);
        let (_, late) = cloud_light(towards, Vec2::ZERO, DVec2::ZERO, 100.0);
        let somewhere = Vec2::splat(CLOUD_SHEET / 2.0 / CLOUD_REPEAT as f32);
        assert!(
            apart(
                early.transform_point2(somewhere),
                late.transform_point2(somewhere)
            ) > 0.01
        );
    }
}
