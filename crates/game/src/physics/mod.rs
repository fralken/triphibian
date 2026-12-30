//! The simulation as a resource: stepped at its own fixed rate and drawn in between steps.

use bevy::prelude::*;
use triphibian_sim::{
    AirBrakeConfig, DQuat, DVec3, EngineTelemetry, FoilSpec, GRAVITY, Ground, HelicopterConfig,
    Impact, JetConfig, SEA_LEVEL, STEP, Simulation, Splash, Start, Telemetry, VehicleConfig,
    VehicleId, VehicleState, dry_land, open_water,
};

use crate::scene::{Origin, Scene};

/// A vehicle this far below the ground has fallen through it.
const SUNK: f64 = 2.0;
/// A vehicle without wheels is flying when all of it is higher than this over the ground, in metres.
const CLEAR: f64 = 0.3;
/// Least speed of an aircraft that starts in the air, in m/s.
const LAUNCH: f64 = 45.0;
/// Margin below the stall angle at which the warning sounds, in radians.
const WARNING: f64 = 0.05;
/// The warning follows the angle of attack of the wing smoothed over about this many seconds. A
/// key pulls the stick all the way back in half a second, and the angle swings past the warning
/// for a moment at every take-off, with the wing in no danger.
const WARNING_DELAY: f64 = 0.3;
/// This far past its stall angle the flow has left the wing altogether, in radians: the ten degrees
/// over which a strip of wing turns into a flat plate.
const LET_GO: f64 = 0.17;
/// A jolt is what is left of the acceleration of the vehicle over the first of these times, in
/// seconds, without its mean over the second: a tight turn is not a jolt, a wall is.
const JOLT: (f64, f64) = (1.0 / 60.0, 0.2);
/// How far below its stall angle the wing is taken to be when it is not flying, in radians.
const FAR: f64 = 0.5;

pub struct PhysicsPlugin;

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_seconds(STEP))
            .add_systems(FixedUpdate, step)
            // After the steps of the frame, for the effects that read what they did.
            .add_systems(Update, gather_events);
    }
}

/// Takes what the water did to the hull, and what the hull hit, since the last frame, once for all
/// who want it.
pub fn gather_events(mut physics: ResMut<Physics>) {
    physics.gather();
}

fn step(mut physics: ResMut<Physics>) {
    physics.step();
}

#[derive(Clone, Copy)]
struct Pose {
    position: DVec3,
    rotation: DQuat,
}

/// How the velocity of the vehicle has been changing.
#[derive(Clone, Copy, Debug, Default)]
struct Motion {
    velocity: DVec3,
    /// Mean acceleration over the two times of [`JOLT`], in m/s².
    sudden: DVec3,
    usual: DVec3,
    /// The strongest jolt since it was last taken, in g.
    jolt: f64,
}

impl Motion {
    /// Just put there with this velocity: that is not a jolt.
    fn at(velocity: DVec3) -> Self {
        Self {
            velocity,
            ..Self::default()
        }
    }

    /// Takes in the velocity after one more step.
    fn follow(&mut self, velocity: DVec3) {
        let acceleration = (velocity - self.velocity) / STEP;
        self.velocity = velocity;
        self.sudden += (acceleration - self.sudden) * (1.0 - (-STEP / JOLT.0).exp());
        self.usual += (acceleration - self.usual) * (1.0 - (-STEP / JOLT.1).exp());
        self.jolt = self.jolt.max((self.sudden - self.usual).length() / GRAVITY);
    }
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
    /// How far the wing is past its stall: 0 while it holds, 1 when the flow has left it.
    pub stall: f64,
}

/// The speed at which an aircraft starts in the air, in m/s: well above its stall. A helicopter
/// starts standing still.
fn launch_speed(config: &VehicleConfig) -> f64 {
    match config {
        VehicleConfig::Plane(plane) => LAUNCH.max(1.4 * plane.stall_speed()),
        VehicleConfig::Car(_) | VehicleConfig::Boat(_) | VehicleConfig::Helicopter(_) => 0.0,
    }
}

