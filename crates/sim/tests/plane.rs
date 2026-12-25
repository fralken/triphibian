//! The aeroplane: does it stand, take off, fly, stall and answer its controls as one should?
//!
//! Run with `--nocapture` to see the measured values.

use std::time::Instant;

use triphibian_sim::{
    AIR_DENSITY, Controls, DQuat, DVec3, Drag, Environment, Fluid, Foil, FoilSpec, GRAVITY, Medium,
    PlaneConfig, PlaneWorld, STEP, Section, Simulation, Surface, SurfaceKind, VehicleId,
    VehicleSpec,
};

fn asphalt() -> Surface {
    Surface {
        friction: 1.0,
        kind: SurfaceKind::Asphalt,
    }
}

/// The plane standing at the origin of flat asphalt, heading towards -z.
fn on_runway() -> (Simulation, VehicleId) {
    let mut sim = Simulation::new(PlaneWorld::flat(asphalt()));
    let plane = sim.spawn(PlaneConfig::standard().vehicle(DVec3::ZERO, DQuat::IDENTITY));
    (sim, plane)
}

/// The plane flying level towards -z at `speed`, high above the ground.
fn in_flight(speed: f64) -> (Simulation, VehicleId) {
    in_flight_of(&PlaneConfig::standard(), speed)
}

fn in_flight_of(config: &PlaneConfig, speed: f64) -> (Simulation, VehicleId) {
    let mut sim = Simulation::new(PlaneWorld::flat(asphalt()));
    let mut spec = config.vehicle(DVec3::new(0.0, 500.0, 0.0), DQuat::IDENTITY);
    spec.velocity = DVec3::new(0.0, 0.0, -speed);
    let plane = sim.spawn(spec);
    (sim, plane)
}

fn drive(sim: &mut Simulation, plane: VehicleId, controls: Controls, seconds: f64) {
    sim.set_controls(plane, controls);
    for _ in 0..(seconds / STEP).round() as usize {
        sim.step();
    }
}

fn airspeed(sim: &Simulation, plane: VehicleId) -> f64 {
    sim.state(plane).velocity.length()
}

/// Positive with the right wing low, in degrees.
fn bank(sim: &Simulation, plane: VehicleId) -> f64 {
    -(sim.state(plane).rotation * DVec3::X).y.asin().to_degrees()
}

/// Positive with the nose up, in degrees.
fn pitch(sim: &Simulation, plane: VehicleId) -> f64 {
    (sim.state(plane).rotation * DVec3::NEG_Z)
        .y
        .asin()
        .to_degrees()
}

/// Positive to the right of -z, in degrees.
fn heading(sim: &Simulation, plane: VehicleId) -> f64 {
    let nose = sim.state(plane).rotation * DVec3::NEG_Z;
    nose.x.atan2(-nose.z).to_degrees()
}

/// Rates of pitch (nose up) and roll (right wing down), in rad/s.
fn rates(sim: &Simulation, plane: VehicleId) -> (f64, f64) {
    let state = sim.state(plane);
    let local = state.rotation.inverse() * state.angular_velocity;
    (local.x, -local.z)
}

/// A pilot who keeps the wings level and the height at `target`.
struct Autopilot {
    target: f64,
    trim: f64,
}

impl Autopilot {
    fn new(target: f64) -> Self {
        Self { target, trim: 0.0 }
    }

    fn controls(&mut self, sim: &Simulation, plane: VehicleId, throttle: f64) -> Controls {
        let state = sim.state(plane);
        let low = self.target - state.position.y;
        let (q, p) = rates(sim, plane);
        self.trim = (self.trim + 0.02 * low * STEP).clamp(-1.0, 1.0);
        Controls {
            throttle,
            pitch: self.trim + 0.05 * low - 0.1 * state.velocity.y - 0.6 * q,
            roll: -0.04 * bank(sim, plane) - 0.3 * p,
            ..Controls::default()
        }
    }
}

