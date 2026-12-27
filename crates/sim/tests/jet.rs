//! The jet: an aircraft that is fast enough to need help between the stick and the surfaces.
//!
//! Run with `--nocapture` to see the measured values.

use std::sync::Arc;
use std::time::Instant;

use triphibian_sim::{
    Controls, DQuat, DVec3, EndlessWorld, Environment, GRAVITY, PlaneConfig, PlaneWorld, STEP,
    Simulation, Surface, SurfaceKind, VehicleConfig, VehicleId,
};

const FILE: &str = include_str!("../../../assets/vehicles/jet.toml");
/// Angle of the stall of its wing, in degrees.
const STALL: f64 = 15.0;

fn config() -> PlaneConfig {
    PlaneConfig::from_toml(FILE).expect("the shipped jet is valid")
}

fn asphalt() -> PlaneWorld {
    PlaneWorld::flat(Surface {
        friction: 1.0,
        kind: SurfaceKind::Asphalt,
    })
}

/// Heading towards -z at `speed`, its wheels `height` metres above flat asphalt.
fn jet(height: f64, speed: f64) -> (Simulation, VehicleId) {
    let mut sim = Simulation::new(asphalt());
    let mut spec = config().vehicle(DVec3::Y * height, DQuat::IDENTITY);
    spec.velocity = DVec3::NEG_Z * speed;
    let id = sim.spawn(spec);
    (sim, id)
}

/// How it flies at one instant. Angles in degrees, rates in rad/s.
struct Flight {
    speed: f64,
    height: f64,
    /// Upwards, in m/s.
    climb: f64,
    /// Nose up.
    pitch: f64,
    /// Right wing down.
    bank: f64,
    /// Of the inner strip of the wing.
    angle_of_attack: f64,
    /// Right wing going down.
    rolling: f64,
    /// Lift of the wing and tail over the weight.
    load: f64,
}

fn flight(sim: &Simulation, id: VehicleId) -> Flight {
    let state = sim.state(id);
    let config = config();
    let foils = &sim.telemetry(id).foils;
    let lift: f64 = config
        .strips()
        .iter()
        .zip(foils)
        .filter(|(strip, _)| strip.normal.y > 0.5)
        .map(|(_, foil)| foil.lift)
        .sum();
    Flight {
        speed: state.velocity.length(),
        height: state.position.y,
        climb: state.velocity.y,
        pitch: (state.rotation * DVec3::NEG_Z).y.asin().to_degrees(),
        bank: -(state.rotation * DVec3::X).y.asin().to_degrees(),
        angle_of_attack: foils
            .first()
            .map_or(0.0, |f| f.angle_of_attack.to_degrees()),
        rolling: -(state.rotation.inverse() * state.angular_velocity).z,
        load: lift / (config.body.mass * GRAVITY),
    }
}

/// Flies for `seconds`: `pilot` sees the flight and the time since the start, and so does `each`,
/// after the step.
fn fly(
    sim: &mut Simulation,
    id: VehicleId,
    seconds: f64,
    mut pilot: impl FnMut(&Flight, f64) -> Controls,
    mut each: impl FnMut(&Flight, f64),
) {
    for k in 0..(seconds / STEP).round() as usize {
        let time = k as f64 * STEP;
        let controls = pilot(&flight(sim, id), time);
        sim.set_controls(id, controls);
        sim.step();
        each(&flight(sim, id), time);
    }
}

/// Only the throttle, and the wings held level by hand.
fn level_wings(now: &Flight, throttle: f64) -> Controls {
    Controls {
        throttle,
        roll: -0.02 * now.bank,
        ..Controls::default()
    }
}

#[test]
fn it_stands_level_and_does_not_creep() {
    let (mut sim, id) = jet(0.0, 0.0);
    fly(&mut sim, id, 5.0, |_, _| Controls::default(), |_, _| {});
    let now = flight(&sim, id);
    println!("pitch {:.2}, creeps {:.3} m/s", now.pitch, now.speed);
    assert!(now.pitch.abs() < 2.0 && now.bank.abs() < 0.2);
    assert!(now.speed < 0.05, "{}", now.speed);
}