/// The lifting strips of an aircraft, and what each hangs on: the index of the attachment and the point
/// about which it bends. `None` for what does not bend.
fn strips(config: &VehicleConfig) -> (Vec<FoilSpec>, Vec<Option<(usize, DVec3)>>) {
    match config {
        VehicleConfig::Plane(_) | VehicleConfig::Helicopter(_) => {
            let attached = config.attached();
            let held = |on: Option<usize>| on.and_then(|on| Some((on, attached.get(on)?.pivot)));
            let strips = config.held_strips().into_iter();
            strips.map(|(strip, on)| (strip, held(on))).unzip()
        }
        VehicleConfig::Car(_) | VehicleConfig::Boat(_) => (Vec::new(), Vec::new()),
    }
}

/// The simulator and the vehicle the player drives or flies.
#[derive(Resource)]
pub struct Physics {
    pub sim: Simulation,
    pub id: VehicleId,
    pub config: VehicleConfig,
    /// Lifting strips of an aircraft, in the order of their telemetry.
    pub strips: Vec<FoilSpec>,
    held: Vec<Option<(usize, DVec3)>>,
    altitude: Option<f64>,
    previous: Pose,
    current: Pose,
    /// The same two of everything else that moves, in the order of the simulation.
    things: Vec<[Pose; 2]>,
    start: Start,
    /// How far the angle of attack of the wing is above its stall angle (below, if negative),
    /// smoothed over a short time: what the stall warning goes by.
    wing_margin: f64,
    /// What the water did to the hull in the last frame, what the hull hit, and the time the
    /// frame covered.
    pub splashes: Vec<Splash>,
    pub impacts: Vec<Impact>,
    pub gathered_for: f64,
    /// The strongest jolt the vehicle took in that time, in g, whatever gave it: a wall, the
    /// ground, a wave.
    pub jolt: f64,
    /// The work that bent wheels, wings and tail further in that time, in joules.
    pub bending: f64,
    /// How far each of them was bent then, in radians.
    bent: Vec<f64>,
    motion: Motion,
    /// Steps taken since these were gathered.
    steps: u32,
}

impl Physics {
    /// `at` is where to start instead of the usual place, as (x, z, yaw in radians); `altitude`, how
    /// many metres above the ground.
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
                sim.furnish(world);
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
        // What lives on the water starts there, as near as can be to where it was asked for.
        if config.afloat() {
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
        let id = sim.spawn(config.damageable(
            DVec3::new(start.x, ground, start.z),
            DQuat::from_rotation_y(start.yaw),
        ));
        let pose = pose(&sim.state(id));
        let (strips, held) = strips(&config);
        let mut physics = Self {
            sim,
            id,
            strips,
            held,
            config,
            altitude,
            previous: pose,
            current: pose,
            things: Vec::new(),
            start,
            wing_margin: -FAR,
            splashes: Vec::new(),
            impacts: Vec::new(),
            gathered_for: 0.0,
            jolt: 0.0,
            bending: 0.0,
            bent: Vec::new(),
            motion: Motion::default(),
            steps: 0,
        };
        physics.launch();
        physics.find_things();
        physics
    }

    /// Takes the things for drawn where they are, as when they have just been put there.
    fn find_things(&mut self) {
        let sim = &self.sim;
        let there = sim.things().map(|(id, _)| [pose(&sim.thing(id)); 2]);
        self.things = there.collect();
    }

    /// Takes from the simulation what happened since this was last done.
    fn gather(&mut self) {
        self.gathered_for = f64::from(std::mem::take(&mut self.steps)) * STEP;
        self.splashes = self.sim.take_splashes(self.id);
        self.impacts = self.sim.take_impacts(self.id);
        self.jolt = std::mem::take(&mut self.motion.jolt);
        let bends = self.sim.bends(self.id);
        let angles = bends.iter().map(|b| b.angle_between(DQuat::IDENTITY));
        let before = std::mem::replace(&mut self.bent, angles.collect());
        self.bending = if self.bent == before {
            0.0
        } else {
            // What was straightened did no work.
            let further = self.bent.iter().zip(&before).map(|(b, a)| (b - a).max(0.0));
            let held = self.config.attached();
            held.iter()
                .zip(further)
                .map(|(on, by)| on.strength * by)
                .sum()
        };
    }

