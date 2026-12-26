//! The car: does it stand, grip, brake, turn and jump as a car should?
//!
//! Run with `--nocapture` to see the measured values.

use std::time::Instant;

use triphibian_sim::{
    CarConfig, Controls, DQuat, DVec3, GRAVITY, Obstacle, PlaneWorld, STEP, Simulation, Surface,
    SurfaceKind, VehicleId,
};

const MASS: f64 = 1200.0;

fn asphalt() -> Surface {
    Surface {
        friction: 1.0,
        kind: SurfaceKind::Asphalt,
    }
}

/// The car is turned to head towards +x.
fn facing_x() -> DQuat {
    DQuat::from_rotation_y(-std::f64::consts::FRAC_PI_2)
}

/// A car at the origin of flat asphalt, heading towards +x at `speed`.
fn on_asphalt(config: &CarConfig, speed: f64) -> (Simulation, VehicleId) {
    let mut sim = Simulation::new(PlaneWorld::flat(asphalt()));
    let mut spec = config.vehicle(DVec3::ZERO, facing_x());
    spec.velocity = DVec3::new(speed, 0.0, 0.0);
    let car = sim.spawn(spec);
    (sim, car)
}

fn drive(sim: &mut Simulation, car: VehicleId, controls: Controls, seconds: f64) {
    sim.set_controls(car, controls);
    for _ in 0..(seconds / STEP).round() as usize {
        sim.step();
    }
}

/// Speed along the nose of the car.
fn forward_speed(sim: &Simulation, car: VehicleId) -> f64 {
    let state = sim.state(car);
    state.velocity.dot(state.rotation * DVec3::NEG_Z)
}

fn throttle(amount: f64) -> Controls {
    Controls {
        throttle: amount,
        ..Controls::default()
    }
}

fn brake(amount: f64) -> Controls {
    Controls {
        brake: amount,
        ..Controls::default()
    }
}

#[test]
fn the_car_stands_on_its_wheels_with_its_weight_on_them() {
    let config = CarConfig::standard();
    let (mut sim, car) = on_asphalt(&config, 0.0);
    drive(&mut sim, car, Controls::default(), 3.0);
    let state = sim.state(car);
    let wheels = &sim.telemetry(car).wheels;
    let load: f64 = wheels.iter().map(|w| w.load).sum();
    println!(
        "at rest: height {:.4} m (expected {:.4}), loads {load:.1} N of {:.1}, speed {:.2e} m/s",
        state.position.y,
        config.ride_height(),
        MASS * GRAVITY,
        state.velocity.length()
    );
    assert_eq!(wheels.len(), 4);
    assert!(wheels.iter().all(|w| w.contact.is_some()));
    assert!((load - MASS * GRAVITY).abs() < 0.005 * MASS * GRAVITY);
    assert!((state.position.y - config.ride_height()).abs() < 0.01);
    assert!(
        state.velocity.length() < 1e-3,
        "it moves: {}",
        state.velocity
    );
    assert!(state.angular_velocity.length() < 1e-3);
}

/// A car parked on a slope, settled for two seconds, then watched for five more.
fn creep_on_slope(degrees: f64, heading: DQuat, controls: Controls) -> f64 {
    let angle = degrees.to_radians();
    let mut sim = Simulation::new(PlaneWorld::sloped(angle.tan(), asphalt()));
    let tilt = DQuat::from_rotation_z(angle);
    let car = sim.spawn(CarConfig::standard().vehicle(DVec3::ZERO, tilt * heading));
    drive(&mut sim, car, controls, 2.0);
    let settled = sim.state(car).position;
    drive(&mut sim, car, controls, 5.0);
    sim.state(car).position.distance(settled)
}

#[test]
fn brakes_hold_the_car_on_a_slope() {
    let handbrake = Controls {
        handbrake: 1.0,
        ..Controls::default()
    };
    for (name, heading, controls) in [
        ("uphill, parking brake", facing_x(), handbrake),
        (
            "downhill, parking brake",
            DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2),
            handbrake,
        ),
        ("uphill, brake pedal", facing_x(), brake(1.0)),
        // Sideways, only the tyres hold it.
        ("across, no brake", DQuat::IDENTITY, Controls::default()),
    ] {
        let creep = creep_on_slope(15.0, heading, controls);
        println!(
            "{name}: crept {:.2} mm in 5 s on 15 degrees",
            creep * 1000.0
        );
        assert!(creep < 0.02, "{name}: crept {creep} m");
    }
}

