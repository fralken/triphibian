//! Things that move and are not vehicles: crates, barrels, cones and balls.

use triphibian_sim::{
    CarConfig, Controls, DQuat, DVec3, EndlessWorld, FlatConfig, FlatWorld, Obstacle, PlaneWorld,
    STEP, Simulation, Solid, Surface, SurfaceKind, ThingId, VehicleConfig, VehicleId, VehicleSpec,
};

const STEEL: Surface = Surface {
    friction: 0.8,
    kind: SurfaceKind::Metal,
};
const ASPHALT: Surface = Surface {
    friction: 1.0,
    kind: SurfaceKind::Asphalt,
};
const BARREL: Solid = Solid::Cylinder {
    radius: 0.29,
    height: 0.88,
};
const CONE: Solid = Solid::Cone {
    radius: 0.2,
    height: 0.7,
};
const CRATE: Solid = Solid::Box(DVec3::splat(0.4));

/// Standing with its base at this place.
fn standing(shape: Solid, x: f64, y: f64, z: f64) -> Obstacle {
    Obstacle {
        shape,
        position: DVec3::new(x, y + shape.half_extents().y, z),
        rotation: DQuat::IDENTITY,
        surface: STEEL,
    }
}

fn flat() -> Simulation {
    Simulation::new(PlaneWorld::flat(ASPHALT))
}

fn run(sim: &mut Simulation, seconds: f64) {
    for _ in 0..(seconds / STEP).round() as usize {
        sim.step();
    }
}

/// The car, with bodywork that dents and wheels that bend, on this place of the ground.
fn vehicle(ground: DVec3) -> VehicleSpec {
    VehicleConfig::Car(CarConfig::standard()).damageable(ground, DQuat::IDENTITY)
}

/// The same in motion, standing at `z` with its front towards -z.
fn car(sim: &mut Simulation, x: f64, z: f64, speed: f64) -> VehicleId {
    sim.spawn(VehicleSpec {
        velocity: DVec3::NEG_Z * speed,
        ..vehicle(DVec3::new(x, 0.0, z))
    })
}

/// A pyramid of barrels about x = 0, a tower of crates at x = 5 and a wall of them, whose every other row
/// ends in halves, from x = 10 on.
fn piles(sim: &mut Simulation, z: f64) {
    for row in 0..4 {
        let y = 0.88 * f64::from(row);
        for i in 0..4 - row {
            let x = 0.62 * (f64::from(i) - f64::from(3 - row) / 2.0);
            sim.add_thing(standing(BARREL, x, y, z), 20.0);
        }
    }
    for i in 0..5 {
        sim.add_thing(standing(CRATE, 5.0, 0.8 * f64::from(i), z), 30.0);
    }
    for row in 0..4 {
        let y = 0.8 * f64::from(row);
        let odd = row % 2 == 1;
        for i in 0..if odd { 5 } else { 6 } {
            let x = 10.0 + 0.82 * (f64::from(i) + if odd { 0.5 } else { 0.0 });
            sim.add_thing(standing(CRATE, x, y, z), 30.0);
        }
        if odd {
            let half = Solid::Box(DVec3::new(0.195, 0.4, 0.4));
            for x in [10.0 - 0.205, 10.0 + 0.82 * 5.0 + 0.205] {
                sim.add_thing(standing(half, x, y, z), 15.0);
            }
        }
    }
}

fn all(sim: &Simulation) -> Vec<ThingId> {
    sim.things().map(|(id, _)| id).collect()
}

/// How far the one that moved most is from where it was added, in metres.
fn farthest(sim: &Simulation) -> f64 {
    sim.things()
        .map(|(id, added)| sim.thing(id).position.distance(added.position))
        .fold(0.0, f64::max)
}

fn awake(sim: &Simulation) -> usize {
    all(sim).iter().filter(|id| sim.awake(**id)).count()
}

