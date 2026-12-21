//! The simulation as a resource: stepped at its own fixed rate and drawn in between steps.

use std::collections::VecDeque;
use std::f64::consts::PI;

use bevy::prelude::*;
use triphibian_sim::{
    CarConfig, DQuat, DVec3, Ground, SEA_LEVEL, STEP, Simulation, Start, Telemetry, VehicleId,
    VehicleState,
};

use crate::proving::{TestGround, obstacles};
use crate::scene::{Origin, Scene};

/// How often a place on dry land is remembered, in steps: twice a second.
const REMEMBER: u64 = 120;
/// Places remembered.
const MEMORY: usize = 10;
/// A car this far below the ground has fallen through it.
const SUNK: f64 = 2.0;

pub struct PhysicsPlugin {
    pub car: CarConfig,
    pub scene: Scene,
    /// Where to start instead of the usual place, as (x, z, heading in radians).
    pub at: Option<(f64, f64, Option<f64>)>,
}

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_seconds(STEP))
            .insert_resource(Physics::new(self.car.clone(), &self.scene, self.at))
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
    start: Start,
    /// Recent places on dry land to come back to, oldest first.
    dry: VecDeque<Start>,
    /// Steps taken, to remember places at regular times.
    steps: u64,
    /// Simulated time of the last rescue from the water.
    pub rescued: Option<f64>,
}

impl Physics {
    fn new(config: CarConfig, scene: &Scene, at: Option<(f64, f64, Option<f64>)>) -> Self {
        let (mut sim, mut start) = match scene {
            Scene::Endless(world) => (Simulation::new(world.clone()), world.start()),
            Scene::Proving => {
                let mut sim = Simulation::new(TestGround);
                for (obstacle, _) in obstacles() {
                    sim.add_obstacle(obstacle);
                }
                let start = Start {
                    x: 0.0,
                    z: 0.0,
                    yaw: 0.0,
                };
                (sim, start)
            }
        };
        if let Some((x, z, yaw)) = at {
            // A car that started in the sea would be put back into it for ever.
            if sim.environment().water_level(x, z, 0.0).is_some() {
                warn!("({x}, {z}) is in the sea: starting at the usual place");
            } else {
                start = Start {
                    x,
                    z,
                    yaw: yaw.unwrap_or(start.yaw),
                };
            }
        }
        let ground = sim.environment().height(start.x, start.z);
        let car = sim.spawn(config.vehicle(
            DVec3::new(start.x, ground, start.z),
            DQuat::from_rotation_y(start.yaw),
        ));
        let pose = pose(&sim.state(car));
        Self {
            sim,
            car,
            config,
            previous: pose,
            current: pose,
            start,
            dry: VecDeque::new(),
            steps: 0,
            rescued: None,
        }
    }

    fn step(&mut self) {
        self.previous = self.current;
        self.sim.step();
        self.steps += 1;
        self.current = pose(&self.sim.state(self.car));
        self.mind_the_water();
    }

    /// Boats come later: until then a car that goes into the water is put back on land, turned
    /// round, where it was a couple of seconds before.
    fn mind_the_water(&mut self) {
        let state = self.state();
        let at = state.position;
        let environment = self.sim.environment();
        let time = self.sim.time();
        if at.y < SEA_LEVEL + 0.35 && environment.water_level(at.x, at.z, time).is_some() {
            // Turned round from where it was driving to; the start as it was meant.
            let back = self.dry.iter().rev().nth(3).or(self.dry.front());
            let back = back.map_or(self.start, |b| Start {
                yaw: b.yaw + PI,
                ..*b
            });
            self.dry.clear();
            self.place(back.x, back.z, back.yaw);
            self.rescued = Some(time);
            return;
        }
        // Should the car ever get through the ground, it is put back on top of it.
        if at.y < environment.height(at.x, at.z) - SUNK {
            self.set_upright();
            return;
        }
        if self.steps.is_multiple_of(REMEMBER) {
            let upright = (state.rotation * DVec3::Y).y > 0.8;
            let grounded = self.telemetry().wheels.iter().all(|w| w.contact.is_some());
            if upright && grounded && environment.height(at.x, at.z) > SEA_LEVEL + 1.5 {
                self.dry.push_back(Start {
                    x: at.x,
                    z: at.z,
                    yaw: heading(state.rotation),
                });
                if self.dry.len() > MEMORY {
                    self.dry.pop_front();
                }
            }
        }
    }

