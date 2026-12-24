//! The scenarios of the motorboat: a run at full throttle, a turn, and a run over waves.

use triphibian_sim::{
    BoatConfig, Controls, DQuat, DVec3, STEP, SeaWorld, Simulation, VehicleId, Waves,
};

use crate::scenario::{Sample, Scenario, WAVE_HEIGHT, WAVE_SEED};

/// When the helm goes over in the turn, in seconds.
const HELM_AT: f64 = 10.0;

fn sample(simulation: &Simulation, boat: VehicleId) -> Sample {
    let state = simulation.state(boat);
    Sample {
        time: simulation.time(),
        position: state.position,
        velocity: state.velocity,
        rotation: state.rotation,
        angular_velocity: state.angular_velocity,
        car: None,
        plane: None,
    }
}

/// Runs a boat scenario from rest, at full throttle. The waves of `boat-waves` come on the beam.
pub fn run(scenario: Scenario, boat: &BoatConfig, steps: usize) -> Vec<Sample> {
    let waves = match scenario {
        Scenario::BoatWaves => Waves::new(WAVE_SEED, WAVE_HEIGHT, DVec3::X),
        _ => Waves::CALM,
    };
    let mut simulation = Simulation::new(SeaWorld { depth: 20.0, waves });
    let id = simulation.spawn(boat.vehicle(DVec3::ZERO, DQuat::IDENTITY));
    let mut samples = vec![sample(&simulation, id)];
    for step in 0..steps {
        let turning = scenario == Scenario::BoatTurn && step as f64 * STEP >= HELM_AT;
        simulation.set_controls(
            id,
            Controls {
                throttle: 1.0,
                steering: if turning { 1.0 } else { 0.0 },
                ..Controls::default()
            },
        );
        simulation.step();
        samples.push(sample(&simulation, id));
    }
    samples
}
