//! The aeroplane: does it stand, take off, fly, stall and answer its controls as one should?
//!
//! Run with `--nocapture` to see the measured values.

use std::time::Instant;

use triphibian_sim::{
    AIR_DENSITY, Controls, DQuat, DVec3, Environment, Fluid, Foil, FoilSpec, GRAVITY, PlaneConfig,
    PlaneWorld, STEP, Section, Simulation, Surface, SurfaceKind, VehicleId, VehicleSpec,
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
    let mut sim = Simulation::new(PlaneWorld::flat(asphalt()));
    let mut spec = PlaneConfig::standard().vehicle(DVec3::new(0.0, 500.0, 0.0), DQuat::IDENTITY);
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

    fn fluid(&self, _point: DVec3, _time: f64) -> Fluid {
        Fluid {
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
