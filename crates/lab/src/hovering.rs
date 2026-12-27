//! The scenario of the helicopter: up from the ground, forwards, and let go.

use triphibian_sim::{
    Controls, DQuat, DVec3, HelicopterConfig, PlaneWorld, STEP, Simulation, Surface, SurfaceKind,
    VehicleId,
};

use crate::scenario::Sample;

/// It climbs until this time, in seconds.
const CLIMB_UNTIL: f64 = 5.0;
/// Then it flies forwards until this one. After that nobody touches the controls.
const FORWARDS_UNTIL: f64 = 10.0;

fn sample(simulation: &Simulation, helicopter: VehicleId) -> Sample {
    let state = simulation.state(helicopter);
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

/// Runs the scenario from rest on flat ground, in still air.
pub fn run(helicopter: &HelicopterConfig, steps: usize) -> Vec<Sample> {
    let mut simulation = Simulation::new(PlaneWorld::flat(Surface {
        friction: 1.0,
        kind: SurfaceKind::Asphalt,
    }));
    let id = simulation.spawn(helicopter.vehicle(DVec3::ZERO, DQuat::IDENTITY));
    let mut samples = vec![sample(&simulation, id)];
    for step in 0..steps {
        let time = step as f64 * STEP;
        simulation.set_controls(
            id,
            Controls {
                // In the middle the lever holds the height.
                throttle: if time < CLIMB_UNTIL { 1.0 } else { 0.5 },
                pitch: if (CLIMB_UNTIL..FORWARDS_UNTIL).contains(&time) {
                    -1.0
                } else {
                    0.0
                },
                ..Controls::default()
            },
        );
        simulation.step();
        samples.push(sample(&simulation, id));
    }
    samples
}