#[test]
fn without_brakes_the_car_rolls_down_a_slope() {
    let creep = creep_on_slope(15.0, facing_x(), Controls::default());
    assert!(creep > 5.0, "only moved {creep} m");
}

#[test]
fn braking_distance_is_close_to_what_friction_allows() {
    let distance = |anti_lock: bool| {
        let mut config = CarConfig::standard();
        config.brakes.anti_lock = anti_lock;
        let (mut sim, car) = on_asphalt(&config, 30.0);
        drive(&mut sim, car, Controls::default(), 0.5);
        let (start, speed) = (sim.state(car).position, forward_speed(&sim, car));
        sim.set_controls(car, brake(1.0));
        while forward_speed(&sim, car) > 0.3 && sim.time() < 20.0 {
            sim.step();
        }
        let distance = sim.state(car).position.distance(start);
        // The asphalt here has friction 1: the tyres decide the grip.
        (distance, speed * speed / (2.0 * GRAVITY * config.tyre.grip))
    };
    let (assisted, ideal) = distance(true);
    let (locked, _) = distance(false);
    println!(
        "stop from 30 m/s: ideal {ideal:.1} m, with anti-lock {assisted:.1} m, wheels locked \
         {locked:.1} m"
    );
    assert!(
        (assisted / ideal - 1.0).abs() < 0.12,
        "{assisted} against {ideal}"
    );
    assert!(locked > 1.1 * assisted, "locked wheels should stop later");
    assert!(locked < 1.6 * ideal);
}

#[test]
fn full_throttle_accelerates_through_the_gears() {
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), 0.0);
    sim.set_controls(car, throttle(1.0));
    let mut to_hundred = None;
    for _ in 0..(20.0 / STEP) as usize {
        sim.step();
        if to_hundred.is_none() && forward_speed(&sim, car) > 100.0 / 3.6 {
            to_hundred = Some(sim.time());
        }
    }
    let speed = forward_speed(&sim, car);
    let gear = sim.telemetry(car).engines[0].gear;
    let drift = sim.state(car).position.z.abs();
    println!(
        "0-100 km/h in {to_hundred:?} s; after 20 s {:.0} km/h in gear {gear}, {drift:.3} m off line",
        speed * 3.6
    );
    assert!(to_hundred.is_some_and(|t| (4.0..9.0).contains(&t)));
    assert!(gear >= 3);
    assert!(drift < 0.5);
}

#[test]
fn the_reverse_gear_goes_backwards() {
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), 0.0);
    let back = Controls {
        throttle: 0.5,
        reverse: true,
        ..Controls::default()
    };
    drive(&mut sim, car, back, 3.0);
    assert!(forward_speed(&sim, car) < -3.0);
    assert_eq!(sim.telemetry(car).engines[0].gear, -1);
    // The gearbox refuses to change direction while moving.
    drive(&mut sim, car, Controls::default(), 0.1);
    assert_eq!(sim.telemetry(car).engines[0].gear, -1);
}

#[test]
fn a_steady_turn_does_not_oscillate() {
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), 15.0);
    let mut rates = Vec::new();
    for step in 0..(8.0 / STEP) as usize {
        let speed = forward_speed(&sim, car);
        sim.set_controls(
            car,
            Controls {
                // Cruise control.
                throttle: (0.2 + (15.0 - speed) * 0.3).clamp(0.0, 1.0),
                steering: 0.2,
                ..Controls::default()
            },
        );
        sim.step();
        if step as f64 * STEP > 4.0 {
            // Turning right is a negative rotation about +y.
            rates.push(-sim.state(car).angular_velocity.y);
        }
    }
    let mean = rates.iter().sum::<f64>() / rates.len() as f64;
    let spread =
        (rates.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / rates.len() as f64).sqrt();
    let speed = forward_speed(&sim, car);
    println!(
        "turn at {speed:.1} m/s: yaw rate {mean:.3} rad/s, spread {spread:.5}, radius {:.1} m, \
         lateral {:.2} g",
        speed / mean,
        speed * mean / GRAVITY
    );
    assert!(mean > 0.2, "not turning right: {mean}");
    assert!(spread < 0.02 * mean, "oscillating: {spread} about {mean}");
}

