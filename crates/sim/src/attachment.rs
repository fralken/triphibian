//! Parts of a vehicle that touch things besides its hull, and the attachments that yield when a part
//! is hit too hard: wheels on their legs, halves of a wing, the tail.
//!
//! A gentle contact is left to the physics engine. One that closes faster than the attachment can
//! stop in a step is taken away from it: the part turns about its attachment until it is out of the
//! way, and pushes the hull with the force that the attachment stands while it yields. What is bent
//! stays bent. No part has a body of its own, so a vehicle that touches nothing moves as if it were
//! all in one piece.
//!
//! The blades of a propeller give way too, but nothing of them stays bent.

use std::f64::consts::FRAC_PI_2;
use std::sync::{Mutex, PoisonError};

use glam::{DQuat, DVec3};
use rapier3d_f64::prelude::*;

use crate::WheelTelemetry;
use crate::body::Bend;
use crate::simulation::{Fixing, HullPart, PartShape, Touch};
use crate::thing::gives_way;

/// How much a contact may push a wheel up along its strut and still count, and how far under the hub,
/// as a share of the radius, it may end. What is lower is climbed on the springs.
const WHEEL_UP: f64 = 0.2;
const UNDER_HUB: f64 = 0.1;
/// A wheel deeper than this in something, in metres, besides what it moved in a step, did not run into
/// it now: it was low, was left out and is being climbed.
const INSIDE: f64 = 0.05;
/// How deep a part that gives way is taken to be in what it rests on, at most, in metres. It may be
/// deeper, and the engine would throw it out.
const RESTING: f64 = 0.005;
/// How closely a push must follow the direction in which a part leaves it to the hull.
const ALONG: f64 = 0.7;
/// The shortest arm about an attachment that is reckoned with, in metres and as a share of the
/// distance from it: a leg that is pushed end on buckles, and does not stand any force.
const SHORTEST_ARM: f64 = 0.05;
const BUCKLES: f64 = 0.5;

/// Where a part is fixed, and how much it stands.
#[derive(Clone, Copy, Debug)]
pub struct AttachmentSpec {
    /// Point about which the part turns, in hull coordinates.
    pub pivot: DVec3,
    /// Moment it stands before it yields, in N m.
    pub strength: f64,
    /// The most it bends, in radians. Past that it still pushes, but stops nothing.
    pub most: f64,
}

struct Attachment {
    spec: AttachmentSpec,
    /// How far it is bent, in hull coordinates.
    bend: DQuat,
}

impl Attachment {
    /// Nothing while it is straight, so that a sound vehicle is reckoned exactly as a rigid one.
    fn bend(&self) -> Bend {
        (self.bend != DQuat::IDENTITY).then_some((self.spec.pivot, self.bend))
    }

    fn spent(&self) -> bool {
        self.bend.angle_between(DQuat::IDENTITY) > self.spec.most - 1e-6
    }

    /// Bends it further, but no more than it can.
    fn turn(&mut self, turn: DQuat) {
        let bend = (turn * self.bend).normalize();
        let angle = bend.angle_between(DQuat::IDENTITY);
        self.bend = if angle > self.spec.most {
            DQuat::IDENTITY.slerp(bend, self.spec.most / angle)
        } else {
            bend
        };
    }
}

/// A part whose contacts are looked at before the engine solves them.
struct Part {
    collider: ColliderHandle,
    spec: HullPart,
}

/// The parts and attachments of one vehicle.
pub(crate) struct Attached {
    attachments: Vec<Attachment>,
    parts: Vec<Part>,
    /// Point and force of what yielded in the last step, to push the hull in the next.
    owed: Vec<(DVec3, DVec3)>,
}

/// What gave way: an attachment, or a part by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Gave {
    Attachment(usize),
    Part(usize),
}

/// A contact that made something give way.
#[derive(Clone, Copy, Debug)]
struct Meeting {
    vehicle: usize,
    gave: Gave,
    other: ColliderHandle,
    point: DVec3,
    /// Unit normal, towards the vehicle.
    normal: DVec3,
    /// How far the part has to go to be out of the way: in radians on an attachment, else in metres.
    way: f64,
    /// Along the normal, in newtons.
    push: f64,
    /// Friction, in newtons.
    rub: DVec3,
}

