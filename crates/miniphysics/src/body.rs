//! State of a rigid box, how it moves by itself, and how forces change that.

use glam::{DMat3, DQuat, DVec3};

/// How many times the turn of a step is guessed again.
const PASSES: usize = 4;

/// A force at a point of the world: what the ground, the air and the water do to a body.
#[derive(Clone, Copy, Debug)]
pub struct Push {
    /// Where it acts, in metres.
    pub point: DVec3,
    /// In newtons.
    pub force: DVec3,
}

/// A solid box of uniform density.
///
/// A rigid body is described by where its centre of mass is and how it is turned, plus how fast
/// each of the two is changing. Mass resists changes of velocity; the inertia tensor does the same
/// for angular velocity, and differs from axis to axis.
#[derive(Clone, Copy, Debug)]
pub struct RigidBody {
    half_extents: DVec3,
    mass: f64,
    /// Moments of inertia about the body's own x, y and z axes, which are its principal axes.
    inertia: DVec3,
    /// Position of the centre of mass.
    pub position: DVec3,
    /// Rotation from body coordinates to world coordinates.
    pub orientation: DQuat,
    /// Velocity of the centre of mass, in m/s.
    pub velocity: DVec3,
    /// Angular velocity in rad/s, in world coordinates.
    pub angular_velocity: DVec3,
}

impl RigidBody {
    /// A box at rest at the origin.
    pub fn cuboid(half_extents: DVec3, mass: f64) -> Self {
        let squares = (half_extents * 2.0) * (half_extents * 2.0);
        let inertia = mass / 12.0
            * DVec3::new(
                squares.y + squares.z,
                squares.x + squares.z,
                squares.x + squares.y,
            );
        Self {
            half_extents,
            mass,
            inertia,
            position: DVec3::ZERO,
            orientation: DQuat::IDENTITY,
            velocity: DVec3::ZERO,
            angular_velocity: DVec3::ZERO,
        }
    }

    /// The same body with other moments of inertia: a car is not an even box.
    pub fn with_inertia(self, inertia: DVec3) -> Self {
        Self { inertia, ..self }
    }

    /// Moments of inertia about the body's own axes, in kg m².
    pub fn inertia(&self) -> DVec3 {
        self.inertia
    }

    /// The eight corners in world coordinates.
    pub fn corners(&self) -> [DVec3; 8] {
        std::array::from_fn(|i| {
            // Bits 0, 1 and 2 of the index choose the side along x, y and z.
            let side = |bit: usize| if i >> bit & 1 == 1 { 1.0 } else { -1.0 };
            let local = self.half_extents * DVec3::new(side(0), side(1), side(2));
            self.place(local)
        })
    }

    /// Where a point fixed to the body is in the world; `local` is measured from the centre of mass.
    pub fn place(&self, local: DVec3) -> DVec3 {
        self.position + self.orientation * local
    }

    /// Velocity of the material at a world point: the centre's plus the effect of rotation.
    pub fn velocity_at(&self, point: DVec3) -> DVec3 {
        self.velocity + self.angular_velocity.cross(point - self.position)
    }

    /// Angular momentum about the centre of mass, in world coordinates.
    pub fn angular_momentum(&self) -> DVec3 {
        let spin = self.orientation.inverse() * self.angular_velocity;
        self.orientation * (self.inertia * spin)
    }

    /// Energy of motion, in joules.
    pub fn kinetic_energy(&self) -> f64 {
        0.5 * self.mass * self.velocity.length_squared()
            + 0.5 * self.angular_velocity.dot(self.angular_momentum())
    }

    /// The inverse inertia tensor in world coordinates: `R I⁻¹ Rᵀ`.
    fn inverse_inertia(&self) -> DMat3 {
        let rotation = DMat3::from_quat(self.orientation);
        rotation * DMat3::from_diagonal(self.inertia.recip()) * rotation.transpose()
    }

    /// Changes the velocities as an instantaneous push at a world point would.
    pub(crate) fn apply_impulse(&mut self, point: DVec3, impulse: DVec3) {
        self.velocity += impulse / self.mass;
        self.angular_velocity += self.inverse_inertia() * (point - self.position).cross(impulse);
    }

    /// How much the speed of a point along `direction` changes per unit of impulse along it.
    pub(crate) fn response(&self, point: DVec3, direction: DVec3) -> f64 {
        let arm = point - self.position;
        let turn = self.inverse_inertia() * arm.cross(direction);
        1.0 / self.mass + direction.dot(turn.cross(arm))
    }

    /// Lets forces act for `dt` seconds. They must all have been worked out from the same state, and
    /// then their order does not matter.
    pub fn push(&mut self, pushes: &[Push], dt: f64) {
        for push in pushes {
            self.apply_impulse(push.point, push.force * dt);
        }
    }

    /// First half of semi-implicit Euler: gravity changes the velocity.
    pub(crate) fn integrate_velocity(&mut self, gravity: DVec3, dt: f64) {
        self.velocity += gravity * dt;
    }

    /// Second half: move with the new velocities.
    ///
    /// Without torque the angular momentum stays, but the angular velocity does not: as the body
    /// turns, its axes of inertia turn with it. That is what makes a spinning box wobble and flip.
    /// So the body turns with the mean of the angular velocities before and after the step (the
    /// implicit midpoint rule). The one after is not known yet, so it is guessed, and each pass
    /// brings the guess nearer.
    pub(crate) fn integrate_position(&mut self, dt: f64) {
        self.position += self.velocity * dt;
        let momentum = self.angular_momentum();
        let (before, start) = (self.angular_velocity, self.orientation);
        for _ in 0..PASSES {
            let mean = (before + self.angular_velocity) / 2.0;
            self.orientation = (DQuat::from_scaled_axis(mean * dt) * start).normalize();
            self.angular_velocity = self.inverse_inertia() * momentum;
        }
    }
}