#[test]
fn it_stands_on_its_wheels_and_their_loads_add_up_to_the_weight() {
    let (mut sim, plane) = on_runway();
    drive(&mut sim, plane, Controls::default(), 3.0);
    let loads: Vec<f64> = sim.telemetry(plane).wheels.iter().map(|w| w.load).collect();
    let total: f64 = loads.iter().sum();
    let weight = PlaneConfig::standard().body.mass * GRAVITY;
    println!(
        "loads {loads:.0?}, pitch {:.2} degrees, height {:.3}",
        pitch(&sim, plane),
        sim.state(plane).position.y
    );
    assert!(
        (total - weight).abs() < 0.01 * weight,
        "{total} against {weight}"
    );
    assert!(pitch(&sim, plane).abs() < 2.0 && bank(&sim, plane).abs() < 0.2);
    assert!(airspeed(&sim, plane) < 0.02);
}

#[test]
fn the_controls_do_nothing_at_standstill() {
    let (mut sim, plane) = on_runway();
    drive(&mut sim, plane, Controls::default(), 3.0);
    let (at, was) = (sim.state(plane).position, pitch(&sim, plane));
    let everything = Controls {
        pitch: 1.0,
        roll: 1.0,
        yaw: 1.0,
        ..Controls::default()
    };
    drive(&mut sim, plane, everything, 4.0);
    assert!(sim.state(plane).position.distance(at) < 0.02);
    assert!((pitch(&sim, plane) - was).abs() < 0.1 && bank(&sim, plane).abs() < 0.2);
}

#[test]
fn it_takes_off_within_a_runway_and_climbs() {
    let (mut sim, plane) = on_runway();
    drive(&mut sim, plane, Controls::default(), 1.0);
    let start = sim.state(plane).position;
    let (mut lifted, mut steps) = (None, 0);
    while lifted.is_none() && steps < (40.0 / STEP) as usize {
        let pull = if airspeed(&sim, plane) > 25.0 {
            0.35
        } else {
            0.0
        };
        sim.set_controls(
            plane,
            Controls {
                throttle: 1.0,
                pitch: pull,
                ..Controls::default()
            },
        );
        sim.step();
        steps += 1;
        if sim
            .telemetry(plane)
            .wheels
            .iter()
            .all(|w| w.contact.is_none())
        {
            lifted = Some((
                sim.state(plane).position.distance(start),
                airspeed(&sim, plane),
            ));
        }
    }
    let (run, speed) = lifted.expect("never left the ground");
    println!("lift-off after {run:.0} m at {speed:.1} m/s");
    assert!(run < 450.0, "needed {run} m");

    let mut pilot = Autopilot::new(0.0);
    for _ in 0..(15.0 / STEP) as usize {
        pilot.target = sim.state(plane).position.y + 20.0;
        let controls = pilot.controls(&sim, plane, 1.0);
        sim.set_controls(plane, controls);
        sim.step();
    }
    let state = sim.state(plane);
    println!(
        "15 s later: {:.0} m up, {:.1} m/s, climbing {:.1} m/s",
        state.position.y,
        airspeed(&sim, plane),
        state.velocity.y
    );
    assert!(state.position.y > 30.0 && state.velocity.y > 1.5);
}

#[test]
fn hands_off_near_cruise_it_flies_level() {
    let (mut sim, plane) = in_flight(45.0);
    let cruise = Controls {
        throttle: 0.6,
        ..Controls::default()
    };
    let mut heights = Vec::new();
    for _ in 0..6 {
        drive(&mut sim, plane, cruise, 10.0);
        let state = sim.state(plane);
        heights.push((state.position.y, airspeed(&sim, plane)));
    }
    println!("height and speed every 10 s: {heights:.1?}");
    println!(
        "pitch {:.1}, bank {:.2}",
        pitch(&sim, plane),
        bank(&sim, plane)
    );
    let state = sim.state(plane);
    assert!((state.position.y - 500.0).abs() < 100.0);
    assert!(state.velocity.y.abs() < 3.0, "still climbing or sinking");
    assert!((35.0..55.0).contains(&airspeed(&sim, plane)));
    assert!(bank(&sim, plane).abs() < 5.0);
}