/// Drives from `speed` for `seconds` with the controls the script gives at each moment, and
/// returns the widest angle between the nose and the way the car is going, in degrees, and how fast
/// it is still turning at the end, in rad/s.
fn worst_slide(speed: f64, seconds: f64, script: impl Fn(f64) -> Controls) -> (f64, f64) {
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), speed);
    let mut worst = 0.0_f64;
    for step in 0..(seconds / STEP) as usize {
        sim.set_controls(car, script(step as f64 * STEP));
        sim.step();
        let state = sim.state(car);
        let velocity = DVec3::new(state.velocity.x, 0.0, state.velocity.z);
        if velocity.length() > 3.0 {
            worst = worst.max((state.rotation * DVec3::NEG_Z).angle_between(velocity));
        }
    }
    (worst.to_degrees(), sim.state(car).angular_velocity.y.abs())
}

#[test]
fn full_lock_at_speed_turns_as_tightly_as_the_tyres_allow() {
    let config = CarConfig::standard();
    let (mut sim, car) = on_asphalt(&config, 20.0);
    for _ in 0..(3.0 / STEP) as usize {
        let cruise = (0.2 + (20.0 - forward_speed(&sim, car)) * 0.4).clamp(0.0, 1.0);
        sim.set_controls(
            car,
            Controls {
                throttle: cruise,
                steering: 1.0,
                ..Controls::default()
            },
        );
        sim.step();
    }
    let speed = forward_speed(&sim, car);
    let radius = speed / -sim.state(car).angular_velocity.y;
    let front = sim.telemetry(car).wheels[0].slip_angle.abs().to_degrees();
    println!("full lock at {speed:.1} m/s: radius {radius:.1} m, front slip {front:.1} degrees");
    assert!(radius < 1.2 * speed * speed / (GRAVITY * config.tyre.grip));
    // The wheels are not turned so far that the front tyres just plough.
    assert!(front < 1.8 * config.tyre.peak_slip_angle);
}

#[test]
fn full_throttle_in_a_turn_does_not_spin_the_car() {
    for speed in [8.0, 18.0] {
        let (slide, _) = worst_slide(speed, 3.5, |_| Controls {
            throttle: 1.0,
            steering: 1.0,
            ..Controls::default()
        });
        println!("full throttle and full lock from {speed} m/s: slid {slide:.1} degrees at most");
        assert!(slide < 25.0, "spun at {speed} m/s: {slide}");
    }
}

#[test]
fn the_car_recovers_from_a_violent_change_of_direction() {
    let (slide, left_turning) = worst_slide(25.0, 5.0, |time| Controls {
        throttle: 0.3,
        steering: match time {
            t if (0.3..1.0).contains(&t) => 1.0,
            t if (1.0..1.7).contains(&t) => -1.0,
            _ => 0.0,
        },
        ..Controls::default()
    });
    println!("flick at 25 m/s: slid {slide:.1} degrees at most, then {left_turning:.3} rad/s");
    assert!(slide < 60.0, "spun: {slide}");
    assert!(left_turning < 0.2, "still spinning: {left_turning}");
}

