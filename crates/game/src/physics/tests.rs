//! Vehicles in the game: starting, driving, being put back.

use super::*;
use std::sync::Arc;
use triphibian_sim::{
    BoatConfig, CarConfig, Controls, EndlessWorld, Environment, FlatConfig, FlatWorld, Obstacle,
    PlaneConfig, Solid,
};

fn car() -> VehicleConfig {
    VehicleConfig::Car(CarConfig::standard())
}

/// The car in the flat world of a file.
fn flat(text: &str) -> Physics {
    let world = FlatWorld::new(FlatConfig::from_toml(text).expect("valid"));
    Physics::new(car(), &Scene::Flat(Arc::new(world)), None, None)
}

fn proving() -> Physics {
    flat(include_str!("../../../../assets/worlds/proving.toml"))
}

fn drive(physics: &mut Physics, throttle: f64, seconds: f64, mut watch: impl FnMut(&Physics)) {
    let car = physics.id;
    let controls = Controls {
        throttle,
        ..Controls::default()
    };
    physics.sim.set_controls(car, controls);
    for _ in 0..(seconds / STEP) as usize {
        physics.step();
        watch(physics);
    }
}

#[test]
fn dents_stay_when_the_car_is_put_on_its_wheels_and_go_when_it_starts_again() {
    let deepest = |physics: &Physics| {
        let dents = physics.sim.dents(physics.id).expect("a shell");
        dents.moved.iter().map(|m| m.length()).fold(0.0, f64::max)
    };
    let mut physics = proving();
    let state = physics.state();
    let ahead = state.rotation * DVec3::NEG_Z;
    physics.sim.add_obstacle(Obstacle {
        shape: Solid::Box(DVec3::new(3.0, 3.0, 0.5)),
        position: state.position + ahead * 5.0,
        rotation: state.rotation,
        surface: triphibian_sim::Surface {
            friction: 0.6,
            kind: triphibian_sim::SurfaceKind::Metal,
        },
    });
    physics.sim.set_velocity(physics.id, ahead * 15.0);
    drive(&mut physics, 0.0, 1.0, |_| ());
    let dented = deepest(&physics);
    assert!(dented > 0.2, "dented by {dented}");
    physics.set_upright();
    assert!((deepest(&physics) - dented).abs() < 0.03);
    physics.restart();
    assert!(deepest(&physics) < 1e-6);
}

#[test]
fn a_rigid_vehicle_has_no_dents() {
    let world = FlatConfig::from_toml(include_str!("../../../../assets/worlds/proving.toml"));
    let scene = Scene::Flat(Arc::new(FlatWorld::new(world.expect("valid"))));
    let mut config = car();
    config.make_rigid();
    let mut physics = Physics::new(config, &scene, None, None);
    assert!(physics.sim.dents(physics.id).is_none());
    physics.restart();
}

#[test]
fn a_hull_that_drives_flies_or_floats_hits_nothing() {
    let world = Arc::new(EndlessWorld::new(42));
    let scene = Scene::Endless(world.clone());
    let boat = VehicleConfig::Boat(BoatConfig::standard());
    let plane = VehicleConfig::Plane(PlaneConfig::standard());
    for (name, mut physics, seconds) in [
        ("car", Physics::new(car(), &scene, None, None), 4.0),
        (
            "taking off",
            Physics::new(plane.clone(), &scene, None, None),
            4.0,
        ),
        (
            "flying",
            Physics::new(plane, &scene, None, Some(300.0)),
            4.0,
        ),
        ("boat", Physics::new(boat, &scene, None, None), 8.0),
    ] {
        drive(&mut physics, 1.0, seconds, |_| ());
        assert!(physics.state().velocity.length() > 8.0, "{name} moves");
        let impacts = physics.sim.take_impacts(physics.id);
        assert!(impacts.is_empty(), "{name}: {impacts:?}");
    }
}

fn upright(physics: &Physics) -> f64 {
    (physics.state().rotation * DVec3::Y).y
}

#[test]
fn full_throttle_from_the_start_jumps_off_the_ramp_and_lands() {
    let mut physics = proving();
    let (mut highest, mut airborne) = (0.0_f64, 0);
    drive(&mut physics, 1.0, 6.0, |p| {
        highest = highest.max(p.state().position.y);
        airborne += u32::from(p.telemetry().wheels.iter().all(|w| w.contact.is_none()));
    });
    assert!(highest > 2.0, "did not climb the ramp: {highest}");
    assert!(f64::from(airborne) * STEP > 0.3, "never left the ground");
    assert!(upright(&physics) > 0.9, "did not land on its wheels");
    assert!(physics.state().position.z < -70.0);
}

#[test]
fn the_speed_bumps_shake_the_car_without_upsetting_it() {
    let mut physics = proving();
    physics.place(8.0, -12.0, 0.0);
    let mut lowest_upright = 1.0_f64;
    let mut bounce = 0.0_f64;
    drive(&mut physics, 0.3, 9.0, |p| {
        lowest_upright = lowest_upright.min(upright(p));
        bounce = bounce.max(p.state().velocity.y.abs());
    });
    assert!(
        physics.state().position.z < -42.0,
        "did not get through: {}",
        physics.state().position
    );
    assert!(bounce > 0.05, "the bumps were not felt: {bounce}");
    assert!(lowest_upright > 0.97);
}