#[test]
fn it_takes_off_from_half_a_runway() {
    let (mut sim, id) = jet(0.0, 0.0);
    let (mut run, mut off, mut steepest) = (0.0, None, 0.0_f64);
    let ride = config().ride_height();
    fly(
        &mut sim,
        id,
        30.0,
        |now, _| Controls {
            throttle: 1.0,
            pitch: if now.speed > 50.0 && now.pitch < 10.0 {
                0.5
            } else {
                0.0
            },
            ..Controls::default()
        },
        |now, time| {
            run += now.speed * STEP;
            steepest = steepest.max(now.pitch);
            if off.is_none() && now.height > ride + 1.0 {
                off = Some((time, run, now.speed));
            }
        },
    );
    let (time, run, speed) = off.expect("it leaves the ground");
    let end = flight(&sim, id);
    println!(
        "off after {time:.1} s and {run:.0} m at {speed:.0} m/s; nose at most {steepest:.0} degrees up; \
         {:.0} m high after 30 s",
        end.height
    );
    assert!(run < 500.0, "{run} m");
    assert!(steepest < 20.0 && end.height > 100.0);
}

/// Someone who holds the stick back all along the runway must not find the aid wound up against
/// them when they let go.
#[test]
fn a_stick_pulled_and_let_go_on_the_runway_leaves_nothing_behind() {
    let (mut sim, id) = jet(0.0, 0.0);
    let mut steepest = 0.0_f64;
    fly(
        &mut sim,
        id,
        11.0,
        |now, _| Controls {
            throttle: 1.0,
            pitch: if now.speed < 38.0 { 1.0 } else { 0.0 },
            ..Controls::default()
        },
        |now, _| steepest = steepest.max(now.pitch),
    );
    let now = flight(&sim, id);
    println!("nose at most {steepest:.1} up, {:.0} m/s", now.speed);
    assert!(steepest < 8.0, "{steepest}");
}

#[test]
fn it_reaches_the_speed_of_a_slow_airliner() {
    let (mut sim, id) = jet(500.0, 150.0);
    let mut unsteady = 0.0_f64;
    fly(
        &mut sim,
        id,
        90.0,
        |now, _| Controls {
            pitch: ((500.0 - now.height) * 0.002 - now.climb * 0.02).clamp(-1.0, 1.0),
            ..level_wings(now, 1.0)
        },
        |now, time| {
            if time > 70.0 {
                unsteady = unsteady.max(now.climb.abs());
            }
        },
    );
    let now = flight(&sim, id);
    println!(
        "{:.0} m/s at {:.0} m, {:.0} km/h, climbing or sinking by {unsteady:.2} m/s at most",
        now.speed,
        now.height,
        now.speed * 3.6
    );
    assert!((200.0..215.0).contains(&now.speed), "{}", now.speed);
    assert!(unsteady < 1.0);
}

#[test]
fn hands_off_it_goes_on_as_it_was() {
    for (speed, throttle) in [(70.0, 0.25), (100.0, 0.3), (150.0, 0.5), (200.0, 0.85)] {
        let (mut sim, id) = jet(3000.0, speed);
        let (mut load, mut angle) = (0.0_f64, 0.0_f64);
        fly(
            &mut sim,
            id,
            40.0,
            |_, _| Controls {
                throttle,
                ..Controls::default()
            },
            |now, _| {
                load = load.max(now.load);
                angle = angle.max(now.angle_of_attack);
            },
        );
        let now = flight(&sim, id);
        println!(
            "from {speed} m/s: {load:.1} g and {angle:.0} degrees at most; after 40 s {:.0} m/s, \
             {:+.0} m, pitch {:.0}, bank {:.1}",
            now.speed,
            now.height - 3000.0,
            now.pitch,
            now.bank
        );
        assert!(load < 3.0 && angle < STALL, "{load} g, {angle} degrees");
        assert!(now.bank.abs() < 10.0);
    }
}

