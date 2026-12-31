//! The world and its vehicles, advanced by fixed steps.

use std::collections::HashMap;

use glam::{DQuat, DVec3};
use rapier3d_f64::prelude::*;
use triphibian_environment::{Environment, FlatWorld, Surface, SurfaceKind};

use crate::attachment::{Attached, Contacts, Yield};
use crate::body::{Body, RigidMounts};
use crate::forces::On;
use crate::ground::{RapierGround, vehicle_of};
use crate::impact::{Push, pushes};
use crate::shell::{Shell, box_inertia, core_box, core_groups};
use crate::terrain::Terrain;
use crate::thing::{Thing, thing_of};
use crate::{
    AttachmentSpec, Controls, Dents, ForceModel, GRAVITY, Ground, Impact, Obstacle, Outline, STEP,
    ShellConfig, Splash, Step, Telemetry, ThingId,
};

/// Identifies a vehicle of a [`Simulation`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VehicleId(pub(crate) usize);

/// The shape of a [`HullPart`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PartShape {
    /// A box, given by its half sizes in metres.
    Box(DVec3),
    /// A wheel or the disc of a propeller, turning about its x axis.
    Disc {
        /// In metres.
        radius: f64,
        /// Along the axis, in metres.
        width: f64,
    },
}

/// How a [`HullPart`] is fixed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fixing {
    /// It is one with the hull.
    Rigid,
    /// It hangs on the one of the [`VehicleSpec::attachments`] with this number, and bends with it. With
    /// no such attachment it is one with the hull.
    Attachment(usize),
    /// It is hit with this force at most, in newtons, and lets go of what pushes harder, as the
    /// blades of a propeller do. Nothing of it stays bent.
    Gives(f64),
}

/// Which contacts of a [`HullPart`] count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    /// All of them.
    All,
    /// It is the wheel with this number in the telemetry, and follows it on its springs. They carry
    /// it over the ground and whatever does not reach the height of its hub; the rest it hits.
    Wheel(usize),
    /// All but those that push it along this unit vector of the hull: they are left to the bodywork
    /// that it stands in front of, as a propeller before the nose.
    Except(DVec3),
}

/// A further part of a hull, such as a wing: it collides but adds no mass of its own.
#[derive(Clone, Copy, Debug)]
pub struct HullPart {
    /// Its shape and size.
    pub shape: PartShape,
    /// Centre in hull coordinates.
    pub position: DVec3,
    /// Orientation in hull coordinates.
    pub rotation: DQuat,
    /// How it is fixed.
    pub fixing: Fixing,
    /// Which contacts count.
    pub touch: Touch,
}

impl HullPart {
    /// A box that is one with the hull.
    pub fn solid(half_extents: DVec3, position: DVec3, rotation: DQuat) -> Self {
        Self {
            shape: PartShape::Box(half_extents),
            position,
            rotation,
            fixing: Fixing::Rigid,
            touch: Touch::All,
        }
    }
}

/// Everything needed to put a vehicle in the world. The hull is a box, but for its top.
pub struct VehicleSpec {
    /// Half width, half height and half length of the hull, in metres.
    pub half_extents: DVec3,
    /// How high its top is from nose to tail.
    pub top: Outline,
    /// Mass in kg.
    pub mass: f64,
    /// Centre of mass relative to the centre of the hull.
    pub centre_of_mass: DVec3,
    /// Moments of inertia about the hull axes, in kg m². `None` for that of an even box.
    pub inertia: Option<DVec3>,
    /// What collides with the world besides the hull.
    pub parts: Vec<HullPart>,
    /// What holds the parts that bend when they are hit hard. Wheels and strips of wing know which one
    /// they hang on; where there is none, they are one with the hull.
    pub attachments: Vec<AttachmentSpec>,
    /// Friction coefficient of the hull when it scrapes something.
    pub friction: f64,
    /// Position of the centre of the hull.
    pub position: DVec3,
    /// Orientation of the hull.
    pub rotation: DQuat,
    /// Initial velocity in m/s.
    pub velocity: DVec3,
    /// Initial angular velocity in rad/s, in world coordinates.
    pub angular_velocity: DVec3,
    /// The parts producing forces.
    pub models: Vec<Box<dyn ForceModel>>,
    /// Bodywork that can be dented. `None` for a hull that is rigid all through.
    pub shell: Option<ShellConfig>,
}