/// Drives the slalom at about 8 m/s along the line `path`, x for each z, and returns how far
/// it got in 45 s.
fn slalom(path: impl Fn(f64) -> f64) -> f64 {
    let mut physics = flat(include_str!("../../../../assets/worlds/slalom.toml"));
    physics.place(path(30.0), 30.0, 0.0);
    for _ in 0..(45.0 / STEP) as usize {
        let state = physics.state();
        let ahead = state.position.z - 6.0;
        let aim = DVec3::new(path(ahead), state.position.y, ahead) - state.position;
        let off = state.rotation.inverse() * aim;
        let controls = Controls {
            throttle: (0.5 * (8.0 - physics.forward_speed())).clamp(0.0, 1.0),
            steering: (2.0 * off.x / -off.z).clamp(-1.0, 1.0),
            ..Controls::default()
        };
        physics.sim.set_controls(physics.id, controls);
        physics.step();
        if physics.state().position.z < -235.0 {
            break;
        }
    }
    physics.state().position.z
}

#[test]
fn the_slalom_is_driven_by_weaving_and_not_by_going_straight() {
    let weaving = slalom(|z| 1.6 * (std::f64::consts::PI * z.min(0.0) / 20.0).cos());
    assert!(weaving < -235.0, "stopped at {weaving}");
    for x in [-0.9, -0.5, 0.0, 0.5, 0.9] {
        let straight = slalom(|_| x);
        assert!(straight > -30.0, "from x = {x} it got to {straight}");
    }
}

#[test]
fn the_jump_at_the_end_of_the_slalom_can_be_landed() {
    let mut physics = flat(include_str!("../../../../assets/worlds/slalom.toml"));
    assert_eq!(physics.state().position.z, 30.0);
    physics.place(0.0, -246.0, 0.0);
    physics.sim.set_velocity(physics.id, DVec3::NEG_Z * 13.0);
    let mut airborne = 0;
    drive(&mut physics, 0.3, 3.5, |p| {
        airborne += u32::from(p.telemetry().wheels.iter().all(|w| w.contact.is_none()));
    });
    assert!(f64::from(airborne) * STEP > 0.3, "never left the ground");
    assert!(upright(&physics) > 0.9, "did not land on its wheels");
    assert!(
        physics.state().position.z < -287.0,
        "{}",
        physics.state().position
    );
}

/// Speed of the car and whether all its wheels touch something.
fn settled(physics: &Physics) -> (f64, bool) {
    let grounded = physics
        .telemetry()
        .wheels
        .iter()
        .all(|w| w.contact.is_some());
    (physics.state().velocity.length(), grounded)
}

#[test]
fn put_back_on_its_wheels_on_a_steep_slope_the_car_stands_on_all_four() {
    let world = Arc::new(EndlessWorld::new(42));
    let scene = Scene::Endless(world.clone());
    let mut physics = Physics::new(car(), &scene, None, None);
    let slope = |x: f64, z: f64| {
        let across = world.height(x + 1.5, z) - world.height(x - 1.5, z);
        let down = world.height(x, z + 1.5) - world.height(x, z - 1.5);
        across.hypot(down) / 3.0
    };
    let steep: Vec<(f64, f64)> = (0..400_000)
        .map(|k| {
            (
                f64::from(k % 632) * 31.7 - 10_000.0,
                f64::from(k / 632) * 31.7 - 10_000.0,
            )
        })
        .filter(|&(x, z)| world.height(x, z) > 5.0 && (0.5..0.7).contains(&slope(x, z)))
        .take(8)
        .collect();
    assert_eq!(steep.len(), 8);
    for (k, (x, z)) in steep.into_iter().enumerate() {
        // Across the slope and along it.
        physics.place(x, z, f64::from(k as u8) * 0.8);
        let state = physics.state();
        let up = (state.rotation * DVec3::Y).y;
        assert!(up < 0.97, "not tilted with the ground at ({x}, {z}): {up}");
        drive(&mut physics, 0.0, 0.5, |_| {});
        let (speed, grounded) = settled(&physics);
        let at = physics.state().position;
        assert!(grounded, "a wheel in the air at ({x}, {z})");
        assert!(speed < 4.0, "thrown at {speed} m/s from ({x}, {z})");
        assert!(at.y > world.height(at.x, at.z), "under the ground at {at}");
    }
}

#[test]
fn put_back_on_its_wheels_on_the_ramp_the_car_stands_on_it() {
    let mut physics = proving();
    // Half way up the ramp of the proving ground, about a metre above the ground.
    physics.place(0.0, -50.0, 0.0);
    drive(&mut physics, 0.0, 0.3, |_| {});
    let (speed, grounded) = settled(&physics);
    assert!(grounded && speed < 3.0, "{speed} m/s, grounded {grounded}");
    let ride = physics.config.ride_height();
    assert!(
        physics.state().position.y > ride + 0.7,
        "{}",
        physics.state().position
    );
}

#[test]
fn a_car_under_the_ground_is_put_back_on_top() {
    let mut physics = proving();
    physics
        .sim
        .place(physics.id, DVec3::new(20.0, -5.0, 20.0), DQuat::IDENTITY);
    drive(&mut physics, 0.0, 0.2, |_| {});
    assert!(
        physics.state().position.y > 0.0,
        "{}",
        physics.state().position
    );
}

