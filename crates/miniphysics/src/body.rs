//! State of a rigid box and how it moves when nothing touches it.

use glam::{DMat3, DQuat, DVec3};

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
            self.position + self.orientation * local
        })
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

    /// First half of semi-implicit Euler: update the velocities.
    pub(crate) fn integrate_velocity(&mut self, gravity: DVec3, dt: f64) {
        self.velocity += gravity * dt;
        self.apply_gyroscopic_term(dt);
    }

    /// Second half: move with the new velocities.
    pub(crate) fn integrate_position(&mut self, dt: f64) {
        self.position += self.velocity * dt;
        // Rotate by the angle travelled about the axis of spin.
        let turn = DQuat::from_scaled_axis(self.angular_velocity * dt);
        self.orientation = (turn * self.orientation).normalize();
    }

    /// Euler's equations without torque, `I dω/dt = -ω × Iω`, in body coordinates.
    ///
    /// The term is what makes a spinning box wobble and flip. Stepping it explicitly adds energy
    /// and eventually blows up, so it is solved implicitly: find the new ω satisfying
    /// `I (ω - ω₀) + dt ω × Iω = 0` with one step of Newton's method.
    fn apply_gyroscopic_term(&mut self, dt: f64) {
        let inertia = DMat3::from_diagonal(self.inertia);
        let spin = self.orientation.inverse() * self.angular_velocity;
        let momentum = self.inertia * spin;
        let residual = dt * spin.cross(momentum);
        let jacobian = inertia + (skew(spin) * inertia - skew(momentum)) * dt;
        let spin = spin - jacobian.inverse() * residual;
        self.angular_velocity = self.orientation * spin;
    }
}

/// The matrix that does `v × ·`.
fn skew(v: DVec3) -> DMat3 {
    DMat3::from_cols(
        DVec3::new(0.0, v.z, -v.y),
        DVec3::new(-v.z, 0.0, v.x),
        DVec3::new(v.y, -v.x, 0.0),
    )
}
