//! Car scenarios: a car, a script for its controls and what to record.

use triphibian_sim::{
    CarConfig, Controls, DQuat, DVec3, Obstacle, PlaneWorld, Simulation, Surface, SurfaceKind,
    VehicleId,
};

use crate::scenario::{Sample, Scenario};

/// Names of the wheels in the order of the telemetry: front left to rear right.
pub const WHEELS: [&str; 4] = ["fl", "fr", "rl", "rr"];

/// What a car adds to the record of its hull.
#[derive(Clone, Copy, Debug)]
pub struct CarSample {
    /// Speed along the nose, in m/s.
    pub speed: f64,
    pub gear: i8,
    pub rpm: f64,
    pub controls: Controls,
    pub wheels: [WheelSample; 4],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WheelSample {
    pub load: f64,
    pub slip_ratio: f64,
    pub slip_angle: f64,
    pub spin: f64,
}

/// The car starts at the origin, heading towards +x.
pub fn run(scenario: Scenario, car: &CarConfig, steps: usize) -> Vec<Sample> {
    let surface = Surface {
        friction: 1.0,
        kind: SurfaceKind::Asphalt,
    };
    let mut sim = Simulation::new(PlaneWorld::flat(surface));
    let speed = match scenario {
        Scenario::CarBrake => 30.0,
        Scenario::CarTurn => 15.0,
        Scenario::CarSkid => 22.0,
        Scenario::CarJump => 18.0,
        _ => 0.0,
    };
    if scenario == Scenario::CarJump {
        let foot = DVec3::new(15.0, 0.0, 0.0);
        sim.add_obstacle(Obstacle::ramp(foot, 0.17, 10.0, 6.0, surface));
    }
    let heading = DQuat::from_rotation_y(-std::f64::consts::FRAC_PI_2);
    let mut spec = car.vehicle(DVec3::ZERO, heading);
    spec.velocity = DVec3::new(speed, 0.0, 0.0);
    let vehicle = sim.spawn(spec);

    let mut controls = Controls::default();
    let mut samples = vec![sample(&sim, vehicle, controls)];
    for _ in 0..steps {
        controls = script(scenario, sim.time(), samples[samples.len() - 1].velocity);
        sim.set_controls(vehicle, controls);
        sim.step();
        samples.push(sample(&sim, vehicle, controls));
    }
    samples
}

/// What the driver does at `time`, moving at `velocity`.
fn script(scenario: Scenario, time: f64, velocity: DVec3) -> Controls {
    let mut controls = Controls::default();
    match scenario {
        Scenario::CarAccelerate => controls.throttle = 1.0,
        Scenario::CarBrake => controls.brake = if time < 0.5 { 0.0 } else { 1.0 },
        Scenario::CarTurn => {
            // Cruise control.
            controls.throttle = (0.2 + (15.0 - velocity.length()) * 0.3).clamp(0.0, 1.0);
            controls.steering = 0.2;
        }
        Scenario::CarSkid => {
            if time >= 0.5 {
                controls.steering = 0.8;
                controls.handbrake = 1.0;
            }
        }
        Scenario::CarJump => controls.throttle = 0.4,
        _ => unreachable!("not a car scenario"),
    }
    controls
}

fn sample(sim: &Simulation, vehicle: VehicleId, controls: Controls) -> Sample {
    let state = sim.state(vehicle);
    let telemetry = sim.telemetry(vehicle);
    let mut wheels = [WheelSample::default(); 4];
    for (to, from) in wheels.iter_mut().zip(&telemetry.wheels) {
        *to = WheelSample {
            load: from.load,
            slip_ratio: from.slip_ratio,
            slip_angle: from.slip_angle,
            spin: from.spin,
        };
    }
    let engine = telemetry.engines.first();
    Sample {
        time: sim.time(),
        position: state.position,
        velocity: state.velocity,
        rotation: state.rotation,
        angular_velocity: state.angular_velocity,
        plane: None,
        car: Some(CarSample {
            speed: state.velocity.dot(state.rotation * DVec3::NEG_Z),
            gear: engine.map_or(1, |e| e.gear),
            rpm: engine.map_or(0.0, |e| e.speed * 60.0 / std::f64::consts::TAU),
            controls,
            wheels,
        }),
    }
}