/// What a yielding part did to its vehicle in a step.
pub(crate) struct Yield {
    pub vehicle: usize,
    pub other: ColliderHandle,
    pub point: DVec3,
    /// Unit normal, towards the vehicle.
    pub normal: DVec3,
    /// In newtons.
    pub push: f64,
    /// Friction, in newtons.
    pub rub: DVec3,
}

/// Local pose of the shape of a part. The cylinders of the engine stand along y, discs turn about x.
fn pose(part: &HullPart) -> Pose {
    let rotation = match part.shape {
        PartShape::Box(_) => part.rotation,
        PartShape::Disc { .. } => part.rotation * DQuat::from_rotation_z(FRAC_PI_2),
    };
    Pose::from_parts(part.position, rotation)
}

impl Attached {
    /// Attachments with nothing on them yet.
    pub fn new(attachments: &[AttachmentSpec]) -> Self {
        let attachments = attachments.iter().map(|spec| Attachment {
            spec: *spec,
            bend: DQuat::IDENTITY,
        });
        Self {
            attachments: attachments.collect(),
            parts: Vec::new(),
            owed: Vec::new(),
        }
    }

    /// Hangs the collider of a part on the hull.
    pub fn add(
        &mut self,
        spec: HullPart,
        hull: RigidBodyHandle,
        groups: InteractionGroups,
        friction: f64,
        world: &mut PhysicsWorld,
    ) -> ColliderHandle {
        let builder = match spec.shape {
            PartShape::Box(half) => ColliderBuilder::cuboid(half.x, half.y, half.z),
            PartShape::Disc { radius, width } => ColliderBuilder::cylinder(width / 2.0, radius),
        };
        // A part that hangs on nothing, or on an attachment that is not there, is one with the hull.
        let spec = HullPart {
            fixing: match spec.fixing {
                Fixing::Attachment(on) if on >= self.attachments.len() => Fixing::Rigid,
                fixing => fixing,
            },
            ..spec
        };
        let groups = match spec.touch {
            // The springs carry the wheels over the ground.
            Touch::Wheel(_) => InteractionGroups {
                filter: groups.filter ^ crate::terrain::TERRAIN_GROUP,
                ..groups
            },
            _ => groups,
        };
        let mut builder = builder
            .position(pose(&spec))
            .density(0.0)
            .collision_groups(groups)
            .friction(friction);
        let watched = spec.fixing != Fixing::Rigid || spec.touch != Touch::All;
        if watched {
            builder = builder.active_hooks(
                ActiveHooks::MODIFY_SOLVER_CONTACTS | ActiveHooks::FILTER_CONTACT_PAIRS,
            );
        }
        let collider = world.insert_collider(builder, Some(hull));
        if watched {
            self.parts.push(Part { collider, spec });
        }
        collider
    }

    /// The attachment on which a part hangs.
    fn held(&self, part: &HullPart) -> Option<&Attachment> {
        match part.fixing {
            Fixing::Attachment(on) => self.attachments.get(on),
            Fixing::Rigid | Fixing::Gives(_) => None,
        }
    }

    /// Where the parts are, now that the wheels have moved on their springs.
    pub fn arrange(&self, wheels: &[WheelTelemetry], world: &mut PhysicsWorld) {
        for part in &self.parts {
            let place = match part.spec.touch {
                Touch::Wheel(index) => {
                    let Some(wheel) = wheels.get(index) else {
                        continue;
                    };
                    HullPart {
                        position: wheel.hub,
                        rotation: wheel.strut * DQuat::from_rotation_y(-wheel.steer),
                        ..part.spec
                    }
                }
                _ => match self.held(&part.spec).and_then(Attachment::bend) {
                    Some((pivot, bend)) => HullPart {
                        position: pivot + bend * (part.spec.position - pivot),
                        rotation: bend * part.spec.rotation,
                        ..part.spec
                    },
                    None => part.spec,
                },
            };
            let place = pose(&place);
            let collider = &mut world.colliders[part.collider];
            if collider.position_wrt_parent() != Some(&place) {
                collider.set_position_wrt_parent(place);
            }
        }
    }

    /// Pivot and rotation of each attachment that is bent.
    pub fn bent(&self) -> Vec<Bend> {
        self.attachments.iter().map(Attachment::bend).collect()
    }

    /// How far each attachment is bent, in hull coordinates.
    pub fn bends(&self) -> Vec<DQuat> {
        self.attachments.iter().map(|a| a.bend).collect()
    }