/// A point well out at sea, east of the origin.
fn sea(world: &EndlessWorld) -> f64 {
    (1..)
        .map(|k| f64::from(k) * 100.0)
        .find(|x| world.height(*x, 0.0) < SEA_LEVEL - 5.0)
        .expect("there is sea to the east")
}

/// Takes off at full throttle, and pulls the stick as a key does: all the way back, over half
/// a second, from `pull_at` m/s for `hold` seconds. Returns whether the stall warning
/// sounded, and for how long, in seconds, over the following ten.
fn pull_after_take_off(hold: f64) -> (bool, f64) {
    let world = Arc::new(EndlessWorld::new(42));
    let scene = Scene::Endless(world);
    let plane = VehicleConfig::Plane(PlaneConfig::standard());
    let mut physics = Physics::new(plane, &scene, None, None);
    let (mut stick, mut pulled_at, mut warned) = (0.0_f64, None, 0.0);
    let mut stalled = false;
    for _ in 0..(40.0 / STEP) as usize {
        let now = physics.sim.time();
        if pulled_at.is_none() && physics.flight().airspeed > 30.0 {
            pulled_at = Some(now);
        }
        let key = pulled_at.map_or(0.0, |at| f64::from(u8::from(now - at < hold)));
        let rate = if key == 0.0 { 2.5 } else { 1.0 } / 0.5;
        stick += (key - stick).clamp(-rate * STEP, rate * STEP);
        let controls = Controls {
            throttle: 1.0,
            pitch: stick,
            ..Controls::default()
        };
        let id = physics.id;
        physics.sim.set_controls(id, controls);
        physics.step();
        if pulled_at.is_some_and(|at| now - at < 10.0) {
            let flight = physics.flight();
            warned += if flight.warning { STEP } else { 0.0 };
            stalled |= flight.stall > 0.0;
        }
    }
    assert!(pulled_at.is_some(), "never reached the speed");
    (stalled, warned)
}

#[test]
fn the_stall_warning_ignores_a_quick_pull_but_sounds_when_the_wing_is_held_at_its_limit() {
    // A tap on the key swings the angle of attack to the stall angle and back within half a
    // second, and the aircraft flies on: that is no warning.
    let (stalled, warned) = pull_after_take_off(1.0);
    println!("one second: wing stalled for an instant {stalled}, warning for {warned:.2} s");
    assert!(warned < 0.05, "{warned}");
    // Held back for several seconds, the wing stays at the edge of the stall.
    let (_, warned) = pull_after_take_off(3.0);
    println!("three seconds: warning for {warned:.2} s");
    assert!(warned > 1.0, "{warned}");
}

#[test]
fn the_wing_counts_as_stalled_only_when_the_nose_begins_to_fall() {
    // The stick is pulled right back and held at half throttle: the warning soon sounds, but the
    // aircraft goes on pulling up for seconds before it lets go.
    let scene = Scene::Endless(Arc::new(EndlessWorld::new(42)));
    let plane = VehicleConfig::Plane(PlaneConfig::standard());
    let mut physics = Physics::new(plane, &scene, None, Some(800.0));
    let (mut warned_at, mut stalled_at, mut falling_at) = (None, None, None);
    for i in 0..(8.0 / STEP) as usize {
        let t = i as f64 * STEP;
        let controls = Controls {
            throttle: 0.5,
            pitch: (t / 0.5).min(1.0),
            ..Controls::default()
        };
        let id = physics.id;
        physics.sim.set_controls(id, controls);
        physics.step();
        let (flight, state) = (physics.flight(), physics.state());
        let nose_up = (state.rotation.inverse() * state.angular_velocity).x;
        if flight.warning {
            warned_at.get_or_insert(t);
        }
        if flight.stall > 0.0 {
            stalled_at.get_or_insert(t);
        }
        if t > 1.0 && nose_up < 0.0 {
            falling_at.get_or_insert(t);
        }
    }
    let [warned, stalled, falling] =
        [warned_at, stalled_at, falling_at].map(|at| at.expect("it happens"));
    println!("warning after {warned:.1} s, stall {stalled:.1}, nose falling {falling:.1}");
    assert!(stalled > warned + 2.0, "{warned} {stalled}");
    assert!((stalled - falling).abs() < 0.5, "{stalled} {falling}");
}

/// The strongest jolt over some seconds, in g, with the pilot doing the same all along.
fn strongest_jolt(physics: &mut Physics, controls: Controls, seconds: f64) -> f64 {
    let id = physics.id;
    physics.sim.set_controls(id, controls);
    physics.motion.jolt = 0.0;
    (0..(seconds / STEP) as usize).for_each(|_| physics.step());
    physics.motion.jolt
}

