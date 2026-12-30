//! The world and its vehicles, advanced by fixed steps.

use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;

use glam::{DQuat, DVec3};
use rapier3d_f64::prelude::*;
use triphibian_environment::{Environment, ObstacleConfig, ObstacleShape, Surface, SurfaceKind};

use crate::attachment::{Attached, Contacts, Yield};
use crate::body::{Body, RigidMounts};
use crate::ground::{RapierGround, vehicle_of};
use crate::impact::{Push, pushes};
use crate::shell::{Shell, box_inertia, core_box, core_groups};
use crate::terrain::Terrain;
use crate::{
    AttachmentSpec, Controls, Dents, ForceModel, GRAVITY, Ground, Impact, STEP, ShellConfig,
    Splash, Step, Telemetry,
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

/// Everything needed to put a vehicle in the world. The hull is a box.
pub struct VehicleSpec {
    /// Half width, half height and half length of the hull, in metres.
    pub half_extents: DVec3,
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

/// A fixed box in the world: ramps, walls, platforms.
#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    /// Half sizes in metres.
    pub half_extents: DVec3,
    /// Position of the centre.
    pub position: DVec3,
    /// Orientation.
    pub rotation: DQuat,
    /// What it is made of.
    pub surface: Surface,
}

/// Thickness of a ramp.
const RAMP_THICKNESS: f64 = 0.4;
/// Depth below the ground of the lower end of a ramp.
const RAMP_FOOT_DEPTH: f64 = 0.25;

impl Obstacle {
    /// A ramp rising towards +x from `foot`, the middle of its lower edge, at ground level.
    /// `angle` is in radians, `length` is measured along the slope and `width` along z.
    ///
    /// The slab carries on below the ground past the foot. A solid edge flush with the ground
    /// can stop a fast hull dead, as if it were a wall (see `docs/rapier-spike.md`).
    pub fn ramp(foot: DVec3, angle: f64, length: f64, width: f64, surface: Surface) -> Self {
        let rotation = DQuat::from_rotation_z(angle);
        let buried = RAMP_FOOT_DEPTH / angle.sin().max(0.05);
        let half_extents = DVec3::new((length + buried) / 2.0, RAMP_THICKNESS / 2.0, width / 2.0);
        // Middle of the upper face, then half a thickness down.
        let along = rotation * DVec3::X * ((length - buried) / 2.0);
        let down = rotation * DVec3::NEG_Y * half_extents.y;
        Self {
            half_extents,
            position: foot + along + down,
            rotation,
            surface,
        }
    }

    /// The obstacles that one entry in the file of a flat world stands for, in the order of the row.
    pub fn row(described: &ObstacleConfig, surface: Surface) -> impl Iterator<Item = Self> {
        let ObstacleConfig {
            at,
            heading,
            count,
            step,
            shape,
            ..
        } = *described;
        // Headings go round like the hands of a clock, rotations the other way.
        let yaw = -heading.to_radians();
        (0..count).map(move |i| {
            let at = at + step * f64::from(i);
            match shape {
                ObstacleShape::Box { size } => {
                    let half_extents = DVec3::from_array(size) / 2.0;
                    Self {
                        half_extents,
                        position: at + DVec3::Y * half_extents.y,
                        rotation: DQuat::from_rotation_y(yaw),
                        surface,
                    }
                }
                // Unturned it rises towards +x, and with a heading of zero towards -z.
                ObstacleShape::Ramp {
                    length,
                    width,
                    angle,
                } => Self::ramp(at, angle.to_radians(), length, width, surface)
                    .turned(at, FRAC_PI_2 + yaw),
            }
        })
    }

    /// The same obstacle turned by `yaw` radians about the vertical through `pivot`.
    pub fn turned(self, pivot: DVec3, yaw: f64) -> Self {
        let turn = DQuat::from_rotation_y(yaw);
        Self {
            position: pivot + turn * (self.position - pivot),
            rotation: turn * self.rotation,
            ..self
        }
    }
}

/// Motion of a vehicle at the end of the last step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleState {
    /// Position of the centre of the hull.
    pub position: DVec3,
    /// Orientation of the hull.
    pub rotation: DQuat,
    /// Velocity of the centre of mass, in m/s.
    pub velocity: DVec3,
    /// Angular velocity in rad/s, in world coordinates.
    pub angular_velocity: DVec3,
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

/// The world and its vehicles.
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
        let (mass, solid, groups) = match &spec.shell {
            None => (
                MassProperties::new(spec.centre_of_mass, spec.mass, inertia),
                size,
                InteractionGroups::default(),
            ),
            Some(shell) => (
                shell
                    .core(size, spec.mass, spec.centre_of_mass, inertia)
                    .expect("the shell must leave a sound core"),
                core_box(size),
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
        let collider = ColliderBuilder::cuboid(solid.x, solid.y, solid.z)
            .density(0.0)
            .collision_groups(groups)
            .friction(spec.friction);
        let (hull, collider) = self.world.insert(body, collider);
        self.world.bodies[hull].recompute_mass_properties_from_colliders(&self.world.colliders);
        let skin = Surface {
            friction: spec.friction,
            kind: SurfaceKind::Metal,
        };
        self.surfaces.insert(collider, skin);
        let mut attached = Attached::new(&spec.attachments);
        for part in &spec.parts {
            let collider = attached.add(*part, hull, groups, spec.friction, &mut self.world);
            self.surfaces.insert(collider, skin);
        }
        let shell = spec.shell.map(|config| {
            Shell::build(
                config,
                size,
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
        // Rapier must not look for contacts between here and its next step: the new hull is where the old
        // one is, and it only gets to know new bodies in a step. So the ground is made ready first, and
        // the step finds nothing to load.
        self.prepare(true);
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

    /// Adds a fixed box.
    pub fn add_obstacle(&mut self, obstacle: Obstacle) {
        let size = obstacle.half_extents;
        let collider = ColliderBuilder::cuboid(size.x, size.y, size.z)
            .position(Pose::from_parts(obstacle.position, obstacle.rotation))
            .friction(obstacle.surface.friction);
        let collider = self.world.insert_collider(collider, None);
        self.surfaces.insert(collider, obstacle.surface);
        self.stale_queries = true;
        self.prepare(true);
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
            self.vehicles[reaction.vehicle.0]
                .mounts
                .apply_force_at(reaction.point, reaction.force);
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
        let contacts = Contacts::new(&self.attached, self.dt);
        self.world.step_with_events(&contacts, &());
        let yielded = contacts
            .met()
            .bend(&mut self.attached, &self.hulls, &self.world);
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
        let body = &self.world.bodies[self.hulls[vehicle.0]];
        VehicleState {
            position: body.translation(),
            rotation: *body.rotation(),
            velocity: body.linvel(),
            angular_velocity: body.angvel(),
        }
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

    /// Loads the terrain around the vehicles, `all` of it at once or spread over several calls,
    /// and keeps ray queries up to date.
    fn prepare(&mut self, all: bool) {
        let centres: Vec<DVec3> = self
            .hulls
            .iter()
            .map(|hull| self.world.bodies[*hull].translation())
            .collect();
        if self
            .terrain
            .update(&mut self.world, &*self.environment, &centres, all)
        {
            self.stale_queries = true;
        }
        if self.stale_queries {
            // Rapier only shows new colliders to ray queries after a collision detection pass.
            // What it finds yielding is not kept: the step finds it again.
            let contacts = Contacts::new(&self.attached, self.dt);
            self.world.detect_collisions(&contacts, &());
            self.stale_queries = false;
        }
    }
}
