//! Sparks where metal scrapes on something hard, and dust where a hull ploughs through the rest.
//!
//! Both come from the impacts the simulation gathers, and grow with how hard the hull is pressed
//! and how fast it slides: a car standing on its roof throws nothing.

use bevy::prelude::*;
use bevy_hanabi::prelude::*;
use triphibian_sim::{GRAVITY, Impact, SurfaceKind, VehicleConfig};

use super::particles::{self, GROUNDED, dust_colour, packed, puff_texture};
use crate::files::world_look::WorldLook;
use crate::physics::{self, Physics};
use crate::scene::{Origin, OriginMoved};
use crate::session::{Kept, NewSession};
use crate::world::sky::{TimeOfDay, daylight};

/// Places sparks, or dust, can start from in one frame.
const EMITTERS: usize = 4;
/// Speed in m/s below which nothing is thrown.
const SLOW: f64 = 3.0;
/// Particles per second for a hull pressed by its own weight, for every m/s above `SLOW`.
const SPARKS: f64 = 80.0;
const DUST: f64 = 6.0;
/// Particles born per second at most, all places together, and how many may be saved up for a blow.
/// With a life of at most `LIFE` seconds no more than 1000 sparks are ever alive.
const PER_SECOND: f64 = 900.0;
const SAVED: f64 = 250.0;
const LIFE: f32 = 0.8;

pub struct SparksPlugin;

impl Plugin for SparksPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(NewSession, build)
            .add_systems(Update, steer.after(physics::gather_events))
            .add_systems(PostUpdate, emit.after(EffectSystems::TickSpawners));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Thrown {
    Sparks,
    Dust,
}

#[derive(Component)]
struct Emitter {
    thrown: Thrown,
    index: usize,
    /// Fraction of a particle not yet thrown.
    owed: f64,
    /// Particles to be born in this frame.
    count: u32,
}

/// What is left to throw.
struct Store {
    sparks: f64,
    dust: f64,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            sparks: SAVED,
            dust: SAVED,
        }
    }
}

/// What comes off a hull, of metal or not, that scrapes on a surface, if anything does.
fn thrown(metal: bool, surface: SurfaceKind) -> Option<Thrown> {
    match surface {
        SurfaceKind::Wood | SurfaceKind::Rubber => None,
        SurfaceKind::Asphalt | SurfaceKind::Rock | SurfaceKind::Metal if metal => {
            Some(Thrown::Sparks)
        }
        _ => Some(Thrown::Dust),
    }
}

/// How much of it, for a hull pressed with `load` times its weight that slides at `slip` m/s for a
/// time `dt`.
fn amount(thrown: Thrown, load: f64, slip: f64, dt: f64) -> f64 {
    let each = match thrown {
        Thrown::Sparks => SPARKS,
        Thrown::Dust => DUST,
    };
    each * load * (slip - SLOW).max(0.0) * dt
}