#[test]
fn walls_and_capsizes_jolt_a_vehicle_but_waves_and_turns_do_not() {
    let sea = |vehicle, waves| {
        let world = EndlessWorld::new(42).with_waves(waves);
        let mut physics = Physics::new(vehicle, &Scene::Endless(Arc::new(world)), None, None);
        strongest_jolt(&mut physics, Controls::default(), 3.0);
        physics
    };
    let full = |pitch| Controls {
        throttle: 1.0,
        pitch,
        ..Controls::default()
    };
    let boat = || VehicleConfig::Boat(BoatConfig::standard());
    let mut calm = sea(boat(), 0.0);
    let mut rough = sea(boat(), 1.0);
    let (calm, rough) = (
        strongest_jolt(&mut calm, full(0.0), 20.0),
        strongest_jolt(&mut rough, full(0.0), 30.0),
    );
    let scene = Scene::Endless(Arc::new(EndlessWorld::new(42)));
    let plane = VehicleConfig::Plane(PlaneConfig::standard());
    let mut plane = Physics::new(plane, &scene, None, Some(800.0));
    let pull = strongest_jolt(&mut plane, full(1.0), 4.0);
    println!("boat: calm {calm:.1} g, waves of 1 m {rough:.1} g; plane pulling up {pull:.1} g");
    assert!(calm < 1.0 && rough < 2.0 && pull < 1.5);

    // The seaplane, with the stick let go while it hops from wave to wave, digs in and goes over.
    let mut seaplane = sea(seaplane(), 0.3);
    let hopping = strongest_jolt(&mut seaplane, full(1.0), 14.0);
    let over = strongest_jolt(&mut seaplane, full(0.0), 8.0);
    println!("seaplane: running {hopping:.1} g, going over {over:.1} g");
    assert!(seaplane.state().rotation.mul_vec3(DVec3::Y).y < 0.0);
    assert!(over > 2.5, "{over}");

    let mut car = flat(
        "kind = \"flat\"\nbase = \"asphalt\"\n\
         [[obstacles]]\nname = \"wall\"\nkind = \"box\"\nsize = [10.0, 3.0, 2.0]\nat = [0.0, 0.0, -20.0]\n\
         surface = \"metal\"\n",
    );
    strongest_jolt(&mut car, Controls::default(), 1.0);
    let crash = strongest_jolt(&mut car, full(0.0), 5.0);
    println!("car against a wall {crash:.1} g");
    assert!(crash > 8.0, "{crash}");
    // Being put back is not a blow.
    car.restart();
    car.set_upright();
    let put_back = strongest_jolt(&mut car, Controls::default(), 1.0);
    println!("put back on its wheels {put_back:.1} g");
    assert!(put_back < 2.0, "{put_back}");
}

#[test]
fn slowing_down_in_level_flight_the_warning_comes_before_the_stall() {
    let world = Arc::new(EndlessWorld::new(42));
    let scene = Scene::Endless(world);
    let plane = VehicleConfig::Plane(PlaneConfig::standard());
    let mut physics = Physics::new(plane, &scene, None, Some(300.0));
    // Engine idle, and the stick used to keep the height as the speed falls away.
    let (mut warning_at, mut stalled_at) = (None, None);
    let (height, mut trim) = (physics.state().position.y, 0.0);
    for _ in 0..(150.0 / STEP) as usize {
        let state = physics.state();
        let wanted = (0.2 * (height - state.position.y)).clamp(-3.0, 3.0);
        let error = wanted - state.velocity.y;
        trim += 0.05 * error * STEP;
        let controls = Controls {
            pitch: (trim + 0.1 * error).clamp(-1.0, 1.0),
            ..Controls::default()
        };
        let id = physics.id;
        physics.sim.set_controls(id, controls);
        physics.step();
        let flight = physics.flight();
        if flight.warning && warning_at.is_none() {
            warning_at = Some(flight.airspeed);
        }
        if flight.stall > 0.0 && stalled_at.is_none() {
            stalled_at = Some(flight.airspeed);
        }
        if stalled_at.is_some() {
            break;
        }
    }
    let (warning, stalled) = (
        warning_at.expect("no warning"),
        stalled_at.expect("no stall"),
    );
    println!("warning at {warning:.1} m/s, the wing stalls at {stalled:.1} m/s");
    assert!(warning > stalled + 1.0 && warning < stalled + 8.0);
}

#[test]
fn a_plane_put_back_on_its_wheels_stands_on_the_ground_it_was_over() {
    let world = Arc::new(EndlessWorld::new(42));
    let scene = Scene::Endless(world.clone());
    let plane = VehicleConfig::Plane(PlaneConfig::standard());
    let mut physics = Physics::new(plane, &scene, None, Some(200.0));
    drive(&mut physics, 0.6, 1.0, |_| {});
    physics.set_upright();
    let mut loaded = 0;
    drive(&mut physics, 0.0, 3.0, |p| {
        loaded = p
            .telemetry()
            .wheels
            .iter()
            .filter(|w| w.contact.is_some())
            .count();
    });
    let flight = physics.flight();
    assert!(
        !flight.airborne && loaded == 3,
        "{flight:?} {loaded} wheels"
    );
    assert!(flight.above_ground < 2.0 && physics.state().velocity.length() < 2.0);
    assert!(upright(&physics) > 0.95);
}

/// The plane on its runway, with nothing yet simulated, must not read as flying: the throttle
/// lever of the game starts from this, and a plane that is thought airborne starts at cruise
/// power and rolls off on its own.
#[test]
fn a_plane_on_its_runway_does_not_read_as_airborne_before_its_first_step() {
    let world = Arc::new(EndlessWorld::new(42));
    let plane = VehicleConfig::Plane(PlaneConfig::standard());
    let physics = Physics::new(plane, &Scene::Endless(world), None, None);
    assert!(!physics.flight().airborne);
    assert!(!physics.starts_in_the_air());
}