    pub fn straighten(&mut self) {
        for attachment in &mut self.attachments {
            attachment.bend = DQuat::IDENTITY;
        }
    }

    /// Points and forces of what yielded in the last step.
    pub fn owed(&mut self) -> Vec<(DVec3, DVec3)> {
        std::mem::take(&mut self.owed)
    }
}

/// Looks at the contacts of the parts of all vehicles during one step of the engine.
pub(crate) struct Contacts<'a> {
    vehicles: &'a [Attached],
    dt: f64,
    /// Behind a lock because the engine may ask from several threads.
    met: Mutex<Vec<Meeting>>,
}

/// How much the velocity of a body at a point changes along a direction for each newton second.
fn response(body: &RigidBody, point: DVec3, direction: DVec3) -> f64 {
    let properties = body.mass_properties();
    let arm = (point - body.center_of_mass()).cross(direction);
    (direction * direction).dot(properties.effective_inv_mass)
        + (properties.effective_world_inv_inertia * arm).dot(arm)
}

impl<'a> Contacts<'a> {
    pub fn new(vehicles: &'a [Attached], dt: f64) -> Self {
        Self {
            vehicles,
            dt,
            met: Mutex::default(),
        }
    }

    /// The vehicle and the part that have a collider.
    fn part(&self, collider: ColliderHandle) -> Option<(usize, usize)> {
        self.vehicles.iter().enumerate().find_map(|(index, own)| {
            let part = own.parts.iter().position(|p| p.collider == collider)?;
            Some((index, part))
        })
    }

    /// The meetings of the step, the strongest for each thing that gave way.
    pub fn met(self) -> Met {
        let mut met = self
            .met
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        // The engine may look at the contacts in any order.
        met.sort_by(|a, b| {
            let key = |m: &Meeting| (m.vehicle, m.gave);
            key(a).cmp(&key(b)).then(b.way.total_cmp(&a.way))
        });
        met.dedup_by_key(|m| (m.vehicle, m.gave));
        Met(met)
    }
}

