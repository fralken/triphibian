//! Tyre smoke on hard ground and dust on loose ground, one emitter of each per wheel.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use bevy_hanabi::prelude::*;
use triphibian_sim::SurfaceKind;

use super::is_loose;
use crate::files::world_look::WorldLook;
use crate::physics::Physics;
use crate::scene::{Origin, OriginMoved};
use crate::session::NewSession;
use crate::world::sky::{TimeOfDay, daylight};

const WHEELS: usize = 4;
/// The [`Look::rise`] of what is born on the ground.
pub(super) const GROUNDED: f32 = 0.4;

pub struct ParticlesPlugin;

impl Plugin for ParticlesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(HanabiPlugin)
            .add_systems(NewSession, build)
            .add_systems(Update, steer_emitters)
            .add_systems(PostUpdate, emit.after(EffectSystems::TickSpawners));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Puff {
    Smoke,
    Dust,
}

#[derive(Component)]
struct Emitter {
    wheel: usize,
    puff: Puff,
    /// Particles per second asked for.
    rate: f32,
    /// Fraction of a particle not yet emitted.
    owed: f32,
}

pub(super) struct Look {
    pub name: &'static str,
    /// Shortest and longest life, in seconds.
    pub life: [f32; 2],
    /// Size at birth and at death, in metres.
    pub size: [f32; 2],
    /// Opacity at birth.
    pub opacity: f32,
    /// Upward acceleration, in m/s².
    pub lift: f32,
    /// How far a puff rises while it swells, as a share of the growth of its radius. A puff is a flat
    /// patch that faces the camera: born on the ground and growing where it is, it goes into the
    /// ground, which cuts it along a hard line that jumps about from frame to frame.
    pub rise: f32,
}

pub(super) fn effect(look: &Look) -> EffectAsset {
    let writer = ExprWriter::new();
    let colour = writer.add_property("colour", 0xFFFF_FFFF_u32.into());
    let drift = writer.add_property("drift", Vec3::ZERO.into());
    // Non-zero only in the frame the drawing origin moves: particles in the air move with it.
    let shift = writer.add_property("shift", Vec3::ZERO.into());

    // How far the emitter came since the last frame: particles are born all along that way, or a
    // fast one would leave them in clumps.
    let way = writer.add_property("way", Vec3::ZERO.into());
    // The length on which particles are born, centred on the emitter.
    let wide = writer.add_property("wide", Vec3::ZERO.into());
    // Share of the usual life.
    let share = writer.add_property("share", 1.0.into());

    let place = SetPositionSphereModifier {
        center: writer.lit(Vec3::ZERO).expr(),
        radius: writer.lit(0.15).expr(),
        dimension: ShapeDimension::Volume,
    };
    let scatter = (writer.rand(VectorType::VEC3F) - writer.lit(Vec3::splat(0.5)))
        * writer.lit(Vec3::new(1.6, 0.8, 1.6));
    let velocity = writer.prop(drift) + scatter + writer.lit(Vec3::Y * 0.5);
    let velocity = SetAttributeModifier::new(Attribute::VELOCITY, velocity.expr());
    let along = writer.attr(Attribute::POSITION)
        - writer.prop(way) * writer.rand(ScalarType::Float)
        + writer.prop(wide) * (writer.rand(ScalarType::Float) - writer.lit(0.5));
    let along = SetAttributeModifier::new(Attribute::POSITION, along.expr());
    let age = SetAttributeModifier::new(Attribute::AGE, writer.lit(0.0).expr());
    let life = writer.lit(look.life[0]).uniform(writer.lit(look.life[1]));
    let life = SetAttributeModifier::new(Attribute::LIFETIME, (life * writer.prop(share)).expr());
    let tint = SetAttributeModifier::new(Attribute::COLOR, writer.prop(colour).expr());
    let drag = LinearDragModifier::new(writer.lit(1.5).expr());
    let lift = AccelModifier::new(writer.lit(Vec3::Y * look.lift).expr());
    let growth = (look.size[1] - look.size[0]) / 2.0;
    let rise = writer.lit(Vec3::Y * look.rise * growth) * writer.delta_time()
        / writer.attr(Attribute::LIFETIME);
    let shifted = writer.attr(Attribute::POSITION) + writer.prop(shift) + rise;
    let shifted = SetAttributeModifier::new(Attribute::POSITION, shifted.expr());

    let mut module = writer.finish();
    module.add_texture_slot("puff", SlotDimension::D2);

    let fade = bevy_hanabi::Gradient::linear(
        Vec4::new(1.0, 1.0, 1.0, look.opacity),
        Vec4::new(1.0, 1.0, 1.0, 0.0),
    );
    // Spawns only what `emit` asks for.
    let spawner = SpawnerSettings::once(1.0.into()).with_emit_on_start(false);
    EffectAsset::new(1024, spawner, module)
        .with_name(look.name)
        .with_simulation_condition(SimulationCondition::Always)
        .init(place)
        .init(along)
        .init(velocity)
        .init(age)
        .init(life)
        .init(tint)
        .update(shifted)
        .update(drag)
        .update(lift)
        .render(ParticleTextureModifier {
            texture_slot: 0,
            sample_mapping: ImageSampleMapping::Modulate,
        })
        .render(ColorOverLifetimeModifier {
            gradient: fade,
            blend: ColorBlendMode::Modulate,
            mask: ColorBlendMask::RGBA,
        })
        .render(SizeOverLifetimeModifier {
            gradient: bevy_hanabi::Gradient::linear(
                Vec3::splat(look.size[0]),
                Vec3::splat(look.size[1]),
            ),
            screen_space_size: false,
        })
        .render(OrientModifier::new(OrientMode::FaceCameraPosition))
}