#[test]
fn a_plane_put_back_on_the_runway_after_flying_does_not_read_as_airborne() {
    let world = Arc::new(EndlessWorld::new(42));
    let plane = VehicleConfig::Plane(PlaneConfig::standard());
    let mut physics = Physics::new(plane, &Scene::Endless(world), None, None);
    // Up in the air for a moment, as after a take-off.
    let at = physics.state().position + DVec3::Y * 300.0;
    let heading = DQuat::from_rotation_y(physics.start.yaw);
    physics.sim.place(physics.id, at, heading);
    drive(&mut physics, 0.6, 0.5, |_| {});
    assert!(physics.flight().airborne);
    physics.restart();
    assert!(!physics.flight().airborne, "{:?}", physics.flight());
    assert!(!physics.starts_in_the_air());
}

#[test]
fn a_plane_asked_to_start_in_the_air_starts_in_the_air_on_every_restart() {
    let world = Arc::new(EndlessWorld::new(42));
    let plane = VehicleConfig::Plane(PlaneConfig::standard());
    let mut physics = Physics::new(plane, &Scene::Endless(world), None, Some(300.0));
    assert!(physics.starts_in_the_air());
    physics.restart();
    assert!(physics.starts_in_the_air());
}

#[test]
fn a_plane_can_start_in_the_air_and_returns_there_on_restart() {
    let plane = VehicleConfig::Plane(PlaneConfig::standard());
    let world = Arc::new(EndlessWorld::new(42));
    let mut physics = Physics::new(plane, &Scene::Endless(world), None, Some(300.0));
    let flight = physics.flight();
    assert!((flight.above_ground - 300.0).abs() < 1.0 && flight.airspeed > 40.0);
    drive(&mut physics, 0.6, 3.0, |_| {});
    let flight = physics.flight();
    assert!(flight.airborne && flight.stall == 0.0 && flight.load_factor > 0.5);
    physics.restart();
    assert!((physics.flight().above_ground - 300.0).abs() < 1.0);
    assert!(physics.flight().airspeed > 40.0);
}

/// Starts in the sea, is left there, and is then taken to land by T.
fn left_in_the_sea_and_brought_back(vehicle: VehicleConfig) {
    let world = Arc::new(EndlessWorld::new(42));
    let scene = Scene::Endless(world.clone());
    let at = sea(&world);
    let mut physics = Physics::new(vehicle, &scene, Some((at, 0.0, None)), None);
    let started = physics.state().position;
    assert!(started.y > SEA_LEVEL, "started on the bed: {started}");
    drive(&mut physics, 0.0, 10.0, |_| {});
    let floating = physics.state().position;
    assert!(floating.distance(started) < 5.0, "moved to {floating}");
    assert!(!physics.telemetry().water.is_empty());
    assert!(!physics.flight().airborne);
    assert!(upright(&physics) > 0.9);

    assert!(physics.set_upright());
    drive(&mut physics, 0.0, 3.0, |_| {});
    let land = physics.state().position;
    assert!(world.height(land.x, land.z) > SEA_LEVEL + 1.0, "{land}");
    assert!(physics.telemetry().water.is_empty());
    assert!(upright(&physics) > 0.9 && physics.state().velocity.length() < 2.0);
}

#[test]
fn a_car_stays_in_the_sea_until_t_takes_it_to_land() {
    left_in_the_sea_and_brought_back(car());
}

#[test]
fn a_plane_stays_in_the_sea_until_t_takes_it_to_land() {
    left_in_the_sea_and_brought_back(VehicleConfig::Plane(PlaneConfig::standard()));
}

#[test]
fn over_land_t_does_not_move_the_vehicle_elsewhere() {
    let mut physics = proving();
    physics.place(5.0, 12.0, 0.7);
    assert!(!physics.set_upright());
    let at = physics.state().position;
    assert!(
        (at.x - 5.0).abs() < 0.1 && (at.z - 12.0).abs() < 0.1,
        "{at}"
    );
    assert!((heading(physics.state().rotation) - 0.7).abs() < 0.01);
}

#[test]
fn a_boat_starts_afloat_and_t_leaves_it_on_the_water() {
    let world = Arc::new(EndlessWorld::new(42));
    let scene = Scene::Endless(world.clone());
    let boat = VehicleConfig::Boat(BoatConfig::standard());
    let mut physics = Physics::new(boat, &scene, None, None);
    drive(&mut physics, 0.0, 5.0, |_| {});
    let at = physics.state().position;
    assert!(world.height(at.x, at.z) < SEA_LEVEL - 3.0, "{at}");
    assert!(at.y.abs() < 1.0 && upright(&physics) > 0.95, "{at}");

    let heading_before = heading(physics.state().rotation);
    assert!(!physics.set_upright());
    let after = physics.state().position;
    assert!((after - at).with_y(0.0).length() < 0.1, "{after}");
    assert!((heading(physics.state().rotation) - heading_before).abs() < 0.01);
}

#[test]
fn the_seabed_is_under_water_and_the_runway_is_not() {
    let world = Arc::new(EndlessWorld::new(42));
    let physics = Physics::new(car(), &Scene::Endless(world.clone()), None, None);
    let ashore = world.start();
    let dry = DVec3::new(ashore.x, world.height(ashore.x, ashore.z), ashore.z);
    assert!(!physics.under_water(dry));
    let out = open_water(&*world, ashore.x, ashore.z).expect("a sea");
    let bed = DVec3::new(out.x, world.height(out.x, out.z), out.z);
    assert!(physics.under_water(bed));
    assert!(!physics.under_water(bed.with_y(SEA_LEVEL + 2.0)));
}