    /// Goes on with other numbers for the vehicle, of the same kind, from where it is and as it moves. It
    /// comes out without dents, and straight.
    pub fn revise(&mut self, config: VehicleConfig) {
        let spec = config.damageable(DVec3::ZERO, DQuat::IDENTITY);
        self.sim.replace(self.id, spec);
        (self.strips, self.held) = strips(&config);
        self.config = config;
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
            let speed = launch_speed(&self.config);
            self.sim
                .set_velocity(self.id, heading * DVec3::NEG_Z * speed);
        }
        self.current = pose(&self.sim.state(self.id));
        self.previous = self.current;
        self.wing_margin = -FAR;
        self.motion = Motion::at(self.state().velocity);
    }

    /// Whether the vehicle has wings: a lever for a throttle, a stall to warn of, vapour and
    /// trails. Spelt out kind by kind, so that a new one cannot be forgotten.
    pub fn is_plane(&self) -> bool {
        match self.config {
            VehicleConfig::Plane(_) => true,
            VehicleConfig::Car(_) | VehicleConfig::Boat(_) | VehicleConfig::Helicopter(_) => false,
        }
    }

    /// The helicopter, if the vehicle is one.
    pub fn helicopter(&self) -> Option<&HelicopterConfig> {
        match &self.config {
            VehicleConfig::Helicopter(helicopter) => Some(helicopter),
            _ => None,
        }
    }

    /// Whether the vehicle flies: it feels the wind and is seen from high up.
    pub fn flies(&self) -> bool {
        self.is_plane() || self.helicopter().is_some()
    }

    /// The jet engine of an aircraft that has one.
    pub fn jet(&self) -> Option<&JetConfig> {
        match &self.config {
            VehicleConfig::Plane(plane) => plane.jet.as_ref(),
            VehicleConfig::Car(_) | VehicleConfig::Boat(_) | VehicleConfig::Helicopter(_) => None,
        }
    }

    /// How far a jet engine is above idle now, from 0 to 1; it follows the throttle slowly. Always 0 without one,
    /// or when it does not push, as in water.
    pub fn jet_power(&self) -> f32 {
        let (Some(jet), Some(engine)) = (self.jet(), self.engine()) else {
            return 0.0;
        };
        if engine.thrust <= 0.0 {
            return 0.0;
        }
        let rpm = engine.speed * 60.0 / std::f64::consts::TAU;
        let range = (jet.max_rpm - jet.idle_rpm).max(1.0);
        // The revolutions grow with the square root of the power.
        ((rpm - jet.idle_rpm) / range).clamp(0.0, 1.0).powi(2) as f32
    }

    /// The air brake of an aircraft that has one.
    pub fn air_brake(&self) -> Option<&AirBrakeConfig> {
        match &self.config {
            VehicleConfig::Plane(plane) => plane.air_brake.as_ref(),
            VehicleConfig::Car(_) | VehicleConfig::Boat(_) | VehicleConfig::Helicopter(_) => None,
        }
    }

    /// Where a point of a lifting strip is now that what holds the strip may be bent, both in hull
    /// coordinates.
    pub fn on_strip(&self, strip: usize, point: DVec3) -> DVec3 {
        let Some((on, pivot)) = self.held.get(strip).copied().flatten() else {
            return point;
        };
        let bends = self.sim.bends(self.id);
        bends
            .get(on)
            .map_or(point, |bend| pivot + *bend * (point - pivot))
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
        let airborne = self.in_the_air();
        // Slower than this, the angle of the flow means nothing.
        let flying = airspeed > 10.0;
        let mut lift = 0.0;
        for (strip, foil) in self.strips.iter().zip(&telemetry.foils) {
            // What stands upright, as a fin or a rudder in the water, holds nothing up.
            if strip.normal.y.abs() > 0.5 {
                lift += foil.lift;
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
            stall: (self.wing_margin / LET_GO).clamp(0.0, 1.0),
        }
    }

    /// How far the most loaded strip of the wing is above its stall angle, in radians, or `FAR`
    /// below it when the aircraft is not flying. The wing is the strips ahead of the middle.
    fn wing_margin_now(&self) -> f64 {
        let telemetry = self.telemetry();
        let flying = self.state().velocity.length() > 10.0 && self.in_the_air();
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
        for ([previous, current], (id, _)) in self.things.iter_mut().zip(self.sim.things()) {
            *previous = *current;
            *current = pose(&self.sim.thing(id));
        }
        self.steps += 1;
        if self.is_plane() {
            let ease = 1.0 - (-STEP / WARNING_DELAY).exp();
            self.wing_margin += (self.wing_margin_now() - self.wing_margin) * ease;
        }
        self.motion.follow(self.state().velocity);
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

    /// Back to where the drive or flight began, with the bodywork as new, and everything that was
    /// pushed about back in its place.
    pub fn restart(&mut self) {
        self.sim.restore_things();
        self.find_things();
        self.sim.repair(self.id);
        self.place(self.start.x, self.start.z, self.start.yaw);
        self.launch();
    }

    /// Puts the vehicle upright where it is, heading the same way, dents and all. Over water, what
    /// has wheels is taken to the nearest dry land instead; what lives on the water and is not in
    /// open water, aground included, is taken to the nearest that is. Returns whether the vehicle
    /// was taken elsewhere.
    pub fn set_upright(&mut self) -> bool {
        let state = self.state();
        let (x, z) = (state.position.x, state.position.z);
        let environment = self.sim.environment();
        let elsewhere = if self.config.afloat() {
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
        elsewhere.is_some()
    }

    /// Whether the vehicle is flying: off the ground and out of the water. Before the first step,
    /// or when the telemetry has just been cleared, nothing says it is.
    fn in_the_air(&self) -> bool {
        let telemetry = self.telemetry();
        if !telemetry.water.is_empty() {
            return false;
        }
        if self.config.has_wheels() {
            let wheels = &telemetry.wheels;
            return !wheels.is_empty() && wheels.iter().all(|w| w.contact.is_none());
        }
        // With no wheel to ask, by how high the lowest corner of its hulls is.
        // The skids of a helicopter reach further down.
        let skids = self.helicopter().and_then(|h| Some((h, h.skids?)));
        let legs = skids.map_or(0.0, |(h, skids)| -skids.bottom - h.body.half_extents[1]);
        !telemetry.engines.is_empty() && self.clearance() > legs + CLEAR
    }

    /// Height over the ground, or the bed of the sea, of the lowest corner of the hulls.
    fn clearance(&self) -> f64 {
        let state = self.state();
        let environment = self.sim.environment();
        let mut lowest = f64::MAX;
        for hull in self.config.hulls() {
            for (x, z) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                let corner = hull.centre + hull.half_extents * DVec3::new(x, -1.0, z);
                let at = state.position + state.rotation * corner;
                lowest = lowest.min(at.y - environment.height(at.x, at.z));
            }
        }
        lowest
    }

    pub fn state(&self) -> VehicleState {
        self.sim.state(self.id)
    }

    pub fn telemetry(&self) -> &Telemetry {
        self.sim.telemetry(self.id)
    }

    /// Whether the outboard engine is the one at work: always in a boat, and in a car that has one
    /// when it is in the water with no wheel on the ground.
    pub fn by_outboard(&self) -> bool {
        let telemetry = self.telemetry();
        self.config.outboard().is_some()
            && (!self.config.has_wheels()
                || !telemetry.water.is_empty()
                    && telemetry.wheels.iter().all(|w| w.contact.is_none()))
    }

    /// The engine to show and to hear. Afloat, that of the wheels runs free and says nothing.
    pub fn engine(&self) -> Option<&EngineTelemetry> {
        let engines = &self.telemetry().engines;
        if self.by_outboard() {
            engines.last()
        } else {
            engines.first()
        }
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
        between([self.previous, self.current], origin, fraction)
    }

    /// The same for the other things that move, in the order of the simulation.
    pub fn drawn_things(
        &self,
        origin: &Origin,
        fraction: f32,
    ) -> impl Iterator<Item = (Vec3, Quat)> {
        let things = self.things.iter();
        things.map(move |poses| between(*poses, origin, fraction))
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
        self.motion = Motion::at(self.state().velocity);
    }
}

/// Heading of a vehicle, in radians to the left of -z.
fn heading(rotation: DQuat) -> f64 {
    let nose = rotation * DVec3::NEG_Z;
    (-nose.x).atan2(-nose.z)
}

/// Where to draw what moved from the first of these poses to the second, `fraction` of the way.
fn between([previous, current]: [Pose; 2], origin: &Origin, fraction: f32) -> (Vec3, Quat) {
    let fraction = f64::from(fraction);
    let position = previous.position.lerp(current.position, fraction);
    let rotation = previous.rotation.slerp(current.rotation, fraction);
    (origin.drawn(position), rotation.as_quat())
}

fn pose(state: &VehicleState) -> Pose {
    Pose {
        position: state.position,
        rotation: state.rotation,
    }
}

#[cfg(test)]
mod tests;