#[test]
fn piles_stand_and_come_to_rest() {
    let mut sim = flat();
    piles(&mut sim, 0.0);
    run(&mut sim, 2.0);
    assert_eq!(awake(&sim), 0);
    // Never let to rest.
    for _ in 0..(8.0 / STEP) as usize {
        for id in all(&sim) {
            sim.wake(id);
        }
        sim.step();
    }
    let moved = farthest(&sim);
    println!("moved {:.1} mm at most", 1e3 * moved);
    assert!(moved < 0.01, "{moved} m");
}

/// The ground around a vehicle that comes near is loaded, and that must not wake what stands on it.
#[test]
fn a_car_that_passes_by_wakes_nothing() {
    for speed in [8.0, 25.0] {
        let mut sim = flat();
        piles(&mut sim, 0.0);
        let id = car(&mut sim, -6.0, 90.0, 0.0);
        run(&mut sim, 2.0);
        assert_eq!(awake(&sim), 0);
        sim.set_velocity(id, DVec3::NEG_Z * speed);
        while sim.state(id).position.z > -60.0 {
            let slow = sim.state(id).velocity.length() < speed;
            let throttle = if slow { 0.6 } else { 0.0 };
            sim.set_controls(
                id,
                Controls {
                    throttle,
                    ..Controls::default()
                },
            );
            sim.step();
            assert_eq!(awake(&sim), 0, "car at {}", sim.state(id).position);
        }
    }
}

/// Moved back instead of made anew, one pile in six fell by itself.
#[test]
fn piles_that_were_run_over_stand_again() {
    for wait in [0.1, 1.0, 3.0] {
        let mut sim = flat();
        piles(&mut sim, 0.0);
        let id = car(&mut sim, 0.3, 30.0, 0.0);
        let home = sim.state(id).position;
        run(&mut sim, 1.0);
        for x in [0.3, 5.2, 11.0] {
            sim.place(id, DVec3 { x, ..home }, DQuat::IDENTITY);
            sim.set_velocity(id, DVec3::NEG_Z * 25.0);
            run(&mut sim, 1.2 + wait);
            assert!(farthest(&sim) > 3.0, "the piles were not hit");

            sim.restore_things();
            sim.repair(id);
            sim.place(id, home + DVec3::Z * 60.0, DQuat::IDENTITY);
            run(&mut sim, 6.0);
            assert!(farthest(&sim) < 0.01, "{} m", farthest(&sim));
            assert_eq!(awake(&sim), 0);
        }
    }
}

/// On the bonnet, at both ends of the roof and on the boot: at the height of
/// the outline, neither above it nor in it. The same on a car that does not dent.
#[test]
fn a_crate_rests_on_the_top_of_the_car() {
    let config = VehicleConfig::Car(CarConfig::standard());
    let half = DVec3::from_array(config.half_extents());
    let crate_half = 0.2;
    for dents in [true, false] {
        for z in [-1.6, -1.0, 0.12, 0.4, 0.75, 1.5, 1.65] {
            let mut sim = flat();
            let mut spec = vehicle(DVec3::ZERO);
            spec.shell = spec.shell.filter(|_| dents);
            let above = spec.position.y + 0.65;
            let car = sim.spawn(spec);
            let small = Solid::Box(DVec3::splat(crate_half));
            let thing = sim.add_thing(standing(small, 0.0, above, z), 10.0);
            run(&mut sim, 4.0);
            let (car, thing) = (sim.state(car), sim.thing(thing));
            let gaps = (0..=20).map(|k| {
                let under = DVec3::new(0.0, -1.0, f64::from(k) / 10.0 - 1.0) * crate_half;
                let point = thing.position + thing.rotation * under;
                let on_car = car.rotation.inverse() * (point - car.position);
                on_car.y - config.top().at(on_car.z, half)
            });
            let gap = gaps.fold(f64::MAX, f64::min);
            assert!(gap.abs() < 0.01, "dents {dents}, dropped at {z}: {gap} m");
        }
    }
}

