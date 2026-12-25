//! The motorboat: how it sits, runs, turns and backs.

use triphibian_sim::{
    BoatConfig, Controls, DQuat, DVec3, GRAVITY, PlaneWorld, STEP, SeaWorld, Simulation, Surface,
    SurfaceKind, VehicleConfig, VehicleId, VehicleState, Waves,
};

/// Depth of the hull below a calm surface at rest, in metres.
const DRAFT: f64 = 0.2;

fn launch(waves: Waves) -> (Simulation, VehicleId) {
    launch_of(&BoatConfig::standard(), waves)
}

fn launch_of(config: &BoatConfig, waves: Waves) -> (Simulation, VehicleId) {
    let mut simulation = Simulation::new(SeaWorld { depth: 30.0, waves });
    let boat = simulation.spawn(config.vehicle(DVec3::ZERO, DQuat::IDENTITY));
    (simulation, boat)
}

fn drive(simulation: &mut Simulation, boat: VehicleId, controls: Controls, seconds: f64) {
    simulation.set_controls(boat, controls);
    for _ in 0..(seconds / STEP).round() as usize {
        simulation.step();
    }
}

fn gas(steering: f64) -> Controls {
    Controls {
        throttle: 1.0,
        steering,
        ..Controls::default()
    }
}

/// Speed along the water in m/s.
fn speed(state: &VehicleState) -> f64 {
    state.velocity.with_y(0.0).length()
}

/// Lean in degrees, above zero with the right side down.
fn lean(state: &VehicleState) -> f64 {
    (-(state.rotation * DVec3::X).y).asin().to_degrees()
}

#[test]
fn at_rest_it_floats_level() {
    let (mut simulation, boat) = launch(Waves::CALM);
    drive(&mut simulation, boat, Controls::default(), 20.0);
    let state = simulation.state(boat);
    let sunk = 0.45 - state.position.y;
    assert!((sunk - DRAFT).abs() < 0.1 * DRAFT, "{sunk} m deep");
    let nose = (state.rotation * DVec3::NEG_Z).y.asin().to_degrees();
    assert!(
        nose.abs() < 6.0 && lean(&state).abs() < 6.0,
        "nose {nose} degrees"
    );
    assert!(state.velocity.length() < 0.1, "{}", state.velocity);
}

#[test]
fn at_full_throttle_it_planes() {
    let (mut simulation, boat) = launch(Waves::CALM);
    drive(&mut simulation, boat, Controls::default(), 2.0);
    let rest = simulation.state(boat).position.y;
    drive(&mut simulation, boat, gas(0.0), 15.0);
    let state = simulation.state(boat);
    println!(
        "top speed {} m/s, up {} m",
        speed(&state),
        state.position.y - rest
    );
    assert!(
        (14.0..19.0).contains(&speed(&state)),
        "{} m/s",
        speed(&state)
    );
    assert!(
        state.position.y - rest > 0.1,
        "{} m up",
        state.position.y - rest
    );
}

/// Full helm from top speed to the given side: the state after six seconds and the radius of the
/// circle then.
fn turn(steering: f64) -> (VehicleState, f64) {
    let (mut simulation, boat) = launch(Waves::CALM);
    drive(&mut simulation, boat, gas(0.0), 12.0);
    drive(&mut simulation, boat, gas(steering), 6.0);
    let state = simulation.state(boat);
    let radius = speed(&state) / state.angular_velocity.y.abs();
    (state, radius)
}

#[test]
fn the_helm_turns_it_and_it_leans_into_the_turn() {
    for steering in [1.0, -1.0] {
        let (state, radius) = turn(steering);
        println!(
            "helm {steering}: {} m/s, radius {radius} m, leans {}",
            speed(&state),
            lean(&state)
        );
        // Turning right is a negative rate about the upward axis.
        assert!(
            state.angular_velocity.y * steering < -0.1,
            "{}",
            state.angular_velocity
        );
        assert!(
            lean(&state) * steering > 1.0,
            "leans {} degrees",
            lean(&state)
        );
        assert!((8.0..25.0).contains(&radius), "radius {radius} m");
    }
}

/// Full helm to both sides from top speed, for waves coming from ahead, abeam and astern: the
/// largest tilt in degrees and the largest acceleration in g.
fn worst_turns(height: f64, towards: DVec3) -> (f64, f64) {
    let (mut tilt, mut jolt) = (0.0_f64, 0.0_f64);
    for seed in 1..=8 {
        for steering in [1.0, -1.0] {
            let (mut simulation, boat) = launch(Waves::new(seed, height, towards));
            for (steering, seconds) in [(0.0, 8.0), (steering, 10.0)] {
                simulation.set_controls(boat, gas(steering));
                for _ in 0..(seconds / STEP) as usize {
                    let before = simulation.state(boat).velocity;
                    simulation.step();
                    let state = simulation.state(boat);
                    let up = (state.rotation * DVec3::Y).y.clamp(-1.0, 1.0);
                    tilt = tilt.max(up.acos().to_degrees());
                    jolt = jolt.max((state.velocity - before).length() / STEP / GRAVITY);
                }
            }
        }
    }
    println!("waves of {height} m towards {towards}: tilt {tilt:.0} degrees, {jolt:.1} g");
    (tilt, jolt)
}