#[test]
fn t_takes_a_boat_that_is_aground_out_to_open_water() {
    let world = Arc::new(EndlessWorld::new(42));
    let scene = Scene::Endless(world.clone());
    let boat = VehicleConfig::Boat(BoatConfig::standard());
    let mut physics = Physics::new(boat, &scene, None, None);
    // On the runway, well away from any water.
    let ashore = world.start();
    physics.place(ashore.x, ashore.z, ashore.yaw);
    drive(&mut physics, 0.0, 1.0, |_| {});
    assert!(physics.telemetry().water.is_empty());

    assert!(physics.set_upright(), "it was not taken elsewhere");
    drive(&mut physics, 0.0, 3.0, |_| {});
    let at = physics.state().position;
    assert!(world.height(at.x, at.z) < SEA_LEVEL - 3.0, "{at}");
    assert!(at.y.abs() < 1.0 && upright(&physics) > 0.95, "{at}");
    assert!(!physics.telemetry().water.is_empty());
}

fn seaplane() -> VehicleConfig {
    let text = include_str!("../../../../assets/vehicles/seaplane.toml");
    VehicleConfig::from_toml(text).expect("a sound file")
}

fn seacopter() -> VehicleConfig {
    let text = include_str!("../../../../assets/vehicles/seacopter.toml");
    VehicleConfig::from_toml(text).expect("a sound file")
}

#[test]
fn what_is_on_floats_starts_afloat_and_t_brings_it_back_from_a_beach() {
    starts_afloat_and_comes_back(seaplane());
    starts_afloat_and_comes_back(seacopter());
}

fn starts_afloat_and_comes_back(vehicle: VehicleConfig) {
    let world = Arc::new(EndlessWorld::new(42));
    let mut physics = Physics::new(vehicle, &Scene::Endless(world.clone()), None, None);
    let afloat = |physics: &mut Physics| {
        drive(physics, 0.0, 5.0, |_| {});
        let at = physics.state().position;
        assert!(world.height(at.x, at.z) < SEA_LEVEL - 3.0, "{at}");
        assert!(upright(physics) > 0.95, "{at}");
        assert!(!physics.telemetry().water.is_empty());
        assert!(!physics.flight().airborne);
        at
    };
    let at = afloat(&mut physics);
    // Afloat, it stays where it is.
    assert!(!physics.set_upright());
    let after = physics.state().position;
    assert!((after - at).with_y(0.0).length() < 0.1, "{after}");

    // The first dry place on the way to the runway.
    let ashore = world.start();
    let beach = (0..=1000)
        .map(|k| at.lerp(DVec3::new(ashore.x, 0.0, ashore.z), f64::from(k) / 1000.0))
        .find(|p| world.height(p.x, p.z) > SEA_LEVEL + 1.0)
        .expect("a shore");
    physics.place(beach.x, beach.z, 0.0);
    drive(&mut physics, 0.0, 2.0, |_| {});
    assert!(physics.telemetry().water.is_empty());
    assert!(!physics.flight().airborne, "it stands on the beach");
    assert!(physics.set_upright(), "it was not taken elsewhere");
    afloat(&mut physics);
}

#[test]
fn a_seaplane_is_in_the_air_only_once_it_has_left_the_water() {
    let world = Arc::new(EndlessWorld::new(42));
    let scene = Scene::Endless(world);
    let physics = Physics::new(seaplane(), &scene, None, None);
    assert!(!physics.flight().airborne, "nothing says so yet");
    let mut physics = Physics::new(seaplane(), &scene, None, Some(200.0));
    drive(&mut physics, 0.8, 1.0, |_| {});
    let flight = physics.flight();
    assert!(flight.airborne && flight.above_ground > 150.0);
    // The rudders in the water hold nothing up: the wing alone carries it.
    assert!(
        (0.3..2.5).contains(&flight.load_factor),
        "{}",
        flight.load_factor
    );
}

fn amphibian() -> VehicleConfig {
    let text = include_str!("../../../../assets/vehicles/amphibian.toml");
    VehicleConfig::from_toml(text).expect("a sound file")
}

#[test]
fn an_amphibious_car_stays_in_the_sea_until_t_takes_it_to_land() {
    left_in_the_sea_and_brought_back(amphibian());
}

#[test]
fn the_engine_shown_is_that_of_the_wheels_on_land_and_the_outboard_afloat() {
    let world = Arc::new(EndlessWorld::new(42));
    let scene = Scene::Endless(world.clone());
    let mut physics = Physics::new(amphibian(), &scene, None, None);
    drive(&mut physics, 0.5, 2.0, |_| {});
    assert!(!physics.by_outboard());
    let engine = physics.engine().expect("an engine");
    assert!(engine.gear > 0 && engine.thrust == 0.0);

    let mut physics = Physics::new(amphibian(), &scene, Some((sea(&world), 0.0, None)), None);
    drive(&mut physics, 0.5, 3.0, |_| {});
    assert!(physics.by_outboard());
    assert!(physics.engine().expect("an engine").thrust > 100.0);
    // A car without a propeller is the same car in the water.
    let mut physics = Physics::new(car(), &scene, Some((sea(&world), 0.0, None)), None);
    drive(&mut physics, 0.5, 3.0, |_| {});
    assert!(!physics.by_outboard() && physics.engine().is_some_and(|e| e.gear > 0));
}

