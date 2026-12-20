//! How force models measure and push the hull that carries them.

use glam::{DQuat, DVec3};
use rapier3d_f64::prelude::RigidBody;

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
    /// Orientation of the hull the mount belongs to.
    pub rotation: DQuat,
}

/// What a force model can do to the hull carrying it.
pub trait Body {
    /// Registers a point given in hull coordinates (metres from the centre of the hull).
    fn attach(&mut self, local: DVec3) -> MountId;

    /// State of a mount at the start of the current step.
    fn mount(&self, id: MountId) -> MountState;

    /// Adds a force, in newtons and world coordinates, for the current step only.
    fn apply_force(&mut self, id: MountId, force: DVec3);

    /// Velocity, at the start of the step, of the hull material at a world point.
    fn velocity_at(&self, point: DVec3) -> DVec3;

    /// Adds a force at a world point that moves relative to the hull, such as a contact patch.
    fn apply_force_at(&mut self, point: DVec3, force: DVec3);
}

/// [`Body`] for a rigid hull.
///
/// Models read a snapshot taken at the start of the step, and their forces are summed here and
/// handed to Rapier together. No model sees the effect of another within a step, so the order in
/// which models and vehicles are processed does not matter.
#[derive(Default)]
pub(crate) struct RigidMounts {
    mounts: Vec<DVec3>,
    position: DVec3,
    rotation: DQuat,
    centre_of_mass: DVec3,
    linear_velocity: DVec3,
    angular_velocity: DVec3,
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

    fn world_point(&self, id: MountId) -> DVec3 {
        self.position + self.rotation * self.mounts[id.0]
    }
}

impl Body for RigidMounts {
    fn attach(&mut self, local: DVec3) -> MountId {
        self.mounts.push(local);
        MountId(self.mounts.len() - 1)
    }

    fn mount(&self, id: MountId) -> MountState {
        let position = self.world_point(id);
        MountState {
            position,
            velocity: self.velocity_at(position),
            rotation: self.rotation,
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
}