/// Until the tyres have had the time to change it much.
#[test]
fn a_hit_hands_over_momentum() {
    let freely = {
        let mut sim = flat();
        let car = car(&mut sim, 0.0, 0.0, 15.0);
        run(&mut sim, 0.2);
        sim.state(car).velocity.z
    };
    for (shape, mass, slower) in [
        (CONE, 3.0, 0.0..0.2),
        (BARREL, 20.0, 0.2..0.8),
        (CRATE, 60.0, 0.7..2.0),
        (BARREL, 180.0, 1.5..6.0),
        (Solid::Box(DVec3::splat(0.5)), 600.0, 4.0..11.0),
    ] {
        let mut sim = flat();
        let car = car(&mut sim, 0.0, 0.0, 15.0);
        let thing = sim.add_thing(standing(shape, 0.0, 0.0, -3.0), mass);
        run(&mut sim, 0.2);
        let (car, thing) = (sim.state(car).velocity, sim.thing(thing).velocity);
        let lost = car.z - freely;
        println!("{mass} kg: the car loses {lost:.2} m/s, the thing goes at {thing:.1}");
        assert!(slower.contains(&lost), "{mass} kg: {lost} m/s");
        let heavy = 1200.0;
        let kept = (heavy * car.z + mass * thing.z) / (heavy * -15.0);
        assert!((0.9..1.02).contains(&kept), "{mass} kg: {kept} of it kept");
        // The car rides up on the cone.
        assert!(-thing.z > 0.25 * -car.z, "{mass} kg: {thing}");
    }
}

#[test]
fn the_same_input_gives_the_same_path_through_a_pile() {
    let path = || {
        let mut sim = flat();
        piles(&mut sim, 0.0);
        let id = car(&mut sim, 0.4, 20.0, 25.0);
        run(&mut sim, 3.0);
        let things = all(&sim).into_iter().map(|id| sim.thing(id));
        let things: Vec<_> = things.collect();
        sim.restore_things();
        run(&mut sim, 1.0);
        (things, sim.state(id))
    };
    assert_eq!(path(), path());
}

#[test]
fn nothing_falls_through_the_ground_however_far_it_is() {
    let world = EndlessWorld::new(42);
    let start = world.start();
    let height = |x, z| triphibian_sim::Environment::height(&world, x, z);
    let mut sim = Simulation::new(world);
    let at = DVec3::new(start.x, height(start.x, start.z), start.z);
    sim.spawn(vehicle(at));
    for (i, shape) in [Solid::Ball(0.5), BARREL, CRATE].into_iter().enumerate() {
        let (x, z) = (start.x + 400.0 + 10.0 * i as f64, start.z);
        sim.add_thing(standing(shape, x, height(x, z) + 1.0, z), 20.0);
    }
    run(&mut sim, 8.0);
    for id in all(&sim) {
        let at = sim.thing(id).position;
        let over = at.y - height(at.x, at.z);
        assert!((0.1..0.7).contains(&over), "{over} m over the ground");
    }

    // Flung about in a flat world.
    let mut sim = flat();
    piles(&mut sim, 0.0);
    car(&mut sim, 11.0, 15.0, 40.0);
    for _ in 0..(6.0 / STEP) as usize {
        sim.step();
        for id in all(&sim) {
            let at = sim.thing(id).position;
            assert!(at.y > 0.1, "{at}");
        }
    }
}

/// A wheel that stood on it by its spring would shoot it off.
#[test]
fn a_light_ball_is_pushed_aside_by_a_wheel() {
    let mut fastest = 0.0_f64;
    for x in [0.7, 0.78, 0.86] {
        let mut sim = flat();
        car(&mut sim, 0.0, 0.0, 15.0);
        let ball = sim.add_thing(standing(Solid::Ball(0.12), x, 0.0, -4.0), 0.5);
        for _ in 0..(2.0 / STEP) as usize {
            sim.step();
            fastest = fastest.max(sim.thing(ball).velocity.length());
        }
    }
    println!("the ball goes at {fastest:.0} m/s");
    assert!((10.0..40.0).contains(&fastest), "{fastest} m/s");
}

