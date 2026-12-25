//! The seaplane: how it sits on the water, leaves it, comes back to it and steers on it.

use triphibian_sim::{
    Controls, DQuat, DVec3, PlaneConfig, STEP, SeaWorld, Simulation, VehicleConfig, VehicleId,
    VehicleState, Waves,
};

const FILE: &str = include_str!("../../../assets/vehicles/seaplane.toml");

fn config() -> PlaneConfig {
    PlaneConfig::from_toml(FILE).expect("the shipped seaplane is valid")
}

/// On the water at the origin, heading towards -z.
fn launch(waves: Waves) -> (Simulation, VehicleId) {
    let mut simulation = Simulation::new(SeaWorld { depth: 30.0, waves });
    let plane = simulation.spawn(config().vehicle(DVec3::ZERO, DQuat::IDENTITY));
    (simulation, plane)
}

fn run(simulation: &mut Simulation, seconds: f64, mut each: impl FnMut(&mut Simulation)) {
    for _ in 0..(seconds / STEP).round() as usize {
        each(simulation);
        simulation.step();
    }
}

/// Nose up, lean to the right and heading to the right of -z, in degrees.
fn attitude(state: &VehicleState) -> (f64, f64, f64) {
    let nose = state.rotation * DVec3::NEG_Z;
    let right = state.rotation * DVec3::X;
    (
        nose.y.asin().to_degrees(),
        (-right.y).asin().to_degrees(),
        nose.x.atan2(-nose.z).to_degrees(),
    )
}

/// What a pilot does who holds the nose at `pitch` degrees, the wings level and the course.
fn hold(state: &VehicleState, throttle: f64, pitch: f64) -> Controls {
    let (nose, lean, heading) = attitude(state);
    let turning = state.rotation.inverse() * state.angular_velocity;
    let limit = |v: f64| v.clamp(-1.0, 1.0);
    Controls {
        throttle,
        pitch: limit(0.12 * (pitch - nose) - 0.8 * turning.x),
        roll: limit(-0.05 * lean + 0.3 * turning.z),
        yaw: limit(-0.05 * heading + 0.5 * turning.y),
        ..Controls::default()
    }
}

fn is_dry(simulation: &Simulation, plane: VehicleId) -> bool {
    simulation.telemetry(plane).water.is_empty()
}

fn capsized(state: &VehicleState) -> bool {
    let (nose, lean, _) = attitude(state);
    nose.abs() > 75.0 || lean.abs() > 80.0
}

/// Settles, opens the throttle for a minute, and says after how many seconds the plane touched the
/// water for the last time: from the top of a wave it hops for a few seconds before it can fly.
/// `stick` replaces the pilot's hand on the elevator while on the water.
fn take_off(waves: Waves, stick: Option<f64>) -> f64 {
    let (mut simulation, plane) = launch(waves);
    run(&mut simulation, 6.0, |_| {});
    let start = simulation.time();
    let mut last = start;
    run(&mut simulation, 60.0, |simulation| {
        let state = simulation.state(plane);
        let time = simulation.time();
        assert!(!capsized(&state), "over at {time:.1} s in {waves:?}");
        if !is_dry(simulation, plane) {
            last = time;
        }
        let on_the_water = time - last < 1.0;
        let mut controls = hold(&state, 1.0, if on_the_water { 7.0 } else { 4.0 });
        if let Some(stick) = stick.filter(|_| on_the_water) {
            controls.pitch = stick;
        }
        simulation.set_controls(plane, controls);
    });
    let height = simulation.state(plane).position.y;
    assert!(height > 30.0, "only {height} m high after a minute");
    last - start
}

#[test]
fn it_is_an_aircraft_that_lives_on_the_water() {
    let seaplane = VehicleConfig::from_toml(FILE).unwrap();
    assert!(matches!(seaplane, VehicleConfig::Plane(_)));
    assert!(seaplane.afloat() && !seaplane.has_wheels());
    assert_eq!(seaplane.hulls().len(), 2);
    let plane = VehicleConfig::Plane(PlaneConfig::standard());
    assert!(!plane.afloat() && plane.has_wheels());
    assert_eq!(plane.hulls().len(), 1);
}

