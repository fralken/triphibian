//! Mist over the wing. When the wing is pulled hard the air over its top is thinned so much that
//! it cools and the moisture in it condenses: a white cloud forms over the wing and is left behind
//! in the air, where it dissolves. It thickens towards the stall.
//!
//! The mist is made of puffs that always face the camera, so that it can be seen from any side,
//! however the wing is banked. One emitter sits over each strip of the wing.

use bevy::prelude::*;
use bevy_hanabi::prelude::*;

use super::particles::{Look, effect, packed, puff_texture};
use crate::physics::Physics;
use crate::scene::{Origin, OriginMoved};
use crate::session::NewVehicle;
use crate::world::sky::{TimeOfDay, daylight};

/// The lift, as a multiple of the weight, at which the mist begins and at which it is thickest.
const FROM: f64 = 1.6;
const TO: f64 = 2.8;
/// Angle of attack, in degrees, at which a strip begins to mist and at which it is thickest.
const ANGLE_FROM: f64 = 10.0;
const ANGLE_TO: f64 = 16.0;
/// Puffs for each metre flown over a strip in the thickest mist: many faint ones make a veil, where a
/// few dense ones are seen one by one.
const DENSEST: f32 = 12.0;
/// Airspeed, in m/s, up to which a puff lives its usual time. Faster, it lives less, or the mist
/// would trail far behind the wing.
const UNHURRIED: f32 = 45.0;
/// Longest frame, in seconds, that is filled with puffs.
const LONGEST: f32 = 0.05;
/// Opacity of the puffs in the thickest mist.
const OPAQUE: f32 = 0.11;

pub struct VapourPlugin;

impl Plugin for VapourPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(NewVehicle, build)
            .add_systems(Update, steer)
            .add_systems(PostUpdate, emit.after(EffectSystems::TickSpawners));
    }
}

/// The emitter over one strip of wing, indexed like the lifting strips.
#[derive(Component)]
struct Mist {
    strip: usize,
    /// Puffs per second asked for.
    rate: f32,
    /// Fraction of a puff not yet emitted.
    owed: f32,
}

fn build(
    mut commands: Commands,
    physics: Res<Physics>,
    mut effects: ResMut<Assets<EffectAsset>>,
    mut images: ResMut<Assets<Image>>,
) {
    if !physics.is_plane() {
        return;
    }
    let texture = images.add(puff_texture());
    let mist = effects.add(effect(&Look {
        name: "wing mist",
        life: [0.25, 0.5],
        size: [0.7, 1.5],
        opacity: 1.0,
        lift: 0.0,
        rise: 0.0,
    }));
    for (index, strip) in physics.strips.iter().enumerate() {
        // The wing only: the strips that face up and are ahead of the tail.
        if strip.normal.y < 0.5 || strip.position.z > 1.0 {
            continue;
        }
        commands.spawn((
            Mist {
                strip: index,
                rate: 0.0,
                owed: 0.0,
            },
            ParticleEffect::new(mist.clone()),
            EffectMaterial {
                images: vec![texture.clone()],
            },
            EffectProperties::default(),
            Transform::default(),
        ));
    }
}

/// Puts each emitter over its strip and decides how thick the mist is there.
fn steer(
    physics: Res<Physics>,
    origin: Res<Origin>,
    time: Res<Time<Virtual>>,
    hour: Res<TimeOfDay>,
    mut moved: MessageReader<OriginMoved>,
    mut mists: Query<(&mut Mist, &mut Transform, &mut EffectProperties)>,
    mut shifting: Local<bool>,
) {
    let flight = physics.flight();
    let state = physics.state();
    let pull = ((flight.load_factor.abs() - FROM) / (TO - FROM)).clamp(0.0, 1.0);
    let fast = ((flight.airspeed - 20.0) / 15.0).clamp(0.0, 1.0);
    let foils = &physics.telemetry().foils;
    let shift: Vec3 = moved.read().map(|m| m.0).sum();
    let shifted = shift != Vec3::ZERO;
    for (mut mist, mut transform, mut properties) in &mut mists {
        mist.rate = 0.0;
        // Puffs already in the air move with the origin of the drawing: set in the frame it
        // moves, and back to zero in the next.
        if shifted || *shifting {
            properties.set("shift", shift.into());
        }
        if shifted {
            continue;
        }
        let Some(foil) = foils.get(mist.strip) else {
            continue;
        };
        let angle = foil.angle_of_attack.to_degrees();
        let high = ((angle - ANGLE_FROM) / (ANGLE_TO - ANGLE_FROM)).clamp(0.0, 1.0);
        let amount = (pull.max(high) * fast * f64::from(u8::from(flight.airborne))) as f32;
        if amount < 0.02 {
            continue;
        }
        let speed = flight.airspeed as f32;
        mist.rate = amount * DENSEST * speed;
        // Over the middle of the chord, a little above the wing.
        let strip = &physics.strips[mist.strip];
        let over =
            strip.position + triphibian_sim::DVec3::Z * (strip.chord / 4.0) + strip.normal * 0.3;
        let over = physics.on_strip(mist.strip, over);
        transform.translation = origin.drawn(state.position + state.rotation * over);
        let white = Color::srgb_u8(250, 252, 255).with_alpha(amount * OPAQUE);
        properties.set("colour", packed(white, daylight(hour.0)).into());
        properties.set("drift", Vec3::ZERO.into());
        let way = state.velocity.as_vec3() * time.delta_secs().min(LONGEST);
        properties.set("way", way.into());
        let wide = foil.tips[1] - foil.tips[0];
        properties.set("wide", wide.as_vec3().into());
        properties.set("share", (UNHURRIED / speed).min(1.0).sqrt().into());
    }
    *shifting = shifted;
}

/// Runs after the spawners have been ticked, and replaces their count with ours.
fn emit(time: Res<Time<Virtual>>, mut mists: Query<(&mut Mist, &mut EffectSpawner)>) {
    for (mut mist, mut spawner) in &mut mists {
        let due = mist.owed + mist.rate * time.delta_secs().min(LONGEST);
        let now = due.floor();
        mist.owed = due - now;
        spawner.spawn_count = now as u32;
    }
}