    /// Back to where the drive began.
    pub fn restart(&mut self) {
        self.dry.clear();
        self.place(self.start.x, self.start.z, self.start.yaw);
    }

    /// Puts the car back on its wheels where it is, heading the same way.
    pub fn set_upright(&mut self) {
        let state = self.state();
        self.place(state.position.x, state.position.z, heading(state.rotation));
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
    pub fn drawn_pose(&self, origin: &Origin, fraction: f32) -> (Vec3, Quat) {
        let position = self
            .previous
            .position
            .lerp(self.current.position, f64::from(fraction));
        let rotation = self
            .previous
            .rotation
            .slerp(self.current.rotation, f64::from(fraction));
        (origin.drawn(position), rotation.as_quat())
    }

    /// Puts the car at rest on whatever is at (x, z), heading `yaw` radians left of -z, tilted
    /// to follow the ground so that no wheel starts inside it.
    fn place(&mut self, x: f64, z: f64, yaw: f64) {
        let heading = DQuat::from_rotation_y(yaw);
        let ride = self.config.ride_height();
        // First roughly, which loads the ground there; then on what the wheels would touch.
        let rough = self.sim.environment().height(x, z);
        self.sim
            .place(self.car, DVec3::new(x, rough + ride, z), heading);
        let ground = self.sim.ground(Some(self.car));
        let below = |along: f64, across: f64| {
            let at = DVec3::new(x, 0.0, z) + heading * DVec3::new(across, 0.0, along);
            let top = DVec3::new(at.x, rough + 50.0, at.z);
            ground
                .cast(top, DVec3::NEG_Y, 150.0)
                .map_or(DVec3::new(at.x, rough, at.z), |hit| hit.point)
        };
        let (half_track, half_base) = self.config.footprint();
        // Front left, front right, rear left, rear right.
        let corners = [
            below(-half_base, -half_track),
            below(-half_base, half_track),
            below(half_base, -half_track),
            below(half_base, half_track),
        ];
        let [fl, fr, rl, rr] = corners;
        let mut normal = (fr - rl).cross(fl - rr).normalize_or(DVec3::Y);
        if normal.y < 0.0 {
            normal = -normal;
        }
        let centre = corners.iter().sum::<DVec3>() / 4.0;
        // Raised by however far the highest corner stands out of the plane through them.
        let proud = corners
            .iter()
            .map(|c| (*c - centre).dot(normal))
            .fold(0.0, f64::max);
        drop(ground);
        let rotation = DQuat::from_rotation_arc(DVec3::Y, normal) * heading;
        let position = centre + normal * (ride + proud + 0.05);
        self.sim.place(self.car, position, rotation);
        self.current = pose(&self.sim.state(self.car));
        self.previous = self.current;
    }
}

/// Heading of a vehicle, in radians to the left of -z.
fn heading(rotation: DQuat) -> f64 {
    let nose = rotation * DVec3::NEG_Z;
    (-nose.x).atan2(-nose.z)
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
    use std::sync::Arc;
    use triphibian_sim::{Controls, EndlessWorld, Environment};

    fn proving() -> Physics {
        Physics::new(CarConfig::standard(), &Scene::Proving, None)
    }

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
        let mut physics = proving();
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
        let mut physics = proving();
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

    /// Speed of the car and whether all its wheels touch something.
    fn settled(physics: &Physics) -> (f64, bool) {
        let grounded = physics
            .telemetry()
            .wheels
            .iter()
            .all(|w| w.contact.is_some());
        (physics.state().velocity.length(), grounded)
    }

    #[test]
    fn put_back_on_its_wheels_on_a_steep_slope_the_car_stands_on_all_four() {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world.clone());
        let mut physics = Physics::new(CarConfig::standard(), &scene, None);
        let slope = |x: f64, z: f64| {
            let across = world.height(x + 1.5, z) - world.height(x - 1.5, z);
            let down = world.height(x, z + 1.5) - world.height(x, z - 1.5);
            across.hypot(down) / 3.0
        };
        let steep: Vec<(f64, f64)> = (0..400_000)
            .map(|k| {
                (
                    f64::from(k % 632) * 31.7 - 10_000.0,
                    f64::from(k / 632) * 31.7 - 10_000.0,
                )
            })
            .filter(|&(x, z)| world.height(x, z) > 5.0 && (0.5..0.7).contains(&slope(x, z)))
            .take(8)
            .collect();
        assert_eq!(steep.len(), 8);
        for (k, (x, z)) in steep.into_iter().enumerate() {
            // Across the slope and along it.
            physics.place(x, z, f64::from(k as u8) * 0.8);
            let state = physics.state();
            let up = (state.rotation * DVec3::Y).y;
            assert!(up < 0.97, "not tilted with the ground at ({x}, {z}): {up}");
            drive(&mut physics, 0.0, 0.5, |_| {});
            let (speed, grounded) = settled(&physics);
            let at = physics.state().position;
            assert!(grounded, "a wheel in the air at ({x}, {z})");
            assert!(speed < 4.0, "thrown at {speed} m/s from ({x}, {z})");
            assert!(at.y > world.height(at.x, at.z), "under the ground at {at}");
        }
    }