#[test]
fn a_closed_throttle_makes_the_propeller_brake_and_opening_it_takes_that_away() {
    let area = PlaneConfig::standard().engine.idle_drag_area;
    let thrust_at = |throttle: f64, speed: f64| {
        let (mut sim, plane) = in_flight(speed);
        let controls = Controls {
            throttle,
            ..Controls::default()
        };
        drive(&mut sim, plane, controls, 0.05);
        let engine = sim.telemetry(plane).engines[0];
        (engine.thrust, airspeed(&sim, plane))
    };
    let (closed, speed) = thrust_at(0.0, 45.0);
    let plate = -0.5 * AIR_DENSITY * area * speed * speed;
    println!(
        "throttle closed at {speed:.1} m/s: {closed:.0} N, a flat plate of {area} m² gives {plate:.0} N"
    );
    assert!(
        (closed - plate).abs() < 0.02 * plate.abs(),
        "{closed} against {plate}"
    );
    // Half open it still has a little left, and open it has none: only the push remains.
    let (half, _) = thrust_at(0.5, 45.0);
    let (full, _) = thrust_at(1.0, 45.0);
    let config = PlaneConfig::standard();
    assert!(
        (full - config.engine.thrust(1.0, speed)).abs() < 5.0,
        "{full}"
    );
    assert!(
        (half - (config.engine.thrust(0.5, speed) + plate * 0.25)).abs() < 5.0,
        "{half}"
    );
    // The slower, the less it brakes; standing still, not at all.
    let (slow, _) = thrust_at(0.0, 20.0);
    assert!(slow < 0.0 && slow > closed / 4.0, "{slow}");
    let (mut sim, plane) = on_runway();
    drive(&mut sim, plane, Controls::default(), 0.05);
    assert!(sim.telemetry(plane).engines[0].thrust.abs() < 1.0);
}

#[test]
fn with_the_engine_off_it_glides_steadily() {
    let (mut sim, plane) = in_flight(40.0);
    drive(&mut sim, plane, Controls::default(), 30.0);
    let from = sim.state(plane).position;
    let (mut slowest, mut fastest) = (f64::MAX, 0.0_f64);
    for _ in 0..20 {
        drive(&mut sim, plane, Controls::default(), 1.0);
        slowest = slowest.min(airspeed(&sim, plane));
        fastest = fastest.max(airspeed(&sim, plane));
    }
    let to = sim.state(plane).position;
    let sink = (from.y - to.y) / 20.0;
    let ratio = (to - from).with_y(0.0).length() / (from.y - to.y);
    println!("glide at {slowest:.1} to {fastest:.1} m/s, sinking {sink:.1} m/s, 1:{ratio:.1}");
    assert!(fastest - slowest < 5.0, "still oscillating");
    assert!((2.0..7.0).contains(&sink), "sinks {sink} m/s");
    assert!((6.0..16.0).contains(&ratio), "glide 1:{ratio}");
    assert!(bank(&sim, plane).abs() < 10.0);
}

/// Lowest speed at which the wing alone can carry the weight, from the shape of its lift curve.
fn wing_stall_speed(config: &PlaneConfig) -> f64 {
    // The wing strips are the ones ahead of the middle.
    let strips: Vec<FoilSpec> = config
        .strips()
        .into_iter()
        .filter(|s| s.position.z < 1.0)
        .collect();
    let area: f64 = strips.iter().map(FoilSpec::area).sum();
    let section = strips[0].section;
    let best = (0..300)
        .map(|k| {
            section
                .coefficients((f64::from(k) / 10.0).to_radians(), 0.0)
                .0
        })
        .fold(0.0, f64::max);
    (2.0 * config.body.mass * GRAVITY / (AIR_DENSITY * area * best)).sqrt()
}

#[test]
fn it_stalls_near_the_speed_its_wing_allows() {
    let expected = wing_stall_speed(&PlaneConfig::standard());
    let (mut sim, plane) = in_flight(40.0);
    let mut pilot = Autopilot::new(500.0);
    // Holding height with the engine idle, the plane slows until the wing gives up.
    let mut slowest = f64::MAX;
    let mut stalled = false;
    for _ in 0..(60.0 / STEP) as usize {
        let controls = pilot.controls(&sim, plane, 0.0);
        sim.set_controls(plane, controls);
        sim.step();
        stalled |= sim.telemetry(plane).foils.iter().any(|f| f.stalled);
        if sim.state(plane).position.y < 495.0 {
            break;
        }
        slowest = slowest.min(airspeed(&sim, plane));
    }
    println!("stall at {slowest:.1} m/s, the wing alone says {expected:.1} m/s");
    assert!(stalled, "the flow never separated");
    assert!(
        (slowest - expected).abs() < 0.12 * expected,
        "{slowest} against {expected}"
    );
}

