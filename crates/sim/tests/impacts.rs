//! What a simulation tells about the things a hull hits and scrapes.

use std::f64::consts::PI;

use triphibian_sim::{
    Controls, DQuat, DVec3, GRAVITY, Obstacle, PlaneWorld, STEP, Simulation, Solid, Surface,
    SurfaceKind, VehicleConfig, VehicleId, VehicleSpec, VehicleState,
};

const CAR: &str = include_str!("../../../assets/vehicles/car.toml");

const ASPHALT: Surface = Surface {
    friction: 0.9,
    kind: SurfaceKind::Asphalt,
};
const STEEL: Surface = Surface {
    friction: 0.6,
    kind: SurfaceKind::Metal,
};

/// The car over a flat road, with a wall across it whose face is 5 m ahead of the origin.
fn road(shell: bool, height: f64, turn: f64, speed: f64) -> (Simulation, VehicleId) {
    let mut sim = Simulation::new(PlaneWorld::flat(ASPHALT));
    sim.add_obstacle(Obstacle {
        shape: Solid::Box(DVec3::new(6.0, 5.0, 1.0)),
        position: DVec3::NEG_Z * 6.0,
        rotation: DQuat::IDENTITY,
        surface: STEEL,
    });
    let id = add_car(&mut sim, shell, DVec3::Y * height, turn, speed);
    (sim, id)
}

fn add_car(sim: &mut Simulation, shell: bool, at: DVec3, turn: f64, speed: f64) -> VehicleId {
    let config = VehicleConfig::from_toml(CAR).expect("a sound file");
    sim.spawn(VehicleSpec {
        shell: config.shell().filter(|_| shell),
        velocity: DVec3::NEG_Z * speed,
        ..config.vehicle(at, DQuat::from_rotation_z(turn))
    })
}

fn run(sim: &mut Simulation, seconds: f64) {
    for _ in 0..(seconds / STEP).round() as usize {
        sim.step();
    }
}

#[test]
fn a_car_on_its_roof_pushes_with_its_weight() {
    let mass = VehicleConfig::from_toml(CAR).unwrap().mass();
    for shell in [false, true] {
        let (mut sim, id) = road(shell, 1.3, PI, 0.0);
        // It rocks on the roof of the cabin for some seconds.
        run(&mut sim, 8.0);
        sim.take_impacts(id);
        run(&mut sim, 1.0);
        let impacts = sim.take_impacts(id);
        assert!(!impacts.is_empty());
        let total: f64 = impacts.iter().map(|i| i.impulse).sum();
        let weight = mass * GRAVITY;
        assert!((total / weight - 1.0).abs() < 0.02, "{total} of {weight}");
        for impact in impacts {
            assert!(impact.normal.y > 0.99, "{impact:?}");
            assert!(impact.point.y.abs() < 0.05, "{impact:?}");
            assert!(impact.slip.length() < 0.1, "{impact:?}");
            assert!(impact.peak < weight, "{impact:?}");
            assert_eq!(impact.surface, ASPHALT);
        }
        assert!(sim.take_impacts(id).is_empty(), "they were taken");
    }
}

#[test]
fn a_crash_tells_what_was_hit_where_and_how_hard() {
    let mass = VehicleConfig::from_toml(CAR).unwrap().mass();
    for shell in [false, true] {
        let (mut sim, id) = road(shell, 0.0, 0.0, 15.0);
        run(&mut sim, 1.0);
        let impacts = sim.take_impacts(id);
        let wall: Vec<_> = impacts.iter().filter(|i| i.surface == STEEL).collect();
        let [wall] = wall[..] else {
            panic!("one entry for the wall, not {impacts:?}");
        };
        assert!(wall.normal.z > 0.99, "{wall:?}");
        assert!((wall.point.z + 5.0).abs() < 0.1, "{wall:?}");
        assert!(
            wall.point.x.abs() < 0.5 && wall.point.y > 0.0,
            "{wall:?} is not in the middle of the nose"
        );
        // It takes the whole momentum, and a little more to send the car back.
        let momentum = mass * 15.0;
        assert!((1.0..1.5).contains(&(wall.impulse / momentum)), "{wall:?}");
        assert!(wall.peak > 10.0 * mass * GRAVITY, "{wall:?}");
        assert!(wall.slip.z.abs() < 0.1, "{wall:?} does not slip into it");
    }
}