/// Thin bright streaks, stretched the way they fly, that fall and burn out.
fn effect() -> EffectAsset {
    let writer = ExprWriter::new();
    let drift = writer.add_property("drift", Vec3::ZERO.into());
    // How far the sparks fly apart, in m/s.
    let scatter = writer.add_property("scatter", 0.0_f32.into());
    // Non-zero only in the frame the drawing origin moves: particles in the air move with it.
    let shift = writer.add_property("shift", Vec3::ZERO.into());

    let place = SetPositionSphereModifier {
        center: writer.lit(Vec3::ZERO).expr(),
        radius: writer.lit(0.12).expr(),
        dimension: ShapeDimension::Volume,
    };
    let apart = (writer.rand(VectorType::VEC3F) - writer.lit(Vec3::splat(0.5)))
        * writer.prop(scatter)
        + writer.prop(drift) * writer.lit(0.6).uniform(writer.lit(1.2));
    let velocity = SetAttributeModifier::new(Attribute::VELOCITY, apart.expr());
    let age = SetAttributeModifier::new(Attribute::AGE, writer.lit(0.0).expr());
    let life = writer.lit(0.2).uniform(writer.lit(LIFE));
    let life = SetAttributeModifier::new(Attribute::LIFETIME, life.expr());
    let drag = LinearDragModifier::new(writer.lit(0.6).expr());
    let fall = AccelModifier::new(writer.lit(Vec3::Y * -(GRAVITY as f32)).expr());
    let shifted = writer.attr(Attribute::POSITION) + writer.prop(shift);
    let shifted = SetAttributeModifier::new(Attribute::POSITION, shifted.expr());

    // Nearly white when they are born, then orange, then red. Anything above 1 would be cut off,
    // which turns orange into yellow.
    let mut colour = bevy_hanabi::Gradient::new();
    colour.add_key(0.0, Vec4::new(1.0, 0.8, 0.42, 1.0));
    colour.add_key(0.4, Vec4::new(1.0, 0.36, 0.04, 1.0));
    colour.add_key(1.0, Vec4::new(0.7, 0.06, 0.0, 0.0));
    // Spawns only what `emit` asks for.
    let spawner = SpawnerSettings::once(1.0.into()).with_emit_on_start(false);
    EffectAsset::new(1024, spawner, writer.finish())
        .with_name("sparks")
        .with_simulation_condition(SimulationCondition::Always)
        .init(place)
        .init(velocity)
        .init(age)
        .init(life)
        .update(shifted)
        .update(drag)
        .update(fall)
        .render(ColorOverLifetimeModifier {
            gradient: colour,
            blend: ColorBlendMode::Overwrite,
            mask: ColorBlendMask::RGBA,
        })
        // Long the way they fly, thin across.
        .render(SizeOverLifetimeModifier {
            gradient: bevy_hanabi::Gradient::linear(
                Vec3::new(0.24, 0.022, 1.0),
                Vec3::new(0.08, 0.012, 1.0),
            ),
            screen_space_size: false,
        })
        .render(OrientModifier::new(OrientMode::AlongVelocity))
}

fn build(
    mut commands: Commands,
    mut effects: ResMut<Assets<EffectAsset>>,
    mut images: ResMut<Assets<Image>>,
) {
    let sparks = effects.add(effect());
    let dust = effects.add(particles::effect(&particles::Look {
        name: "scraped dust",
        life: [0.8, 1.8],
        size: [0.5, 2.6],
        opacity: 0.7,
        lift: 0.1,
        rise: GROUNDED,
    }));
    let texture = images.add(puff_texture());
    for index in 0..EMITTERS {
        for (thrown, effect, images) in [
            (Thrown::Sparks, &sparks, vec![]),
            (Thrown::Dust, &dust, vec![texture.clone()]),
        ] {
            commands.spawn((
                Emitter {
                    thrown,
                    index,
                    owed: 0.0,
                    count: 0,
                },
                ParticleEffect::new(effect.clone()),
                EffectMaterial { images },
                EffectProperties::default(),
                Transform::default(),
            ));
        }
    }
}

