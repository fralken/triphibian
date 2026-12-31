//! How force models measure and push the hull that carries them.

use glam::{DQuat, DVec3};
use rapier3d_f64::prelude::{AngularInertia, RigidBody};

/// A point of a hull where a force model measures and pushes. Created by [`Body::attach`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MountId(usize);

/// Where a mount is and how it moves, in world coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MountState {
    /// Position in metres.
    pub position: DVec3,
    /// Velocity in m/s, including the effect of rotation.
    pub velocity: DVec3,
    /// Orientation of what the mount is fixed to: the hull, or a part of it that may be bent.
    pub rotation: DQuat,
}

/// What a force model can do to the hull carrying it.
pub trait Body {
    /// Registers a point given in hull coordinates (metres from the centre of the hull).
    fn attach(&mut self, local: DVec3) -> MountId {
        self.attach_on(local, None)
    }

    /// The same for a point that hangs on one of the attachments of the vehicle, counted from 0, and
    /// moves with it when it bends. With no such attachment it is fixed to the hull.
    fn attach_on(&mut self, local: DVec3, attachment: Option<usize>) -> MountId;

    /// Where a mount is on the hull, and how what it is fixed to is turned there: as registered,
    /// unless its attachment is bent.
    fn on_hull(&self, id: MountId) -> (DVec3, DQuat);

    /// State of a mount at the start of the current step.
    fn mount(&self, id: MountId) -> MountState;

    /// Adds a force, in newtons and world coordinates, for the current step only.
    fn apply_force(&mut self, id: MountId, force: DVec3);

    /// Velocity, at the start of the step, of the hull material at a world point.
    fn velocity_at(&self, point: DVec3) -> DVec3;

    /// Adds a force at a world point that moves relative to the hull, such as a contact patch.
    fn apply_force_at(&mut self, point: DVec3, force: DVec3);

    /// How much the velocity of the hull material at a world point changes along the unit vector
    /// `direction`, in m/s, for each newton second pushed there along it: the inverse of the mass
    /// the hull seems to have to that push, with its spin included, in 1/kg. A force that grows
    /// with the velocity it acts on (drag, lift) is stable under explicit integration only while
    /// its stiffness times the step times this stays below 2.
    fn response(&self, point: DVec3, direction: DVec3) -> f64;
}

/// Pivot and rotation of an attachment that is bent, in hull coordinates.
pub(crate) type Bend = Option<(DVec3, DQuat)>;

/// [`Body`] for a rigid hull, some parts of which may be bent.
///
/// Models read a snapshot taken at the start of the step, and their forces are summed here and
/// handed to Rapier together. No model sees the effect of another within a step, so the order in
/// which models and vehicles are processed does not matter.
#[derive(Default)]
pub(crate) struct RigidMounts {
    /// Place on the hull, and attachment it hangs on.
    mounts: Vec<(DVec3, Option<usize>)>,
    /// One for each attachment.
    pub bends: Vec<Bend>,
    position: DVec3,
    rotation: DQuat,
    centre_of_mass: DVec3,
    linear_velocity: DVec3,
    angular_velocity: DVec3,
    inverse_mass: DVec3,
    inverse_inertia: AngularInertia,
    force: DVec3,
    torque: DVec3,
}

impl RigidMounts {
    /// Takes the snapshot for a new step and clears the summed forces.
    pub fn refresh(&mut self, body: &RigidBody) {
        self.position = body.translation();
        self.rotation = *body.rotation();
        self.centre_of_mass = body.center_of_mass();
        self.linear_velocity = body.linvel();
        self.angular_velocity = body.angvel();
        let properties = body.mass_properties();
        self.inverse_mass = properties.effective_inv_mass;
        self.inverse_inertia = properties.effective_world_inv_inertia;
        self.force = DVec3::ZERO;
        self.torque = DVec3::ZERO;
    }

    /// Replaces the forces of the previous step with the ones summed in this step.
    pub fn load(&self, body: &mut RigidBody) {
        // Rapier keeps user forces until they are reset.
        body.reset_forces(false);
        body.reset_torques(false);
        body.add_force(self.force, true);
        body.add_torque(self.torque, true);
    }

    /// Hands over the forces of this step as impulses, for a body that not every step loads. It may come to
    /// rest unless it is to be kept awake.
    pub fn push(&self, body: &mut RigidBody, dt: f64, awake: bool) {
        body.apply_impulse(self.force * dt, awake);
        body.apply_torque_impulse(self.torque * dt, awake);
    }

    fn world_point(&self, id: MountId) -> DVec3 {
        self.position + self.rotation * self.on_hull(id).0
    }
}

impl Body for RigidMounts {
    fn attach_on(&mut self, local: DVec3, attachment: Option<usize>) -> MountId {
        self.mounts.push((local, attachment));
        MountId(self.mounts.len() - 1)
    }

    fn on_hull(&self, id: MountId) -> (DVec3, DQuat) {
        let (local, attachment) = self.mounts[id.0];
        match attachment.and_then(|on| *self.bends.get(on)?) {
            Some((pivot, bend)) => (pivot + bend * (local - pivot), bend),
            None => (local, DQuat::IDENTITY),
        }
    }

    fn mount(&self, id: MountId) -> MountState {
        let position = self.world_point(id);
        MountState {
            position,
            velocity: self.velocity_at(position),
            rotation: self.rotation * self.on_hull(id).1,
        }
    }

    fn apply_force(&mut self, id: MountId, force: DVec3) {
        self.apply_force_at(self.world_point(id), force);
    }

    fn velocity_at(&self, point: DVec3) -> DVec3 {
        self.linear_velocity + self.angular_velocity.cross(point - self.centre_of_mass)
    }

    fn apply_force_at(&mut self, point: DVec3, force: DVec3) {
        self.force += force;
        self.torque += (point - self.centre_of_mass).cross(force);
    }

    fn response(&self, point: DVec3, direction: DVec3) -> f64 {
        let arm = (point - self.centre_of_mass).cross(direction);
        (direction * direction).dot(self.inverse_mass) + (self.inverse_inertia * arm).dot(arm)
    }
}
