//! The simulation as a resource: stepped at its own fixed rate and drawn in between steps.

use bevy::prelude::*;
use triphibian_sim::{
    DQuat, DVec3, FoilSpec, GRAVITY, Ground, Impact, Obstacle, SEA_LEVEL, STEP, Simulation, Splash,
    Start, Telemetry, VehicleConfig, VehicleId, VehicleSpec, VehicleState, dry_land, open_water,
};

use crate::scene::{Origin, Scene};

/// A vehicle this far below the ground has fallen through it.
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
            .add_systems(FixedUpdate, step)
            // After the steps of the frame, for the effects that read what they did.
            .add_systems(Update, gather_events);
    }
}

/// Takes what the water did to the hull, and what the hull hit, since the last frame, once for all
/// who want it.
pub fn gather_events(mut physics: ResMut<Physics>) {
    let physics = &mut *physics;
    physics.gathered_for = f64::from(std::mem::take(&mut physics.steps)) * STEP;
    physics.splashes = physics.sim.take_splashes(physics.id);
    physics.impacts = physics.sim.take_impacts(physics.id);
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
    /// How far the angle of attack of the wing is above its stall angle (below, if negative),
    /// smoothed over a short time: what the stall warning goes by.
    wing_margin: f64,
    /// What the water did to the hull in the last frame, what the hull hit, and the time the
    /// frame covered.
    pub splashes: Vec<Splash>,
    pub impacts: Vec<Impact>,
    pub gathered_for: f64,
    /// Steps taken since these were gathered.
    steps: u32,
}

