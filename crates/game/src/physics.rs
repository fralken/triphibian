//! The simulation as a resource: stepped at its own fixed rate and drawn in between steps.

use std::collections::VecDeque;
use std::f64::consts::PI;

use bevy::prelude::*;
use triphibian_sim::{
    DQuat, DVec3, FoilSpec, GRAVITY, Ground, SEA_LEVEL, STEP, Simulation, Start, Telemetry,
    VehicleConfig, VehicleId, VehicleState,
};

use crate::proving::{TestGround, obstacles};
use crate::scene::{Origin, Scene};

/// How often a place on dry land is remembered, in steps: twice a second.
const REMEMBER: u64 = 120;
/// Places remembered.
const MEMORY: usize = 10;
/// A car this far below the ground has fallen through it.
const SUNK: f64 = 2.0;
/// Speed of an aircraft that starts in the air, in m/s.
const LAUNCH: f64 = 45.0;
/// Margin below the stall angle at which the warning sounds, in radians.
const WARNING: f64 = 0.05;
/// The warning follows the angle of attack of the wing smoothed over about this many seconds. A
/// key pulls the stick all the way back in half a second, and the angle swings past the warning
/// for a moment at every take-off, with the wing in no danger.
const WARNING_DELAY: f64 = 0.3;
/// How far below its stall angle the wing is taken to be when it is not flying, in radians.
const FAR: f64 = 0.5;

pub struct PhysicsPlugin {
    pub vehicle: VehicleConfig,
    pub scene: Scene,
    /// Where to start instead of the usual place, as (x, z, heading in radians).
    pub at: Option<(f64, f64, Option<f64>)>,
    /// Start this many metres above the ground, flying.
    pub altitude: Option<f64>,
}

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_seconds(STEP))
            .insert_resource(Physics::new(
                self.vehicle.clone(),
                &self.scene,
                self.at,
                self.altitude,
            ))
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

/// What a pilot reads off the instruments.
#[derive(Clone, Copy, Debug, Default)]
pub struct Flight {
    /// Speed through the air, in m/s.
    pub airspeed: f64,
    /// Angle between the nose and the flow, in the plane of symmetry, in radians.
    pub angle_of_attack: f64,
    /// Height above the ground or the sea, in metres.
    pub above_ground: f64,
    /// Lift as a multiple of the weight: more than 1 in a tight turn.
    pub load_factor: f64,
    /// No wheel touches anything.
    pub airborne: bool,
    /// The wing is close to the stall, or past it.
    pub warning: bool,
    /// Part of the wing has stalled.
    pub stalled: bool,
}

/// The simulator and the vehicle the player drives or flies.
#[derive(Resource)]
pub struct Physics {
    pub sim: Simulation,
    pub id: VehicleId,
    pub config: VehicleConfig,
    /// Lifting strips of an aircraft, in the order of their telemetry.
    pub strips: Vec<FoilSpec>,
    altitude: Option<f64>,
    previous: Pose,
    current: Pose,
    start: Start,
    /// Recent places on dry land to come back to, oldest first.
    dry: VecDeque<Start>,
    /// Steps taken, to remember places at regular times.
    steps: u64,
    /// How far the angle of attack of the wing is above its stall angle (below, if negative),
    /// smoothed over a short time: what the stall warning goes by.
    wing_margin: f64,
    /// Simulated time of the last rescue from the water.
    pub rescued: Option<f64>,
}

impl Physics {
    fn new(
        config: VehicleConfig,
        scene: &Scene,
        at: Option<(f64, f64, Option<f64>)>,
        altitude: Option<f64>,
    ) -> Self {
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
        let id = sim.spawn(config.vehicle(
            DVec3::new(start.x, ground, start.z),
            DQuat::from_rotation_y(start.yaw),
        ));
        let pose = pose(&sim.state(id));
        let strips = match &config {
            VehicleConfig::Plane(plane) => plane.strips(),
            VehicleConfig::Car(_) | VehicleConfig::Boat(_) => Vec::new(),
        };
        let mut physics = Self {
            sim,
            id,
            config,
            strips,
            altitude,
            previous: pose,
            current: pose,
            start,
            dry: VecDeque::new(),
            steps: 0,
            wing_margin: -FAR,
            rescued: None,
        };
        physics.launch();
        physics
    }

