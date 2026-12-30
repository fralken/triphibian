//! What a vehicle can touch: terrain, solid objects and other vehicles.

use std::collections::HashMap;

use glam::DVec3;
use rapier3d_f64::prelude::*;
use triphibian_environment::{Environment, Surface};

use crate::shell::Shell;
use crate::thing::{gives_way, thing_of};
use crate::{ThingId, VehicleId};

/// The first solid thing found along a ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundHit {
    /// Distance from the origin of the ray, in metres.
    pub distance: f64,
    /// The point that was hit.
    pub point: DVec3,
    /// Unit normal of the surface at that point.
    pub normal: DVec3,
    /// What the surface is made of.
    pub surface: Surface,
    /// Velocity of the surface at that point, in m/s. Zero for anything fixed.
    pub velocity: DVec3,
    /// The vehicle that was hit, if it is one: forces can be applied back to it.
    pub vehicle: Option<VehicleId>,
    /// The thing that was hit, if it is one that moves: the same goes for it.
    pub thing: Option<ThingId>,
}

/// Ray queries against everything solid.
pub trait Ground {
    /// First solid thing from `origin` towards `direction`, within `max_distance` metres. The
    /// vehicle asking is ignored, and so are things too light to carry its wheels. Terrain exists only
    /// around vehicles and under things.
    fn cast(&self, origin: DVec3, direction: DVec3, max_distance: f64) -> Option<GroundHit>;
}

/// [`Ground`] answered by Rapier, using the same colliders that hold the hulls.
pub(crate) struct RapierGround<'a> {
    pub world: &'a PhysicsWorld,
    pub environment: &'a dyn Environment,
    /// Surfaces of obstacles and hulls. Colliders that are not listed are terrain.
    pub surfaces: &'a HashMap<ColliderHandle, Surface>,
    /// Hulls, indexed by vehicle.
    pub vehicles: &'a [RigidBodyHandle],
    /// Their shells, in the same order.
    pub shells: &'a [Option<Shell>],
    pub ignoring: Option<VehicleId>,
}

/// Index of the vehicle whose hull, or shell, hangs on `body`.
pub(crate) fn vehicle_of(
    body: RigidBodyHandle,
    hulls: &[RigidBodyHandle],
    shells: &[Option<Shell>],
) -> Option<usize> {
    let shell_of = |s: &Option<Shell>| s.as_ref().is_some_and(|s| s.root() == body);
    hulls
        .iter()
        .position(|hull| *hull == body)
        .or_else(|| shells.iter().position(shell_of))
}

/// How far a ray that found nothing is moved for a second try.
const NUDGE: DVec3 = DVec3::new(1.0e-7, 0.0, 1.0e-7);

impl Ground for RapierGround<'_> {
    fn cast(&self, origin: DVec3, direction: DVec3, max_distance: f64) -> Option<GroundHit> {
        let direction = direction.try_normalize()?;
        let mut filter = QueryFilter::default();
        let own_shell = self
            .ignoring
            .and_then(|v| self.shells[v.0].as_ref())
            .map(Shell::root);
        let hull = self
            .ignoring
            .map(|v| &self.world.bodies[self.vehicles[v.0]]);
        let carries = |_: ColliderHandle, c: &Collider| {
            let light = |b| hull.is_some_and(|hull| gives_way(&self.world.bodies[b], hull));
            c.parent().is_none_or(|b| Some(b) != own_shell && !light(b))
        };
        if let Some(vehicle) = self.ignoring {
            filter = filter.exclude_rigid_body(self.vehicles[vehicle.0]);
        }
        if hull.is_some() {
            filter = filter.predicate(&carries);
        }
        let from = |origin: DVec3| {
            let ray = Ray::new(origin, direction);
            self.world
                .cast_ray_and_get_normal(&ray, max_distance, true, filter)
                .map(|found| (origin, found))
        };
        // A ray lying all but in the plane where two terrain meshes meet can be missed by both.
        // Moved by a tenth of a micrometre, it is not.
        let (origin, (collider, hit)) = from(origin).or_else(|| from(origin + NUDGE))?;

        let point = origin + direction * hit.time_of_impact;
        let parent = self.world.colliders[collider].parent();
        // Whoever hits the shell of a vehicle pushes its core.
        let vehicle = parent.and_then(|body| vehicle_of(body, self.vehicles, self.shells));
        let body = vehicle.map(|v| self.vehicles[v]).or(parent);
        let surface = self
            .surfaces
            .get(&collider)
            .copied()
            .unwrap_or_else(|| self.environment.surface(point.x, point.z));
        Some(GroundHit {
            distance: hit.time_of_impact,
            point,
            // A ray that starts inside a solid has no surface normal.
            normal: hit.normal.try_normalize().unwrap_or(-direction),
            surface,
            velocity: body.map_or(DVec3::ZERO, |body| {
                self.world.bodies[body].velocity_at_point(point)
            }),
            vehicle: vehicle.map(VehicleId),
            thing: parent.and_then(|body| thing_of(&self.world.bodies[body])),
        })
    }
}
