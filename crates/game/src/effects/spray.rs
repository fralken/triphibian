//! Spray: sheets of water thrown up and outwards where the water pushes hard on a hull, from the
//! bow when it is under way.
//!
//! The pushes come from the splashes the simulation gathers. A hull at rest throws nothing, one
//! planing throws a little at its sides, and a slam throws a burst.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use bevy_hanabi::prelude::*;
use triphibian_sim::{BowConfig, DVec3, GRAVITY, Splash, VehicleConfig, VehicleState};

use super::particles::packed;
use crate::physics::{self, Physics};
use crate::scene::{Origin, OriginMoved};
use crate::sky::{TimeOfDay, sky_colours};

/// Emitters, and so the places drops can start from in one frame.
const EMITTERS: usize = 8;
/// Drops per second a planing hull throws, all its cells together.
const RUN: f64 = 900.0;
/// Drops per second for every unit of a cell's load above `HARD`.
const SLAM: f64 = 6000.0;
/// The load of a cell, as a share of the weight of the vehicle, beyond which the water slams it.
/// A planing boat stays below it, a wave or an entry at speed goes well above.
const HARD: f64 = 0.12;
/// Speeds in m/s between which the drops of a hull under way come in.
const SLOW: f64 = 3.0;
const FAST: f64 = 13.0;
/// Drops born per second at most, and how many may be saved up for a slam. With a life of at most
/// `LIFE` seconds no more than 2000 are ever alive.
const PER_SECOND: f64 = 2000.0;
const SAVED: f64 = 250.0;
const LIFE: f32 = 0.85;

pub struct SprayPlugin;

impl Plugin for SprayPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, build)
            .add_systems(Update, steer.after(physics::gather_splashes))
            .add_systems(PostUpdate, emit.after(EffectSystems::TickSpawners));
    }
}

#[derive(Component)]
struct Emitter {
    index: usize,
    /// Drops to be born in this frame.
    count: u32,
}

/// What is left to throw.
#[derive(Default)]
struct Store {
    /// Fractions of drops owed by each cell of the hull.
    owed: Vec<f64>,
    saved: f64,
}

/// Drops thrown by one cell over a time `dt`, in which the water gave it `impulse` newton seconds,
/// for a vehicle of `weight` newtons going at `speed` over the water.
fn drops(impulse: f64, weight: f64, speed: f64, dt: f64) -> f64 {
    let load = impulse / (weight * dt);
    (RUN * load * under_way(speed) + SLAM * (load - HARD).max(0.0)) * dt
}

/// The part of a hull that spray comes from.
#[derive(Clone, Copy)]
struct Hull {
    weight: f64,
    half_width: f64,
    half_length: f64,
    bow: Option<BowConfig>,
}

impl Hull {
    fn of(config: &VehicleConfig) -> Self {
        let (mass, half, bow) = match config {
            VehicleConfig::Car(car) => (car.body.mass, car.body.half_extents, None),
            VehicleConfig::Plane(plane) => (plane.body.mass, plane.body.half_extents, None),
            VehicleConfig::Boat(boat) => {
                (boat.body.mass, boat.body.half_extents, boat.buoyancy.bow)
            }
        };
        Self {
            weight: mass * GRAVITY,
            half_width: half[0],
            half_length: half[2],
            bow,
        }
    }

    /// Where along the hull, forward being negative, the sheet of a hull under way leaves it.
    fn shoulder(&self) -> f64 {
        let back = self
            .bow
            .map_or(0.5 * self.half_length, |bow| 0.6 * bow.length);
        back - self.half_length
    }
}