    /// Puts the vehicle in the air above the start, if a height was asked for.
    fn launch(&mut self) {
        let Some(altitude) = self.altitude else {
            return;
        };
        let Start { x, z, yaw } = self.start;
        let ground = self.sim.environment().height(x, z).max(SEA_LEVEL);
        let heading = DQuat::from_rotation_y(yaw);
        self.sim
            .place(self.id, DVec3::new(x, ground + altitude, z), heading);
        if self.is_plane() {
            self.sim
                .set_velocity(self.id, heading * DVec3::NEG_Z * LAUNCH);
        }
        self.current = pose(&self.sim.state(self.id));
        self.previous = self.current;
        self.wing_margin = -FAR;
    }

    pub fn is_plane(&self) -> bool {
        matches!(self.config, VehicleConfig::Plane(_))
    }

    /// Whether the vehicle was asked to start, and to start again, in the air: what decides where
    /// the throttle lever of an aircraft begins.
    pub fn starts_in_the_air(&self) -> bool {
        self.altitude.is_some()
    }

    /// The instruments of an aircraft.
    pub fn flight(&self) -> Flight {
        let state = self.state();
        let environment = self.sim.environment();
        let at = state.position;
        let fluid = environment.fluid(at, self.sim.time());
        let relative = state.velocity - fluid.flow;
        let local = state.rotation.inverse() * relative;
        let airspeed = relative.length();
        let telemetry = self.telemetry();
        let airborne = in_the_air(telemetry);
        // Slower than this, the angle of the flow means nothing.
        let flying = airspeed > 10.0;
        let (mut stalled, mut lift) = (false, 0.0);
        for (strip, foil) in self.strips.iter().zip(&telemetry.foils) {
            lift += foil.lift;
            // Only the wing counts: the strips ahead of the middle.
            if flying && airborne && strip.position.z < 1.0 {
                stalled |= foil.stalled;
            }
        }
        let mass = match &self.config {
            VehicleConfig::Plane(plane) => plane.body.mass,
            VehicleConfig::Car(car) => car.body.mass,
            VehicleConfig::Boat(boat) => boat.body.mass,
        };
        Flight {
            airspeed,
            angle_of_attack: if flying {
                (-local.y).atan2(-local.z)
            } else {
                0.0
            },
            above_ground: at.y - environment.height(at.x, at.z).max(SEA_LEVEL),
            load_factor: lift / (mass * GRAVITY),
            airborne,
            warning: self.wing_margin > -WARNING,
            stalled,
        }
    }

    /// How far the most loaded strip of the wing is above its stall angle, in radians, or `FAR`
    /// below it when the aircraft is not flying.
    fn wing_margin_now(&self) -> f64 {
        let telemetry = self.telemetry();
        let flying = self.state().velocity.length() > 10.0 && in_the_air(telemetry);
        if !flying {
            return -FAR;
        }
        self.strips
            .iter()
            .zip(&telemetry.foils)
            .filter(|(strip, _)| strip.position.z < 1.0)
            .map(|(strip, foil)| foil.angle_of_attack - strip.section.stall)
            .fold(-FAR, f64::max)
    }