impl PhysicsHooks for Contacts<'_> {
    /// Asked twice in a step: before the contacts are found, and again once the motion is known, when
    /// the engine would hold back a body one of whose parts is about to go through something fixed.
    /// The second time the answer is no: the bodywork would go on without the core.
    fn filter_contact_pair(&self, context: &PairFilterContext) -> Option<SolverFlags> {
        let held_back = |collider, body: Option<RigidBodyHandle>| {
            let moved = body.map(|b| &context.bodies[b]);
            moved.is_some_and(|b| b.next_position() != b.position())
                && self.part(collider).is_some()
        };
        let refused = held_back(context.collider1, context.rigid_body1)
            || held_back(context.collider2, context.rigid_body2);
        (!refused).then(SolverFlags::default)
    }

    fn modify_solver_contacts(&self, context: &mut ContactModificationContext) {
        // The normal points from the first collider to the second. Of two parts that meet, the first
        // yields.
        let first = self.part(context.collider1);
        let (sign, other, other_body) = match first {
            Some(_) => (-1.0, context.collider2, context.rigid_body2),
            None => (1.0, context.collider1, context.rigid_body1),
        };
        let Some((vehicle, index)) = first.or_else(|| self.part(context.collider2)) else {
            return;
        };
        let own = &self.vehicles[vehicle];
        let part = &own.parts[index];
        let collider = &context.colliders[part.collider];
        let hub = collider.position().translation;
        let hull = &context.bodies[collider.parent().expect("parts hang on a hull")];
        let other_body = other_body.map(|body| &context.bodies[body]);
        let Some(rigid) = context.rigid_mut() else {
            return;
        };
        let normal = *rigid.normal * sign;
        let held = own.held(&part.spec);

        let left_out = match (part.spec.touch, part.spec.shape) {
            // The springs do not carry it over this.
            (Touch::Wheel(_), _) if other_body.is_some_and(|b| gives_way(b, hull)) => false,
            (Touch::Wheel(_), PartShape::Disc { radius, .. }) => {
                let bend = held.map_or(DQuat::IDENTITY, |held| held.bend);
                let up = *hull.rotation() * bend * DVec3::Y;
                let height = |c: &SolverContact| ((c.anchor1 + c.anchor2) / 2.0 - hub).dot(up);
                let highest = rigid.solver_contacts.iter().map(height);
                let speed = (hull.velocity_at_point(hub)
                    - other_body.map_or(DVec3::ZERO, |b| b.velocity_at_point(hub)))
                .length();
                let nearest = rigid.solver_contacts.iter().map(|c| c.dist);
                normal.dot(up) > WHEEL_UP
                    || highest.fold(f64::MIN, f64::max) < -UNDER_HUB * radius
                    || nearest.fold(f64::MAX, f64::min) < -(speed * self.dt + INSIDE)
            }
            (Touch::Except(towards), _) => normal.dot(*hull.rotation() * towards) > ALONG,
            _ => false,
        };
        if left_out {
            rigid.solver_contacts.clear();
            return;
        }

        let gave = match part.spec.fixing {
            Fixing::Rigid => return,
            Fixing::Attachment(on) => Gave::Attachment(on),
            Fixing::Gives(_) => Gave::Part(index),
        };
        let mut worst: Option<Meeting> = None;
        for contact in rigid.solver_contacts.iter() {
            let point = (contact.anchor1 + contact.anchor2) / 2.0;
            let velocity = hull.velocity_at_point(point)
                - other_body.map_or(DVec3::ZERO, |b| b.velocity_at_point(point));
            let closing = -velocity.dot(normal);
            let way = closing * self.dt - contact.dist;
            if way <= 0.0 {
                continue;
            }
            // The force it stands, and the arm on which it does.
            let (stands, arm) = match (held, part.spec.fixing) {
                (Some(held), _) => {
                    let pivot = hull.position().transform_point(held.spec.pivot);
                    let reach = point - pivot;
                    let shortest = SHORTEST_ARM.max(BUCKLES * reach.length());
                    let arm = reach.cross(normal).length().max(shortest);
                    (held.spec.strength / arm, arm)
                }
                (None, Fixing::Gives(force)) => (force, 1.0),
                (None, _) => return,
            };
            // How easily the two are pushed apart: what cannot move adds nothing.
            let apart = |along| {
                let other = other_body.filter(|body| body.is_dynamic());
                response(hull, point, along)
                    + other.map_or(0.0, |other| response(other, point, along))
            };
            // What would stop it in this step.
            let stop = closing.max(0.0) / (apart(normal) * self.dt);
            if stop <= stands && !held.is_some_and(Attachment::spent) {
                continue;
            }
            let slide = velocity + normal * closing;
            let rub = slide.try_normalize().map_or(DVec3::ZERO, |along| {
                let stop = slide.length() / (apart(along) * self.dt);
                -along * (*rigid.friction * stands).min(stop)
            });
            let way = way / arm;
            if worst.is_none_or(|w| way > w.way) {
                worst = Some(Meeting {
                    vehicle,
                    gave,
                    other,
                    point,
                    normal,
                    way,
                    push: stands.min(stop),
                    rub,
                });
            }
        }
        if let Some(meeting) = worst {
            rigid.solver_contacts.clear();
            let met = self.met.lock();
            met.unwrap_or_else(PoisonError::into_inner).push(meeting);
        } else if let Fixing::Gives(_) = part.spec.fixing {
            for contact in rigid.solver_contacts.iter_mut() {
                contact.dist = contact.dist.max(-RESTING);
            }
        }
    }
}

/// The contacts of a step that made something give way.
pub(crate) struct Met(Vec<Meeting>);

impl Met {
    /// Turns the parts that yielded, and keeps what they push with for the next step.
    pub fn bend(
        self,
        vehicles: &mut [Attached],
        hulls: &[RigidBodyHandle],
        world: &PhysicsWorld,
    ) -> Vec<Yield> {
        let bend = |m: Meeting| {
            let own = &mut vehicles[m.vehicle];
            if let Gave::Attachment(on) = m.gave
                && !own.attachments[on].spent()
            {
                let held = &mut own.attachments[on];
                let pose = world.bodies[hulls[m.vehicle]].position();
                let pivot = pose.transform_point(held.spec.pivot);
                let axis = (m.point - pivot).cross(m.normal).normalize_or_zero();
                let turn = DQuat::from_axis_angle(pose.rotation.inverse() * axis, m.way);
                held.turn(turn);
            }
            own.owed.push((m.point, m.normal * m.push + m.rub));
            Yield {
                vehicle: m.vehicle,
                other: m.other,
                point: m.point,
                normal: m.normal,
                push: m.push,
                rub: m.rub,
            }
        };
        self.0.into_iter().map(bend).collect()
    }
}
