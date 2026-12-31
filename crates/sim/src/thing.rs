//! Obstacles that move: crates, barrels, cones and balls, which vehicles push about.

use glam::DVec3;
use rapier3d_f64::prelude::*;
use triphibian_environment::Environment;

use crate::afloat::Afloat;
use crate::{GRAVITY, Obstacle, Solid};

/// Identifies something that moves and is not a vehicle in a [`Simulation`](crate::Simulation).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThingId(pub(crate) usize);

/// The thing that a body belongs to. Its number is written on the body, from 1 on: that of others is 0.
pub(crate) fn thing_of(body: &RigidBody) -> Option<ThingId> {
    let number = usize::try_from(body.user_data).ok()?;
    number.checked_sub(1).map(ThingId)
}

/// A thing lighter than this share of a hull does not carry its wheels.
const LIGHT: f64 = 0.1;

/// Whether a body is a thing too light to carry the wheels of a vehicle with this hull. They push it
/// aside instead: a wheel whose spring pressed on a ball of 1 kg would shoot it off.
pub(crate) fn gives_way(body: &RigidBody, hull: &RigidBody) -> bool {
    thing_of(body).is_some() && body.mass() < LIGHT * hull.mass()
}

/// Rolling resistance, as a share of the weight. It stops what rolls, and holds it on a gentle slope.
const ROLLING: f64 = 0.05;
/// How far round a thing there must be ground, in metres.
const ROOM: f64 = 1.0;

pub(crate) struct Thing {
    /// As it was added.
    pub added: Obstacle,
    /// In kg.
    pub mass: f64,
    /// How far a chain lets it go, in metres; 0 if it has none.
    pub moored: f64,
    /// How water acts on it, if there is any in this world.
    water: Option<Box<Afloat>>,
    pub body: RigidBodyHandle,
    pub collider: ColliderHandle,
}

impl Thing {
    /// Puts it in the world, `wet` if there is water in it.
    pub fn new(
        id: ThingId,
        added: Obstacle,
        mass: f64,
        moored: f64,
        wet: bool,
        world: &mut PhysicsWorld,
    ) -> Self {
        let body = RigidBodyBuilder::dynamic()
            .pose(Pose::from_parts(added.position, added.rotation))
            .user_data(id.0 as u128 + 1)
            // The terrain mesh has no thickness: what is hit hard needs continuous detection.
            .ccd_enabled(true);
        let collider = added.shape.collider().mass(mass);
        let collider = collider.friction(added.surface.friction);
        let (body, collider) = world.insert(body, collider);
        if moored > 0.0 {
            // Buoys are heavy at the bottom, so that they stand up in the water.
            let shape = &mut world.colliders[collider];
            let mut heavy = shape.mass_properties();
            heavy.local_com.y -= 0.5 * added.shape.half_extents().y;
            shape.set_mass_properties(heavy);
        }
        Self {
            added,
            mass,
            moored,
            water: wet.then(|| Box::new(Afloat::new(&added, mass, moored))),
            body,
            collider,
        }
    }

    /// Where it is, and how far from there it needs ground, in metres.
    pub fn stands(&self, world: &PhysicsWorld) -> (DVec3, f64) {
        let reach = self.added.shape.half_extents().length() + ROOM;
        (world.bodies[self.body].translation(), reach)
    }

    /// Slows its turning if it is round, as a tyre is slowed by rolling.
    pub fn slow(&self, world: &mut PhysicsWorld, dt: f64) {
        // The second is the moment of inertia about its axis, as a share of mass times radius squared.
        let (radius, inertia) = match self.added.shape {
            Solid::Box(_) => return,
            Solid::Cylinder { radius, .. } => (radius, 0.5),
            Solid::Cone { radius, .. } => (radius, 0.3),
            Solid::Ball(radius) => (radius, 0.4),
        };
        if world.bodies[self.body].is_sleeping() {
            return;
        }
        // In the air nothing slows it.
        let mut touching = world.narrow_phase.contact_pairs_with(self.collider);
        if !touching.any(|pair| pair.has_any_active_contact()) {
            return;
        }
        let body = &mut world.bodies[self.body];
        let spin = body.angvel();
        let less = ROLLING * GRAVITY / (inertia * radius) * dt;
        let left = (1.0 - less / spin.length().max(less)).max(0.0);
        body.set_angvel(spin * left, false);
    }

    /// Whether water keeps it off the ground where it is now.
    pub fn floats(&self, world: &PhysicsWorld, environment: &dyn Environment) -> bool {
        let at = world.bodies[self.body].translation();
        let reach = 2.0 * self.added.shape.half_extents().length() + ROOM;
        self.water.as_ref().is_some_and(|water| water.carries)
            && environment.height(at.x, at.z) + reach < -environment.highest_water()
    }

    /// Lets the water act on it, and its chain.
    pub fn float(
        &mut self,
        world: &mut PhysicsWorld,
        environment: &dyn Environment,
        time: f64,
        dt: f64,
    ) {
        if let Some(water) = &mut self.water
            && !world.bodies[self.body].is_sleeping()
        {
            water.act(world, self.body, environment, time, dt);
        }
    }
}