/// A round white patch that fades towards its edge, a little ragged.
pub(super) fn puff_texture() -> Image {
    const SIDE: u32 = 64;
    let data = (0..SIDE * SIDE)
        .flat_map(|k| {
            let place = |i: u32| (i as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
            let (x, y) = (place(k % SIDE), place(k / SIDE));
            let ragged = 0.12 * ((x * 9.0).sin() * (y * 7.0).cos());
            let inside = (1.0 - x.hypot(y) - ragged).clamp(0.0, 1.0);
            let alpha = inside * inside * (3.0 - 2.0 * inside);
            [255, 255, 255, (alpha * 255.0) as u8]
        })
        .collect();
    Image::new(
        Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn build(
    mut commands: Commands,
    mut effects: ResMut<Assets<EffectAsset>>,
    mut images: ResMut<Assets<Image>>,
) {
    let texture = images.add(puff_texture());
    let smoke = effects.add(effect(&Look {
        name: "tyre smoke",
        life: [1.0, 1.8],
        size: [0.35, 1.8],
        opacity: 0.45,
        lift: 0.8,
        rise: GROUNDED,
    }));
    let dust = effects.add(effect(&Look {
        name: "dust",
        life: [1.0, 2.0],
        size: [0.45, 2.4],
        opacity: 0.55,
        lift: 0.15,
        rise: GROUNDED,
    }));
    for wheel in 0..WHEELS {
        for (puff, effect) in [(Puff::Smoke, &smoke), (Puff::Dust, &dust)] {
            commands.spawn((
                Emitter {
                    wheel,
                    puff,
                    rate: 0.0,
                    owed: 0.0,
                },
                ParticleEffect::new(effect.clone()),
                EffectMaterial {
                    images: vec![texture.clone()],
                },
                EffectProperties::default(),
                Transform::default(),
            ));
        }
    }
}

/// The colour of the dust of a surface.
pub(super) fn dust_colour(look: &WorldLook, kind: SurfaceKind) -> Color {
    let usual: [u8; 3] = match kind {
        SurfaceKind::Grass => [146, 126, 86],
        SurfaceKind::Sand => [236, 214, 164],
        SurfaceKind::Snow | SurfaceKind::Ice => [245, 247, 252],
        _ => [212, 198, 174],
    };
    let [red, green, blue] = look.tinted(kind, usual.map(|v| f32::from(v) / 255.0));
    Color::srgb(red, green, blue)
}

/// Packs a colour as the shader reads it: linear, red in the lowest byte. Particles are not lit, so
/// `shade` says how much light there is (see `daylight`). They keep the opacity of the colour
/// through their life.
pub(super) fn packed(colour: Color, shade: f32) -> u32 {
    let linear = colour.to_linear();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    byte(linear.alpha) << 24
        | byte(linear.blue * shade) << 16
        | byte(linear.green * shade) << 8
        | byte(linear.red * shade)
}

fn steer_emitters(
    physics: Res<Physics>,
    look: Res<WorldLook>,
    hour: Res<TimeOfDay>,
    origin: Res<Origin>,
    mut moved: MessageReader<OriginMoved>,
    mut emitters: Query<(&mut Emitter, &mut Transform, &mut EffectProperties)>,
    mut shifting: Local<bool>,
) {
    let state = physics.state();
    let speed = state.velocity.length() as f32;
    let wheels = &physics.telemetry().wheels;
    let shift: Vec3 = moved.read().map(|m| m.0).sum();
    let shifted = shift != Vec3::ZERO;
    for (mut emitter, mut transform, mut properties) in &mut emitters {
        emitter.rate = 0.0;
        // Set when the origin moves, and back to zero in the next frame.
        if shifted || *shifting {
            properties.set("shift", shift.into());
        }
        // Nothing is born while the others are moved, or it would be moved too.
        if shifted {
            continue;
        }
        let Some((wheel, contact)) = wheels
            .get(emitter.wheel)
            .and_then(|wheel| Some((wheel, wheel.contact?)))
            .filter(|(_, contact)| !physics.under_water(contact.point))
        else {
            continue;
        };
        let skid = wheel.skid_intensity() as f32;
        let kind = contact.surface.kind;
        emitter.rate = match emitter.puff {
            Puff::Smoke if !is_loose(kind) => skid * 70.0,
            // Loose ground is thrown up by speed alone, and more by sliding.
            Puff::Dust if is_loose(kind) && speed > 2.0 => {
                (speed / 15.0).min(1.0) * 45.0 + skid * 60.0
            }
            _ => 0.0,
        };
        if emitter.rate == 0.0 {
            continue;
        }
        transform.translation = origin.drawn(contact.point + contact.normal * 0.2);
        let colour = match emitter.puff {
            // Smoke comes from paved ground, which gives it no colour.
            Puff::Smoke => Color::srgb_u8(215, 215, 220),
            Puff::Dust => dust_colour(&look, kind),
        };
        properties.set("colour", packed(colour, daylight(hour.0)).into());
        // Some of the motion of the car is left in the air behind it.
        properties.set("drift", (state.velocity.as_vec3() * 0.12).into());
    }
    *shifting = shifted;
}

/// Runs after the spawners have been ticked, and replaces their count with ours.
fn emit(time: Res<Time<Virtual>>, mut emitters: Query<(&mut Emitter, &mut EffectSpawner)>) {
    for (mut emitter, mut spawner) in &mut emitters {
        let due = emitter.owed + emitter.rate * time.delta_secs().min(0.05);
        let now = due.floor();
        emitter.owed = due - now;
        spawner.spawn_count = now as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_packed_with_red_lowest_and_dimmed_without_its_opacity() {
        assert_eq!(
            packed(Color::linear_rgba(1.0, 0.4, 0.2, 0.6), 1.0),
            0x9933_66FF
        );
        assert_eq!(
            packed(Color::linear_rgba(1.0, 0.4, 0.2, 0.6), 0.5),
            0x991A_3380
        );
    }
}