/// It must not capsize, nor be thrown about: a bow that looks down made it jump off the waves at
/// more than 20 g and roll over.
fn takes_the_waves(towards: DVec3) {
    for height in [0.5, 1.0] {
        let (tilt, jolt) = worst_turns(height, towards);
        assert!(tilt < 60.0, "{tilt} degrees over");
        assert!(jolt < 12.0, "{jolt} g");
    }
}

#[test]
fn full_helm_in_waves_from_ahead_does_not_capsize_it() {
    takes_the_waves(DVec3::Z);
}

#[test]
fn full_helm_in_waves_on_the_beam_does_not_capsize_it() {
    takes_the_waves(DVec3::X);
}

#[test]
fn full_helm_in_waves_from_astern_does_not_capsize_it() {
    takes_the_waves(DVec3::NEG_Z);
}

#[test]
fn it_backs_up() {
    let (mut simulation, boat) = launch(Waves::CALM);
    let astern = Controls {
        throttle: 1.0,
        reverse: true,
        ..Controls::default()
    };
    drive(&mut simulation, boat, astern, 5.0);
    let state = simulation.state(boat);
    // The nose points towards -z, so astern is towards +z.
    assert!(state.velocity.z > 1.0, "{}", state.velocity);
    assert_eq!(simulation.telemetry(boat).engines[0].gear, -1);
}

#[test]
fn out_of_the_water_it_has_no_thrust() {
    let grass = Surface {
        friction: 1.0,
        kind: SurfaceKind::Grass,
    };
    let mut simulation = Simulation::new(PlaneWorld::flat(grass));
    let spec = BoatConfig::standard().vehicle(DVec3::Y * 5.0, DQuat::IDENTITY);
    let boat = simulation.spawn(spec);
    drive(&mut simulation, boat, gas(0.0), 0.5);
    assert_eq!(simulation.telemetry(boat).engines[0].thrust, 0.0);
}

#[test]
fn a_file_with_an_outboard_is_a_boat() {
    let file = include_str!("../../../assets/vehicles/boat.toml");
    assert!(matches!(
        VehicleConfig::from_toml(file),
        Ok(VehicleConfig::Boat(_))
    ));
    // Too heavy for its hull.
    let heavy = file.replace("mass = 900.0", "mass = 9000.0");
    assert!(BoatConfig::from_toml(&heavy).is_err());
}

/// The trawler is only a file: the same models with other numbers. It stays in the water where the
/// motorboat rises onto it.
#[test]
fn the_trawler_sits_deep_goes_slowly_and_rides_out_big_waves() {
    let file = include_str!("../../../assets/vehicles/trawler.toml");
    let config = BoatConfig::from_toml(file).expect("the shipped trawler is valid");
    let (mut simulation, boat) = launch_of(&config, Waves::CALM);
    drive(&mut simulation, boat, Controls::default(), 20.0);
    let rest = simulation.state(boat);
    assert!((rest.position.y - config.ride_height()).abs() < 0.03);
    let nose = (rest.rotation * DVec3::NEG_Z).y.asin().to_degrees();
    assert!(nose.abs() < 2.0 && lean(&rest).abs() < 0.5, "nose {nose}");

    drive(&mut simulation, boat, gas(0.0), 15.0);
    let state = simulation.state(boat);
    let up = state.position.y - rest.position.y;
    println!("top speed {} m/s, up {up} m", speed(&state));
    assert!((4.0..6.0).contains(&speed(&state)), "{}", speed(&state));
    assert!(up < 0.1, "{up} m up");

    let mut tilt = 0.0_f64;
    for towards in [DVec3::X, DVec3::Z, DVec3::NEG_Z] {
        for steering in [1.0, -1.0] {
            let (mut simulation, boat) = launch_of(&config, Waves::new(3, 2.0, towards));
            for (steering, tenths) in [(0.0, 80), (steering, 100)] {
                for _ in 0..tenths {
                    drive(&mut simulation, boat, gas(steering), 0.1);
                    let up = (simulation.state(boat).rotation * DVec3::Y).y;
                    tilt = tilt.max(up.clamp(-1.0, 1.0).acos().to_degrees());
                }
            }
        }
    }
    println!("in waves of 2 m it tilts by {tilt:.0} degrees at most");
    assert!(tilt < 30.0, "{tilt} degrees");
}