#[test]
fn the_revs_climb_and_the_handbrake_lets_the_engine_rev_at_a_standstill() {
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), 0.0);
    let rpm = |sim: &Simulation| sim.telemetry(car).engines[0].speed * 60.0 / std::f64::consts::TAU;
    drive(&mut sim, car, Controls::default(), 1.0);
    let idle = rpm(&sim);
    let start = sim.state(car).position;
    let held = Controls {
        throttle: 1.0,
        handbrake: 1.0,
        ..Controls::default()
    };
    drive(&mut sim, car, held, 0.2);
    let climbing = rpm(&sim);
    drive(&mut sim, car, held, 2.0);
    let top = rpm(&sim);
    let moved = sim.state(car).position.distance(start);
    println!("revs: idle {idle:.0}, after 0.2 s {climbing:.0}, then {top:.0}; moved {moved:.4} m");
    assert!((idle - 900.0).abs() < 1.0);
    assert!(climbing > 1500.0 && climbing < 3000.0);
    assert!(top > 7000.0);
    assert!(moved < 0.02, "crept {moved} m");
}

#[test]
fn the_revs_keep_climbing_through_first_gear() {
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), 0.0);
    // The first moment is the engine gathering speed on its own.
    drive(&mut sim, car, throttle(1.0), 0.4);
    let mut readings = Vec::new();
    while sim.telemetry(car).engines[0].gear == 1 && sim.time() < 10.0 {
        let engine = &sim.telemetry(car).engines[0];
        readings.push((engine.speed * 60.0 / std::f64::consts::TAU).round());
        drive(&mut sim, car, throttle(1.0), 0.25);
    }
    println!("rpm every quarter second in first gear: {readings:?}");
    assert!(readings.len() > 4);
    assert!(
        readings.windows(2).all(|pair| pair[1] > pair[0] + 100.0),
        "the revs stall: {readings:?}"
    );
}

#[test]
fn a_crawling_car_does_not_jitter() {
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), 0.0);
    drive(&mut sim, car, Controls::default(), 1.0);
    // A little throttle, then nothing: the car rolls slowly until rolling resistance stops it.
    drive(&mut sim, car, throttle(0.15), 1.5);
    sim.set_controls(car, Controls::default());
    let start = forward_speed(&sim, car);
    let mut previous = start;
    let (mut jumps, mut backwards) = (0.0_f64, 0.0_f64);
    for _ in 0..(10.0 / STEP) as usize {
        sim.step();
        let speed = forward_speed(&sim, car);
        jumps = jumps.max((speed - previous).abs());
        backwards = backwards.min(speed);
        previous = speed;
    }
    println!(
        "crawl from {start:.3} m/s: ends at {previous:.2e} m/s, largest change in one step \
         {jumps:.2e} m/s, fastest backwards {backwards:.2e} m/s"
    );
    assert!(start > 0.3 && start < 3.0, "did not creep forward: {start}");
    assert!(previous.abs() < 1e-3, "still moving: {previous}");
    assert!(jumps < 0.01, "jitter: {jumps}");
    assert!(backwards > -0.01, "bounced back: {backwards}");
}

#[test]
fn the_car_jumps_from_a_ramp_and_lands_on_its_wheels() {
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), 18.0);
    sim.add_obstacle(Obstacle::ramp(
        DVec3::new(15.0, 0.0, 0.0),
        0.17,
        10.0,
        6.0,
        asphalt(),
    ));
    sim.set_controls(car, throttle(0.4));
    let (mut highest, mut airborne) = (0.0_f64, 0);
    for _ in 0..(5.0 / STEP) as usize {
        sim.step();
        highest = highest.max(sim.state(car).position.y);
        if sim
            .telemetry(car)
            .wheels
            .iter()
            .all(|w| w.contact.is_none())
        {
            airborne += 1;
        }
    }
    let state = sim.state(car);
    let upright = (state.rotation * DVec3::Y).y;
    println!(
        "jump: highest {highest:.2} m, {:.2} s in the air, landed at x = {:.1} m, {:.1} m/s, \
         upright {upright:.3}",
        f64::from(airborne) * STEP,
        state.position.x,
        state.velocity.length()
    );
    assert!(highest > 2.0, "did not climb: {highest}");
    assert!(airborne as f64 * STEP > 0.3, "never left the ground");
    assert!(
        upright > 0.95 && state.position.y < 1.2,
        "did not land well"
    );
    assert!(state.velocity.length() > 8.0);
}

