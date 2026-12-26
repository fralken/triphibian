//! Driving on the generated world: the ground that is computed is the ground the wheels meet, and
//! loading it does not hold the simulation up.
//!
//! Run with `--nocapture` to see the measured values.

use std::time::Instant;

use triphibian_sim::{
    CarConfig, Controls, DQuat, DVec3, EndlessWorld, Environment, PlaneConfig, SEA_LEVEL, STEP,
    Simulation, SurfaceKind, VehicleId, VehicleSpec,
};

/// A car on the ground of the world at (x, z), heading `yaw` radians left of -z.
fn car_at(world: EndlessWorld, x: f64, z: f64, yaw: f64) -> (Simulation, VehicleId) {
    let config = CarConfig::standard();
    let mut sim = Simulation::new(world);
    let ground = DVec3::new(x, world.height(x, z), z);
    let car = sim.spawn(config.vehicle(ground, DQuat::from_rotation_y(yaw)));
    (sim, car)
}

fn drive(sim: &mut Simulation, car: VehicleId, controls: Controls, seconds: f64) {
    sim.set_controls(car, controls);
    for _ in 0..(seconds / STEP).round() as usize {
        sim.step();
    }
}

#[test]
fn the_car_stands_at_the_start_and_drives_down_the_runway() {
    for seed in [1, 42, 1000] {
        let world = EndlessWorld::new(seed);
        let start = world.start();
        let (mut sim, car) = car_at(world, start.x, start.z, start.yaw);
        drive(&mut sim, car, Controls::default(), 2.0);
        assert!(sim.state(car).velocity.length() < 0.01, "seed {seed}");
        let go = Controls {
            throttle: 1.0,
            ..Controls::default()
        };
        drive(&mut sim, car, go, 6.0);
        let state = sim.state(car);
        let (along, across) = world.home().local(state.position.x, state.position.z);
        println!(
            "seed {seed}: {:.0} km/h, {along:.0} m from the middle of the runway, {across:.2} m aside",
            state.velocity.length() * 3.6
        );
        assert!(state.velocity.length() > 25.0, "seed {seed}");
        assert!(across.abs() < 2.0, "seed {seed}: {across}");
        for wheel in &sim.telemetry(car).wheels {
            let contact = wheel.contact.expect("on the ground");
            assert_eq!(contact.surface.kind, SurfaceKind::Asphalt, "seed {seed}");
        }
    }
}

#[test]
fn the_plane_takes_off_from_the_home_runway() {
    for (seed, wind) in [(1, 0.0), (42, 0.0), (1000, 0.0), (42, 6.0)] {
        let world = EndlessWorld::new(seed).with_wind(wind);
        let start = world.start();
        let ground = DVec3::new(start.x, world.height(start.x, start.z), start.z);
        let mut sim = Simulation::new(world);
        let plane =
            sim.spawn(PlaneConfig::standard().vehicle(ground, DQuat::from_rotation_y(start.yaw)));
        drive(&mut sim, plane, Controls::default(), 2.0);
        let from = sim.state(plane).position;
        let mut run = None;
        for _ in 0..(30.0 / STEP) as usize {
            let state = sim.state(plane);
            let pull = if state.velocity.length() > 25.0 {
                0.35
            } else {
                0.0
            };
            // Rudder and nose wheel keep to the middle of the runway against the wind.
            let (_, aside) = world.home().local(state.position.x, state.position.z);
            let nose = state.rotation * DVec3::NEG_Z;
            let (ax, az) = world.home().along();
            let askew = nose.z * ax - nose.x * az;
            let rudder = -0.15 * aside - 4.0 * askew;
            sim.set_controls(
                plane,
                Controls {
                    throttle: 1.0,
                    pitch: pull,
                    steering: rudder,
                    yaw: rudder,
                    ..Controls::default()
                },
            );
            sim.step();
            if sim
                .telemetry(plane)
                .wheels
                .iter()
                .all(|w| w.contact.is_none())
            {
                run = Some(sim.state(plane).position.distance(from));
                break;
            }
        }
        let run = run.expect("never left the ground");
        let (_, across) = world
            .home()
            .local(sim.state(plane).position.x, sim.state(plane).position.z);
        println!("seed {seed}, wind {wind}: airborne after {run:.0} m, {across:.1} m aside");
        // The whole runway is 600 m, and the start is 30 m from its end.
        assert!(run < 500.0, "seed {seed}: {run}");
        assert!(
            across.abs() < 15.0,
            "seed {seed}: left the runway by {across}"
        );
    }
}

