//! A vehicle that takes the place of another while it moves.
//!
//! Run with `--nocapture` to see the measured values.

use std::time::Instant;

use triphibian_sim::{
    Controls, DQuat, DVec3, Environment, PlaneWorld, STEP, SeaWorld, Simulation, Surface,
    SurfaceKind, VehicleConfig, VehicleId, VehicleSpec, Waves,
};

const LAND: Surface = Surface {
    friction: 1.0,
    kind: SurfaceKind::Asphalt,
};

fn file(name: &str) -> String {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/vehicles");
    std::fs::read_to_string(format!("{folder}/{name}.toml")).expect("a shipped vehicle")
}

fn config(file: &str) -> VehicleConfig {
    VehicleConfig::from_toml(file).expect("a sound file")
}

fn spec(config: &VehicleConfig, height: f64) -> VehicleSpec {
    VehicleSpec {
        shell: config.shell(),
        ..config.vehicle(DVec3::Y * height, DQuat::IDENTITY)
    }
}

fn drive(throttle: f64, steering: f64) -> Controls {
    Controls {
        throttle,
        steering,
        ..Controls::default()
    }
}

fn run(sim: &mut Simulation, seconds: f64) {
    for _ in 0..(seconds / STEP).round() as usize {
        sim.step();
    }
}

/// A vehicle that has been going for some seconds, `height` metres up and at `speed` to begin with.
fn going(
    world: impl Environment + 'static,
    config: &VehicleConfig,
    (height, speed): (f64, f64),
    controls: Controls,
    seconds: f64,
) -> (Simulation, VehicleId) {
    let mut sim = Simulation::new(world);
    let id = sim.spawn(VehicleSpec {
        velocity: DVec3::NEG_Z * speed,
        ..spec(config, height)
    });
    sim.set_controls(id, controls);
    run(&mut sim, seconds);
    (sim, id)
}

#[test]
fn replaced_by_itself_a_vehicle_goes_on_as_if_nothing_had_happened() {
    let level = |throttle| Controls {
        throttle,
        ..Controls::default()
    };
    // Name, height and speed at the start, controls, seconds before it is replaced.
    let cases = [
        ("car", (0.0, 28.0), level(0.6), 3.0),
        ("car", (0.0, 25.0), drive(0.5, 0.3), 3.0),
        ("van", (0.0, 20.0), level(0.5), 3.0),
        ("offroader", (0.0, 15.0), drive(0.5, 0.2), 3.0),
        ("plane", (300.0, 50.0), level(0.7), 3.0),
        ("biplane", (300.0, 40.0), level(0.7), 3.0),
        ("jet", (600.0, 150.0), level(0.8), 6.0),
        ("helicopter", (100.0, 0.0), level(0.5), 6.0),
        ("seacopter", (100.0, 0.0), level(0.7), 6.0),
        ("boat", (0.0, 0.0), drive(1.0, 0.1), 8.0),
        ("trawler", (0.0, 0.0), level(1.0), 8.0),
        ("seaplane", (0.0, 0.0), level(1.0), 6.0),
        ("amphibian", (0.0, 0.0), level(1.0), 6.0),
    ];
    for (name, start, controls, seconds) in cases {
        let config = config(&file(name));
        let floats = matches!(name, "boat" | "trawler" | "seaplane" | "amphibian");
        let made = || {
            if floats {
                going(
                    SeaWorld {
                        depth: 20.0,
                        waves: Waves::new(1, 0.5, DVec3::X),
                    },
                    &config,
                    start,
                    controls,
                    seconds,
                )
            } else {
                going(PlaneWorld::flat(LAND), &config, start, controls, seconds)
            }
        };
        let (mut left, id) = made();
        let (mut changed, _) = made();
        assert_eq!(left.state(id), changed.state(id), "{name}: the same so far");
        let before = Instant::now();
        changed.replace(id, spec(&config, 0.0));
        let took = before.elapsed().as_secs_f64() * 1e3;
        assert_eq!(
            left.state(id).position,
            changed.state(id).position,
            "{name}"
        );
        run(&mut left, 4.0);
        run(&mut changed, 4.0);
        let (a, b) = (left.state(id), changed.state(id));
        let apart = a.position.distance(b.position);
        assert!(apart < 0.01, "{name}: {apart} m apart after 4 s");
        println!(
            "{name:10} {apart:.5} m, {:.5} m/s apart after 4 s; {took:.2} ms",
            a.velocity.distance(b.velocity)
        );
    }
}

/// The file with the text `from`, which must be there, changed.
fn changed(file: &str, from: &str, to: &str) -> VehicleConfig {
    assert!(file.contains(from), "no {from:?} in the file");
    config(&file.replace(from, to))
}