    #[test]
    fn put_back_on_its_wheels_on_the_ramp_the_car_stands_on_it() {
        let mut physics = proving();
        // Half way up the ramp of the proving ground, about a metre above the ground.
        physics.place(0.0, -50.0, 0.0);
        drive(&mut physics, 0.0, 0.3, |_| {});
        let (speed, grounded) = settled(&physics);
        assert!(grounded && speed < 3.0, "{speed} m/s, grounded {grounded}");
        let ride = physics.config.ride_height();
        assert!(
            physics.state().position.y > ride + 0.7,
            "{}",
            physics.state().position
        );
    }

    #[test]
    fn a_car_under_the_ground_is_put_back_on_top() {
        let mut physics = proving();
        physics
            .sim
            .place(physics.car, DVec3::new(20.0, -5.0, 20.0), DQuat::IDENTITY);
        drive(&mut physics, 0.0, 0.2, |_| {});
        assert!(
            physics.state().position.y > 0.0,
            "{}",
            physics.state().position
        );
    }

    /// A point well out at sea, east of the origin.
    fn sea(world: &EndlessWorld) -> f64 {
        (1..)
            .map(|k| f64::from(k) * 100.0)
            .find(|x| world.height(*x, 0.0) < SEA_LEVEL - 5.0)
            .expect("there is sea to the east")
    }

    #[test]
    fn a_start_asked_for_in_the_sea_is_not_taken() {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world.clone());
        let at = Some((sea(&world), 0.0, None));
        let mut physics = Physics::new(CarConfig::standard(), &scene, at);
        drive(&mut physics, 0.0, 1.0, |_| {});
        assert!(physics.rescued.is_none());
        assert_eq!(physics.start.x, world.start().x);
    }

    #[test]
    fn a_car_in_the_sea_comes_back_to_dry_land() {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world.clone());
        let mut physics = Physics::new(CarConfig::standard(), &scene, None);
        // A few seconds on the runway, to have somewhere to come back to.
        drive(&mut physics, 0.0, 3.0, |_| {});
        assert!(physics.rescued.is_none());

        physics.place(sea(&world), 0.0, 0.0);
        drive(&mut physics, 0.0, 3.0, |_| {});
        assert!(physics.rescued.is_some());
        let at = physics.state().position;
        assert!(world.height(at.x, at.z) > SEA_LEVEL + 1.0, "{at}");
        assert!(at.distance(DVec3::new(world.start().x, at.y, world.start().z)) < 5.0);
    }
}