#[test]
fn wheels_stand_on_the_ground_the_world_describes() {
    let world = EndlessWorld::new(42);
    let parked = Controls {
        handbrake: 1.0,
        ..Controls::default()
    };
    let (mut places, mut widest) = (0, 0.0_f64);
    let mut k = 0;
    while places < 12 {
        // Scattered far and wide, keeping those on fairly level dry land.
        k += 1;
        let (x, z) = (f64::from(k) * 731.3, f64::from(k % 17) * -977.9);
        let height = world.height(x, z);
        let tilted = [(3.0, 0.0), (0.0, 3.0), (-3.0, 0.0), (0.0, -3.0)]
            .iter()
            .any(|(dx, dz)| (world.height(x + dx, z + dz) - height).abs() > 0.3);
        if height < SEA_LEVEL + 2.0 || tilted {
            continue;
        }
        places += 1;
        let (mut sim, car) = car_at(world, x, z, f64::from(k));
        drive(&mut sim, car, parked, 2.0);
        for wheel in &sim.telemetry(car).wheels {
            let point = wheel
                .contact
                .unwrap_or_else(|| panic!("a wheel in the air at {x} {z}"))
                .point;
            widest = widest.max((point.y - world.height(point.x, point.z)).abs());
        }
    }
    println!(
        "12 places: contact points within {:.1} mm of the ground",
        widest * 1000.0
    );
    assert!(widest < 0.03, "{widest}");
}

/// What a traverse of ten kilometres at 200 km/h costs, deep below the ground so that only the
/// loading of the terrain around the hull is measured: high above it none would be loaded.
struct Traverse {
    steps: u32,
    /// Slowest step, in milliseconds.
    worst: f64,
    /// Average step, in milliseconds.
    average: f64,
    /// Most chunks loaded at any time.
    most: usize,
}

fn traverse() -> Traverse {
    let world = EndlessWorld::new(42);
    let mut sim = Simulation::new(world);
    sim.set_gravity(DVec3::ZERO);
    let mut hull = VehicleSpec::cuboid(DVec3::new(0.85, 0.35, 1.9), 1200.0);
    hull.position = DVec3::new(0.0, -200.0, 0.0);
    hull.velocity = DVec3::new(44.0, 0.0, 33.0);
    let hull = sim.spawn(hull);

    let (mut worst, mut total, mut most, mut steps) = (0.0_f64, 0.0, 0, 0);
    while sim.state(hull).position.length() < 10_000.0 {
        let before = Instant::now();
        sim.step();
        let each = before.elapsed().as_secs_f64() * 1000.0;
        worst = worst.max(each);
        total += each;
        steps += 1;
        most = most.max(sim.terrain_chunks());
    }
    Traverse {
        steps,
        worst,
        average: total / f64::from(steps),
        most,
    }
}

/// A frame has 16 ms; the limit leaves room for a busy machine.
///
/// The slowest of 43 000 steps is a poor thing to time: on a quiet machine it is 5 to 6 ms, but when
/// another program takes the core during a step it reaches 15 to 30 ms whatever the code does. A
/// slowdown of the code is there every time, a scheduling accident is not, so the traverse is
/// repeated, up to three times, and the test fails only if none of them stays under the limit.
#[test]
fn ten_kilometres_of_terrain_load_without_stutters() {
    const LIMIT: f64 = 25.0;
    let mut worst = Vec::new();
    for attempt in 1..=3 {
        let run = traverse();
        println!(
            "10 km, attempt {attempt}: {} steps, {:.3} ms on average, {:.2} ms at worst, at most {} chunks",
            run.steps, run.average, run.worst, run.most
        );
        assert!(run.most <= 16, "old terrain is kept: {}", run.most);
        if run.worst < LIMIT {
            return;
        }
        worst.push(run.worst);
    }
    panic!("the slowest step took more than {LIMIT} ms in every traverse: {worst:?}");
}