#[test]
fn files_that_make_no_sense_are_refused() {
    let without = |from: &str, to: &str| {
        let (start, end) = (FILE.find(from).unwrap(), FILE.find(to).unwrap());
        PlaneConfig::from_toml(&format!("{}{}", &FILE[..start], &FILE[end..]))
    };
    let neither = without("[floats]", "# Wing:").unwrap_err().to_string();
    assert!(neither.contains("landing gear or floats"), "{neither}");
    let wheel = format!("{FILE}\n[wheel]\nradius = 0.2\ninertia = 0.1\n");
    assert!(PlaneConfig::from_toml(&wheel).is_err());
    let both = FILE.replace(
        "effectiveness = 1.0",
        "effectiveness = 1.0\nmirrored = true",
    );
    let both = PlaneConfig::from_toml(&both).unwrap_err().to_string();
    assert!(both.contains("mirrored rudder"), "{both}");
}

#[test]
fn at_rest_it_floats_level_with_its_nose_a_little_up() {
    let (mut simulation, plane) = launch(Waves::CALM);
    run(&mut simulation, 20.0, |_| {});
    let state = simulation.state(plane);
    let (nose, lean, _) = attitude(&state);
    println!(
        "nose {nose} degrees, centre at {}, expected {}",
        state.position.y,
        config().ride_height()
    );
    assert!((2.0..6.0).contains(&nose), "nose {nose} degrees");
    assert!(lean.abs() < 1.0, "lean {lean} degrees");
    assert!(state.velocity.length() < 0.1, "{}", state.velocity);
    assert!((state.position.y - config().ride_height()).abs() < 0.08);
}

#[test]
fn it_takes_off_from_a_calm_sea() {
    for stick in [None, Some(1.0)] {
        let off = take_off(Waves::CALM, stick);
        println!("stick {stick:?}: off after {off:.1} s");
        assert!((10.0..30.0).contains(&off), "{off} s");
    }
}

#[test]
fn it_takes_off_among_waves() {
    std::thread::scope(|scope| {
        for height in [0.3, 0.6] {
            for seed in 1..=4 {
                scope.spawn(move || {
                    let off = take_off(Waves::new(seed, height, DVec3::Z), None);
                    println!("{height} m, sea {seed}: off after {off:.1} s");
                    assert!(off < 35.0, "{off} s, {height} m, sea {seed}");
                });
            }
        }
    });
}

/// Comes down from 25 m, raises the nose near the water and closes the throttle.
fn land(waves: Waves) {
    let mut simulation = Simulation::new(SeaWorld { depth: 30.0, waves });
    let mut spec = config().vehicle(DVec3::Y * 25.0, DQuat::IDENTITY);
    spec.velocity = DVec3::NEG_Z * 38.0;
    let floating = spec.position.y - 25.0;
    let plane = simulation.spawn(spec);
    let mut touched = false;
    run(&mut simulation, 50.0, |simulation| {
        let state = simulation.state(plane);
        assert!(!capsized(&state), "over on landing in {waves:?}");
        touched |= !is_dry(simulation, plane);
        let controls = if state.position.y - floating > 5.0 {
            hold(&state, 0.35, -1.5)
        } else {
            hold(&state, 0.0, 6.0)
        };
        simulation.set_controls(plane, controls);
    });
    let speed = simulation.state(plane).velocity.length();
    assert!(
        touched && speed < 3.0,
        "{speed} m/s at the end in {waves:?}"
    );
}

#[test]
fn it_lands_on_a_calm_sea_and_among_waves() {
    std::thread::scope(|scope| {
        scope.spawn(|| land(Waves::CALM));
        for height in [0.3, 0.6] {
            for seed in 1..=4 {
                scope.spawn(move || land(Waves::new(seed, height, DVec3::Z)));
            }
        }
    });
}

#[test]
fn the_rudders_in_the_water_turn_it() {
    for side in [1.0, -1.0] {
        let (mut simulation, plane) = launch(Waves::CALM);
        let taxi = Controls {
            throttle: 0.25,
            yaw: side,
            ..Controls::default()
        };
        simulation.set_controls(plane, taxi);
        run(&mut simulation, 25.0, |_| {});
        let state = simulation.state(plane);
        // Turning right is negative about the vertical.
        let rate = -side * state.angular_velocity.y;
        let radius = state.velocity.length() / rate;
        println!("{} degrees/s, radius {radius} m", rate.to_degrees());
        assert!((5.0..25.0).contains(&radius), "radius {radius} m");
    }
}

#[test]
fn high_waves_on_the_beam_do_not_turn_it_over() {
    let (mut simulation, plane) = launch(Waves::new(3, 2.0, DVec3::X));
    let mut most = 0.0_f64;
    run(&mut simulation, 60.0, |simulation| {
        most = most.max(attitude(&simulation.state(plane)).1.abs());
    });
    println!("lean up to {most} degrees");
    assert!(most < 30.0, "{most} degrees");
}