#[test]
fn full_stick_breaks_nothing_at_any_speed() {
    let mut rolls = Vec::new();
    for speed in [60.0, 80.0, 110.0, 150.0, 200.0, 250.0] {
        for sense in [1.0, -1.0] {
            let (mut sim, id) = jet(3000.0, speed);
            let (mut least, mut most, mut angle) = (f64::MAX, f64::MIN, 0.0_f64);
            fly(
                &mut sim,
                id,
                3.0,
                |_, time| Controls {
                    throttle: 1.0,
                    pitch: sense * (time / 0.5).min(1.0),
                    ..Controls::default()
                },
                |now, _| {
                    least = least.min(now.load);
                    most = most.max(now.load);
                    angle = angle.max(now.angle_of_attack);
                },
            );
            println!(
                "stick {sense:+} at {speed} m/s: {least:.1} to {most:.1} g, {angle:.0} degrees"
            );
            assert!(most < 7.0 && least > -4.5, "{least} to {most} g at {speed}");
            assert!(angle < STALL + 3.0, "{angle} degrees at {speed}");
        }
        let (mut sim, id) = jet(3000.0, speed);
        let mut fastest = 0.0_f64;
        fly(
            &mut sim,
            id,
            1.5,
            |_, time| Controls {
                throttle: 1.0,
                roll: (time / 0.5).min(1.0),
                ..Controls::default()
            },
            |now, _| fastest = fastest.max(now.rolling.to_degrees()),
        );
        println!("full roll at {speed} m/s: {fastest:.0} degrees/s");
        rolls.push(fastest);
    }
    // From 110 m/s up it rolls as fast whatever the speed.
    let fast = &rolls[2..];
    let (low, high) = (
        fast.iter().copied().fold(f64::MAX, f64::min),
        fast.iter().copied().fold(0.0, f64::max),
    );
    assert!(low > 90.0 && high < 1.25 * low, "{rolls:?}");
}

#[test]
fn it_comes_out_of_a_stall_when_the_stick_is_let_go() {
    for speed in [55.0, 70.0, 90.0] {
        let (mut sim, id) = jet(3000.0, speed);
        let mut after = 0.0_f64;
        fly(
            &mut sim,
            id,
            45.0,
            |now, time| {
                if time < 4.0 {
                    Controls {
                        throttle: 0.6,
                        pitch: 1.0,
                        ..Controls::default()
                    }
                } else {
                    level_wings(now, 0.6)
                }
            },
            |now, time| {
                if time > 20.0 {
                    after = after.max(now.angle_of_attack);
                }
            },
        );
        let now = flight(&sim, id);
        println!(
            "from {speed} m/s: {after:.0} degrees at most after 20 s, then {:.1} m/s, {:+.0} m, pitch {:.0}; \
             the wing carries it from {:.1} m/s",
            now.speed,
            now.height - 3000.0,
            now.pitch,
            config().stall_speed()
        );
        assert!(after < STALL, "still stalled: {after}");
        assert!(now.speed > config().stall_speed());
    }
}

#[test]
fn it_only_comes_down_with_the_air_brake_open() {
    let glide = |handbrake: f64| {
        let (mut sim, id) = jet(2000.0, 75.0);
        fly(
            &mut sim,
            id,
            40.0,
            |now, _| Controls {
                pitch: ((now.speed - 75.0) * 0.04 - (now.pitch + 5.0) * 0.02).clamp(-1.0, 1.0),
                handbrake,
                ..level_wings(now, 0.0)
            },
            |_, _| {},
        );
        let now = flight(&sim, id);
        let ratio = now.speed / -now.climb;
        println!("brake {handbrake}: {:.0} m/s, 1 in {ratio:.1}", now.speed);
        ratio
    };
    let (closed, open) = (glide(0.0), glide(1.0));
    assert!(closed > 10.0, "{closed}");
    assert!((5.0..7.0).contains(&open), "{open}");
}

#[test]
fn it_lands_and_stops_on_the_runway() {
    let ride = config().ride_height();
    for sink in [1.0, 2.5, 4.0] {
        let (mut sim, id) = jet(1.5, 62.0);
        sim.set_velocity(id, DVec3::new(0.0, -sink, -62.0));
        let from = sim.state(id).position.z;
        let mut down = false;
        fly(
            &mut sim,
            id,
            25.0,
            |now, _| {
                down |= now.height < ride + 0.1;
                let stick = ((4.0 - now.pitch) * 0.1).clamp(-1.0, 1.0);
                let brake = if down { 1.0 } else { 0.0 };
                Controls {
                    pitch: if down { 0.0 } else { stick },
                    brake,
                    handbrake: brake,
                    ..Controls::default()
                }
            },
            |_, _| {},
        );
        let (state, now) = (sim.state(id), flight(&sim, id));
        let run = from - state.position.z;
        println!("sinking at {sink} m/s: stops after {run:.0} m");
        assert!(now.speed < 0.5, "still at {} m/s", now.speed);
        assert!(run < 450.0, "{run} m");
        assert!((state.rotation * DVec3::Y).y > 0.99, "not on its wheels");
    }
}