    fn step(&mut self) {
        self.previous = self.current;
        self.sim.step();
        self.steps += 1;
        if self.is_plane() {
            let ease = 1.0 - (-STEP / WARNING_DELAY).exp();
            self.wing_margin += (self.wing_margin_now() - self.wing_margin) * ease;
        }
        self.current = pose(&self.sim.state(self.id));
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
            // An aircraft starts again as it began: there is no dry land to turn back to.
            if self.is_plane() {
                self.restart();
                self.rescued = Some(time);
                return;
            }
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

    /// Back to where the drive or flight began.
    pub fn restart(&mut self) {
        self.dry.clear();
        self.place(self.start.x, self.start.z, self.start.yaw);
        self.launch();
    }

    /// Puts the car back on its wheels where it is, heading the same way.
    pub fn set_upright(&mut self) {
        let state = self.state();
        self.place(state.position.x, state.position.z, heading(state.rotation));
    }

    pub fn state(&self) -> VehicleState {
        self.sim.state(self.id)
    }

    pub fn telemetry(&self) -> &Telemetry {
        self.sim.telemetry(self.id)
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
            .place(self.id, DVec3::new(x, rough + ride, z), heading);
        let ground = self.sim.ground(Some(self.id));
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
        self.sim.place(self.id, position, rotation);
        self.current = pose(&self.sim.state(self.id));
        self.previous = self.current;
        self.wing_margin = -FAR;
    }
}

/// Heading of a vehicle, in radians to the left of -z.
fn heading(rotation: DQuat) -> f64 {
    let nose = rotation * DVec3::NEG_Z;
    (-nose.x).atan2(-nose.z)
}

/// Whether a vehicle that stands on wheels has left the ground. With no wheel to ask, as before
/// the first step or when the telemetry has just been cleared, nothing says it has.
fn in_the_air(telemetry: &Telemetry) -> bool {
    !telemetry.wheels.is_empty() && telemetry.wheels.iter().all(|w| w.contact.is_none())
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
    use triphibian_sim::{CarConfig, Controls, EndlessWorld, Environment, PlaneConfig};

    fn car() -> VehicleConfig {
        VehicleConfig::Car(CarConfig::standard())
    }

    fn proving() -> Physics {
        Physics::new(car(), &Scene::Proving, None, None)
    }

    fn drive(physics: &mut Physics, throttle: f64, seconds: f64, mut watch: impl FnMut(&Physics)) {
        let car = physics.id;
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
        let mut physics = Physics::new(car(), &scene, None, None);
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
            .place(physics.id, DVec3::new(20.0, -5.0, 20.0), DQuat::IDENTITY);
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

    /// Takes off at full throttle, and pulls the stick as a key does: all the way back, over half
    /// a second, from `pull_at` m/s for `hold` seconds. Returns whether the stall warning
    /// sounded, and for how long, in seconds, over the following ten.
    fn pull_after_take_off(hold: f64) -> (bool, f64) {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world);
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        let mut physics = Physics::new(plane, &scene, None, None);
        let (mut stick, mut pulled_at, mut warned) = (0.0_f64, None, 0.0);
        let mut stalled = false;
        for _ in 0..(40.0 / STEP) as usize {
            let now = physics.sim.time();
            if pulled_at.is_none() && physics.flight().airspeed > 30.0 {
                pulled_at = Some(now);
            }
            let key = pulled_at.map_or(0.0, |at| f64::from(u8::from(now - at < hold)));
            let rate = if key == 0.0 { 2.5 } else { 1.0 } / 0.5;
            stick += (key - stick).clamp(-rate * STEP, rate * STEP);
            let controls = Controls {
                throttle: 1.0,
                pitch: stick,
                ..Controls::default()
            };
            let id = physics.id;
            physics.sim.set_controls(id, controls);
            physics.step();
            if pulled_at.is_some_and(|at| now - at < 10.0) {
                let flight = physics.flight();
                warned += if flight.warning { STEP } else { 0.0 };
                stalled |= flight.stalled;
            }
        }
        assert!(pulled_at.is_some(), "never reached the speed");
        (stalled, warned)
    }

    #[test]
    fn the_stall_warning_ignores_a_quick_pull_but_sounds_when_the_wing_is_held_at_its_limit() {
        // A tap on the key swings the angle of attack to the stall angle and back within half a
        // second, and the aircraft flies on: that is no warning.
        let (stalled, warned) = pull_after_take_off(1.0);
        println!("one second: wing stalled for an instant {stalled}, warning for {warned:.2} s");
        assert!(warned < 0.05, "{warned}");
        // Held back for several seconds, the wing stays at the edge of the stall.
        let (_, warned) = pull_after_take_off(3.0);
        println!("three seconds: warning for {warned:.2} s");
        assert!(warned > 1.0, "{warned}");
    }

    #[test]
    fn slowing_down_in_level_flight_the_warning_comes_before_the_stall() {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world);
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        let mut physics = Physics::new(plane, &scene, None, Some(300.0));
        // Engine idle, and the stick used to keep the height as the speed falls away.
        let (mut warning_at, mut stalled_at) = (None, None);
        let (height, mut trim) = (physics.state().position.y, 0.0);
        for _ in 0..(150.0 / STEP) as usize {
            let state = physics.state();
            let wanted = (0.2 * (height - state.position.y)).clamp(-3.0, 3.0);
            let error = wanted - state.velocity.y;
            trim += 0.05 * error * STEP;
            let controls = Controls {
                pitch: (trim + 0.1 * error).clamp(-1.0, 1.0),
                ..Controls::default()
            };
            let id = physics.id;
            physics.sim.set_controls(id, controls);
            physics.step();
            let flight = physics.flight();
            if flight.warning && warning_at.is_none() {
                warning_at = Some(flight.airspeed);
            }
            if flight.stalled && stalled_at.is_none() {
                stalled_at = Some(flight.airspeed);
            }
            if stalled_at.is_some() {
                break;
            }
        }
        let (warning, stalled) = (
            warning_at.expect("no warning"),
            stalled_at.expect("no stall"),
        );
        println!("warning at {warning:.1} m/s, the wing stalls at {stalled:.1} m/s");
        assert!(warning > stalled + 1.0 && warning < stalled + 8.0);
    }