fn helicopter() -> VehicleConfig {
    VehicleConfig::Helicopter(HelicopterConfig::standard())
}

#[test]
fn a_helicopter_starts_in_the_air_standing_still_and_stays_there() {
    let world = Scene::Endless(Arc::new(EndlessWorld::new(42)));
    let mut physics = Physics::new(helicopter(), &world, None, Some(100.0));
    assert!(physics.flies() && !physics.is_plane());
    for _ in 0..2 {
        assert_eq!(physics.state().velocity, DVec3::ZERO);
        let start = physics.state().position;
        // The middle of the lever holds the height.
        drive(&mut physics, 0.5, 10.0, |_| {});
        let away = physics.state().position.distance(start);
        println!("{away:.2} m away after 10 s");
        assert!(away < 3.0 && physics.flight().airborne, "{away}");
        physics.restart();
    }
}

#[test]
fn a_helicopter_on_its_skids_does_not_read_as_airborne() {
    let world = Scene::Endless(Arc::new(EndlessWorld::new(42)));
    let mut physics = Physics::new(helicopter(), &world, None, None);
    drive(&mut physics, 0.5, 1.0, |physics| {
        assert!(!physics.flight().airborne);
    });
    drive(&mut physics, 1.0, 3.0, |_| {});
    assert!(physics.flight().airborne);
}

#[test]
fn a_helicopter_stays_in_the_sea_until_t_takes_it_to_land() {
    left_in_the_sea_and_brought_back(helicopter());
}

#[test]
fn an_aircraft_starts_in_the_air_well_above_its_stall() {
    let read = |text: &str| VehicleConfig::from_toml(text).expect("a sound file");
    for (file, wanted) in [
        (
            include_str!("../../../../assets/vehicles/plane.toml"),
            45.0..=45.0,
        ),
        (
            include_str!("../../../../assets/vehicles/biplane.toml"),
            45.0..=45.0,
        ),
        (
            include_str!("../../../../assets/vehicles/seaplane.toml"),
            45.0..=45.0,
        ),
        (
            include_str!("../../../../assets/vehicles/jet.toml"),
            65.0..=75.0,
        ),
    ] {
        let vehicle = read(file);
        let world = Scene::Endless(Arc::new(EndlessWorld::new(42)));
        let mut physics = Physics::new(vehicle, &world, None, Some(300.0));
        let speed = physics.state().velocity.length();
        println!("starts at {speed:.1} m/s");
        assert!(wanted.contains(&speed), "{speed}");
        // It flies on, without a stall, while the engine answers.
        drive(&mut physics, 0.5, 5.0, |physics| {
            assert!(physics.flight().stall == 0.0);
        });
    }
}

#[test]
fn a_helicopter_on_floats_is_in_the_air_only_once_it_has_left_the_water() {
    let world = Scene::Endless(Arc::new(EndlessWorld::new(42)));
    let mut physics = Physics::new(seacopter(), &world, None, None);
    // The middle of the lever leaves it on the water.
    drive(&mut physics, 0.5, 3.0, |physics| {
        assert!(!physics.flight().airborne);
    });
    drive(&mut physics, 1.0, 4.0, |_| {});
    assert!(physics.flight().airborne && physics.telemetry().water.is_empty());
}

#[test]
fn other_numbers_reach_a_vehicle_that_is_moving() {
    let mut physics = proving();
    drive(&mut physics, 1.0, 2.0, |_| ());
    let before = physics.state();
    let text = include_str!("../../../../assets/vehicles/car.toml");
    assert!(text.contains("mass = 1200.0"));
    let heavier = CarConfig::from_toml(&text.replace("mass = 1200.0", "mass = 2400.0"));
    let heavier = VehicleConfig::Car(heavier.expect("valid"));
    physics.revise(heavier);
    let after = physics.state();
    assert!(before.position.distance(after.position) < 1e-9);
    assert!(before.velocity.distance(after.velocity) < 1e-9);
    let VehicleConfig::Car(car) = &physics.config else {
        panic!("still a car");
    };
    assert_eq!(car.body.mass, 2400.0);
    drive(&mut physics, 1.0, 1.0, |_| ());
    assert!(physics.state().velocity.length() > before.velocity.length());
}