#[test]
fn the_stick_and_the_surfaces_are_told_apart() {
    let (mut sim, id) = jet(3000.0, 200.0);
    let asked = Controls {
        pitch: 1.0,
        roll: 1.0,
        ..Controls::default()
    };
    sim.set_controls(id, asked);
    for _ in 0..240 {
        sim.step();
    }
    let moved = sim.moved(id);
    assert_eq!(sim.controls(id), asked);
    assert!(moved.pitch.abs() < 0.6, "{}", moved.pitch);
    assert!((0.4..0.65).contains(&moved.roll), "{}", moved.roll);
    // Without the aid the surfaces are where the stick is.
    let mut sim = Simulation::new(asphalt());
    let plane = sim.spawn(PlaneConfig::standard().vehicle(DVec3::Y * 500.0, DQuat::IDENTITY));
    sim.set_controls(plane, asked);
    sim.step();
    assert_eq!(sim.moved(plane), asked);
}

/// Colliders of the ground are left out far above it, and are back before anything can touch it.
#[test]
fn the_ground_is_there_only_when_it_can_be_reached() {
    let (sim, _) = jet(300.0, 100.0);
    assert_eq!(sim.terrain_chunks(), 0);

    let world = Arc::new(EndlessWorld::new(42));
    for (speed, down) in [
        (100.0, 30.0_f64),
        (200.0, 10.0),
        (200.0, 45.0),
        (250.0, 80.0),
    ] {
        for shell in [config().shell, None] {
            let mut sim = Simulation::new(world.clone());
            let ground = world.height(0.0, 0.0);
            let turned = DQuat::from_rotation_x(-down.to_radians());
            let vehicle = VehicleConfig::Plane(config());
            let mut spec = vehicle.vehicle(DVec3::Y * (ground + 150.0), turned);
            spec.velocity = turned * DVec3::NEG_Z * speed;
            spec.shell = shell;
            let id = sim.spawn(spec);
            assert_eq!(sim.terrain_chunks(), 0);
            let (mut deepest, mut slowest, mut rebound) = (f64::MAX, 0.0_f64, 0.0_f64);
            // Straight on, as the stabiliser holds the nose where it is.
            for _ in 0..(12.0 / STEP) as usize {
                let before = Instant::now();
                sim.step();
                slowest = slowest.max(before.elapsed().as_secs_f64());
                let at = sim.state(id).position;
                assert!(at.is_finite());
                let over = at.y - world.height(at.x, at.z);
                deepest = deepest.min(over);
                rebound = if over < 3.0 { 0.0 } else { rebound.max(over) };
            }
            println!(
                "{speed} m/s, {down} degrees down, shell {}: centre at least {deepest:.1} m over the \
                 ground, then up to {rebound:.0} m; slowest step {:.1} ms",
                shell.is_some(),
                slowest * 1000.0
            );
            assert!(deepest > -0.5, "through the ground: {deepest}");
        }
    }
}

#[test]
fn a_jet_step_is_cheap() {
    let (mut sim, id) = jet(500.0, 150.0);
    sim.set_controls(id, level_wings(&flight(&sim, id), 0.5));
    let best = (0..5)
        .map(|_| {
            let before = Instant::now();
            for _ in 0..240 {
                sim.step();
            }
            before.elapsed().as_secs_f64() / 240.0 * 1000.0
        })
        .fold(f64::MAX, f64::min);
    println!("{best:.3} ms a step");
    // Unoptimised builds are some ten times slower.
    let limit = if cfg!(debug_assertions) { 3.0 } else { 0.3 };
    assert!(best < limit, "{best} ms");
}

/// The lowest wheel under the middle of the hull, in metres, and whether any touches.
fn wheels(sim: &Simulation, id: VehicleId) -> (f64, bool) {
    let wheels = &sim.telemetry(id).wheels;
    let lowest = wheels.iter().map(|w| w.hub.y).fold(f64::MAX, f64::min);
    (lowest, wheels.iter().any(|w| w.contact.is_some()))
}