impl VehicleSpec {
    /// A level, rigid hull at rest at the origin, with no force models.
    pub fn cuboid(half_extents: DVec3, mass: f64) -> Self {
        Self {
            half_extents,
            top: Outline::default(),
            mass,
            centre_of_mass: DVec3::ZERO,
            inertia: None,
            parts: Vec::new(),
            attachments: Vec::new(),
            friction: 0.5,
            position: DVec3::ZERO,
            rotation: DQuat::IDENTITY,
            velocity: DVec3::ZERO,
            angular_velocity: DVec3::ZERO,
            models: Vec::new(),
            shell: None,
        }
    }
}

fn block(half_extents: DVec3, position: DVec3) -> ColliderBuilder {
    ColliderBuilder::cuboid(half_extents.x, half_extents.y, half_extents.z).translation(position)
}

/// A hull that is rigid all through: a solid under each straight piece of its outline.
fn solids(half_extents: DVec3, top: &Outline) -> Vec<ColliderBuilder> {
    let DVec3 { x, y: low, .. } = half_extents;
    let mut points: Vec<[f64; 2]> = top.points(half_extents).collect();
    points.extend(
        top.stations(half_extents)
            .iter()
            .map(|&z| [z, top.at(z, half_extents)]),
    );
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    points.dedup_by(|a, b| (a[0] - b[0]).abs() < 0.02);
    let solid = |ends: &[[f64; 2]]| {
        let ([from, a], [to, b]) = (ends[0], ends[1]);
        if a == b && top.breadth(from, half_extents) == 1.0 {
            let half = DVec3::new(x, (a + low) / 2.0, (to - from) / 2.0);
            return block(half, DVec3::new(0.0, (a - low) / 2.0, (from + to) / 2.0));
        }
        let end = |[z, high]: [f64; 2]| {
            let x = x * top.breadth(z, half_extents);
            [(-x, -low), (x, -low), (-x, high), (x, high)].map(|(x, y)| DVec3::new(x, y, z))
        };
        let corners = [end([from, a]), end([to, b])].concat();
        ColliderBuilder::convex_hull(&corners).expect("a solid with eight corners")
    };
    points.windows(2).map(solid).collect()
}

/// Motion of a vehicle, or of a thing, at the end of the last step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleState {
    /// Position of the centre of the hull, or of the thing.
    pub position: DVec3,
    /// Orientation.
    pub rotation: DQuat,
    /// Velocity of the centre of mass, in m/s.
    pub velocity: DVec3,
    /// Angular velocity in rad/s, in world coordinates.
    pub angular_velocity: DVec3,
}

impl VehicleState {
    fn of(body: &RigidBody) -> Self {
        Self {
            position: body.translation(),
            rotation: *body.rotation(),
            velocity: body.linvel(),
            angular_velocity: body.angvel(),
        }
    }
}

struct Vehicle {
    mounts: RigidMounts,
    models: Vec<Box<dyn ForceModel>>,
    controls: Controls,
    /// The controls as the models left them in the last step.
    moved: Controls,
    telemetry: Telemetry,
    /// Not yet taken; at most one for each cell of the hull.
    splashes: Vec<Splash>,
    /// Not yet taken, with what was hit; at most one for each.
    impacts: Vec<(ColliderHandle, Impact)>,
}

