//! Things that float, and buoys on chains, in a flat world covered with water.

use triphibian_sim::{
    Controls, DQuat, DVec3, FlatConfig, FlatWorld, STEP, Simulation, ThingId, VehicleConfig,
    VehicleId, VehicleSpec,
};

const DEPTH: f64 = 8.0;
const BALL: &str = "kind = \"ball\"\nradius = 0.5\nmass = 90.0\nmoored = 0.4";
const CONE: &str = "kind = \"cone\"\nradius = 0.5\nheight = 1.4\nmass = 80.0\nmoored = 0.4";
const POST: &str = "kind = \"cylinder\"\nradius = 0.35\nheight = 1.6\nmass = 150.0\nmoored = 0.4";
const BUOYS: [&str; 3] = [BALL, CONE, POST];

/// What a file says of something put at this place on the level of the water at rest.
fn at(x: f64, z: f64, what: &str) -> String {
    format!(
        "[[obstacles]]\nname = \"it\"\nsurface = \"rubber\"\nat = [{x:?}, 0.0, {z:?}]\n{what}\n"
    )
}

fn sea(waves: f64, obstacles: &str) -> Simulation {
    let water = format!("[water]\ndepth = {DEPTH:?}\nwaves = {waves:?}\n");
    let config = format!("kind = \"flat\"\nbase = \"sand\"\n{water}{obstacles}");
    let world = FlatWorld::new(FlatConfig::from_toml(&config).unwrap());
    let mut sim = Simulation::new(world.clone());
    sim.furnish(&world);
    sim
}

fn run(sim: &mut Simulation, seconds: f64) {
    for _ in 0..(seconds / STEP).round() as usize {
        sim.step();
    }
}

fn all(sim: &Simulation) -> Vec<ThingId> {
    sim.things().map(|(id, _)| id).collect()
}

