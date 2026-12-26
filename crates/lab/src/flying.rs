//! Aeroplane scenarios: a script for its controls and what to record.

use triphibian_sim::{
    Controls, DQuat, DVec3, PlaneConfig, PlaneWorld, SeaWorld, Simulation, Surface, SurfaceKind,
    VehicleId, Waves,
};

use crate::scenario::{Sample, Scenario};

/// What a plane adds to the record of its hull.
#[derive(Clone, Copy, Debug)]
pub struct PlaneSample {
    /// Speed through the still air, in m/s.
    pub airspeed: f64,
    /// Angle between the nose and the path, in the plane of symmetry, in degrees.
    pub angle_of_attack: f64,
    /// Sum of the lift of all strips, in newtons.
    pub lift: f64,
    /// Push of the engine, in newtons.
    pub thrust: f64,
    pub controls: Controls,
}

/// The plane starts at the origin heading towards -z: on the ground for a take-off, on
/// calm water for that of a seaplane, level at 300 m for a glide.
pub fn run(scenario: Scenario, plane: &PlaneConfig, steps: usize) -> Vec<Sample> {
    let surface = Surface {
        friction: 1.0,
        kind: SurfaceKind::Asphalt,
    };
    let mut sim = if scenario == Scenario::SeaplaneTakeoff {
        Simulation::new(SeaWorld {
            depth: 20.0,
            waves: Waves::CALM,
        })
    } else {
        Simulation::new(PlaneWorld::flat(surface))
    };
    let mut spec = plane.vehicle(DVec3::ZERO, DQuat::IDENTITY);
    if scenario == Scenario::PlaneGlide {
        spec.position.y += 300.0;
        spec.velocity = DVec3::new(0.0, 0.0, -40.0);
    }
    let vehicle = sim.spawn(spec);

    let mut samples = vec![sample(&sim, vehicle, Controls::default())];
    for _ in 0..steps {
        let last = &samples[samples.len() - 1];
        let airspeed = last.velocity.length();
        let nose_up = (last.rotation * DVec3::NEG_Z).y.asin().to_degrees();
        let controls = match scenario {
            Scenario::PlaneTakeoff => Controls {
                throttle: 1.0,
                pitch: if airspeed > 25.0 { 0.35 } else { 0.0 },
                ..Controls::default()
            },
            // Off the water at some 38 m/s; before that the stick is held back half way.
            Scenario::SeaplaneTakeoff => Controls {
                throttle: 1.0,
                pitch: if airspeed < 39.0 { 0.5 } else { 0.25 },
                ..Controls::default()
            },
            // Its stick asks for a rate: pulled until the nose is up, then let go.
            Scenario::JetTakeoff => Controls {
                throttle: 1.0,
                pitch: if airspeed > 50.0 && nose_up < 10.0 {
                    0.5
                } else {
                    0.0
                },
                ..Controls::default()
            },
            Scenario::PlaneGlide => Controls::default(),
            _ => unreachable!("not a plane scenario"),
        };
        sim.set_controls(vehicle, controls);
        sim.step();
        samples.push(sample(&sim, vehicle, controls));
    }
    samples
}

fn sample(sim: &Simulation, vehicle: VehicleId, controls: Controls) -> Sample {
    let state = sim.state(vehicle);
    let telemetry = sim.telemetry(vehicle);
    let local = state.rotation.inverse() * state.velocity;
    let angle = if local.length() > 1.0 {
        (-local.y).atan2(-local.z).to_degrees()
    } else {
        0.0
    };
    Sample {
        time: sim.time(),
        position: state.position,
        velocity: state.velocity,
        rotation: state.rotation,
        angular_velocity: state.angular_velocity,
        car: None,
        plane: Some(PlaneSample {
            airspeed: state.velocity.length(),
            angle_of_attack: angle,
            lift: telemetry.foils.iter().map(|f| f.lift).sum(),
            thrust: telemetry.engines.first().map_or(0.0, |e| e.thrust),
            controls,
        }),
    }
}