#[test]
fn the_wheels_fold_in_fast_flight_and_come_out_to_land() {
    let (config, stall) = (config(), config().stall_speed());
    let (mut sim, id) = jet(1000.0, 1.5 * stall);
    let steady = |now: &Flight, wanted: f64| Controls {
        throttle: ((wanted - now.speed) * 0.1 + 0.3).clamp(0.0, 1.0),
        handbrake: ((now.speed - wanted) * 0.1).clamp(0.0, 1.0),
        ..level_wings(now, 0.0)
    };
    // Between the two speeds nothing changes.
    fly(
        &mut sim,
        id,
        5.0,
        |now, _| steady(now, 1.5 * stall),
        |_, _| {},
    );
    let out = wheels(&sim, id).0;
    assert!(out < -1.0, "folded too soon: {out}");
    sim.set_velocity(id, DVec3::NEG_Z * 2.0 * stall);
    fly(
        &mut sim,
        id,
        6.0,
        |now, _| steady(now, 2.0 * stall),
        |_, _| {},
    );
    // Folded, each wheel is inside the hull.
    let half = config.body.half_extents;
    for wheel in &sim.telemetry(id).wheels {
        let [x, y, z] = half;
        let hub = wheel.hub.abs();
        let inside = hub.x < x && hub.y + wheel.radius < y && hub.z + wheel.radius < z;
        assert!(inside, "sticks out: {}", wheel.hub);
    }
    let mut out_at = None;
    fly(
        &mut sim,
        id,
        25.0,
        // Slowed down at the same height.
        |now, _| Controls {
            pitch: (-now.climb * 0.1).clamp(-0.5, 0.5),
            ..steady(now, 1.2 * stall)
        },
        |now, _| {
            if now.speed < 1.4 * stall && out_at.is_none() {
                out_at = Some(now.speed);
            }
        },
    );
    println!(
        "stall {stall:.1} m/s; out below {:.1}",
        out_at.unwrap_or(0.0)
    );
    let again = wheels(&sim, id).0;
    assert!((again - out).abs() < 0.01, "still at {again}");
}

#[test]
fn a_fast_run_keeps_its_wheels_and_a_belly_landing_is_left_in_peace() {
    // Much faster than the speed at which they fold, and thrown up for a moment on the way.
    let stall = config().stall_speed();
    let (mut sim, id) = jet(0.0, 2.0 * stall);
    let hold_down = |now: &Flight, _: f64| Controls {
        pitch: (-0.5 - now.climb * 0.3).clamp(-1.0, 0.2),
        ..level_wings(now, 0.3)
    };
    fly(&mut sim, id, 2.0, hold_down, |_, _| {});
    assert!(wheels(&sim, id).1, "not on the runway");
    let along = sim.state(id).velocity;
    sim.set_velocity(id, along + DVec3::Y * 2.0);
    let mut highest = 0.0_f64;
    fly(&mut sim, id, 3.0, hold_down, |now, _| {
        highest = highest.max(now.height);
    });
    let (lowest, touching) = wheels(&sim, id);
    let now = flight(&sim, id);
    println!(
        "a bounce to {:.2} m at {:.0} m/s",
        highest - config().ride_height(),
        now.speed
    );
    assert!(highest > config().ride_height() + 0.15 && now.speed > 1.6 * stall);
    assert!(touching && lowest < -0.6, "wheels at {lowest}");

    // Folded, then flown onto its belly: it slides to a stop and is not thrown up again.
    let (mut sim, id) = jet(40.0, 2.0 * stall);
    let (mut touched, mut thrown) = (false, 0.0_f64);
    let sink = |now: &Flight, time: f64| {
        let wanted = if time < 5.0 {
            0.0
        } else {
            -(now.height * 0.3).clamp(1.5, 6.0)
        };
        Controls {
            pitch: ((wanted - now.climb) * 0.15).clamp(-0.5, 0.5),
            ..level_wings(now, if now.height > 1.5 { 0.45 } else { 0.0 })
        }
    };
    fly(&mut sim, id, 45.0, sink, |now, _| {
        touched |= now.height < 0.8;
        if touched {
            thrown = thrown.max(now.height);
        }
    });
    let now = flight(&sim, id);
    println!(
        "on its belly: {:.1} m/s after 45 s, thrown {thrown:.1} m up at most",
        now.speed
    );
    assert!(touched && now.speed < 1.0, "{} m/s", now.speed);
    assert!(thrown < 3.0 && !wheels(&sim, id).1, "{thrown} m");
    // Put back on its wheels, it stands on them.
    let ride = config().ride_height();
    let place = sim.state(id).position.with_y(ride);
    sim.place(id, place, DQuat::IDENTITY);
    fly(&mut sim, id, 2.0, |_, _| Controls::default(), |_, _| {});
    assert!(wheels(&sim, id).1 && (sim.state(id).position.y - ride).abs() < 0.1);
}