impl Vehicle {
    /// Adds what the water did to the faces of the hull in this step to the splashes. It only
    /// reads the telemetry: what is gathered, or taken, does not change the motion.
    fn gather_splashes(&mut self, dt: f64) {
        for water in &self.telemetry.water {
            let size = water.push.length();
            if size == 0.0 {
                continue;
            }
            let impulse = water.push * dt;
            match self.splashes.iter_mut().find(|s| s.cell == water.cell) {
                Some(splash) => {
                    splash.impulse += impulse;
                    if size > splash.peak {
                        splash.peak = size;
                        splash.point = water.point;
                    }
                }
                None => self.splashes.push(Splash {
                    cell: water.cell,
                    point: water.point,
                    impulse,
                    peak: size,
                }),
            }
        }
    }
}

/// The world, its vehicles, and the things that they can push about.
///
/// Two simulations built the same way and given the same controls at the same steps follow
/// bit-identical trajectories.
pub struct Simulation {
    world: PhysicsWorld,
    environment: Box<dyn Environment>,
    terrain: Terrain,
    vehicles: Vec<Vehicle>,
    /// Hulls, in the same order as `vehicles`.
    hulls: Vec<RigidBodyHandle>,
    /// Shells, in the same order as `vehicles`. The hull of a vehicle that has one is its core.
    shells: Vec<Option<Shell>>,
    /// Parts that bend, in the same order as `vehicles`.
    attached: Vec<Attached>,
    surfaces: HashMap<ColliderHandle, Surface>,
    /// What moves and is not a vehicle, in the order of the [`ThingId`]s.
    things: Vec<Thing>,
    /// Colliders have changed since ray queries were last brought up to date.
    stale_queries: bool,
    steps: u64,
    /// Duration of a step: [`STEP`], except in tests that check what the step changes.
    dt: f64,
}

impl Simulation {
    /// An empty world with standard gravity.
    pub fn new(environment: impl Environment + 'static) -> Self {
        let mut world = PhysicsWorld::new();
        world.gravity = Vector::new(0.0, -GRAVITY, 0.0);
        world.integration_parameters.dt = STEP;
        Self {
            world,
            environment: Box::new(environment),
            terrain: Terrain::default(),
            vehicles: Vec::new(),
            hulls: Vec::new(),
            shells: Vec::new(),
            attached: Vec::new(),
            surfaces: HashMap::new(),
            things: Vec::new(),
            stale_queries: false,
            steps: 0,
            dt: STEP,
        }
    }

    /// Changes gravity, for experiments.
    pub fn set_gravity(&mut self, gravity: DVec3) {
        self.world.gravity = gravity;
    }

    /// Changes the duration of a step, before the first one.
    #[cfg(test)]
    pub(crate) fn set_step(&mut self, dt: f64) {
        self.dt = dt;
        self.world.integration_parameters.dt = dt;
    }

    /// Adds a vehicle.
    ///
    /// # Panics
    ///
    /// If its shell is too heavy for the inertia of the hull. Vehicle files are checked for that
    /// when they are read.
    pub fn spawn(&mut self, spec: VehicleSpec) -> VehicleId {
        self.insert(spec);
        self.stale_queries = true;
        self.prepare(true);
        VehicleId(self.vehicles.len() - 1)
    }