impl Physics {
    pub(crate) fn new(
        config: VehicleConfig,
        scene: &Scene,
        at: Option<(f64, f64, Option<f64>)>,
        altitude: Option<f64>,
    ) -> Self {
        let (mut sim, mut start) = match scene {
            Scene::Endless(world) => (Simulation::new(world.clone()), world.start()),
            Scene::Flat(world) => {
                let mut sim = Simulation::new(world.clone());
                for described in &world.config().obstacles {
                    for obstacle in Obstacle::row(described, world.surface_of(described)) {
                        sim.add_obstacle(obstacle);
                    }
                }
                (sim, world.start())
            }
        };
        if let Some((x, z, yaw)) = at {
            start = Start {
                x,
                z,
                yaw: yaw.unwrap_or(start.yaw),
            };
        }
        // A boat starts afloat, as near as can be to where it was asked for.
        if matches!(config, VehicleConfig::Boat(_)) {
            match open_water(sim.environment(), start.x, start.z) {
                Some(found) => {
                    let asked = at.and_then(|(_, _, yaw)| yaw);
                    start = Start {
                        yaw: asked.unwrap_or(found.yaw),
                        ..found
                    };
                }
                None => warn!("no open water near ({}, {})", start.x, start.z),
            }
        }
        // In the sea the vehicle starts on the water, not on the bed.
        let environment = sim.environment();
        let height = environment.height(start.x, start.z);
        let ground = environment
            .water_level(start.x, start.z, 0.0)
            .map_or(height, |level| level.max(height));
        let id = sim.spawn(VehicleSpec {
            shell: config.shell(),
            ..config.vehicle(
                DVec3::new(start.x, ground, start.z),
                DQuat::from_rotation_y(start.yaw),
            )
        });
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
            wing_margin: -FAR,
            splashes: Vec::new(),
            impacts: Vec::new(),
            gathered_for: 0.0,
            steps: 0,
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

    /// Whether the vehicle has wings: a lever for a throttle, a stall to warn of, vapour and
    /// trails. Spelt out kind by kind, so that a new one cannot be forgotten.
    pub fn is_plane(&self) -> bool {
        match self.config {
            VehicleConfig::Plane(_) => true,
            VehicleConfig::Car(_) | VehicleConfig::Boat(_) => false,
        }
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
        Flight {
            airspeed,
            angle_of_attack: if flying {
                (-local.y).atan2(-local.z)
            } else {
                0.0
            },
            above_ground: at.y - environment.height(at.x, at.z).max(SEA_LEVEL),
            load_factor: lift / (self.config.mass() * GRAVITY),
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
        self.mind_the_ground();
    }

    /// Should the vehicle ever get through the ground, it is put back on top of it.
    fn mind_the_ground(&mut self) {
        let at = self.state().position;
        if at.y < self.sim.environment().height(at.x, at.z) - SUNK {
            self.set_upright();
        }
    }

    /// Back to where the drive or flight began, with the bodywork as new.
    pub fn restart(&mut self) {
        self.sim.repair(self.id);
        self.place(self.start.x, self.start.z, self.start.yaw);
        self.launch();
    }

    /// Puts the vehicle upright where it is, heading the same way, dents and all. Over water, a car or a plane
    /// is taken to the nearest dry land instead; a boat that is not in open water, aground
    /// included, is taken to the nearest that is. Returns whether the vehicle was taken to dry
    /// land.
    pub fn set_upright(&mut self) -> bool {
        let state = self.state();
        let (x, z) = (state.position.x, state.position.z);
        let environment = self.sim.environment();
        let boat = matches!(self.config, VehicleConfig::Boat(_));
        let elsewhere = if boat {
            open_water(environment, x, z)
        } else {
            environment
                .water_level(x, z, self.sim.time())
                .and_then(|_| dry_land(environment, x, z))
        }
        .filter(|found| (found.x, found.z) != (x, z));
        match elsewhere {
            Some(found) => self.place(found.x, found.z, found.yaw),
            None => self.place(x, z, heading(state.rotation)),
        }
        elsewhere.is_some() && !boat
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

    /// The time of what is drawn `fraction` of the way from the previous step to the latest one.
    pub fn drawn_time(&self, fraction: f32) -> f64 {
        self.sim.time() - (1.0 - f64::from(fraction)) * STEP
    }

    /// Whether a point is under the surface of the water now. What wheels do there raises no dust
    /// and leaves no mark: the sea writes no depth, so either would be drawn on top of it.
    pub fn under_water(&self, point: DVec3) -> bool {
        self.sim
            .environment()
            .water_level(point.x, point.z, self.sim.time())
            .is_some_and(|level| point.y < level)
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
        let time = self.sim.time();
        if let Some(level) = self.sim.environment().water_level(x, z, time) {
            self.settle(DVec3::new(x, level + ride, z), heading);
            return;
        }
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
        self.settle(position, rotation);
    }

    /// Moves the vehicle there, at rest, and draws it there at once.
    fn settle(&mut self, position: DVec3, rotation: DQuat) {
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

/// Whether a vehicle that stands on wheels is flying: off the ground and out of the water. With no wheel to ask, as before
/// the first step or when the telemetry has just been cleared, nothing says it has.
fn in_the_air(telemetry: &Telemetry) -> bool {
    !telemetry.wheels.is_empty()
        && telemetry.wheels.iter().all(|w| w.contact.is_none())
        && telemetry.water.is_empty()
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
    use triphibian_sim::{
        BoatConfig, CarConfig, Controls, EndlessWorld, Environment, FlatConfig, FlatWorld,
        PlaneConfig,
    };

    fn car() -> VehicleConfig {
        VehicleConfig::Car(CarConfig::standard())
    }

    /// The car in the flat world of a file.
    fn flat(text: &str) -> Physics {
        let world = FlatWorld::new(FlatConfig::from_toml(text).expect("valid"));
        Physics::new(car(), &Scene::Flat(Arc::new(world)), None, None)
    }

    fn proving() -> Physics {
        flat(include_str!("../../../assets/worlds/proving.toml"))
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

    #[test]
    fn dents_stay_when_the_car_is_put_on_its_wheels_and_go_when_it_starts_again() {
        let deepest = |physics: &Physics| {
            let dents = physics.sim.dents(physics.id).expect("a shell");
            dents.moved.iter().map(|m| m.length()).fold(0.0, f64::max)
        };
        let mut physics = proving();
        let state = physics.state();
        let ahead = state.rotation * DVec3::NEG_Z;
        physics.sim.add_obstacle(Obstacle {
            half_extents: DVec3::new(3.0, 3.0, 0.5),
            position: state.position + ahead * 5.0,
            rotation: state.rotation,
            surface: triphibian_sim::Surface {
                friction: 0.6,
                kind: triphibian_sim::SurfaceKind::Metal,
            },
        });
        physics.sim.set_velocity(physics.id, ahead * 15.0);
        drive(&mut physics, 0.0, 1.0, |_| ());
        let dented = deepest(&physics);
        assert!(dented > 0.2, "dented by {dented}");
        physics.set_upright();
        assert!((deepest(&physics) - dented).abs() < 0.03);
        physics.restart();
        assert!(deepest(&physics) < 1e-6);
    }

    #[test]
    fn a_rigid_vehicle_has_no_dents() {
        let world = FlatConfig::from_toml(include_str!("../../../assets/worlds/proving.toml"));
        let scene = Scene::Flat(Arc::new(FlatWorld::new(world.expect("valid"))));
        let mut config = car();
        config.make_rigid();
        let mut physics = Physics::new(config, &scene, None, None);
        assert!(physics.sim.dents(physics.id).is_none());
        physics.restart();
    }

    #[test]
    fn a_hull_that_drives_flies_or_floats_hits_nothing() {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world.clone());
        let boat = VehicleConfig::Boat(BoatConfig::standard());
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        for (name, mut physics, seconds) in [
            ("car", Physics::new(car(), &scene, None, None), 4.0),
            (
                "taking off",
                Physics::new(plane.clone(), &scene, None, None),
                4.0,
            ),
            (
                "flying",
                Physics::new(plane, &scene, None, Some(300.0)),
                4.0,
            ),
            ("boat", Physics::new(boat, &scene, None, None), 8.0),
        ] {
            drive(&mut physics, 1.0, seconds, |_| ());
            assert!(physics.state().velocity.length() > 8.0, "{name} moves");
            let impacts = physics.sim.take_impacts(physics.id);
            assert!(impacts.is_empty(), "{name}: {impacts:?}");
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

    /// Drives the slalom at about 8 m/s along the line `path`, x for each z, and returns how far
    /// it got in 45 s.
    fn slalom(path: impl Fn(f64) -> f64) -> f64 {
        let mut physics = flat(include_str!("../../../assets/worlds/slalom.toml"));
        physics.place(path(30.0), 30.0, 0.0);
        for _ in 0..(45.0 / STEP) as usize {
            let state = physics.state();
            let ahead = state.position.z - 6.0;
            let aim = DVec3::new(path(ahead), state.position.y, ahead) - state.position;
            let off = state.rotation.inverse() * aim;
            let controls = Controls {
                throttle: (0.5 * (8.0 - physics.forward_speed())).clamp(0.0, 1.0),
                steering: (2.0 * off.x / -off.z).clamp(-1.0, 1.0),
                ..Controls::default()
            };
            physics.sim.set_controls(physics.id, controls);
            physics.step();
            if physics.state().position.z < -235.0 {
                break;
            }
        }
        physics.state().position.z
    }

    #[test]
    fn the_slalom_is_driven_by_weaving_and_not_by_going_straight() {
        let weaving = slalom(|z| 1.6 * (std::f64::consts::PI * z.min(0.0) / 20.0).cos());
        assert!(weaving < -235.0, "stopped at {weaving}");
        for x in [-0.9, -0.5, 0.0, 0.5, 0.9] {
            let straight = slalom(|_| x);
            assert!(straight > -30.0, "from x = {x} it got to {straight}");
        }
    }

    #[test]
    fn the_jump_at_the_end_of_the_slalom_can_be_landed() {
        let mut physics = flat(include_str!("../../../assets/worlds/slalom.toml"));
        assert_eq!(physics.state().position.z, 30.0);
        physics.place(0.0, -246.0, 0.0);
        physics.sim.set_velocity(physics.id, DVec3::NEG_Z * 13.0);
        let mut airborne = 0;
        drive(&mut physics, 0.3, 3.5, |p| {
            airborne += u32::from(p.telemetry().wheels.iter().all(|w| w.contact.is_none()));
        });
        assert!(f64::from(airborne) * STEP > 0.3, "never left the ground");
        assert!(upright(&physics) > 0.9, "did not land on its wheels");
        assert!(
            physics.state().position.z < -287.0,
            "{}",
            physics.state().position
        );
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

    /// Starts in the sea, is left there, and is then taken to land by T.
    fn left_in_the_sea_and_brought_back(vehicle: VehicleConfig) {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world.clone());
        let at = sea(&world);
        let mut physics = Physics::new(vehicle, &scene, Some((at, 0.0, None)), None);
        let started = physics.state().position;
        assert!(started.y > SEA_LEVEL, "started on the bed: {started}");
        drive(&mut physics, 0.0, 10.0, |_| {});
        let floating = physics.state().position;
        assert!(floating.distance(started) < 5.0, "moved to {floating}");
        assert!(!physics.telemetry().water.is_empty());
        assert!(!physics.flight().airborne);
        assert!(upright(&physics) > 0.9);

        assert!(physics.set_upright());
        drive(&mut physics, 0.0, 3.0, |_| {});
        let land = physics.state().position;
        assert!(world.height(land.x, land.z) > SEA_LEVEL + 1.0, "{land}");
        assert!(physics.telemetry().water.is_empty());
        assert!(upright(&physics) > 0.9 && physics.state().velocity.length() < 2.0);
    }

    #[test]
    fn a_car_stays_in_the_sea_until_t_takes_it_to_land() {
        left_in_the_sea_and_brought_back(car());
    }

    #[test]
    fn a_plane_stays_in_the_sea_until_t_takes_it_to_land() {
        left_in_the_sea_and_brought_back(VehicleConfig::Plane(PlaneConfig::standard()));
    }

    #[test]
    fn over_land_t_does_not_move_the_vehicle_elsewhere() {
        let mut physics = proving();
        physics.place(5.0, 12.0, 0.7);
        assert!(!physics.set_upright());
        let at = physics.state().position;
        assert!(
            (at.x - 5.0).abs() < 0.1 && (at.z - 12.0).abs() < 0.1,
            "{at}"
        );
        assert!((heading(physics.state().rotation) - 0.7).abs() < 0.01);
    }

    #[test]
    fn a_boat_starts_afloat_and_t_leaves_it_on_the_water() {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world.clone());
        let boat = VehicleConfig::Boat(BoatConfig::standard());
        let mut physics = Physics::new(boat, &scene, None, None);
        drive(&mut physics, 0.0, 5.0, |_| {});
        let at = physics.state().position;
        assert!(world.height(at.x, at.z) < SEA_LEVEL - 3.0, "{at}");
        assert!(at.y.abs() < 1.0 && upright(&physics) > 0.95, "{at}");

        let heading_before = heading(physics.state().rotation);
        assert!(!physics.set_upright());
        let after = physics.state().position;
        assert!((after - at).with_y(0.0).length() < 0.1, "{after}");
        assert!((heading(physics.state().rotation) - heading_before).abs() < 0.01);
    }

    #[test]
    fn the_seabed_is_under_water_and_the_runway_is_not() {
        let world = Arc::new(EndlessWorld::new(42));
        let physics = Physics::new(car(), &Scene::Endless(world.clone()), None, None);
        let ashore = world.start();
        let dry = DVec3::new(ashore.x, world.height(ashore.x, ashore.z), ashore.z);
        assert!(!physics.under_water(dry));
        let out = open_water(&*world, ashore.x, ashore.z).expect("a sea");
        let bed = DVec3::new(out.x, world.height(out.x, out.z), out.z);
        assert!(physics.under_water(bed));
        assert!(!physics.under_water(bed.with_y(SEA_LEVEL + 2.0)));
    }

    #[test]
    fn t_takes_a_boat_that_is_aground_out_to_open_water() {
        let world = Arc::new(EndlessWorld::new(42));
        let scene = Scene::Endless(world.clone());
        let boat = VehicleConfig::Boat(BoatConfig::standard());
        let mut physics = Physics::new(boat, &scene, None, None);
        // On the runway, well away from any water.
        let ashore = world.start();
        physics.place(ashore.x, ashore.z, ashore.yaw);
        drive(&mut physics, 0.0, 1.0, |_| {});
        assert!(physics.telemetry().water.is_empty());

        assert!(!physics.set_upright(), "it was not taken to dry land");
        drive(&mut physics, 0.0, 3.0, |_| {});
        let at = physics.state().position;
        assert!(world.height(at.x, at.z) < SEA_LEVEL - 3.0, "{at}");
        assert!(at.y.abs() < 1.0 && upright(&physics) > 0.95, "{at}");
        assert!(!physics.telemetry().water.is_empty());
    }
}
