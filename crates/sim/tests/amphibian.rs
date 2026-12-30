//! The amphibious car: into the sea, across it, back up the beach, and on the road.

use triphibian_sim::{
    CarConfig, Controls, DQuat, DVec3, Environment, Fluid, PlaneWorld, STEP, SeaWorld, Simulation,
    Surface, SurfaceKind, VehicleConfig, VehicleId, VehicleState, Waves,
};

const FILE: &str = include_str!("../../../assets/vehicles/amphibian.toml");

fn config() -> CarConfig {
    CarConfig::from_toml(FILE).expect("the shipped amphibian is valid")
}

/// Sand that goes down into the sea: land for z > 0, water for z < 0.
#[derive(Clone, Copy)]
struct Beach {
    slope: f64,
    waves: Waves,
}

impl Environment for Beach {
    fn height(&self, _x: f64, z: f64) -> f64 {
        (z * self.slope).clamp(-8.0, 4.0)
    }

    fn surface(&self, _x: f64, _z: f64) -> Surface {
        Surface {
            friction: 0.6,
            kind: SurfaceKind::Sand,
        }
    }

    fn water_level(&self, x: f64, z: f64, time: f64) -> Option<f64> {
        let level = self.waves.height(x, z, time);
        (self.height(x, z) < level).then_some(level)
    }

    fn highest_water(&self) -> f64 {
        self.waves.highest()
    }

    fn fluid(&self, point: DVec3, time: f64) -> Fluid {
        match self.water_level(point.x, point.z, time) {
            Some(level) if point.y < level => Fluid::water(self.waves.velocity(point, time)),
            _ => Fluid::STILL_AIR,
        }
    }
}

/// How far the nose is to the right of -z, in degrees.
fn heading(state: &VehicleState) -> f64 {
    let nose = state.rotation * DVec3::NEG_Z;
    nose.x.atan2(-nose.z).to_degrees()
}

/// The smallest turn from one heading to another, in degrees.
fn turn(from: f64, to: f64) -> f64 {
    (to - from + 540.0).rem_euclid(360.0) - 180.0
}

fn upright(state: &VehicleState) -> f64 {
    (state.rotation * DVec3::Y).y
}

/// One step with these pedals, steering for `course` in degrees.
fn drive(simulation: &mut Simulation, car: VehicleId, throttle: f64, course: f64) -> VehicleState {
    let state = simulation.state(car);
    let controls = Controls {
        throttle,
        steering: (0.04 * turn(heading(&state), course)).clamp(-1.0, 1.0),
        ..Controls::default()
    };
    simulation.set_controls(car, controls);
    simulation.step();
    let state = simulation.state(car);
    assert!(upright(&state) > 0.2, "turned over at {}", state.position);
    state
}

/// Drives until `there` holds, and says how many seconds it took.
fn until(
    simulation: &mut Simulation,
    car: VehicleId,
    course: f64,
    limit: f64,
    pedal: impl Fn(f64) -> f64,
    there: impl Fn(&VehicleState) -> bool,
) -> f64 {
    let start = simulation.time();
    loop {
        let state = simulation.state(car);
        let took = simulation.time() - start;
        if there(&state) {
            return took;
        }
        assert!(
            took < limit,
            "still at {} after {took:.0} s, {:.1} m/s",
            state.position,
            state.velocity.length()
        );
        let speed = state.velocity.with_y(0.0).length();
        drive(simulation, car, pedal(speed), course);
    }
}

/// Down the beach, out to sea, round, and back up to dry land. Returns the speed at sea.
fn there_and_back(beach: Beach) -> f64 {
    let mut simulation = Simulation::new(beach);
    let start = DVec3::new(0.0, beach.height(0.0, 25.0), 25.0);
    let car = simulation.spawn(config().vehicle(start, DQuat::IDENTITY));
    let afloat = -4.0 / beach.slope;
    let in_slowly = |speed: f64| if speed < 8.0 { 0.6 } else { 0.0 };
    until(&mut simulation, car, 0.0, 40.0, in_slowly, |s| {
        s.position.z < afloat
    });
    let wheels = &simulation.telemetry(car).wheels;
    assert!(wheels.iter().all(|w| w.contact.is_none()), "not afloat");
    for _ in 0..(15.0 / STEP) as usize {
        drive(&mut simulation, car, 1.0, 0.0);
    }
    let speed = simulation.state(car).velocity.with_y(0.0).length();
    until(
        &mut simulation,
        car,
        180.0,
        40.0,
        |_| 1.0,
        |s| turn(heading(s), 180.0).abs() < 10.0,
    );
    let ashore = |speed: f64| if speed < 9.0 { 1.0 } else { 0.0 };
    until(
        &mut simulation,
        car,
        180.0,
        90.0,
        |_| 1.0,
        |s| s.position.z > -1.0 / beach.slope,
    );
    let out = until(&mut simulation, car, 180.0, 15.0, ashore, |s| {
        s.position.z > 15.0
    });
    println!(
        "slope {}: {speed:.1} m/s at sea, out in {out:.1} s",
        beach.slope
    );
    assert!(simulation.telemetry(car).water.is_empty(), "still wet");
    speed
}