    /// Adds a vehicle as the last one, without looking for what it touches.
    fn insert(&mut self, spec: VehicleSpec) {
        let size = spec.half_extents;
        let inertia = spec.inertia.unwrap_or_else(|| box_inertia(size, spec.mass));
        let (mass, solids, groups) = match &spec.shell {
            None => (
                MassProperties::new(spec.centre_of_mass, spec.mass, inertia),
                solids(size, &spec.top),
                InteractionGroups::default(),
            ),
            Some(shell) => (
                shell
                    .core(size, &spec.top, spec.mass, spec.centre_of_mass, inertia)
                    .expect("the shell must leave a sound core"),
                vec![core_box(size, &spec.top)],
                core_groups(),
            ),
        };
        let body = RigidBodyBuilder::dynamic()
            .additional_mass_properties(mass)
            .pose(Pose::from_parts(spec.position, spec.rotation))
            .linvel(spec.velocity)
            .angvel(spec.angular_velocity)
            // A sleeping body ignores gentle forces.
            .can_sleep(false)
            // The terrain mesh has no thickness: fast hulls need continuous detection.
            .ccd_enabled(true);
        // The mass is all given to the body, so that its centre can be chosen.
        let hull = self.world.insert_body(body);
        let skin = Surface {
            friction: spec.friction,
            kind: SurfaceKind::Metal,
        };
        for solid in solids {
            let collider = solid
                .density(0.0)
                .collision_groups(groups)
                .friction(spec.friction);
            let collider = self.world.insert_collider(collider, Some(hull));
            self.surfaces.insert(collider, skin);
        }
        self.world.bodies[hull].recompute_mass_properties_from_colliders(&self.world.colliders);
        let mut attached = Attached::new(&spec.attachments);
        for part in &spec.parts {
            let collider = attached.add(*part, hull, groups, spec.friction, &mut self.world);
            self.surfaces.insert(collider, skin);
        }
        let shell = spec.shell.map(|config| {
            Shell::build(
                config,
                size,
                &spec.top,
                spec.mass,
                spec.friction,
                hull,
                &mut self.world,
            )
        });
        for collider in shell.iter().flat_map(|s| s.colliders(&self.world)) {
            self.surfaces.insert(collider, skin);
        }

        let mut mounts = RigidMounts::default();
        mounts.refresh(&self.world.bodies[hull]);
        let mut models = spec.models;
        for model in &mut models {
            model.attach(&mut mounts);
        }
        self.vehicles.push(Vehicle {
            mounts,
            models,
            controls: Controls::default(),
            moved: Controls::default(),
            telemetry: Telemetry::default(),
            splashes: Vec::new(),
            impacts: Vec::new(),
        });
        self.hulls.push(hull);
        self.shells.push(shell);
        self.attached.push(attached);
    }

    /// Puts another vehicle in the place of this one, as when a number of its file is changed while it
    /// moves. The new one goes on from the position, the motion and the controls of the old, and its
    /// parts from the state of the old ones: engines go on turning. It is not dented or bent, and its
    /// telemetry is that of the old one until the next step.
    ///
    /// # Panics
    ///
    /// As [`Simulation::spawn`].
    pub fn replace(&mut self, vehicle: VehicleId, spec: VehicleSpec) {
        let state = self.state(vehicle);
        self.insert(VehicleSpec {
            position: state.position,
            rotation: state.rotation,
            velocity: state.velocity,
            angular_velocity: state.angular_velocity,
            ..spec
        });
        let index = vehicle.0;
        // Taking the old one out puts the last, which is the new one, in its place.
        let old = self.vehicles.swap_remove(index);
        let hull = self.hulls.swap_remove(index);
        let shell = self.shells.swap_remove(index);
        self.attached.swap_remove(index);

        let new = &mut self.vehicles[index];
        for model in &mut new.models {
            for before in &old.models {
                model.take_over(&**before);
            }
        }
        new.controls = old.controls;
        new.moved = old.moved;
        new.telemetry = old.telemetry;
        // Not yet taken by whoever wants them.
        new.splashes = old.splashes;
        new.impacts = old.impacts;

        let skin = shell.iter().flat_map(|shell| shell.colliders(&self.world));
        for collider in skin.chain(self.world.bodies[hull].colliders().to_vec()) {
            self.surfaces.remove(&collider);
        }
        if let Some(shell) = shell {
            shell.remove(&mut self.world);
        }
        self.world.remove_body_with_colliders(hull, true);
    }