/// A shipped vehicle at `z` that heads for the origin at this speed.
fn boat(sim: &mut Simulation, name: &str, x: f64, z: f64, speed: f64) -> VehicleId {
    let file = format!(
        "{}/../../assets/vehicles/{name}.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    let config = VehicleConfig::from_toml(&std::fs::read_to_string(file).unwrap()).unwrap();
    let id = sim.spawn(VehicleSpec {
        velocity: DVec3::NEG_Z * speed,
        ..config.damageable(DVec3::new(x, 0.0, z), DQuat::IDENTITY)
    });
    let ahead = Controls {
        throttle: 1.0,
        ..Controls::default()
    };
    sim.set_controls(id, ahead);
    id
}

/// How far a thing is from where it was put, seen from above.
fn away(sim: &Simulation, id: ThingId) -> f64 {
    let home = sim
        .things()
        .find(|(other, _)| *other == id)
        .unwrap()
        .1
        .position;
    (sim.thing(id).position - home).with_y(0.0).length()
}

#[test]
fn things_float_as_deep_as_they_are_heavy() {
    // Height of the centre over the water, from the mass and the area at the water.
    for (what, height) in [
        ("kind = \"box\"\nsize = [1.0, 1.0, 1.0]\nmass = 205.0", 0.3),
        ("kind = \"box\"\nsize = [1.0, 1.0, 1.0]\nmass = 717.5", -0.2),
        (
            "kind = \"box\"\nsize = [2.4, 2.6, 6.0]\nmass = 4000.0",
            1.03,
        ),
        (
            "kind = \"cylinder\"\nradius = 0.5\nheight = 0.6\nmass = 241.5",
            0.0,
        ),
        // Heavier than water: on the bed.
        (
            "kind = \"box\"\nsize = [1.0, 1.0, 1.0]\nmass = 1500.0",
            0.5 - DEPTH,
        ),
    ] {
        let mut sim = sea(0.0, &at(0.0, 0.0, what));
        run(&mut sim, 15.0);
        let thing = sim.thing(all(&sim)[0]);
        assert!(
            (thing.position.y - height).abs() < 0.03,
            "{what}: {}",
            thing.position
        );
        assert!(
            (thing.rotation * DVec3::Y).y > 0.99,
            "{what}: {}",
            thing.rotation
        );
        assert!(!sim.awake(all(&sim)[0]), "{what}: nothing keeps it moving");
    }
}

#[test]
fn buoys_stand_up_on_waves_and_stay_near_their_place() {
    for waves in [0.0, 0.3, 1.0] {
        for buoy in BUOYS {
            let mut sim = sea(waves, &at(0.0, 0.0, buoy));
            let id = all(&sim)[0];
            let (mut least, mut far) = (1.0_f64, 0.0_f64);
            for _ in 0..(60.0 / STEP) as usize {
                sim.step();
                let state = sim.thing(id);
                least = least.min((state.rotation * DVec3::Y).y);
                far = far.max(away(&sim, id));
            }
            println!("waves {waves}: {buoy:?}: upright {least:.2}, {far:.1} m away");
            assert!(least > 0.4, "waves {waves}: {buoy} leans to {least}");
            assert!(far < 4.0, "waves {waves}: {buoy} goes {far} m");
        }
    }
}

#[test]
fn what_drifts_is_carried_by_the_waves_and_never_left_behind() {
    let barrel = "kind = \"cylinder\"\nradius = 0.29\nheight = 0.88\nmass = 40.0";
    let crates = "kind = \"box\"\nsize = [1.0, 1.0, 1.0]\nmass = 250.0";
    let mut sim = sea(1.0, &[at(0.0, 0.0, barrel), at(9.0, 0.0, crates)].concat());
    for _ in 0..(60.0 / STEP) as usize {
        sim.step();
        for id in all(&sim) {
            let at = sim.thing(id).position;
            let level = sim
                .environment()
                .water_level(at.x, at.z, sim.time())
                .unwrap();
            assert!(
                (at.y - level).abs() < 1.0,
                "{} m over the water",
                at.y - level
            );
            assert!(sim.awake(id));
        }
    }
}

/// Runs a boat into a buoy that is this far off its middle, and gives how far that goes, when it is back for
/// good, in seconds, and how fast the boat is in the end.
fn hit(name: &str, speed: f64, buoy: &str, aside: f64) -> (f64, f64, f64) {
    let mut sim = sea(0.0, &at(aside, 0.0, buoy));
    let id = boat(&mut sim, name, 0.0, 15.0, speed);
    let hit = all(&sim)[0];
    let (mut far, mut back) = (0.0_f64, 0.0);
    for step in 0..(25.0 / STEP) as usize {
        sim.step();
        let gone = away(&sim, hit);
        far = far.max(gone);
        // The slack of its chain.
        if gone > 4.0 {
            back = step as f64 * STEP;
        }
        let up = (sim.state(id).rotation * DVec3::Y).y;
        assert!(up > 0.85, "{name} leans to {up} on {buoy}");
    }
    let up = (sim.thing(hit).rotation * DVec3::Y).y;
    assert!(up > 0.95, "{name}: {buoy} is left leaning to {up}");
    (far, back, sim.state(id).velocity.length())
}

#[test]
fn a_buoy_that_is_hit_gives_way_and_comes_back() {
    std::thread::scope(|threads| {
        for (name, speed) in [("boat", 14.0), ("trawler", 4.5), ("amphibian", 8.0)] {
            for buoy in BUOYS {
                for aside in [0.0, 0.05, 0.4] {
                    threads.spawn(move || {
                        let (far, back, end) = hit(name, speed, buoy, aside);
                        println!(
                            "{name}, {aside} m off {buoy:?}: {far:.1} m, {back:.1} s, {end:.1} m/s"
                        );
                        assert!(far < 9.0, "{name} takes it along for {far} m: {buoy}");
                        assert!(back < 12.0, "{name}: back after {back} s: {buoy}");
                        assert!(end > speed, "{name} is held at {end} m/s by {buoy}");
                    });
                }
            }
        }
    });
}

#[test]
fn a_boat_jumps_off_a_ramp() {
    // The one of the shipped course.
    let ramp = "kind = \"ramp\"\nlength = 12.0\nwidth = 7.0\nangle = 10.0\nfriction = 0.05";
    let ramp = at(0.0, 0.0, ramp).replace("[0.0, 0.0, 0.0]", "[0.0, -0.6, 0.0]");
    for name in ["boat", "amphibian"] {
        let mut sim = sea(0.0, &ramp);
        let id = boat(&mut sim, name, 0.0, 50.0, 0.0);
        let mut flown = 0.0;
        for _ in 0..(25.0 / STEP) as usize {
            sim.step();
            let at = sim.state(id).position;
            if at.z < -12.0 && at.y > 1.2 {
                flown += STEP;
            }
        }
        let end = sim.state(id);
        let up = (end.rotation * DVec3::Y).y;
        println!(
            "{name}: {flown:.2} s high up, {:.0} m on, upright {up:.2}",
            -end.position.z
        );
        assert!(flown > 0.3, "{name}: {flown} s");
        assert!(end.position.z < -60.0 && up > 0.95, "{name}: {end:?}");
    }
}

#[test]
fn everything_comes_back_with_the_same_path() {
    let path = || {
        let mut sim = sea(
            0.5,
            &BUOYS
                .iter()
                .enumerate()
                .map(|(i, buoy)| at(i as f64, 0.0, buoy))
                .collect::<String>(),
        );
        let id = boat(&mut sim, "boat", 0.4, 15.0, 14.0);
        run(&mut sim, 3.0);
        sim.restore_things();
        assert!(all(&sim).into_iter().all(|id| away(&sim, id) < 1e-9));
        run(&mut sim, 1.0);
        (
            all(&sim)
                .into_iter()
                .map(|id| sim.thing(id))
                .collect::<Vec<_>>(),
            sim.state(id),
        )
    };
    assert_eq!(path(), path());
}