#[test]
fn skid_marks_appear_only_when_a_tyre_slides() {
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), 0.0);
    let skid = |sim: &Simulation| {
        sim.telemetry(car)
            .wheels
            .iter()
            .map(|w| w.skid_intensity())
            .fold(0.0, f64::max)
    };
    let mut gentle = 0.0_f64;
    for step in 0..(8.0 / STEP) as usize {
        let time = step as f64 * STEP;
        let controls = Controls {
            throttle: if time < 5.0 { 0.3 } else { 0.0 },
            brake: if time > 6.0 { 0.2 } else { 0.0 },
            steering: if time > 2.0 { 0.15 } else { 0.0 },
            ..Controls::default()
        };
        sim.set_controls(car, controls);
        sim.step();
        gentle = gentle.max(skid(&sim));
    }

    // A handbrake turn at speed.
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), 22.0);
    drive(&mut sim, car, Controls::default(), 0.5);
    let turn = Controls {
        steering: 0.8,
        handbrake: 1.0,
        ..Controls::default()
    };
    sim.set_controls(car, turn);
    let mut hard = 0.0_f64;
    for _ in 0..240 {
        sim.step();
        hard = hard.max(
            sim.telemetry(car)
                .wheels
                .iter()
                .map(|w| w.skid_intensity())
                .fold(0.0, f64::max),
        );
    }
    println!("strongest skid: gentle driving {gentle:.3}, handbrake turn {hard:.3}");
    assert_eq!(gentle, 0.0);
    assert!(hard > 0.3);
}

#[test]
fn a_placed_car_forgets_what_it_was_doing() {
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), 0.0);
    drive(&mut sim, car, throttle(1.0), 4.0);
    assert!(sim.telemetry(car).engines[0].gear > 1);
    let config = CarConfig::standard();
    sim.place(car, DVec3::Y * config.ride_height(), facing_x());
    drive(&mut sim, car, Controls::default(), 2.0);
    let state = sim.state(car);
    assert_eq!(sim.telemetry(car).engines[0].gear, 1);
    assert!(state.velocity.length() < 0.01, "{}", state.velocity);
    assert!(state.position.x.abs() < 0.1);
}

#[test]
fn a_car_replay_is_bit_identical() {
    let replay = || {
        let (mut sim, car) = on_asphalt(&CarConfig::standard(), 5.0);
        let mut bits = Vec::new();
        for step in 0..1200 {
            let time = f64::from(step) * STEP;
            sim.set_controls(
                car,
                Controls {
                    throttle: if time < 3.0 { 1.0 } else { 0.3 },
                    steering: (time * 2.0).sin(),
                    handbrake: if (3.0..3.5).contains(&time) { 1.0 } else { 0.0 },
                    ..Controls::default()
                },
            );
            sim.step();
            let state = sim.state(car);
            bits.extend(state.position.to_array().map(f64::to_bits));
            bits.extend(state.velocity.to_array().map(f64::to_bits));
        }
        bits
    };
    assert_eq!(replay(), replay());
}

#[test]
fn a_broken_vehicle_file_is_refused() {
    let good = include_str!("../../../assets/vehicles/car.toml");
    assert!(CarConfig::from_toml(good).is_ok());
    for (old, new, why) in [
        ("mass = 1200.0", "mass = -1.0", "mass"),
        ("drive_share = 1.0", "drive_share = 0.5", "drive shares"),
        ("shape_long = 1.5", "shape_long = 2.5", "tyre"),
        ("mass = 1200.0", "mass = 1200.0\nwings = 2", "unknown"),
        ("position = 1.35", "position = -1.35", "axles in one place"),
        ("damping_bump = 2200.0", "damping_bump = -5.0", "damping"),
        (
            "shift_down_rpm = 3400.0",
            "shift_down_rpm = 7000.0",
            "gearbox",
        ),
    ] {
        assert!(good.contains(old), "{old}");
        let error = CarConfig::from_toml(&good.replacen(old, new, 1))
            .expect_err(why)
            .to_string();
        println!("{why}: {}", error.lines().next().unwrap_or_default());
    }
}