    /// Adds something that does not move.
    pub fn add_obstacle(&mut self, obstacle: Obstacle) {
        let collider = obstacle
            .shape
            .collider()
            .position(Pose::from_parts(obstacle.position, obstacle.rotation))
            .friction(obstacle.surface.friction);
        let collider = self.world.insert_collider(collider, None);
        self.surfaces.insert(collider, obstacle.surface);
        self.stale_queries = true;
        self.prepare(true);
    }

    /// Adds something with a mass, in kg, that moves when it is pushed. It comes to rest and then costs
    /// next to nothing, until something touches it.
    pub fn add_thing(&mut self, obstacle: Obstacle, mass: f64) -> ThingId {
        self.add_moored(obstacle, mass, 0.0)
    }

    /// The same for something on a chain that lets it go this far, in metres.
    pub fn add_moored(&mut self, obstacle: Obstacle, mass: f64, moored: f64) -> ThingId {
        let wet = self.environment.highest_water().is_finite();
        let id = ThingId(self.things.len());
        let thing = Thing::new(id, obstacle, mass, moored, wet, &mut self.world);
        self.surfaces.insert(thing.collider, obstacle.surface);
        self.things.push(thing);
        self.stale_queries = true;
        id
    }

    /// Adds all that stands in a flat world: what has a mass as a thing that moves, the rest fixed.
    pub fn furnish(&mut self, world: &FlatWorld) {
        let ground = world.height(0.0, 0.0);
        for described in &world.config().obstacles {
            let surface = world.surface_of(described);
            for post in Obstacle::posts(described, surface, ground) {
                self.add_obstacle(post);
            }
            for obstacle in Obstacle::row(described, surface) {
                if described.mass > 0.0 {
                    self.add_moored(obstacle, described.mass, described.moored);
                } else {
                    self.add_obstacle(obstacle);
                }
            }
        }
    }

    /// Everything that moves and is not a vehicle, as and where it was added, in that order.
    pub fn things(&self) -> impl Iterator<Item = (ThingId, &Obstacle)> {
        let all = self.things.iter().enumerate();
        all.map(|(i, thing)| (ThingId(i), &thing.added))
    }

    /// Motion of a thing.
    pub fn thing(&self, thing: ThingId) -> VehicleState {
        VehicleState::of(&self.world.bodies[self.things[thing.0].body])
    }

    /// Whether a thing is in motion, and not at rest until something touches it.
    pub fn awake(&self, thing: ThingId) -> bool {
        !self.world.bodies[self.things[thing.0].body].is_sleeping()
    }

    /// Sets a thing in motion again, as a touch would.
    pub fn wake(&mut self, thing: ThingId) {
        self.world.wake_up(self.things[thing.0].body, true);
    }

    /// Puts all things back where they were added.
    ///
    /// They are made anew. When they were moved instead, they kept something of the contacts they had,
    /// and one pile in six then fell by itself.
    pub fn restore_things(&mut self) {
        for thing in &self.things {
            self.surfaces.remove(&thing.collider);
            self.world.remove_body(thing.body);
        }
        let wet = self.environment.highest_water().is_finite();
        for (i, thing) in self.things.iter_mut().enumerate() {
            *thing = Thing::new(
                ThingId(i),
                thing.added,
                thing.mass,
                thing.moored,
                wet,
                &mut self.world,
            );
            self.surfaces.insert(thing.collider, thing.added.surface);
        }
        self.stale_queries = true;
    }

    /// The controls a vehicle has at present.
    pub fn controls(&self, vehicle: VehicleId) -> Controls {
        self.vehicles[vehicle.0].controls
    }

    /// The controls as they acted in the last step, after the driver aids changed what was asked:
    /// where the control surfaces really are.
    pub fn moved(&self, vehicle: VehicleId) -> Controls {
        self.vehicles[vehicle.0].moved
    }

