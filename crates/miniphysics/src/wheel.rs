//! A wheel: a spring that stands on the ground, and a tyre that grips it.

use std::f64::consts::PI;

use glam::{DQuat, DVec3};

use crate::{Plane, Push, RigidBody};

const GRAVITY: f64 = 9.81;
/// Slip at which a tyre grips best: metres sideways for each metre rolled. About 8 degrees.
const BEST: f64 = 0.14;
/// From 1 to 2: the higher, the more grip is lost past the best.
const SHAPE: f64 = 1.5;
/// Metres to roll before the tread is bent as much as the slip asks.
const RELAXATION: f64 = 0.35;

/// One wheel with its suspension. It rolls freely or is locked: there is no engine.
#[derive(Clone, Copy, Debug)]
pub struct Wheel {
    /// Top of the strut, from the centre of mass. The strut points down.
    pub top: DVec3,
    /// Length of the strut without load, down to the centre of the wheel.
    pub length: f64,
    /// Radius of the wheel.
    pub radius: f64,
    /// Newtons for each metre the strut is squeezed.
    pub stiffness: f64,
    /// Newtons for each m/s at which it is being squeezed.
    pub damping: f64,
    /// Multiplies the friction of the ground.
    pub grip: f64,
    /// How far it is steered to the right, in radians.
    pub steer: f64,
    /// Whether the brake holds it still.
    pub locked: bool,
    /// How far the tread is bent, in metres. Starts at zero.
    pub tread: DVec3,
}

impl Wheel {
    /// What the ground does to the body through this wheel, or nothing if it is in the air.
    pub fn push(&mut self, body: &RigidBody, ground: &Plane, dt: f64) -> Option<Push> {
        let up = ground.normal;
        let top = body.place(self.top);
        let down = body.orientation * DVec3::NEG_Y;
        // How squarely the strut stands on the ground: 1 is upright, 0 or less never meets it.
        let facing = -down.dot(up);
        let reach = (up.dot(top) - ground.offset) / facing.max(0.3);
        let squeeze = self.length + self.radius - reach;
        if facing < 0.3 || squeeze <= 0.0 {
            self.tread = DVec3::ZERO;
            return None;
        }

        // The suspension. It can push but not pull.
        let point = top + down * reach;
        let squeezing = -body.velocity_at(top).dot(up) / facing;
        let load = (self.stiffness * squeeze + self.damping * squeezing).max(0.0);

        // How the tyre slides over the ground. A wheel that rolls does not slide along its heading.
        let heading = body.orientation * DQuat::from_rotation_y(-self.steer) * DVec3::NEG_Z;
        let forward = (heading - up * heading.dot(up)).normalize();
        let speed = body.velocity_at(point);
        let speed = speed - up * speed.dot(up);
        let slip = if self.locked {
            speed
        } else {
            speed - forward * speed.dot(forward)
        };

        // The tread sticks to the ground and is bent by the slip, while rolling brings up tread that
        // is not bent yet. That is why the force of a tyre comes a little late.
        self.tread = (self.tread + slip * dt) / (1.0 + speed.length() * dt / RELAXATION);
        self.tread -= up * self.tread.dot(up);

        // The more it is bent the more it holds, up to the best at 1. Past that it slides.
        let bend = self.tread.length() / (BEST * RELAXATION);
        let share = (SHAPE * ((PI / 2.0 / SHAPE).tan() * bend).atan()).sin();
        let most = self.grip * ground.friction * load;
        let hold = self.tread.normalize_or_zero() * most * share;

        // At a crawl hardly any tread is renewed, so the car would swing on it for ever.
        let ringing =
            2.0 * load * (self.grip * ground.friction / (GRAVITY * BEST * RELAXATION)).sqrt();
        let calm = slip * ringing * (1.0 - speed.length() / 3.0).max(0.0);

        // Along and across share the same grip: the friction circle.
        let grip = (hold + calm).clamp_length_max(most);
        Some(Push {
            point,
            force: up * load - grip,
        })
    }
}