#[test]
fn each_control_turns_the_plane_its_own_way() {
    let answer = |controls: Controls, seconds: f64| {
        let (mut sim, plane) = in_flight(45.0);
        drive(
            &mut sim,
            plane,
            Controls {
                throttle: 0.6,
                ..controls
            },
            seconds,
        );
        (
            pitch(&sim, plane),
            bank(&sim, plane),
            heading(&sim, plane),
            rates(&sim, plane),
        )
    };
    let none = answer(Controls::default(), 0.8);
    let up = answer(
        Controls {
            pitch: 1.0,
            ..Controls::default()
        },
        0.8,
    );
    let right = answer(
        Controls {
            roll: 1.0,
            ..Controls::default()
        },
        0.8,
    );
    let rudder = answer(
        Controls {
            yaw: 1.0,
            ..Controls::default()
        },
        0.8,
    );
    println!(
        "full aileron: {:.0} degrees/s, full elevator after 0.8 s: {:.0} degrees of pitch",
        right.3.1.to_degrees(),
        up.0
    );
    assert!(up.0 > none.0 + 8.0, "nose did not rise: {}", up.0);
    assert!(right.1 > 25.0, "did not roll right: {}", right.1);
    assert!(
        rudder.2 > none.2 + 3.0,
        "nose did not go right: {}",
        rudder.2
    );
}

/// Water for a density of 100 kg/m³ or more, air for less.
fn medium_of(density: f64) -> Medium {
    if density >= 100.0 {
        Medium::Water
    } else {
        Medium::Air
    }
}

/// A world that is nothing but still water.
struct Sea(f64);

impl Environment for Sea {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        -10_000.0
    }

    fn surface(&self, _x: f64, _z: f64) -> Surface {
        asphalt()
    }

    fn water_level(&self, _x: f64, _z: f64, _time: f64) -> Option<f64> {
        Some(0.0)
    }

    fn highest_water(&self) -> f64 {
        0.0
    }

    fn fluid(&self, _point: DVec3, _time: f64) -> Fluid {
        Fluid {
            medium: medium_of(self.0),
            density: self.0,
            flow: DVec3::ZERO,
        }
    }
}

#[test]
fn a_strip_pushes_as_much_harder_as_its_fluid_is_denser() {
    let push = |density: f64| {
        let mut sim = Simulation::new(Sea(density));
        let strip = FoilSpec {
            position: DVec3::ZERO,
            normal: DVec3::Y,
            span: 1.0,
            chord: 0.5,
            incidence: 0.1,
            section: Section {
                zero_lift: 0.0,
                stall: 0.3,
                drag: 0.01,
                aspect: 4.0,
            },
            control: None,
        };
        let mut spec = VehicleSpec::cuboid(DVec3::splat(0.5), 100.0);
        spec.velocity = DVec3::new(0.0, 0.0, -3.0);
        spec.models = vec![Box::new(Foil::new(strip))];
        let body = sim.spawn(spec);
        sim.step();
        sim.telemetry(body).foils[0].force.length()
    };
    let ratio = push(1000.0) / push(AIR_DENSITY);
    assert!((ratio - 1000.0 / AIR_DENSITY).abs() < 1.0, "{ratio}");
}

/// Water below the level 0 and air above it, as the world will be once vehicles can enter the
/// water. There is no ground to hit.
struct Pond;

impl Environment for Pond {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        -10_000.0
    }

    fn surface(&self, _x: f64, _z: f64) -> Surface {
        asphalt()
    }

    fn water_level(&self, _x: f64, _z: f64, _time: f64) -> Option<f64> {
        Some(0.0)
    }

    fn highest_water(&self) -> f64 {
        0.0
    }

    fn fluid(&self, point: DVec3, _time: f64) -> Fluid {
        let density = if point.y < 0.0 { 1000.0 } else { AIR_DENSITY };
        Fluid {
            medium: medium_of(density),
            density,
            flow: DVec3::ZERO,
        }
    }
}