    /// Gives a vehicle a velocity, in m/s, as when it starts in the air.
    pub fn set_velocity(&mut self, vehicle: VehicleId, velocity: DVec3) {
        let hull = self.hulls[vehicle.0];
        self.world.bodies[hull].set_linvel(velocity, true);
        if let Some(shell) = &self.shells[vehicle.0] {
            shell.follow(hull, &mut self.world);
        }
    }

    /// Sets the controls of a vehicle. They stay in place until set again.
    pub fn set_controls(&mut self, vehicle: VehicleId, controls: Controls) {
        self.vehicles[vehicle.0].controls = controls.clamped();
    }

    /// Moves a vehicle and stops it, as after a crash. Its controls stay as they are, and its
    /// telemetry is cleared: what it recorded was about the place it left. Dents and bends stay: see
    /// [`Simulation::repair`].
    pub fn place(&mut self, vehicle: VehicleId, position: DVec3, rotation: DQuat) {
        let body = &mut self.world.bodies[self.hulls[vehicle.0]];
        let (before, after) = (*body.position(), Pose::from_parts(position, rotation));
        body.set_position(after, true);
        body.set_linvel(DVec3::ZERO, true);
        body.set_angvel(DVec3::ZERO, true);
        if let Some(shell) = &self.shells[vehicle.0] {
            shell.place(before, after, &mut self.world);
        }
        for model in &mut self.vehicles[vehicle.0].models {
            model.reset();
        }
        self.vehicles[vehicle.0].moved = self.vehicles[vehicle.0].controls;
        self.vehicles[vehicle.0].telemetry.clear();
        self.vehicles[vehicle.0].splashes.clear();
        self.vehicles[vehicle.0].impacts.clear();
        self.attached[vehicle.0].owed();
        self.stale_queries = true;
        self.prepare(true);
    }

    /// Takes the dents out of a vehicle and straightens what is bent, wherever it is and however it
    /// moves. Nothing happens to one that is rigid.
    pub fn repair(&mut self, vehicle: VehicleId) {
        self.attached[vehicle.0].straighten();
        self.vehicles[vehicle.0].mounts.bends.clear();
        if let Some(shell) = &mut self.shells[vehicle.0] {
            shell.repair(self.hulls[vehicle.0], &mut self.world);
            self.stale_queries = true;
            self.prepare(true);
        }
    }

    /// Advances the world by [`STEP`] seconds.
    pub fn step(&mut self) {
        self.prepare(false);
        for (vehicle, hull) in self.vehicles.iter_mut().zip(&self.hulls) {
            vehicle.mounts.refresh(&self.world.bodies[*hull]);
            vehicle.telemetry.clear();
        }

        let time = self.time();
        let mut reactions = Vec::new();
        for (index, vehicle) in self.vehicles.iter_mut().enumerate() {
            let ground = RapierGround {
                world: &self.world,
                environment: &*self.environment,
                surfaces: &self.surfaces,
                vehicles: &self.hulls,
                shells: &self.shells,
                ignoring: Some(VehicleId(index)),
            };
            vehicle.moved = vehicle.controls;
            for model in &mut vehicle.models {
                let mut step = Step {
                    dt: self.dt,
                    time,
                    controls: vehicle.moved,
                    environment: &*self.environment,
                    ground: &ground,
                    body: &mut vehicle.mounts,
                    telemetry: &mut vehicle.telemetry,
                    reactions: &mut reactions,
                };
                model.apply(&mut step);
                vehicle.moved = step.controls;
            }
        }

        for vehicle in &mut self.vehicles {
            vehicle.gather_splashes(self.dt);
        }

        for reaction in reactions {
            match reaction.on {
                On::Vehicle(vehicle) => self.vehicles[vehicle.0]
                    .mounts
                    .apply_force_at(reaction.point, reaction.force),
                On::Thing(thing) => self.push(thing, reaction.point, reaction.force),
            }
        }
        for (vehicle, attached) in self.vehicles.iter_mut().zip(&mut self.attached) {
            for (point, force) in attached.owed() {
                vehicle.mounts.apply_force_at(point, force);
            }
            attached.arrange(&vehicle.telemetry.wheels, &mut self.world);
        }
        for (vehicle, hull) in self.vehicles.iter().zip(&self.hulls) {
            vehicle.mounts.load(&mut self.world.bodies[*hull]);
        }
        for thing in &mut self.things {
            thing.float(&mut self.world, &*self.environment, time, self.dt);
            thing.slow(&mut self.world, self.dt);
        }
        let contacts = Contacts::new(&self.attached, self.dt);
        self.world.step_with_events(&contacts, &());
        let yielded = contacts
            .met()
            .bend(&mut self.attached, &self.hulls, &self.world);
        for met in &yielded {
            let hit = self.world.colliders[met.other].parent();
            if let Some(thing) = hit.and_then(|body| thing_of(&self.world.bodies[body])) {
                self.push(thing, met.point, -(met.normal * met.push + met.rub));
            }
        }
        for (vehicle, attached) in self.vehicles.iter_mut().zip(&self.attached) {
            vehicle.mounts.bends = attached.bent();
        }
        self.steps += 1;
        for (shell, hull) in self.shells.iter_mut().zip(&self.hulls) {
            if let Some(shell) = shell {
                shell.notice(*hull, &self.world);
            }
        }
        self.gather_impacts(&yielded);
    }