#[test]
fn it_is_a_car_that_lives_on_land() {
    let amphibian = VehicleConfig::from_toml(FILE).unwrap();
    assert!(matches!(amphibian, VehicleConfig::Car(_)));
    assert!(!amphibian.afloat() && amphibian.has_wheels());
    assert!(amphibian.hulls()[0].bow.is_some());
}

#[test]
fn a_propeller_without_a_hull_that_floats_is_refused_and_so_is_an_unsound_one() {
    let start = FILE.find("[buoyancy]").expect("a table");
    let end = FILE.find("[outboard]").expect("a table");
    let heavy = [&FILE[..start], &FILE[end..]].concat();
    let refused = |text: &str| CarConfig::from_toml(text).unwrap_err().to_string();
    assert!(refused(&heavy).contains("[buoyancy]"));
    let weak = FILE.replace("static_thrust = 4500.0", "static_thrust = 0.0");
    assert!(refused(&weak).contains("outboard"));
    let long = FILE.replace("length = 0.9", "length = 4.0");
    assert!(refused(&long).contains("bow"));
}

#[test]
fn it_goes_into_the_sea_and_comes_back_on_gentle_and_steep_beaches() {
    for slope in [0.05, 0.1, 0.3] {
        let waves = Waves::CALM;
        let speed = there_and_back(Beach { slope, waves });
        assert!(speed > 7.0, "{speed} m/s in calm water");
    }
}

#[test]
fn it_goes_into_the_sea_and_comes_back_in_waves() {
    for (height, towards) in [
        (0.3, DVec3::NEG_Z),
        (0.3, DVec3::X),
        (1.0, DVec3::NEG_Z),
        (1.0, DVec3::X),
    ] {
        for seed in 1..=2 {
            let waves = Waves::new(seed, height, towards);
            there_and_back(Beach { slope: 0.12, waves });
        }
    }
}

#[test]
fn on_the_road_it_is_a_quick_car_and_the_propeller_does_nothing() {
    let asphalt = Surface {
        friction: 1.0,
        kind: SurfaceKind::Asphalt,
    };
    let mut simulation = Simulation::new(PlaneWorld::flat(asphalt));
    let car = simulation.spawn(config().vehicle(DVec3::ZERO, DQuat::IDENTITY));
    let fast = 100.0 / 3.6;
    let took = until(
        &mut simulation,
        car,
        0.0,
        10.0,
        |_| 1.0,
        |s| s.velocity.length() > fast,
    );
    println!("100 km/h in {took:.1} s");
    assert!(took < 5.5, "100 km/h in {took} s");
    let engines = &simulation.telemetry(car).engines;
    assert_eq!(engines.len(), 2, "that of the car, then the outboard");
    assert!(engines[0].gear > 0 && engines[1].thrust == 0.0);
    // Round a bend at speed it does not spin.
    for _ in 0..(5.0 / STEP) as usize {
        let controls = Controls {
            throttle: 0.3,
            steering: 0.5,
            ..Controls::default()
        };
        simulation.set_controls(car, controls);
        simulation.step();
        let state = simulation.state(car);
        let local = state.rotation.inverse() * state.velocity;
        let slide = local.x.atan2(-local.z).to_degrees().abs();
        assert!(slide < 15.0 && upright(&state) > 0.9, "{slide} degrees");
    }
}

/// Out where it is deep.
fn afloat(waves: Waves) -> (Simulation, VehicleId) {
    let mut simulation = Simulation::new(SeaWorld { depth: 30.0, waves });
    let car = simulation.spawn(config().vehicle(DVec3::ZERO, DQuat::IDENTITY));
    (simulation, car)
}

/// Holds these controls. Gives how far it turned to the right, in degrees, and how far from where it points it went
/// on average.
fn hold(
    simulation: &mut Simulation,
    car: VehicleId,
    throttle: f64,
    steering: f64,
    seconds: f64,
) -> (f64, f64) {
    let controls = Controls {
        throttle,
        steering,
        ..Controls::default()
    };
    simulation.set_controls(car, controls);
    let (mut turned, mut slide) = (0.0, 0.0);
    let steps = (seconds / STEP) as usize;
    for _ in 0..steps {
        simulation.step();
        let state = simulation.state(car);
        turned -= state.angular_velocity.y.to_degrees() * STEP;
        let local = state.rotation.inverse() * state.velocity;
        slide += local.x.atan2(-local.z).to_degrees().abs() / steps as f64;
        assert!(upright(&state) > 0.8, "leans over at {}", state.position);
    }
    (turned, slide)
}