/// Where the drops of a splash start and how they fly: from the side of the hull, outwards, up,
/// and carried along. At rest they start beside the cell that was hit, under way at the bow.
fn throw(splash: &Splash, state: &VehicleState, hull: &Hull, load: f64) -> (DVec3, DVec3) {
    let in_hull = state.rotation.inverse() * (splash.point - state.position);
    let side = if in_hull.x < 0.0 { -1.0 } else { 1.0 };
    let along = state.velocity.with_y(0.0);
    let speed = along.length();
    let z = in_hull.z + (hull.shoulder() - in_hull.z) * under_way(speed);
    let breadth = hull.bow.map_or(1.0, |bow| bow.breadth(hull.half_length, z));
    let beside = DVec3::new(side * hull.half_width * breadth, 0.0, z);
    let mut at = state.position + state.rotation * beside;
    at.y = splash.point.y + 0.1;
    let outwards = (state.rotation * DVec3::X * side)
        .with_y(0.0)
        .normalize_or_zero();
    let velocity = along * 0.55
        + outwards * (1.0 + 0.12 * speed)
        + DVec3::Y * (1.2 + 2.5 * load.min(1.0) + 0.08 * speed);
    (at, velocity)
}

/// From 0 for a hull that hardly moves to 1 for one at speed.
fn under_way(speed: f64) -> f64 {
    let t = ((speed - SLOW) / (FAST - SLOW)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Streaks of water: born along a short stretch of the hull, stretched the way they fly, and gone
/// where they fall back into the sea. The sea writes no depth, so a drop under it would be drawn on
/// top of it.
fn effect() -> EffectAsset {
    let writer = ExprWriter::new();
    let colour = writer.add_property("colour", 0xFFFF_FFFF_u32.into());
    let drift = writer.add_property("drift", Vec3::ZERO.into());
    // The stretch of hull the drops of this frame start along.
    let stretch = writer.add_property("stretch", Vec3::ZERO.into());
    // The height of the water the drops fall back into.
    let floor = writer.add_property("floor", 0.0_f32.into());
    // Non-zero only in the frame the drawing origin moves: particles in the air move with it.
    let shift = writer.add_property("shift", Vec3::ZERO.into());

    let place = SetPositionSphereModifier {
        center: writer.lit(Vec3::ZERO).expr(),
        radius: writer.lit(0.18).expr(),
        dimension: ShapeDimension::Volume,
    };
    let spread = writer.attr(Attribute::POSITION)
        + writer.prop(stretch) * (writer.rand(ScalarType::Float) - writer.lit(0.5));
    let spread = SetAttributeModifier::new(Attribute::POSITION, spread.expr());
    let scatter = (writer.rand(VectorType::VEC3F) - writer.lit(Vec3::splat(0.5)))
        * writer.lit(Vec3::new(1.2, 1.4, 1.2));
    let velocity = writer.prop(drift) + scatter;
    let velocity = SetAttributeModifier::new(Attribute::VELOCITY, velocity.expr());
    let age = SetAttributeModifier::new(Attribute::AGE, writer.lit(0.0).expr());
    let life = writer.lit(0.5).uniform(writer.lit(LIFE));
    let life = SetAttributeModifier::new(Attribute::LIFETIME, life.expr());
    let tint = SetAttributeModifier::new(Attribute::COLOR, writer.prop(colour).expr());
    let own_floor = SetAttributeModifier::new(Attribute::F32_0, writer.prop(floor).expr());
    let drag = LinearDragModifier::new(writer.lit(0.8).expr());
    let fall = AccelModifier::new(writer.lit(Vec3::Y * -(GRAVITY as f32)).expr());
    let shifted = writer.attr(Attribute::POSITION) + writer.prop(shift);
    let shifted = SetAttributeModifier::new(Attribute::POSITION, shifted.expr());
    // A box that reaches up from the floor of the particle and follows it across: what leaves it
    // has fallen into the water.
    let middle = writer.attr(Attribute::POSITION) * writer.lit(Vec3::new(1.0, 0.0, 1.0))
        + writer.lit(Vec3::Y) * (writer.attr(Attribute::F32_0) + writer.lit(1000.0));
    let sunk = KillAabbModifier::new(
        middle.expr(),
        writer.lit(Vec3::new(1.0, 1000.0, 1.0)).expr(),
    );

    let mut module = writer.finish();
    module.add_texture_slot("drop", SlotDimension::D2);

    let fade = bevy_hanabi::Gradient::linear(
        Vec4::new(1.0, 1.0, 1.0, 0.55),
        Vec4::new(1.0, 1.0, 1.0, 0.0),
    );
    // Spawns only what `emit` asks for.
    let spawner = SpawnerSettings::once(1.0.into()).with_emit_on_start(false);
    EffectAsset::new(1024, spawner, module)
        .with_name("spray")
        .with_simulation_condition(SimulationCondition::Always)
        .init(place)
        .init(spread)
        .init(velocity)
        .init(age)
        .init(life)
        .init(tint)
        .init(own_floor)
        .update(shifted)
        .update(drag)
        .update(fall)
        .update(sunk)
        .render(ParticleTextureModifier {
            texture_slot: 0,
            sample_mapping: ImageSampleMapping::Modulate,
        })
        .render(ColorOverLifetimeModifier {
            gradient: fade,
            blend: ColorBlendMode::Modulate,
            mask: ColorBlendMask::RGBA,
        })
        // Long the way it flies, thin across.
        .render(SizeOverLifetimeModifier {
            gradient: bevy_hanabi::Gradient::linear(
                Vec3::new(0.28, 0.07, 1.0),
                Vec3::new(0.6, 0.22, 1.0),
            ),
            screen_space_size: false,
        })
        .render(OrientModifier::new(OrientMode::AlongVelocity))
}

/// A soft round patch: stretched by the particle it makes a streak with no edge.
fn drop_texture() -> Image {
    const SIDE: u32 = 32;
    let data = (0..SIDE * SIDE)
        .flat_map(|k| {
            let place = |i: u32| (i as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
            let away = place(k % SIDE).hypot(place(k / SIDE));
            let inside = (1.0 - away).clamp(0.0, 1.0);
            [
                255,
                255,
                255,
                (inside * inside * (3.0 - 2.0 * inside) * 255.0) as u8,
            ]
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
    let texture = images.add(drop_texture());
    let spray = effects.add(effect());
    for index in 0..EMITTERS {
        commands.spawn((
            Emitter { index, count: 0 },
            ParticleEffect::new(spray.clone()),
            EffectMaterial {
                images: vec![texture.clone()],
            },
            EffectProperties::default(),
            Transform::default(),
        ));
    }
}

fn steer(
    physics: Res<Physics>,
    origin: Res<Origin>,
    hour: Res<TimeOfDay>,
    mut moved: MessageReader<OriginMoved>,
    mut emitters: Query<(&mut Emitter, &mut Transform, &mut EffectProperties)>,
    mut store: Local<Store>,
    mut shifting: Local<bool>,
) {
    let shift: Vec3 = moved.read().map(|m| m.0).sum();
    let shifted = shift != Vec3::ZERO;
    let state = physics.state();
    let hull = Hull::of(&physics.config);
    let speed = state.velocity.with_y(0.0).length();
    let dt = physics.splashed_for;
    store.saved = (store.saved + PER_SECOND * dt).min(SAVED);

    // The cells that have at least one drop to throw, the most first.
    let mut due: Vec<(f64, &Splash)> = Vec::new();
    // Nothing is born while the others are moved, or it would be moved too.
    if !shifted && dt > 0.0 {
        for splash in &physics.splashes {
            if store.owed.len() <= splash.cell {
                store.owed.resize(splash.cell + 1, 0.0);
            }
            let owed = &mut store.owed[splash.cell];
            *owed = (*owed + drops(splash.impulse.length(), hull.weight, speed, dt)).min(SAVED);
            if *owed >= 1.0 {
                due.push((*owed, splash));
            }
        }
    }
    due.sort_by(|a, b| b.0.total_cmp(&a.0));

    // Drops are not lit: at night they are as dim as the sky.
    let shade = {
        let light = |hour| sky_colours(hour).0.luminance();
        (light(hour.0) / light(12.0)).clamp(0.04, 1.0)
    };
    let white = LinearRgba::new(0.85 * shade, 0.88 * shade, 0.92 * shade, 1.0);
    let [red, green, blue, _] = Color::from(white).to_srgba().to_u8_array();

    for (mut emitter, mut transform, mut properties) in &mut emitters {
        emitter.count = 0;
        // Set when the origin moves, and back to zero in the next frame.
        if shifted || *shifting {
            properties.set("shift", shift.into());
        }
        let Some(&(owed, splash)) = due.get(emitter.index) else {
            continue;
        };
        let now = owed.min(store.saved).floor();
        if now < 1.0 {
            continue;
        }
        store.saved -= now;
        store.owed[splash.cell] -= now;
        let load = splash.impulse.length() / (hull.weight * dt);
        let (at, velocity) = throw(splash, &state, &hull, load);
        transform.translation = origin.drawn(at);
        let forward = (state.rotation * DVec3::NEG_Z).with_y(0.0);
        let long = 0.4 + 1.2 * under_way(speed);
        properties.set(
            "stretch",
            (forward.normalize_or_zero() * long).as_vec3().into(),
        );
        properties.set("floor", (splash.point.y as f32).into());
        properties.set("drift", velocity.as_vec3().into());
        properties.set("colour", packed(red, green, blue).into());
        emitter.count = now as u32;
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
    use triphibian_sim::{BoatConfig, DQuat};

    /// A boat of 900 kg, one frame of a game at 60 per second.
    const WEIGHT: f64 = 900.0 * GRAVITY;
    const FRAME: f64 = 1.0 / 60.0;

    #[test]
    fn a_hull_at_rest_throws_nothing() {
        // The most a resting hull was given in waves of 0.3 m, and a car at rest.
        assert_eq!(drops(1.0, WEIGHT, 0.1, FRAME), 0.0);
        assert_eq!(drops(0.0, WEIGHT, 20.0, FRAME), 0.0);
    }

    #[test]
    fn a_planing_hull_throws_a_little_and_a_slam_a_burst() {
        // Cells of a boat at 17 m/s on calm water, and of one hit by a wave.
        let planing = drops(10.0, WEIGHT, 17.0, FRAME);
        let slam = drops(100.0, WEIGHT, 12.0, FRAME);
        assert!(planing > 0.3 && planing < 3.0, "{planing}");
        assert!(slam > 20.0, "{slam}");
        // A car that enters the water throws its burst even when it has slowed down.
        assert!(drops(200.0, 1200.0 * GRAVITY, 1.0, FRAME) > 40.0);
    }

    #[test]
    fn drops_do_not_depend_on_the_frame_rate() {
        let one = drops(60.0, WEIGHT, 10.0, FRAME);
        let two = drops(30.0, WEIGHT, 10.0, FRAME / 2.0);
        assert!((one - 2.0 * two).abs() < 1e-9, "{one} {two}");
    }

    #[test]
    fn drops_leave_from_the_side_of_the_hull_and_outwards() {
        let hull = Hull::of(&VehicleConfig::Boat(BoatConfig::standard()));
        let state = |speed: f64| VehicleState {
            position: DVec3::ZERO,
            rotation: DQuat::IDENTITY,
            velocity: DVec3::NEG_Z * speed,
            angular_velocity: DVec3::ZERO,
        };
        for x in [-0.25, 0.25] {
            let splash = Splash {
                cell: 0,
                point: DVec3::new(x, 0.0, 1.0),
                impulse: DVec3::Y * 10.0,
                peak: 100.0,
            };
            // At rest beside the cell that was hit, under way at the bow.
            let (still, _) = throw(&splash, &state(0.0), &hull, 0.1);
            assert!((still.z - 1.0).abs() < 1e-9, "{still}");
            let (at, velocity) = throw(&splash, &state(FAST), &hull, 0.1);
            assert!(at.z < -1.0 && at.x * x > 0.0, "{at}");
            assert!(at.x.abs() < hull.half_width, "the bow is narrower: {at}");
            assert!(velocity.x * x > 0.0 && velocity.y > 1.0, "{velocity}");
            assert!(velocity.z < 0.0, "carried along: {velocity}");
        }
    }

    #[test]
    fn no_more_than_two_thousand_drops_are_ever_alive() {
        assert!(PER_SECOND * f64::from(LIFE) + SAVED <= 2000.0);
    }
}