    /// Lets a force act on a thing for one step. It is given as an impulse: a force would go on until it
    /// is taken away.
    fn push(&mut self, thing: ThingId, point: DVec3, force: DVec3) {
        let body = &mut self.world.bodies[self.things[thing.0].body];
        body.apply_impulse_at_point(force * self.dt, point, true);
    }

    /// Adds what the hulls touched in this step, and what made their parts yield, to the impacts. It
    /// only reads the world, so that the motion does not depend on what is gathered, or taken.
    fn gather_impacts(&mut self, yielded: &[Yield]) {
        let yielded = yielded.iter().map(|y| Push {
            vehicle: y.vehicle,
            other: y.other,
            point: y.point,
            normal: y.normal,
            impulse: y.push * self.dt,
        });
        let pushes = pushes(&self.world, &self.hulls, &self.shells);
        for push in pushes.into_iter().chain(yielded) {
            let velocity_of = |body: RigidBodyHandle| {
                let core = vehicle_of(body, &self.hulls, &self.shells);
                let body = core.map_or(body, |v| self.hulls[v]);
                self.world.bodies[body].velocity_at_point(push.point)
            };
            let other = self.world.colliders[push.other].parent();
            let velocity =
                velocity_of(self.hulls[push.vehicle]) - other.map_or(DVec3::ZERO, velocity_of);
            let surface = self
                .surfaces
                .get(&push.other)
                .copied()
                .unwrap_or_else(|| self.environment.surface(push.point.x, push.point.z));
            let impact = Impact {
                point: push.point,
                normal: push.normal,
                impulse: push.impulse,
                peak: push.impulse / self.dt,
                slip: velocity.reject_from_normalized(push.normal),
                surface,
            };
            let impacts = &mut self.vehicles[push.vehicle].impacts;
            match impacts.iter_mut().find(|(other, _)| *other == push.other) {
                Some((_, known)) => {
                    let impulse = known.impulse + impact.impulse;
                    if impact.peak > known.peak {
                        *known = impact;
                    }
                    known.impulse = impulse;
                }
                None => impacts.push((push.other, impact)),
            }
        }
    }

    /// Simulated time in seconds.
    pub fn time(&self) -> f64 {
        self.steps as f64 * self.dt
    }

    /// Motion of a vehicle.
    pub fn state(&self, vehicle: VehicleId) -> VehicleState {
        VehicleState::of(&self.world.bodies[self.hulls[vehicle.0]])
    }