/// The force of one strip of 1 m by 0.5 m on a very heavy hull in `world`, with its centre at
/// `height` above the level 0 and rolled by `roll` radians about the direction it moves in, so
/// that its two ends are `0.5 sin(roll)` above and below the centre. The hull is heavy so that no
/// limit holds the strip back.
fn push_at(world: impl Environment + 'static, height: f64, roll: f64) -> f64 {
    let mut sim = Simulation::new(world);
    let strip = FoilSpec {
        position: DVec3::ZERO,
        normal: DVec3::Y,
        span: 1.0,
        chord: 0.5,
        incidence: 0.1,
        section: Section {
            zero_lift: 0.0,
            stall: 0.3,
            drag: 0.01,
            aspect: 4.0,
        },
        control: None,
    };
    let mut spec = VehicleSpec::cuboid(DVec3::splat(0.5), 1.0e7);
    spec.position = DVec3::new(0.0, height, 0.0);
    spec.rotation = DQuat::from_rotation_z(roll);
    spec.velocity = DVec3::new(0.0, 0.0, -3.0);
    spec.models = vec![Box::new(Foil::new(strip))];
    let body = sim.spawn(spec);
    sim.step();
    sim.telemetry(body).foils[0].force.length()
}

#[test]
fn a_strip_half_under_the_water_pushes_with_the_mean_of_air_and_water() {
    let air = push_at(Sea(AIR_DENSITY), 0.0, 0.0);
    let water = push_at(Sea(1000.0), 0.0, 0.0);
    // The ends 0.25 m above and 0.25 m below the surface: half of the strip is wet.
    let half = push_at(Pond, 0.0, 30.0_f64.to_radians());
    let wanted = (air + water) / 2.0;
    println!("air {air:.2} N, water {water:.1} N, half wet {half:.1} N, mean {wanted:.1} N");
    assert!(
        (half - wanted).abs() < 1e-3 * wanted,
        "{half} against {wanted}"
    );
    // A quarter wet: the lower end 0.15 m under and the other 0.45 m over, with the centre 0.15 m
    // above the surface.
    let quarter = push_at(Pond, 0.15, 0.6_f64.asin());
    let wanted = air + 0.25 * (water - air);
    assert!(
        (quarter - wanted).abs() < 1e-3 * wanted,
        "{quarter} against {wanted}"
    );
    // Wholly over the water it is air, wholly under it water.
    let over = push_at(Pond, 1.0, 0.0);
    assert!((over - air).abs() < 1e-3 * air, "{over} against {air}");
    let under = push_at(Pond, -1.0, 0.0);
    assert!(
        (under - water).abs() < 1e-3 * water,
        "{under} against {water}"
    );
}

/// The plane flying towards -z at `speed`, rolled by `bank` degrees with the right wing low, with
/// its centre `height` metres above the water, and the controls left alone; the largest turning
/// rate seen over `seconds`, in rad/s, and whether everything stayed finite.
fn dip_a_wing(speed: f64, bank: f64, height: f64, seconds: f64) -> (f64, bool) {
    let mut sim = Simulation::new(Pond);
    let rolled = DQuat::from_rotation_z(-bank.to_radians());
    let mut spec = PlaneConfig::standard().vehicle(DVec3::new(0.0, height, 0.0), rolled);
    spec.position.y = height;
    spec.velocity = DVec3::new(0.0, 0.0, -speed);
    let plane = sim.spawn(spec);
    let mut worst: f64 = 0.0;
    for _ in 0..(seconds / STEP).round() as usize {
        sim.step();
        let state = sim.state(plane);
        let rate = state.angular_velocity.length();
        if !rate.is_finite() || !state.velocity.is_finite() || !state.position.is_finite() {
            return (f64::INFINITY, false);
        }
        worst = worst.max(rate);
    }
    (worst, true)
}

#[test]
fn a_wing_tip_in_water_keeps_the_turning_rate_finite() {
    // Rolled 20 degrees with the centre 1 m up, the right tip is about 0.9 m under the water and
    // the middle strip of that wing just in it.
    let (worst, finite) = dip_a_wing(40.0, 20.0, 1.0, 2.0);
    println!(
        "wing tip 0.9 m under water at 40 m/s: largest turning rate {worst:.2} rad/s, finite {finite}"
    );
    assert!(finite, "the state stopped being a number");
    assert!(worst < 10.0, "the turning rate reached {worst} rad/s");
}