fn steer(
    physics: Res<Physics>,
    (look, hour): (Res<WorldLook>, Res<TimeOfDay>),
    origin: Res<Origin>,
    mut moved: MessageReader<OriginMoved>,
    mut emitters: Query<(&mut Emitter, &mut Transform, &mut EffectProperties)>,
    mut store: Kept<Store>,
    mut shifting: Local<bool>,
) {
    let shift: Vec3 = moved.read().map(|m| m.0).sum();
    let shifted = shift != Vec3::ZERO;
    let dt = physics.gathered_for;
    let store = store.get();
    store.sparks = (store.sparks + PER_SECOND * dt).min(SAVED);
    store.dust = (store.dust + PER_SECOND * dt).min(SAVED);

    // The hull of a boat is not of metal.
    let metal = !matches!(physics.config, VehicleConfig::Boat(_));
    let weight = physics.config.mass() * GRAVITY;
    let (mut sparks, mut dust): (Vec<(f64, &Impact)>, Vec<_>) = (Vec::new(), Vec::new());
    // Nothing is born while the others are moved, or it would be moved too.
    if !shifted && dt > 0.0 {
        for impact in &physics.impacts {
            if physics.under_water(impact.point) {
                continue;
            }
            let Some(thrown) = thrown(metal, impact.surface.kind) else {
                continue;
            };
            let load = impact.impulse / (weight * dt);
            let many = amount(thrown, load, impact.slip.length(), dt);
            match thrown {
                Thrown::Sparks => sparks.push((many, impact)),
                Thrown::Dust => dust.push((many, impact)),
            }
        }
    }
    // The most first.
    sparks.sort_by(|a, b| b.0.total_cmp(&a.0));
    dust.sort_by(|a, b| b.0.total_cmp(&a.0));

    for (mut emitter, mut transform, mut properties) in &mut emitters {
        emitter.count = 0;
        // Set when the origin moves, and back to zero in the next frame.
        if shifted || *shifting {
            properties.set("shift", shift.into());
        }
        let (due, left) = match emitter.thrown {
            Thrown::Sparks => (&sparks, &mut store.sparks),
            Thrown::Dust => (&dust, &mut store.dust),
        };
        let Some(&(many, impact)) = due.get(emitter.index) else {
            emitter.owed = 0.0;
            continue;
        };
        emitter.owed += many;
        let now = emitter.owed.min(*left).floor();
        // What the store cannot give is not thrown later.
        emitter.owed = emitter.owed.fract();
        if now < 1.0 {
            continue;
        }
        *left -= now;
        emitter.count = now as u32;
        transform.translation = origin.drawn(impact.point + impact.normal * 0.12);
        let slip = impact.slip.length();
        match emitter.thrown {
            // Carried along by the hull, more slowly than it goes, and off the surface.
            Thrown::Sparks => {
                let velocity = impact.slip * 0.6 + impact.normal * (1.0 + 0.08 * slip);
                properties.set("drift", velocity.as_vec3().into());
                properties.set("scatter", ((1.5 + 0.3 * slip) as f32).into());
            }
            Thrown::Dust => {
                properties.set("drift", (impact.slip * 0.2).as_vec3().into());
                let colour = dust_colour(&look, impact.surface.kind);
                properties.set("colour", packed(colour, daylight(hour.0)).into());
            }
        }
    }
    *shifting = shifted;
}

/// Runs after the spawners have been ticked, and replaces their count with ours.
fn emit(mut emitters: Query<(&Emitter, &mut EffectSpawner)>) {
    for (emitter, mut spawner) in &mut emitters {
        spawner.spawn_count = emitter.count;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1.0 / 60.0;

    #[test]
    fn metal_sparks_on_hard_surfaces_and_raises_dust_on_the_others() {
        use SurfaceKind::{Asphalt, Grass, Gravel, Ice, Metal, Rock, Sand, Snow};
        for hard in [Asphalt, Rock, Metal] {
            assert_eq!(thrown(true, hard), Some(Thrown::Sparks));
            assert_eq!(thrown(false, hard), Some(Thrown::Dust));
        }
        for soft in [Grass, Gravel, Sand, Snow, Ice] {
            assert_eq!(thrown(true, soft), Some(Thrown::Dust));
        }
        for clean in [SurfaceKind::Wood, SurfaceKind::Rubber] {
            assert_eq!(thrown(true, clean), None);
        }
    }

    #[test]
    fn nothing_is_thrown_at_rest_and_more_the_harder_and_faster_the_hull_scrapes() {
        let sparks = |load, slip| amount(Thrown::Sparks, load, slip, FRAME);
        // On its roof, standing and creeping, and pressed against a wall without sliding.
        assert_eq!(sparks(1.0, 0.0), 0.0);
        assert_eq!(sparks(1.0, SLOW), 0.0);
        assert_eq!(sparks(30.0, 1.0), 0.0);
        // Sliding on its roof at 18 m/s, at 9 m/s, and brushing a wall at 20 m/s.
        let (fast, slower, brush) = (sparks(1.0, 18.0), sparks(1.0, 9.0), sparks(10.0, 20.0));
        assert!(fast > 10.0 && fast < 30.0, "{fast}");
        assert!(slower < 0.5 * fast && slower > 4.0, "{slower}");
        assert!(brush > 10.0 * fast, "{brush}");
    }

    #[test]
    fn the_amount_does_not_depend_on_the_frame_rate() {
        // The load is a mean over the frame, so it is the same in half the time.
        let one = amount(Thrown::Sparks, 1.0, 18.0, FRAME);
        let two = amount(Thrown::Sparks, 1.0, 18.0, FRAME / 2.0);
        assert!((one - 2.0 * two).abs() < 1e-9, "{one} {two}");
    }

    #[test]
    fn no_more_than_a_thousand_sparks_are_ever_alive() {
        assert!(PER_SECOND * f64::from(LIFE) + SAVED <= 1000.0);
    }
}