#[test]
fn a_heavier_car_is_felt_at_once() {
    let text = file("car");
    let mut speeds = Vec::new();
    for heavier in [false, true] {
        let car = config(&text);
        let land = PlaneWorld::flat(LAND);
        let (mut sim, id) = going(land, &car, (0.0, 20.0), drive(1.0, 0.0), 2.0);
        let before = sim.state(id).velocity.length();
        if heavier {
            sim.replace(
                id,
                spec(&changed(&text, "mass = 1200.0", "mass = 2400.0"), 0.0),
            );
        }
        run(&mut sim, 2.0);
        speeds.push(sim.state(id).velocity.length() - before);
    }
    let [usual, heavy] = speeds[..] else {
        unreachable!()
    };
    println!("in 2 s: {usual:.2} m/s faster, {heavy:.2} with twice the mass");
    assert!((0.35..0.65).contains(&(heavy / usual)));
}

#[test]
fn larger_wheels_do_not_throw_a_car_up() {
    let text = file("car");
    let land = PlaneWorld::flat(LAND);
    let (mut sim, id) = going(land, &config(&text), (0.0, 0.0), Controls::default(), 2.0);
    let rest = sim.state(id).position.y;
    sim.replace(
        id,
        spec(&changed(&text, "radius = 0.33", "radius = 0.396"), 0.0),
    );
    let mut highest = rest;
    for _ in 0..(3.0 / STEP) as usize {
        sim.step();
        highest = highest.max(sim.state(id).position.y);
    }
    let settled = sim.state(id).position.y - rest;
    println!("up to {:.3} m higher, then {settled:.3}", highest - rest);
    assert!(highest - rest < 0.3);
    assert!(
        (settled - 0.066).abs() < 0.01,
        "stands on its larger wheels"
    );
}

/// While a number is dragged the vehicle is replaced in every frame. All it had built up goes on to the
/// last bit, but for the bodywork: a new one takes some steps to hang its weight on the hull, which is
/// lighter for as long.
#[test]
fn a_number_that_is_dragged_changes_the_vehicle_in_every_frame() {
    let jet = config(&file("jet"));
    let apart = |bodywork: bool| {
        let new = || VehicleSpec {
            shell: jet.shell().filter(|_| bodywork),
            ..spec(&jet, 600.0)
        };
        let made = || {
            let mut sim = Simulation::new(PlaneWorld::flat(LAND));
            let id = sim.spawn(VehicleSpec {
                velocity: DVec3::NEG_Z * 150.0,
                ..new()
            });
            sim.set_controls(id, drive(0.8, 0.0));
            run(&mut sim, 3.0);
            (sim, id)
        };
        let (mut left, id) = made();
        let (mut dragged, _) = made();
        for _ in 0..60 {
            dragged.replace(id, new());
            run(&mut left, 4.0 * STEP);
            run(&mut dragged, 4.0 * STEP);
        }
        left.state(id).position.distance(dragged.state(id).position)
    };
    let (with, without) = (apart(true), apart(false));
    println!("after 60 in a second {with:.3} m apart, {without:.6} without bodywork");
    assert_eq!(without, 0.0);
    assert!(with < 0.4);
}

#[test]
fn the_other_vehicles_do_not_notice() {
    let car = config(&file("car"));
    let run_with = |replaced: bool| {
        let land = PlaneWorld::flat(LAND);
        let (mut sim, first) = going(land, &car, (0.0, 10.0), drive(0.5, 0.0), 0.5);
        let mut beside = spec(&car, 0.0);
        beside.position.x += 10.0;
        let second = sim.spawn(beside);
        sim.set_controls(second, drive(1.0, 0.0));
        run(&mut sim, 1.0);
        if replaced {
            sim.replace(first, spec(&config(&file("van")), 0.0));
        }
        run(&mut sim, 1.0);
        (sim.state(second), sim.controls(first), sim.state(first))
    };
    let (usual, controls, first) = run_with(false);
    let (other, kept, replaced) = run_with(true);
    assert!(usual.position.distance(other.position) < 1e-6);
    assert_eq!(controls, kept, "the controls stay");
    assert!(first.position.distance(replaced.position) > 0.01, "a van");
}

#[test]
fn a_car_on_its_roof_can_be_replaced() {
    let car = config(&file("car"));
    let mut sim = Simulation::new(PlaneWorld::flat(LAND));
    let id = sim.spawn(VehicleSpec {
        rotation: DQuat::from_rotation_z(std::f64::consts::PI),
        ..spec(&car, 1.0)
    });
    run(&mut sim, 3.0);
    let before = sim.state(id);
    for _ in 0..30 {
        sim.replace(id, spec(&car, 0.0));
        run(&mut sim, 4.0 * STEP);
    }
    run(&mut sim, 1.0);
    let moved = sim.state(id).position.distance(before.position);
    println!("moved by {moved:.4} m");
    assert!(moved < 0.05);
}
