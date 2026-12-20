//! The simulation as a resource: stepped at its own fixed rate and drawn in between steps.

use bevy::prelude::*;
use triphibian_sim::{
    CarConfig, DQuat, DVec3, STEP, Simulation, Telemetry, VehicleId, VehicleState,
};

use crate::world::{TestGround, obstacles};

pub struct PhysicsPlugin {
    pub car: CarConfig,
}

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_seconds(STEP))
            .insert_resource(Physics::new(self.car.clone()))
            .add_systems(FixedUpdate, step);
    }
}

fn step(mut physics: ResMut<Physics>) {
    physics.step();
}

#[derive(Clone, Copy)]
struct Pose {
    position: DVec3,
    rotation: DQuat,
}

/// The simulator and the car the player drives.
#[derive(Resource)]
pub struct Physics {
    pub sim: Simulation,
    pub car: VehicleId,
    pub config: CarConfig,
    previous: Pose,
    current: Pose,
}

impl Physics {
    fn new(config: CarConfig) -> Self {
        let mut sim = Simulation::new(TestGround);
        for (obstacle, _) in obstacles() {
            sim.add_obstacle(obstacle);
        }
        let car = sim.spawn(config.vehicle(DVec3::ZERO, DQuat::IDENTITY));
        let pose = pose(&sim.state(car));
        Self {
            sim,
            car,
            config,
            previous: pose,
            current: pose,
        }
    }

    fn step(&mut self) {
        self.previous = self.current;
        self.sim.step();
        self.current = pose(&self.sim.state(self.car));
    }

    pub fn state(&self) -> VehicleState {
        self.sim.state(self.car)
    }

    pub fn telemetry(&self) -> &Telemetry {
        self.sim.telemetry(self.car)
    }

    /// Speed along the nose of the car, in m/s.
    pub fn forward_speed(&self) -> f64 {
        let state = self.state();
        state.velocity.dot(state.rotation * DVec3::NEG_Z)
    }

    /// Where to draw the car, `fraction` of the way from the previous step to the latest one.
    pub fn drawn_pose(&self, fraction: f32) -> (Vec3, Quat) {
        let position = self
            .previous
            .position
            .lerp(self.current.position, f64::from(fraction));
        let rotation = self
            .previous
            .rotation
            .slerp(self.current.rotation, f64::from(fraction));
        (position.as_vec3(), rotation.as_quat())
    }

    /// Puts the car at rest on the ground at (x, z), heading `yaw` radians left of -z.
    pub fn place(&mut self, x: f64, z: f64, yaw: f64) {
        let ground = self.sim.environment().height(x, z);
        let position = DVec3::new(x, ground + self.config.ride_height(), z);
        self.sim
            .place(self.car, position, DQuat::from_rotation_y(yaw));
        self.current = pose(&self.sim.state(self.car));
        self.previous = self.current;
    }
}

fn pose(state: &VehicleState) -> Pose {
    Pose {
        position: state.position,
        rotation: state.rotation,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use triphibian_sim::Controls;

    fn drive(physics: &mut Physics, throttle: f64, seconds: f64, mut watch: impl FnMut(&Physics)) {
        let car = physics.car;
        let controls = Controls {
            throttle,
            ..Controls::default()
        };
        physics.sim.set_controls(car, controls);
        for _ in 0..(seconds / STEP) as usize {
            physics.step();
            watch(physics);
        }
    }

    fn upright(physics: &Physics) -> f64 {
        (physics.state().rotation * DVec3::Y).y
    }

    #[test]
    fn full_throttle_from_the_start_jumps_off_the_ramp_and_lands() {
        let mut physics = Physics::new(CarConfig::standard());
        let (mut highest, mut airborne) = (0.0_f64, 0);
        drive(&mut physics, 1.0, 6.0, |p| {
            highest = highest.max(p.state().position.y);
            airborne += u32::from(p.telemetry().wheels.iter().all(|w| w.contact.is_none()));
        });
        assert!(highest > 2.0, "did not climb the ramp: {highest}");
        assert!(f64::from(airborne) * STEP > 0.3, "never left the ground");
        assert!(upright(&physics) > 0.9, "did not land on its wheels");
        assert!(physics.state().position.z < -70.0);
    }

    #[test]
    fn the_speed_bumps_shake_the_car_without_upsetting_it() {
        let mut physics = Physics::new(CarConfig::standard());
        physics.place(8.0, -12.0, 0.0);
        let mut lowest_upright = 1.0_f64;
        let mut bounce = 0.0_f64;
        drive(&mut physics, 0.3, 9.0, |p| {
            lowest_upright = lowest_upright.min(upright(p));
            bounce = bounce.max(p.state().velocity.y.abs());
        });
        assert!(
            physics.state().position.z < -42.0,
            "did not get through: {}",
            physics.state().position
        );
        assert!(bounce > 0.05, "the bumps were not felt: {bounce}");
        assert!(lowest_upright > 0.97);
    }
}