#[test]
fn a_bent_wing_stays_bent_until_the_flight_starts_again() {
    let mut physics = Physics::new(
        VehicleConfig::Plane(PlaneConfig::standard()),
        &Scene::Flat(Arc::new(FlatWorld::new(
            FlatConfig::from_toml(include_str!("../../../../assets/worlds/proving.toml"))
                .expect("valid"),
        ))),
        None,
        None,
    );
    let state = physics.state();
    let ahead = state.rotation * DVec3::NEG_Z;
    let right = state.rotation * DVec3::X;
    physics.sim.add_obstacle(Obstacle {
        shape: Solid::Box(DVec3::new(0.15, 4.0, 0.15)),
        position: state.position + ahead * 8.0 + right * 3.0,
        rotation: state.rotation,
        surface: triphibian_sim::Surface {
            friction: 0.6,
            kind: triphibian_sim::SurfaceKind::Metal,
        },
    });
    physics.sim.set_velocity(physics.id, ahead * 20.0);
    // It is told as one blow that fades, and not for as long as the wing touches the pole.
    let mut told = Vec::new();
    for _ in 0..60 {
        drive(&mut physics, 0.0, 1.0 / 60.0, |_| ());
        physics.gather();
        told.push(physics.bending);
    }
    let hardest = told.iter().copied().fold(0.0, f64::max);
    let loud = |work: &f64| *work > 0.1 * hardest;
    let (first, last) = (told.iter().position(loud), told.iter().rposition(loud));
    let blow = &told[first.expect("a blow")..=last.expect("a blow")];
    assert!(blow.len() < 12, "{told:?}");
    assert!(blow[1..].is_sorted_by(|a, b| a > b), "{told:?}");
    let most = |physics: &Physics| {
        let bends = physics.sim.bends(physics.id);
        bends
            .iter()
            .map(|b| b.angle_between(DQuat::IDENTITY))
            .fold(0.0, f64::max)
    };
    let bent = most(&physics);
    assert!(bent > 0.05, "bent by {bent}");
    // What is drawn is where the air is felt.
    let state = physics.state();
    for (index, strip) in physics.strips.iter().enumerate() {
        let tips = physics.telemetry().foils[index].tips;
        let middle = state.rotation.inverse() * (tips[0].midpoint(tips[1]) - state.position);
        let drawn = physics.on_strip(index, strip.position);
        assert!(drawn.distance(middle) < 0.15, "{drawn} and {middle}");
    }
    physics.set_upright();
    assert!((most(&physics) - bent).abs() < 1e-9);
    physics.restart();
    assert!(most(&physics) < 1e-9);
    physics.gather();
    assert_eq!(physics.bending, 0.0, "straightening is not heard");
}

fn yard() -> Physics {
    flat(include_str!("../../../../assets/worlds/yard.toml"))
}

#[test]
fn every_vehicle_starts_afloat_in_a_world_of_water() {
    let text = include_str!("../../../../assets/worlds/regatta.toml");
    for vehicle in [car(), VehicleConfig::Boat(BoatConfig::standard())] {
        let config = FlatConfig::from_toml(text).unwrap();
        let scene = Scene::Flat(Arc::new(FlatWorld::new(config)));
        let mut physics = Physics::new(vehicle, &scene, None, None);
        let start = physics.state().position;
        drive(&mut physics, 0.0, 5.0, |_| ());
        // There is no dry land to go to.
        physics.set_upright();
        drive(&mut physics, 0.0, 3.0, |_| ());
        let at = physics.state().position;
        assert!((at - start).length() < 6.0 && at.y.abs() < 1.5, "{at}");
        assert!(upright(&physics) > 0.9);
        // The buoys, too, are near where they were put; what drifts goes farther.
        let near = astray(&physics).into_iter().filter(|d| *d < 4.0).count();
        assert!(near >= 21, "only {near}");
        physics.restart();
        assert!(farthest(&physics) < 1e-9);
    }
}

/// How far each thing is from where it was put, in the order of the simulation.
fn astray(physics: &Physics) -> Vec<f64> {
    let there = |(id, put): (_, &Obstacle)| {
        let now = physics.sim.thing(id).position;
        now.distance(put.position)
    };
    physics.sim.things().map(there).collect()
}

fn farthest(physics: &Physics) -> f64 {
    astray(physics).into_iter().fold(0.0, f64::max)
}

#[test]
fn the_yard_stands_until_it_is_hit_and_stands_again_after_a_restart() {
    let mut physics = yard();
    drive(&mut physics, 0.0, 3.0, |_| ());
    assert!(farthest(&physics) < 0.02, "{}", farthest(&physics));
    for _ in 0..2 {
        // Into the barrels, and into the wall of crates.
        for (x, z) in [(0.0, -60.0), (-17.0, -25.0)] {
            physics.place(x, z, 0.0);
            physics.sim.set_velocity(physics.id, DVec3::NEG_Z * 20.0);
            drive(&mut physics, 0.0, 2.0, |_| ());
        }
        let moved = astray(&physics).into_iter().filter(|d| *d > 0.5).count();
        assert!(moved > 15, "only {moved} things were moved");
        physics.restart();
        assert!(farthest(&physics) < 1e-9);
        drive(&mut physics, 0.0, 3.0, |_| ());
        assert!(farthest(&physics) < 0.02, "{}", farthest(&physics));
    }
}

#[test]
fn things_are_drawn_between_two_steps_and_at_once_after_a_restart() {
    let mut physics = yard();
    let origin = Origin::default();
    let first = |physics: &Physics, fraction| {
        let drawn = physics.drawn_things(&origin, fraction).next();
        drawn.expect("a cone").0
    };
    let start = first(&physics, 0.0);
    // Off the first cone, on the left.
    physics.place(-1.5, 46.0, 0.0);
    physics.sim.set_velocity(physics.id, DVec3::NEG_Z * 15.0);
    drive(&mut physics, 0.0, 0.5, |_| ());
    let [before, half, after] = [0.0, 0.5, 1.0].map(|fraction| first(&physics, fraction));
    assert!(before.distance(start) > 1.0 && before.distance(after) > 0.01);
    assert!(half.distance(before.midpoint(after)) < 1e-4);
    physics.restart();
    assert_eq!(first(&physics, 0.0), start);
    assert_eq!(first(&physics, 1.0), start);
}