    /// What the water did to the hull of a vehicle since this was last asked, and forgets it.
    pub fn take_splashes(&mut self, vehicle: VehicleId) -> Vec<Splash> {
        std::mem::take(&mut self.vehicles[vehicle.0].splashes)
    }

    /// What the hull of a vehicle and its parts hit or scraped since this was last asked, and forgets
    /// it. Wheels count only for what they hit, and not for the ground they roll on.
    pub fn take_impacts(&mut self, vehicle: VehicleId) -> Vec<Impact> {
        let taken = std::mem::take(&mut self.vehicles[vehicle.0].impacts);
        taken.into_iter().map(|(_, impact)| impact).collect()
    }

    /// How the bodywork of a vehicle is dented. `None` for one without a shell.
    pub fn dents(&self, vehicle: VehicleId) -> Option<Dents<'_>> {
        let shell = self.shells[vehicle.0].as_ref()?;
        Some(shell.dents(self.hulls[vehicle.0], &self.world))
    }

    /// How far each of the attachments of a vehicle is bent, in hull coordinates and in the order of
    /// [`VehicleSpec::attachments`].
    pub fn bends(&self, vehicle: VehicleId) -> Vec<DQuat> {
        self.attached[vehicle.0].bends()
    }

    /// What the models of a vehicle reported during the last step.
    pub fn telemetry(&self, vehicle: VehicleId) -> &Telemetry {
        &self.vehicles[vehicle.0].telemetry
    }

    /// The world the vehicles move in.
    pub fn environment(&self) -> &dyn Environment {
        &*self.environment
    }

    /// Ray queries, optionally ignoring one vehicle.
    pub fn ground(&self, ignoring: Option<VehicleId>) -> impl Ground + '_ {
        RapierGround {
            world: &self.world,
            environment: &*self.environment,
            surfaces: &self.surfaces,
            vehicles: &self.hulls,
            shells: &self.shells,
            ignoring,
        }
    }

    /// The rigid body and the soft body of a vehicle with a shell, for tests.
    #[cfg(test)]
    pub(crate) fn core_and_shell(&self, vehicle: VehicleId) -> (&RigidBody, &SoftBody) {
        let shell = self.shells[vehicle.0].as_ref().expect("a shell");
        (
            &self.world.bodies[self.hulls[vehicle.0]],
            shell.soft(&self.world),
        )
    }

    /// Number of terrain chunks currently loaded.
    pub fn terrain_chunks(&self) -> usize {
        self.terrain.len()
    }

    /// Loads the terrain around the vehicles, `all` of it at once or spread over several calls, and that
    /// under the things, and keeps ray queries up to date.
    fn prepare(&mut self, all: bool) {
        let centres: Vec<DVec3> = self
            .hulls
            .iter()
            .map(|hull| self.world.bodies[*hull].translation())
            .collect();
        // Under those at rest too: ground that comes back under a thing wakes it, and all that leans on it.
        let things: Vec<_> = self
            .things
            .iter()
            .filter(|t| !t.floats(&self.world, &*self.environment))
            .map(|t| t.stands(&self.world))
            .collect();
        if self
            .terrain
            .update(&mut self.world, &*self.environment, &centres, &things, all)
        {
            self.stale_queries = true;
        }
        if self.stale_queries {
            self.show_to_rays();
            self.stale_queries = false;
        }
    }

    /// Lets rays find what was added or moved since the last step.
    ///
    /// Looking for contacts would do it too, but Rapier only takes note of bodies and colliders that come and
    /// go in a step: outside one, it would lose track of what touches what.
    fn show_to_rays(&mut self) {
        let PhysicsWorld {
            integration_parameters,
            broad_phase,
            bodies,
            colliders,
            ..
        } = &mut self.world;
        bodies.propagate_modified_body_positions_to_colliders(colliders);
        for (handle, collider) in colliders.iter() {
            broad_phase.set_aabb(integration_parameters, handle, collider.compute_aabb());
        }
    }
}