#[test]
fn the_propeller_and_the_drag_of_the_hull_act_only_in_air() {
    // The thrust of the propeller at full throttle, in a world that is all `density`.
    let thrust = |density: f64| {
        let mut sim = Simulation::new(Sea(density));
        let plane = sim.spawn(PlaneConfig::standard().vehicle(DVec3::ZERO, DQuat::IDENTITY));
        let full = Controls {
            throttle: 1.0,
            ..Controls::default()
        };
        drive(&mut sim, plane, full, 0.05);
        sim.telemetry(plane).engines[0].thrust
    };
    let in_air = thrust(AIR_DENSITY);
    assert!(in_air > 500.0, "the propeller pushes in air: {in_air} N");
    assert_eq!(thrust(1025.0), 0.0, "and not in water");
    // The drag of a hull, in the direction it moves in.
    let slowed = |density: f64| {
        let mut sim = Simulation::new(Sea(density));
        let mut spec = VehicleSpec::cuboid(DVec3::splat(0.5), 10.0);
        spec.velocity = DVec3::new(0.0, 0.0, -30.0);
        spec.models = vec![Box::new(Drag::new(1.0, DVec3::ZERO))];
        let body = sim.spawn(spec);
        sim.step();
        30.0 + sim.state(body).velocity.z
    };
    assert!(slowed(AIR_DENSITY) > 0.1, "air slows the hull");
    assert_eq!(slowed(1025.0), 0.0, "water, for these models, does not");
}

/// The biplane is only a file: the same models with other numbers, and one more wing.
#[test]
fn the_biplane_takes_off_sooner_flies_level_and_rolls_faster() {
    let file = include_str!("../../../assets/vehicles/biplane.toml");
    let biplane = PlaneConfig::from_toml(file).expect("the shipped biplane is valid");
    let standard = PlaneConfig::standard();

    // Metres to leave the ground, with a light pull above 25 m/s.
    let run = |config: &PlaneConfig| {
        let mut sim = Simulation::new(PlaneWorld::flat(asphalt()));
        let id = sim.spawn(config.vehicle(DVec3::ZERO, DQuat::IDENTITY));
        drive(&mut sim, id, Controls::default(), 2.0);
        assert!(pitch(&sim, id).abs() < 2.0 && airspeed(&sim, id) < 0.02);
        for _ in 0..(40.0 / STEP) as usize {
            let controls = Controls {
                throttle: 1.0,
                pitch: if airspeed(&sim, id) > 25.0 { 0.35 } else { 0.0 },
                ..Controls::default()
            };
            sim.set_controls(id, controls);
            sim.step();
            if sim.telemetry(id).wheels.iter().all(|w| w.contact.is_none()) {
                return -sim.state(id).position.z;
            }
        }
        panic!("never left the ground");
    };
    let (short, long) = (run(&biplane), run(&standard));

    // Roll reached in a second of full aileron, in rad/s.
    let roll = |config: &PlaneConfig| {
        let (mut sim, id) = in_flight_of(config, 45.0);
        let controls = Controls {
            throttle: 0.6,
            roll: 1.0,
            ..Controls::default()
        };
        drive(&mut sim, id, controls, 1.0);
        rates(&sim, id).1
    };
    let (fast, slow) = (roll(&biplane), roll(&standard));
    println!(
        "off after {short:.0} m against {long:.0}, rolls at {fast:.1} rad/s against {slow:.1}"
    );
    assert!(short < 0.9 * long, "{short} against {long}");
    assert!(fast > 1.5 * slow, "{fast} against {slow}");

    let (mut sim, id) = in_flight_of(&biplane, 40.0);
    let cruise = Controls {
        throttle: 0.6,
        ..Controls::default()
    };
    drive(&mut sim, id, cruise, 60.0);
    let state = sim.state(id);
    println!("hands off for a minute: {:.0} m", state.position.y);
    assert!((state.position.y - 500.0).abs() < 100.0 && state.velocity.y.abs() < 3.0);
    assert!(bank(&sim, id).abs() < 5.0);
}

#[test]
fn a_plane_step_is_cheap() {
    let (mut sim, plane) = on_runway();
    drive(&mut sim, plane, Controls::default(), 1.0);
    let start = Instant::now();
    drive(&mut sim, plane, Controls::default(), 10.0);
    let each = start.elapsed().as_secs_f64() * 1000.0 / 2400.0;
    println!("one step with a plane: {each:.4} ms");
    assert!(each < 1.0);
}
