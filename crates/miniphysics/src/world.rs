//! Contacts between boxes and planes, solved by sequential impulses.

use glam::DVec3;

use crate::RigidBody;

/// Penetration left uncorrected, so that resting contacts do not flicker on and off.
const SLOP: f64 = 0.001;
/// Share of the remaining penetration removed in one step.
const CORRECTION: f64 = 0.2;

/// An endless flat surface. Points with `normal · p < offset` are inside it.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    /// Unit normal pointing out of the solid side.
    pub normal: DVec3,
    /// Distance of the plane from the origin along the normal.
    pub offset: f64,
    /// Coulomb friction coefficient.
    pub friction: f64,
}

/// Boxes moving over planes. Boxes do not collide with each other.
#[derive(Clone, Debug)]
pub struct World {
    /// Acceleration of gravity, in m/s².
    pub gravity: DVec3,
    /// The solid surfaces.
    pub planes: Vec<Plane>,
    /// The moving boxes.
    pub bodies: Vec<RigidBody>,
    /// Passes of the contact solver per step.
    pub iterations: usize,
}

impl Default for World {
    fn default() -> Self {
        Self {
            gravity: DVec3::new(0.0, -9.81, 0.0),
            planes: Vec::new(),
            bodies: Vec::new(),
            iterations: 10,
        }
    }
}

/// A corner touching a plane, with the impulses given to it so far in this step.
struct Contact {
    body: usize,
    point: DVec3,
    normal: DVec3,
    friction: f64,
    /// Separating speed the contact must reach.
    target: f64,
    normal_impulse: f64,
    friction_impulse: DVec3,
}

impl World {
    /// Advances by `dt` seconds: velocities from forces, then impulses from contacts, then
    /// positions from velocities.
    pub fn step(&mut self, dt: f64) {
        for body in &mut self.bodies {
            body.integrate_velocity(self.gravity, dt);
        }
        let mut contacts = self.find_contacts(dt);
        for _ in 0..self.iterations {
            for contact in &mut contacts {
                contact.solve(&mut self.bodies[contact.body]);
            }
        }
        for body in &mut self.bodies {
            body.integrate_position(dt);
        }
    }

    fn find_contacts(&self, dt: f64) -> Vec<Contact> {
        let mut contacts = Vec::new();
        for (index, body) in self.bodies.iter().enumerate() {
            for plane in &self.planes {
                for corner in body.corners() {
                    let depth = plane.offset - plane.normal.dot(corner);
                    if depth < 0.0 {
                        continue;
                    }
                    contacts.push(Contact {
                        body: index,
                        point: corner,
                        normal: plane.normal,
                        friction: plane.friction,
                        target: CORRECTION * (depth - SLOP).max(0.0) / dt,
                        normal_impulse: 0.0,
                        friction_impulse: DVec3::ZERO,
                    });
                }
            }
        }
        contacts
    }
}

impl Contact {
    /// One pass: stop the approach, then oppose sliding.
    ///
    /// Each contact is solved as if it were alone, and disturbs the others; repeating the passes
    /// makes them agree. What is limited is the impulse summed over the passes, not each
    /// correction, so a later pass can take back what an earlier one overdid.
    fn solve(&mut self, body: &mut RigidBody) {
        // A surface can push but never pull.
        let speed = self.normal.dot(body.velocity_at(self.point));
        let wanted = (self.target - speed) / body.response(self.point, self.normal);
        let total = (self.normal_impulse + wanted).max(0.0);
        body.apply_impulse(self.point, self.normal * (total - self.normal_impulse));
        self.normal_impulse = total;

        // Friction opposes sliding, up to `friction` times the normal impulse.
        let velocity = body.velocity_at(self.point);
        let sliding = velocity - self.normal * self.normal.dot(velocity);
        let Some(direction) = sliding.try_normalize() else {
            return;
        };
        let stop = -sliding.length() / body.response(self.point, direction);
        let total = (self.friction_impulse + direction * stop)
            .clamp_length_max(self.friction * self.normal_impulse);
        body.apply_impulse(self.point, total - self.friction_impulse);
        self.friction_impulse = total;
    }
}