    #[test]
    fn a_plane_that_falls_into_the_sea_starts_again_where_it_began() {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world.clone());
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        let mut physics = Physics::new(plane, &scene, None, Some(100.0));
        drive(&mut physics, 0.6, 1.0, |_| {});
        assert!(physics.rescued.is_none());

        physics.place(sea(&world), 0.0, 0.0);
        drive(&mut physics, 0.6, 2.0, |_| {});
        assert!(physics.rescued.is_some());
        let flight = physics.flight();
        let at = physics.state().position;
        // Back in the air above the start, not turned round on a runway that is not there.
        assert!(
            flight.above_ground > 60.0 && flight.airspeed > 30.0,
            "{flight:?}"
        );
        assert!(at.distance(DVec3::new(world.start().x, at.y, world.start().z)) < 150.0);
    }

    #[test]
    fn a_plane_put_back_on_its_wheels_stands_on_the_ground_it_was_over() {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world.clone());
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        let mut physics = Physics::new(plane, &scene, None, Some(200.0));
        drive(&mut physics, 0.6, 1.0, |_| {});
        physics.set_upright();
        let mut loaded = 0;
        drive(&mut physics, 0.0, 3.0, |p| {
            loaded = p
                .telemetry()
                .wheels
                .iter()
                .filter(|w| w.contact.is_some())
                .count();
        });
        let flight = physics.flight();
        assert!(
            !flight.airborne && loaded == 3,
            "{flight:?} {loaded} wheels"
        );
        assert!(flight.above_ground < 2.0 && physics.state().velocity.length() < 2.0);
        assert!(upright(&physics) > 0.95);
    }

    #[test]
    fn a_start_asked_for_in_the_sea_is_not_taken() {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world.clone());
        let at = Some((sea(&world), 0.0, None));
        let mut physics = Physics::new(car(), &scene, at, None);
        drive(&mut physics, 0.0, 1.0, |_| {});
        assert!(physics.rescued.is_none());
        assert_eq!(physics.start.x, world.start().x);
    }

    /// The plane on its runway, with nothing yet simulated, must not read as flying: the throttle
    /// lever of the game starts from this, and a plane that is thought airborne starts at cruise
    /// power and rolls off on its own.
    #[test]
    fn a_plane_on_its_runway_does_not_read_as_airborne_before_its_first_step() {
        let world = Arc::new(EndlessWorld::new(42));
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        let physics = Physics::new(plane, &Scene::Endless(world), None, None);
        assert!(!physics.flight().airborne);
        assert!(!physics.starts_in_the_air());
    }

    #[test]
    fn a_plane_put_back_on_the_runway_after_flying_does_not_read_as_airborne() {
        let world = Arc::new(EndlessWorld::new(42));
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        let mut physics = Physics::new(plane, &Scene::Endless(world), None, None);
        // Up in the air for a moment, as after a take-off.
        let at = physics.state().position + DVec3::Y * 300.0;
        let heading = DQuat::from_rotation_y(physics.start.yaw);
        physics.sim.place(physics.id, at, heading);
        drive(&mut physics, 0.6, 0.5, |_| {});
        assert!(physics.flight().airborne);
        physics.restart();
        assert!(!physics.flight().airborne, "{:?}", physics.flight());
        assert!(!physics.starts_in_the_air());
    }

    #[test]
    fn a_plane_asked_to_start_in_the_air_starts_in_the_air_on_every_restart() {
        let world = Arc::new(EndlessWorld::new(42));
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        let mut physics = Physics::new(plane, &Scene::Endless(world), None, Some(300.0));
        assert!(physics.starts_in_the_air());
        physics.restart();
        assert!(physics.starts_in_the_air());
    }

    #[test]
    fn a_plane_can_start_in_the_air_and_returns_there_on_restart() {
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        let world = Arc::new(EndlessWorld::new(42));
        let mut physics = Physics::new(plane, &Scene::Endless(world), None, Some(300.0));
        let flight = physics.flight();
        assert!((flight.above_ground - 300.0).abs() < 1.0 && flight.airspeed > 40.0);
        drive(&mut physics, 0.6, 3.0, |_| {});
        let flight = physics.flight();
        assert!(flight.airborne && !flight.stalled && flight.load_factor > 0.5);
        physics.restart();
        assert!((physics.flight().above_ground - 300.0).abs() < 1.0);
        assert!(physics.flight().airspeed > 40.0);
    }

    #[test]
    fn a_car_in_the_sea_comes_back_to_dry_land() {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world.clone());
        let mut physics = Physics::new(car(), &scene, None, None);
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
