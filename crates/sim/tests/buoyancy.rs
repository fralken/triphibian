//! Boxes floating, righting themselves, capsizing and sinking on an open sea.

use triphibian_sim::{
    Buoyancy, BuoyancyConfig, DQuat, DVec3, GRAVITY, PlaneWorld, STEP, SeaWorld, Simulation,
    Surface, SurfaceKind, VehicleConfig, VehicleId, VehicleSpec, WATER_DENSITY, Waves,
};

const CONFIG: BuoyancyConfig = BuoyancyConfig {
    share: 1.0,
    cells: [3, 2, 5],
    damping: 0.3,
};

/// Half sizes of a flat box, 1.8 m wide, 0.7 m high and 4 m long, of 1000 kg.
const FLAT: DVec3 = DVec3::new(0.9, 0.35, 2.0);
const MASS: f64 = 1000.0;

/// How deep the flat box sits: the water it displaces weighs as much as it does.
fn draft() -> f64 {
    MASS / (WATER_DENSITY * 4.0 * FLAT.x * FLAT.z)
}

/// The height of the centre of the flat box when it floats on a flat sea.
fn floating() -> f64 {
    FLAT.y - draft()
}

fn sea(depth: f64, waves: Waves) -> Simulation {
    Simulation::new(SeaWorld { depth, waves })
}

fn drop_box(
    simulation: &mut Simulation,
    half: DVec3,
    mass: f64,
    position: DVec3,
    rotation: DQuat,
) -> VehicleId {
    let mut spec = VehicleSpec::cuboid(half, mass);
    spec.position = position;
    spec.rotation = rotation;
    spec.models = vec![Box::new(Buoyancy::new(half, &CONFIG))];
    simulation.spawn(spec)
}

fn run(simulation: &mut Simulation, seconds: f64) {
    for _ in 0..(seconds / STEP).round() as usize {
        simulation.step();
    }
}

#[test]
fn a_box_floats_as_deep_as_the_water_it_displaces_weighs() {
    let mut simulation = sea(20.0, Waves::CALM);
    let start = DVec3::new(0.0, floating() + 0.1, 0.0);
    let hull = drop_box(&mut simulation, FLAT, MASS, start, DQuat::IDENTITY);
    run(&mut simulation, 15.0);
    let sunk = FLAT.y - simulation.state(hull).position.y;
    assert!(
        (sunk - draft()).abs() < 0.01 * draft(),
        "{sunk} m instead of {} m",
        draft()
    );
    let force: DVec3 = simulation
        .telemetry(hull)
        .water
        .iter()
        .map(|c| c.force)
        .sum();
    assert!(
        (force.y - MASS * GRAVITY).abs() < 0.01 * MASS * GRAVITY,
        "{force}"
    );
    assert_eq!((force.x, force.z), (0.0, 0.0));
}

#[test]
fn a_heeled_box_rights_itself() {
    let mut simulation = sea(20.0, Waves::CALM);
    let heel = DQuat::from_rotation_z(20.0_f64.to_radians());
    let start = DVec3::new(0.0, floating(), 0.0);
    let hull = drop_box(&mut simulation, FLAT, MASS, start, heel);
    run(&mut simulation, 20.0);
    let up = simulation.state(hull).rotation * DVec3::Y;
    assert!(up.y > 2.0_f64.to_radians().cos(), "{up}");
}

/// Twice as high as wide, and sunk halfway: the middle of the water plane is below the centre of
/// mass, so upright is not where it can stay.
#[test]
fn a_tall_box_capsizes() {
    let mut simulation = sea(20.0, Waves::CALM);
    let tall = DVec3::new(0.5, 1.0, 0.5);
    let heel = DQuat::from_rotation_z(3.0_f64.to_radians());
    let hull = drop_box(&mut simulation, tall, MASS, DVec3::ZERO, heel);
    run(&mut simulation, 30.0);
    let up = simulation.state(hull).rotation * DVec3::Y;
    assert!(up.y.abs() < 0.5, "still standing: {up}");
}

#[test]
fn a_box_denser_than_water_sinks_to_the_bed() {
    let mut simulation = sea(3.0, Waves::CALM);
    let cube = DVec3::splat(0.5);
    let hull = drop_box(&mut simulation, cube, 1200.0, DVec3::ZERO, DQuat::IDENTITY);
    run(&mut simulation, 30.0);
    let height = simulation.state(hull).position.y;
    assert!((height + 2.5).abs() < 0.05, "at {height} m");
}

