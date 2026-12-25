//! What the hulls push against, read from the contacts of the physics engine.

use glam::DVec3;
use rapier3d_f64::prelude::*;

use crate::ground::vehicle_of;
use crate::shell::Shell;

/// One vehicle against one solid thing, in the last step.
pub(crate) struct Push {
    pub vehicle: usize,
    /// What it touched.
    pub other: ColliderHandle,
    /// Mean of the points of contact, each counted by its impulse.
    pub point: DVec3,
    /// Mean of the normals in the same way, towards the vehicle.
    pub normal: DVec3,
    /// Sum of the impulses along the normals, in newton seconds.
    pub impulse: f64,
}

impl Push {
    fn add(&mut self, point: DVec3, normal: DVec3, impulse: f64) {
        self.point += point * impulse;
        self.normal += normal * impulse;
        self.impulse += impulse;
    }
}

/// All that the vehicles pushed against in the last step, one for each vehicle and thing.
pub(crate) fn pushes(
    world: &PhysicsWorld,
    hulls: &[RigidBodyHandle],
    shells: &[Option<Shell>],
) -> Vec<Push> {
    let vehicle = |collider: ColliderHandle| {
        let body = world.colliders.get(collider)?.parent()?;
        vehicle_of(body, hulls, shells)
    };
    let mut found: Vec<Push> = Vec::new();
    for pair in world.narrow_phase.contact_pairs() {
        let touches = touches(world, pair);
        if touches.is_empty() {
            continue;
        }
        // The normals point from the first collider to the second.
        for (own, other, sign) in [
            (pair.collider1, pair.collider2, -1.0),
            (pair.collider2, pair.collider1, 1.0),
        ] {
            let Some(vehicle) = vehicle(own) else {
                continue;
            };
            let known = found
                .iter()
                .position(|p| p.vehicle == vehicle && p.other == other);
            let index = known.unwrap_or_else(|| {
                found.push(Push {
                    vehicle,
                    other,
                    point: DVec3::ZERO,
                    normal: DVec3::ZERO,
                    impulse: 0.0,
                });
                found.len() - 1
            });
            for (point, normal, impulse) in &touches {
                found[index].add(*point, *normal * sign, *impulse);
            }
        }
    }
    for push in &mut found {
        push.point /= push.impulse;
        push.normal = push.normal.normalize_or(DVec3::Y);
    }
    found
}

/// Point, normal and impulse of each contact of a pair that pushed.
fn touches(world: &PhysicsWorld, pair: &ContactPair) -> Vec<(DVec3, DVec3, f64)> {
    let mut touches = Vec::new();
    for manifold in pair.solver_manifolds() {
        for contact in &manifold.data.solver_contacts {
            let index = contact.contact_indices()[0] as usize;
            let Some(impulse) = manifold.points.get(index).map(|p| p.data.impulse) else {
                continue;
            };
            if impulse > 0.0 {
                let (a, b) = manifold
                    .data
                    .solver_contact_world_points(contact, &world.bodies);
                touches.push(((a + b) / 2.0, manifold.data.normal, impulse));
            }
        }
    }
    // Two shells: the engine says how hard they push, but not where.
    if let Some(soft) = pair.soft() {
        let [a, b] = [pair.collider1, pair.collider2].map(|c| world.colliders[c].compute_aabb());
        let middle = (a.mins.max(b.mins) + a.maxs.min(b.maxs)) / 2.0;
        touches.extend(
            soft.impulses(pair.collider1)
                .filter(|touch| touch.impulse > 0.0)
                .map(|touch| (middle, touch.normal, touch.impulse)),
        );
    }
    touches
}