/// Without its fin it went on for 8 seconds, and then span round on the spot.
#[test]
fn afloat_it_answers_the_helm_at_once_and_does_not_spin() {
    for throttle in [1.0, 0.75, 0.5] {
        for side in [1.0, -1.0] {
            let (mut simulation, car) = afloat(Waves::CALM);
            hold(&mut simulation, car, throttle, 0.0, 15.0);
            let (first, _) = hold(&mut simulation, car, throttle, side, 3.0);
            hold(&mut simulation, car, throttle, side, 5.0);
            let (turned, slide) = hold(&mut simulation, car, throttle, side, 5.0);
            let state = simulation.state(car);
            let rate = side * turned / 5.0;
            let radius = state.velocity.length() / rate.to_radians();
            println!(
                "throttle {throttle}, helm {side}: {:.0} degrees in 3 s, then {rate:.0} each second, \
                 radius {radius:.0} m, sliding {slide:.0}",
                side * first
            );
            assert!(side * first > 40.0, "{first} degrees in 3 s");
            assert!((15.0..40.0).contains(&rate), "{rate} degrees per second");
            assert!(slide < 25.0, "it slides by {slide} degrees");
            // And goes straight on when the helm is let go.
            hold(&mut simulation, car, throttle, 0.0, 3.0);
            let (still, _) = hold(&mut simulation, car, throttle, 0.0, 2.0);
            assert!(still.abs() < 3.0, "it goes on turning: {still} degrees");
        }
    }
}

#[test]
fn it_answers_the_helm_in_waves_too() {
    for height in [0.3, 1.0] {
        for towards in [DVec3::X, DVec3::Z, DVec3::NEG_Z] {
            for seed in 1..=3 {
                for side in [1.0, -1.0] {
                    let (mut simulation, car) = afloat(Waves::new(seed, height, towards));
                    hold(&mut simulation, car, 1.0, 0.0, 8.0);
                    let (turned, slide) = hold(&mut simulation, car, 1.0, side, 10.0);
                    let rate = side * turned / 10.0;
                    assert!(
                        (15.0..45.0).contains(&rate) && slide < 30.0,
                        "waves of {height} m: {rate} degrees per second, sliding {slide}"
                    );
                }
            }
        }
    }
}

#[test]
fn fins_need_water_and_only_the_helm_moves_them() {
    let refused = |text: &str| CarConfig::from_toml(text).unwrap_err().to_string();
    let table = |text: &str, from: &str, to: &str| {
        let start = text.find(from).expect("a table");
        start..start + text[start..].find(to).expect("what follows")
    };
    let fins = &FILE[table(FILE, "# The fin under", "# What holds")];
    let road = include_str!("../../../assets/vehicles/car.toml");
    let mut dry = format!("{road}\n{fins}");
    assert!(CarConfig::from_toml(&dry).is_ok(), "that one floats");
    dry.replace_range(table(road, "[buoyancy]", "\n["), "");
    assert!(refused(&dry).contains("[buoyancy]"), "{}", refused(&dry));
    let flying = FILE.replace("control = \"helm\"", "control = \"rudder\"");
    assert!(refused(&flying).contains("helm"), "{}", refused(&flying));
}

#[test]
fn afloat_the_brake_stops_it_and_reverse_takes_it_astern() {
    let beach = Beach {
        slope: 0.12,
        waves: Waves::CALM,
    };
    let mut simulation = Simulation::new(beach);
    // Out where it is deep, a little above the water.
    let car = simulation.spawn(config().vehicle(DVec3::new(0.0, 0.0, -100.0), DQuat::IDENTITY));
    let ahead = |simulation: &mut Simulation, controls: Controls, seconds: f64| {
        simulation.set_controls(car, controls);
        for _ in 0..(seconds / STEP) as usize {
            simulation.step();
        }
        -simulation.state(car).velocity.z
    };
    let pedal = |throttle: f64, brake: f64, reverse: bool| Controls {
        throttle,
        brake,
        reverse,
        ..Controls::default()
    };
    assert!(ahead(&mut simulation, pedal(1.0, 0.0, false), 15.0) > 7.0);
    assert!(ahead(&mut simulation, pedal(0.0, 1.0, false), 4.0) < 2.0);
    let astern = ahead(&mut simulation, pedal(1.0, 0.0, true), 10.0);
    assert!(astern < -1.0, "{astern} m/s ahead");
}