#[test]
fn the_bobbing_of_a_dropped_box_dies() {
    let mut simulation = sea(20.0, Waves::CALM);
    let start = DVec3::new(0.0, floating() + 0.5, 0.0);
    let hull = drop_box(&mut simulation, FLAT, MASS, start, DQuat::IDENTITY);
    run(&mut simulation, 10.0);
    let speed = simulation.state(hull).velocity.length();
    assert!(speed < 0.01, "{speed} m/s");
}

#[test]
fn nothing_happens_above_the_water_or_without_it() {
    let above = DVec3::new(0.0, 5.0, 0.0);
    let land = Surface {
        friction: 1.0,
        kind: SurfaceKind::Grass,
    };
    for mut simulation in [
        sea(20.0, Waves::new(1, 2.0, DVec3::X)),
        Simulation::new(PlaneWorld::flat(land)),
    ] {
        let hull = drop_box(&mut simulation, FLAT, MASS, above, DQuat::IDENTITY);
        simulation.step();
        assert!(simulation.telemetry(hull).water.is_empty());
        let fall = simulation.state(hull).velocity.y;
        assert!((fall + GRAVITY * STEP).abs() < 1e-9, "{fall}");
    }
}

#[test]
fn a_box_rides_the_waves() {
    let waves = Waves::new(42, 0.5, DVec3::X);
    let mut simulation = sea(20.0, waves);
    let start = DVec3::new(0.0, floating(), 0.0);
    let hull = drop_box(&mut simulation, FLAT, MASS, start, DQuat::IDENTITY);
    let (mut error, mut steps) = (0.0, 0);
    for _ in 0..(60.0 / STEP) as usize {
        simulation.step();
        let state = simulation.state(hull);
        assert!(state.position.is_finite() && state.angular_velocity.length() < 10.0);
        let surface = waves.height(state.position.x, state.position.z, simulation.time());
        error += (state.position.y - surface - floating()).abs();
        steps += 1;
    }
    let mean = error / f64::from(steps);
    assert!(mean < 0.1, "{mean} m from the draft of a flat sea");
}

const CAR: &str = include_str!("../../../assets/vehicles/car.toml");
const PLANE: &str = include_str!("../../../assets/vehicles/plane.toml");

/// Left on a calm sea for half a minute: the depth of the hull in the water, and which way is up.
fn left_on_the_sea(file: &str) -> (f64, DVec3) {
    let config = VehicleConfig::from_toml(file).expect("the shipped vehicle is valid");
    let half = DVec3::from_array(config.half_extents());
    let mut simulation = sea(20.0, Waves::CALM);
    // Put with the bottom of the hull just above the surface.
    let mut spec = config.vehicle(DVec3::ZERO, DQuat::IDENTITY);
    spec.position = DVec3::new(0.0, half.y + 0.05, 0.0);
    let vehicle = simulation.spawn(spec);
    run(&mut simulation, 30.0);
    let state = simulation.state(vehicle);
    assert!(
        state.velocity.length() < 0.05,
        "still moving: {}",
        state.velocity
    );
    (half.y - state.position.y, state.rotation * DVec3::Y)
}

#[test]
fn the_car_floats_upright() {
    let (sunk, up) = left_on_the_sea(CAR);
    assert!((sunk - 0.52).abs() < 0.052, "{sunk} m deep");
    assert!(up.y > 5.0_f64.to_radians().cos(), "{up}");
}

#[test]
fn the_plane_floats_upright() {
    let (sunk, up) = left_on_the_sea(PLANE);
    assert!((sunk - 0.55).abs() < 0.055, "{sunk} m deep");
    assert!(up.y > 5.0_f64.to_radians().cos(), "{up}");
}

#[test]
fn a_vehicle_file_without_buoyancy_still_loads() {
    for file in [CAR, PLANE] {
        let (before, after) = file.split_once("[buoyancy]").expect("it has the table");
        let (_, after) = after.split_once("[engine]").expect("the engine follows it");
        let without = format!("{before}[engine]{after}");
        assert!(VehicleConfig::from_toml(&without).is_ok());
    }
}