#[test]
fn a_heavy_thing_carries_a_car() {
    let mut sim = flat();
    let slab = Solid::Box(DVec3::new(3.0, 0.2, 4.0));
    let slab = sim.add_thing(standing(slab, 0.0, 0.0, 0.0), 3000.0);
    let spec = vehicle(DVec3::Y * 0.4);
    let height = spec.position.y;
    let car = sim.spawn(spec);
    run(&mut sim, 3.0);
    let car = sim.state(car);
    assert!((car.position.y - height).abs() < 0.03, "{}", car.position);
    assert!(car.velocity.length() < 0.02, "{}", car.velocity);
    assert!(sim.thing(slab).position.distance(DVec3::Y * 0.2) < 0.02);
}

#[test]
fn a_heavy_thing_bends_a_wheel_and_a_light_one_does_not() {
    let bent = |shape, mass| {
        let mut sim = flat();
        let id = car(&mut sim, 0.0, 0.0, 25.0);
        sim.add_thing(standing(shape, 0.78, 0.0, -4.0), mass);
        run(&mut sim, 2.0);
        let bends = sim.bends(id);
        let bends = bends.iter().map(|b| b.angle_between(DQuat::IDENTITY));
        bends.fold(0.0, f64::max).to_degrees()
    };
    assert_eq!(bent(CONE, 3.0), 0.0);
    let heavy = bent(Solid::Box(DVec3::splat(0.5)), 600.0);
    println!("600 kg bend the wheel by {heavy:.0} degrees");
    assert!(heavy > 10.0, "{heavy} degrees");
}

#[test]
fn what_rolls_comes_to_rest() {
    let mut sim = flat();
    let id = car(&mut sim, 0.0, 0.0, 6.0);
    let ball = sim.add_thing(standing(Solid::Ball(0.4), 0.0, 0.0, -3.0), 5.0);
    run(&mut sim, 1.0);
    assert!(sim.thing(ball).velocity.length() > 4.0);
    // Out of its way.
    sim.place(id, DVec3::new(50.0, 0.6, 0.0), DQuat::IDENTITY);
    run(&mut sim, 25.0);
    assert!(!sim.awake(ball), "{}", sim.thing(ball).velocity);
    assert!(sim.thing(ball).position.y < 0.41);
}

#[test]
fn a_file_says_what_moves_by_its_mass() {
    let entry = |kind: &str, x: f64, mass: &str| {
        format!(
            "[[obstacles]]\nname = \"it\"\nkind = \"{kind}\"\nradius = 0.4\nheight = 0.8\n\
             at = [{x}, 0.0, -4.0]\nsurface = \"metal\"\n{mass}\n"
        )
    };
    let text = format!(
        "kind = \"flat\"\nbase = \"asphalt\"\n{}{}",
        entry("cylinder", 0.0, "mass = 20.0"),
        entry("cylinder", 20.0, "")
    );
    let world = FlatWorld::new(FlatConfig::from_toml(&text).expect("valid"));
    let mut sim = Simulation::new(world.clone());
    sim.furnish(&world);
    let things: Vec<_> = sim.things().map(|(_, added)| added.shape).collect();
    let (radius, height) = (0.4, 0.8);
    assert_eq!(things, [Solid::Cylinder { radius, height }]);
    // The first is pushed aside, the second is not.
    car(&mut sim, 0.0, 0.0, 15.0);
    let stopped = car(&mut sim, 20.0, 0.0, 15.0);
    run(&mut sim, 2.0);
    assert!(farthest(&sim) > 3.0);
    assert!(sim.state(stopped).position.z > -4.0);
}