/// Measurement with a generous limit: the plan allows 1 ms per step for a car.
#[test]
fn a_car_step_is_cheap() {
    let (mut sim, car) = on_asphalt(&CarConfig::standard(), 10.0);
    drive(&mut sim, car, throttle(0.3), 1.0);
    let start = Instant::now();
    drive(&mut sim, car, throttle(0.3), 10.0);
    let each = start.elapsed().as_secs_f64() * 1000.0 / 2400.0;
    println!("one step with a car: {each:.4} ms");
    assert!(each < 1.0);
}

/// The van is only a file: the same models with other numbers.
#[test]
fn the_van_stands_level_and_stays_on_its_wheels_at_full_lock() {
    let file = include_str!("../../../assets/vehicles/van.toml");
    let config = CarConfig::from_toml(file).expect("the shipped van is valid");
    let (mut sim, van) = on_asphalt(&config, 0.0);
    drive(&mut sim, van, Controls::default(), 3.0);
    let state = sim.state(van);
    assert!((state.position.y - config.ride_height()).abs() < 0.01);
    assert!((state.rotation * DVec3::Y).y > 0.9999);

    for speed in [0.0, 12.0, 20.0, 28.0] {
        let (mut sim, van) = on_asphalt(&config, speed);
        let turn = Controls {
            steering: 1.0,
            ..throttle(1.0)
        };
        let mut upright: f64 = 1.0;
        for _ in 0..50 {
            drive(&mut sim, van, turn, 0.1);
            upright = upright.min((sim.state(van).rotation * DVec3::Y).y);
        }
        println!(
            "from {speed} m/s: leans to {:.1} degrees, ends at {:.1} m/s",
            upright.acos().to_degrees(),
            forward_speed(&sim, van)
        );
        assert!(upright > 0.95, "from {speed} m/s: {upright}");
    }
}

fn offroader() -> CarConfig {
    let file = include_str!("../../../assets/vehicles/offroader.toml");
    CarConfig::from_toml(file).expect("the shipped off-roader is valid")
}

/// Tall and soft, it must still not fall over when it is thrown from one side to the other.
#[test]
fn the_offroader_stands_level_and_stays_on_its_wheels_when_weaving() {
    let config = offroader();
    let (mut sim, car) = on_asphalt(&config, 0.0);
    drive(&mut sim, car, Controls::default(), 3.0);
    let state = sim.state(car);
    assert!((state.position.y - config.ride_height()).abs() < 0.01);
    assert!((state.rotation * DVec3::Y).y > 0.9999);

    for speed in [15.0, 25.0, 40.0] {
        let (mut sim, car) = on_asphalt(&config, speed);
        let mut upright: f64 = 1.0;
        for tenth in 0..60 {
            let weave = Controls {
                steering: if tenth % 20 < 10 { 1.0 } else { -1.0 },
                ..throttle(0.5)
            };
            drive(&mut sim, car, weave, 0.1);
            upright = upright.min((sim.state(car).rotation * DVec3::Y).y);
        }
        println!(
            "off-roader weaving from {speed} m/s: leans to {:.1} degrees",
            upright.acos().to_degrees()
        );
        assert!(upright > 0.95, "from {speed} m/s: {upright}");
    }
}

#[test]
fn four_driven_wheels_climb_snow_that_two_do_not() {
    let climbed = |config: &CarConfig, degrees: f64| {
        let snow = Surface {
            friction: 0.3,
            kind: SurfaceKind::Snow,
        };
        let slope = degrees.to_radians();
        let mut sim = Simulation::new(PlaneWorld::sloped(slope.tan(), snow));
        let uphill = DQuat::from_rotation_z(slope) * facing_x();
        let car = sim.spawn(config.vehicle(DVec3::ZERO, uphill));
        drive(&mut sim, car, throttle(1.0), 8.0);
        sim.state(car).position.x
    };
    let (car, offroader) = (CarConfig::standard(), offroader());
    let (two, four) = (climbed(&car, 14.0), climbed(&offroader, 14.0));
    println!("up 14 degrees of snow in 8 s: the car {two:.1} m, the off-roader {four:.1} m");
    assert!(two < 0.0, "the car climbed {two} m");
    assert!(four > 10.0, "the off-roader climbed only {four} m");
}