#[test]
fn a_slide_tells_which_way_it_goes() {
    for shell in [false, true] {
        let mut sim = Simulation::new(PlaneWorld::flat(ASPHALT));
        let id = add_car(&mut sim, shell, DVec3::Y * 1.3, PI, 20.0);
        run(&mut sim, 0.6);
        sim.take_impacts(id);
        run(&mut sim, STEP * 4.0);
        let speed = sim.state(id).velocity.length();
        let impacts = sim.take_impacts(id);
        assert!(!impacts.is_empty() && speed > 5.0);
        for impact in impacts {
            assert!((-impact.slip.z / speed - 1.0).abs() < 0.2, "{impact:?}");
            assert!(impact.slip.dot(impact.normal).abs() < 1e-9);
        }
    }
}

#[test]
fn wheels_are_not_impacts() {
    let mut sim = Simulation::new(PlaneWorld::flat(ASPHALT));
    let id = add_car(&mut sim, true, DVec3::ZERO, 0.0, 0.0);
    for step in 0..(6.0 / STEP) as usize {
        let turning = step as f64 * STEP > 3.0;
        sim.set_controls(
            id,
            Controls {
                throttle: 1.0,
                steering: if turning { 1.0 } else { 0.0 },
                ..Controls::default()
            },
        );
        sim.step();
    }
    assert!(sim.state(id).velocity.length() > 5.0);
    assert_eq!(sim.take_impacts(id), []);
}

#[test]
fn taking_the_impacts_does_not_change_the_motion() {
    let path = |taken: bool| -> Vec<VehicleState> {
        let (mut sim, id) = road(true, 0.0, 0.2, 18.0);
        (0..480)
            .map(|step| {
                sim.step();
                if taken && step % 3 == 0 {
                    sim.take_impacts(id);
                }
                sim.state(id)
            })
            .collect()
    };
    assert!(path(true) == path(false));
}

#[test]
fn there_is_one_entry_for_each_thing_until_the_car_is_placed_elsewhere() {
    let (mut sim, id) = road(true, 1.3, PI, 3.0);
    run(&mut sim, 6.0);
    let things = sim.terrain_chunks() + 1;
    // Moving it forgets what it hit where it was.
    let (mut again, same) = road(true, 1.3, PI, 3.0);
    run(&mut again, 6.0);
    again.place(same, DVec3::Y * 50.0, DQuat::IDENTITY);
    assert!(again.take_impacts(same).is_empty());

    let count = sim.take_impacts(id).len();
    assert!((1..=things).contains(&count), "{count} for {things} things");
}

#[test]
fn two_cars_tell_the_same_crash_from_both_sides() {
    for shell in [false, true] {
        let mut sim = Simulation::new(PlaneWorld::flat(ASPHALT));
        let still = add_car(&mut sim, shell, DVec3::NEG_Z * 6.0, 0.0, 0.0);
        let moving = add_car(&mut sim, shell, DVec3::ZERO, 0.0, 10.0);
        run(&mut sim, 0.6);
        let (a, b) = (sim.take_impacts(moving), sim.take_impacts(still));
        let (Some(a), Some(b)) = (
            a.iter().find(|i| i.surface.kind == SurfaceKind::Metal),
            b.iter().find(|i| i.surface.kind == SurfaceKind::Metal),
        ) else {
            panic!("with a shell: {shell}, {a:?} and {b:?}");
        };
        assert!(a.normal.z > 0.9 && b.normal.z < -0.9, "{a:?} {b:?}");
        assert!((a.impulse / b.impulse - 1.0).abs() < 1e-9);
        assert!((-5.0..-1.0).contains(&a.point.z), "{a:?}");
    }
}

#[test]
fn the_count_of_the_dents_goes_up_when_they_change() {
    let count = |sim: &Simulation, id| sim.dents(id).expect("a shell").changes;
    let (mut sim, id) = road(true, 0.0, 0.0, 0.0);
    run(&mut sim, 3.0);
    let before = count(&sim, id);
    run(&mut sim, 1.0);
    assert_eq!(count(&sim, id), before, "nothing moves in a car at rest");

    sim.set_velocity(id, DVec3::NEG_Z * 15.0);
    run(&mut sim, 3.0);
    let crashed = count(&sim, id);
    assert!(crashed > before);
    sim.repair(id);
    assert!(count(&sim, id) > crashed, "a repair is a change");
}
