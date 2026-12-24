//! Boxes floating, righting themselves, capsizing and sinking on an open sea.

use triphibian_sim::{
    BuoyancyConfig, DQuat, DVec3, Floating, GRAVITY, PlaneWorld, STEP, SeaWorld, Simulation,
    Surface, SurfaceKind, VehicleConfig, VehicleId, VehicleSpec, WATER_DENSITY, Waves,
};

const CONFIG: BuoyancyConfig = BuoyancyConfig {
    share: 1.0,
    cells: [3, 2, 5],
    damping: 0.3,
    deadrise: 0.0,
    skin: 0.004,
    bow: None,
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
    spec.models = vec![Box::new(Floating::new(half, &CONFIG))];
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
    assert!(force.x.abs() < 1e-6 && force.z.abs() < 1e-6, "{force}");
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

/// Puts the flat box afloat, moving at `velocity`, on a calm sea.
fn pushed(velocity: DVec3, config: &BuoyancyConfig) -> (Simulation, VehicleId) {
    let mut simulation = sea(20.0, Waves::CALM);
    let mut spec = VehicleSpec::cuboid(FLAT, MASS);
    spec.position = DVec3::new(0.0, floating(), 0.0);
    spec.velocity = velocity;
    spec.models = vec![Box::new(Floating::new(FLAT, config))];
    let hull = simulation.spawn(spec);
    (simulation, hull)
}

/// Pushed along `direction` at 5 m/s: the distance covered in ten seconds and the final speed.
/// Fails if the water ever turns the hull back.
fn glide(direction: DVec3) -> (f64, f64) {
    let (mut simulation, hull) = pushed(direction * 5.0, &CONFIG);
    for _ in 0..(10.0 / STEP) as usize {
        simulation.step();
        let along = simulation.state(hull).velocity.dot(direction);
        assert!(along > -0.05, "turned back at {along} m/s");
    }
    let state = simulation.state(hull);
    (state.position.dot(direction), state.velocity.length())
}

#[test]
fn the_water_stops_a_pushed_box_sideways_sooner_than_lengthways() {
    let (ahead, ahead_speed) = glide(DVec3::NEG_Z);
    let (aside, aside_speed) = glide(DVec3::X);
    assert!(
        ahead_speed < 1.0 && aside_speed < 1.0,
        "{ahead_speed} {aside_speed}"
    );
    assert!(
        aside < 0.8 * ahead,
        "{aside} m sideways, {ahead} m lengthways"
    );
}

/// Kinetic energy of the flat box, and the potential energy of its weight and of the water its
/// cells have pushed out of the way.
fn energy(simulation: &Simulation, hull: VehicleId) -> f64 {
    let state = simulation.state(hull);
    let spin = state.rotation.inverse() * state.angular_velocity;
    let square = FLAT * FLAT;
    let inertia = DVec3::new(
        square.y + square.z,
        square.x + square.z,
        square.x + square.y,
    ) * MASS
        / 3.0;
    let [across, up, along] = CONFIG.cells;
    let half = FLAT / DVec3::new(across as f64, up as f64, along as f64);
    let lift = WATER_DENSITY * GRAVITY * 8.0 * half.x * half.y * half.z * CONFIG.share;
    let h = (state.rotation * DVec3::X).y.abs() * half.x
        + (state.rotation * DVec3::Y).y.abs() * half.y
        + (state.rotation * DVec3::Z).y.abs() * half.z;
    let mut total = 0.5 * MASS * state.velocity.length_squared()
        + 0.5 * spin.dot(inertia * spin)
        + MASS * GRAVITY * state.position.y;
    for i in 0..across {
        for j in 0..up {
            for k in 0..along {
                let index = DVec3::new(i as f64, j as f64, k as f64);
                let centre = half * (2.0 * index + DVec3::ONE) - FLAT;
                let depth = -(state.position + state.rotation * centre).y;
                total += lift
                    * if depth >= h {
                        depth
                    } else {
                        (depth + h).max(0.0).powi(2) / (4.0 * h)
                    };
            }
        }
    }
    total
}

#[test]
fn a_hard_arrival_on_the_water_gains_no_energy() {
    for (start, velocity, heel) in [
        (DVec3::new(0.0, 10.0, 0.0), DVec3::ZERO, 0.2),
        (
            DVec3::new(0.0, 1.0, 0.0),
            DVec3::new(0.0, -3.0, -60.0),
            0.05,
        ),
    ] {
        let (mut simulation, hull) = pushed(velocity, &CONFIG);
        simulation.place(hull, start, DQuat::from_rotation_x(heel));
        simulation.set_velocity(hull, velocity);
        let (mut wet, mut previous, mut worst) = (false, 0.0, 0.0_f64);
        let first = energy(&simulation, hull);
        for _ in 0..(10.0 / STEP) as usize {
            simulation.step();
            let now = energy(&simulation, hull);
            assert!(now.is_finite());
            if wet {
                worst = worst.max(now - previous);
            }
            wet |= !simulation.telemetry(hull).water.is_empty();
            previous = now;
        }
        println!("energy {first:.0} -> {previous:.0}, largest rise in a step {worst:.1} J");
        assert!(worst < 0.001 * first, "rose by {worst} J in a step");
        assert!(previous < 0.5 * first);
    }
}

#[test]
fn a_box_on_the_face_of_a_wave_starts_down_it() {
    let waves = Waves::new(42, 4.0, DVec3::X);
    let slope = |x: f64| (waves.height(x + 0.5, 0.0, 0.0) - waves.height(x - 0.5, 0.0, 0.0)) / 1.0;
    // The steepest place in the first 200 m.
    let x = (0..400)
        .map(|i| f64::from(i) * 0.5)
        .max_by(|&a, &b| slope(a).abs().total_cmp(&slope(b).abs()))
        .expect("there are places");
    let mut simulation = sea(30.0, waves);
    let start = DVec3::new(x, waves.height(x, 0.0, 0.0) + floating(), 0.0);
    let tilt = DQuat::from_rotation_z(slope(x).atan());
    let hull = drop_box(&mut simulation, FLAT, MASS, start, tilt);
    run(&mut simulation, 0.5);
    let downhill = -slope(x).signum();
    let speed = simulation.state(hull).velocity.x * downhill;
    assert!(speed > 0.1, "{speed} m/s down a slope of {}", slope(x));
}

#[test]
fn a_v_bottom_leans_away_from_the_side_it_is_pushed_to() {
    let lean = |deadrise: f64| {
        let config = BuoyancyConfig { deadrise, ..CONFIG };
        let (mut simulation, hull) = pushed(DVec3::X * 5.0, &config);
        run(&mut simulation, 0.3);
        // Above zero when the right side, the one in front, has risen.
        (simulation.state(hull).rotation * DVec3::X).y
    };
    let (flat, vee) = (lean(0.0), lean(20.0));
    println!("flat {flat}, vee {vee}");
    assert!(vee > 0.01 && vee > flat, "flat {flat}, vee {vee}");
}

/// So light for its size that the forces on its faces would, unlimited, throw it back out of the
/// water faster than it came.
#[test]
fn a_very_light_box_thrown_in_is_only_slowed() {
    let mut simulation = sea(20.0, Waves::CALM);
    let mut spec = VehicleSpec::cuboid(FLAT, 10.0);
    spec.position = DVec3::new(0.0, floating(), 0.0);
    spec.velocity = DVec3::new(0.0, 0.0, -60.0);
    spec.models = vec![Box::new(Floating::new(FLAT, &CONFIG))];
    let hull = simulation.spawn(spec);
    for _ in 0..(2.0 / STEP) as usize {
        simulation.step();
        let velocity = simulation.state(hull).velocity;
        assert!(
            velocity.is_finite() && velocity.length() < 60.0,
            "{velocity}"
        );
    }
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

/// Arrives on a calm sea at `speed`, nose pitched by `pitch`, and is left there for half a minute.
/// It must stay finite, and end afloat and nearly still.
fn arrives_on_the_sea(file: &str, height: f64, speed: f64, pitch: f64) {
    let config = VehicleConfig::from_toml(file).expect("the shipped vehicle is valid");
    let mut simulation = sea(20.0, Waves::CALM);
    let rotation = DQuat::from_rotation_x(pitch);
    let mut spec = config.vehicle(DVec3::ZERO, rotation);
    spec.position = DVec3::new(0.0, height, 0.0);
    spec.velocity = rotation * DVec3::NEG_Z * speed;
    let vehicle = simulation.spawn(spec);
    for _ in 0..(30.0 / STEP) as usize {
        simulation.step();
        let state = simulation.state(vehicle);
        assert!(state.position.is_finite() && state.angular_velocity.is_finite());
    }
    let state = simulation.state(vehicle);
    println!(
        "{speed} m/s: ends at {} moving at {}",
        state.position, state.velocity
    );
    assert!(
        state.velocity.length() < 0.2,
        "still moving: {}",
        state.velocity
    );
    assert!(
        state.position.y.abs() < 0.6,
        "not afloat: {}",
        state.position
    );
    let up = state.rotation * DVec3::Y;
    assert!(up.y > 10.0_f64.to_radians().cos(), "not upright: {up}");
}

#[test]
fn a_car_driven_into_the_sea_floats() {
    arrives_on_the_sea(CAR, 0.8, 28.0, 0.0);
}

#[test]
fn a_ditched_plane_floats() {
    arrives_on_the_sea(PLANE, 1.5, 28.0, 0.05);
    arrives_on_the_sea(PLANE, 5.0, 50.0, -0.3);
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

/// A box thrown onto a calm sea, so that the water meets its faces hard and then gently.
fn thrown() -> (Simulation, VehicleId) {
    let mut simulation = sea(20.0, Waves::CALM);
    let start = DVec3::new(0.0, floating() + 2.0, 0.0);
    let heel = DQuat::from_rotation_z(0.3);
    let hull = drop_box(&mut simulation, FLAT, MASS, start, heel);
    simulation.set_velocity(hull, DVec3::new(6.0, -2.0, 1.0));
    (simulation, hull)
}

#[test]
fn no_push_of_the_water_is_lost_between_two_takings() {
    let (mut simulation, hull) = thrown();
    let (mut pushed, mut strongest) = (DVec3::ZERO, 0.0_f64);
    let mut taken = Vec::new();
    for step in 0..960 {
        simulation.step();
        for water in &simulation.telemetry(hull).water {
            pushed += water.push * STEP;
            strongest = strongest.max(water.push.length());
        }
        // As a game does, now and then.
        if step % 7 == 0 {
            taken.extend(simulation.take_splashes(hull));
        }
    }
    taken.extend(simulation.take_splashes(hull));
    let impulse: DVec3 = taken.iter().map(|s| s.impulse).sum();
    assert!(pushed.length() > 100.0, "{pushed}");
    assert!(
        (impulse - pushed).length() < 1e-6 * pushed.length(),
        "{impulse} {pushed}"
    );
    let peak = taken.iter().map(|s| s.peak).fold(0.0, f64::max);
    assert_eq!(peak, strongest);
    assert!(simulation.take_splashes(hull).is_empty());
}

#[test]
fn taking_the_splashes_does_not_change_the_motion() {
    let (mut read, a) = thrown();
    let (mut unread, b) = thrown();
    for _ in 0..960 {
        read.step();
        read.take_splashes(a);
        unread.step();
    }
    assert_eq!(read.state(a), unread.state(b));
}

#[test]
fn splashes_nobody_takes_stay_one_to_a_cell() {
    let (mut simulation, hull) = thrown();
    run(&mut simulation, 10_000.0 * STEP);
    let splashes = simulation.take_splashes(hull);
    let [across, up, along] = CONFIG.cells;
    assert!(!splashes.is_empty() && splashes.len() <= across * up * along);
    let mut cells: Vec<_> = splashes.iter().map(|s| s.cell).collect();
    cells.sort_unstable();
    cells.dedup();
    assert_eq!(cells.len(), splashes.len());
}

#[test]
fn a_moved_hull_forgets_its_splashes() {
    let (mut simulation, hull) = thrown();
    run(&mut simulation, 4.0);
    simulation.place(hull, DVec3::new(0.0, 5.0, 0.0), DQuat::IDENTITY);
    assert!(simulation.take_splashes(hull).is_empty());
}
