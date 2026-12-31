//! A strip of wing.

use std::f64::consts::PI;

use glam::DVec3;

use crate::{Push, RigidBody};

/// Kilograms in a cubic metre of air.
const AIR: f64 = 1.225;
/// How well a real wing does compared with the best one of the same aspect ratio.
const EFFICIENCY: f64 = 0.8;

/// A piece of a wing, tailplane or fin, small enough for the air to meet all of it at one speed.
///
/// A plane is a rigid body with some of these: everything else, such as why it noses down by itself
/// when it is slow, follows from where they are.
#[derive(Clone, Copy, Debug)]
pub struct Strip {
    /// Where the air pushes, a quarter of the width behind the front edge, from the centre of mass.
    pub at: DVec3,
    /// Which way it lifts: a direction of length 1 on the body.
    pub up: DVec3,
    /// Which way its front edge points, square to `up`. A little raised, it lifts in level flight.
    pub front: DVec3,
    /// In square metres.
    pub area: f64,
    /// Length of the whole wing over its width.
    pub aspect: f64,
    /// Angle to the air without lift, in radians. Below 0 for a wing that is curved on top.
    pub zero: f64,
    /// Angle to the air at which it stalls, in radians.
    pub stall: f64,
    /// Drag coefficient without lift.
    pub drag: f64,
}

impl Strip {
    /// Coefficients of lift and drag at an angle to the air, in radians.
    pub fn coefficients(&self, angle: f64) -> (f64, f64) {
        if (angle - self.zero).abs() < self.stall - self.zero {
            // The air follows the strip. Lift grows with the angle, less so on a short wing, where
            // air slips round the tips; making it costs drag.
            let lift = 2.0 * PI * self.aspect / (self.aspect + 2.0) * (angle - self.zero);
            let induced = lift * lift / (PI * EFFICIENCY * self.aspect);
            (lift, self.drag + induced)
        } else {
            // The air has come off: a flat plate held in the wind.
            let plate = 2.0 * angle.sin().powi(2);
            ((2.0 * angle).sin(), self.drag + plate)
        }
    }

    /// What still air does to the body through this strip.
    ///
    /// The speed is that of the strip and not of the body, which turns too: a wing that goes down
    /// meets the air at a larger angle and is pushed up. That is what damps the turning.
    pub fn push(&self, body: &RigidBody) -> Push {
        let point = body.place(self.at);
        let (up, front) = (body.orientation * self.up, body.orientation * self.front);
        let speed = body.velocity_at(point);
        // Air that goes along the strip, towards the tip, does nothing.
        let (ahead, sinking) = (speed.dot(front), -speed.dot(up));
        let (lift, drag) = self.coefficients(sinking.atan2(ahead));

        // Drag is against the motion, lift is square to it. Both of these are as long as the speed.
        let motion = front * ahead - up * sinking;
        let square = up * ahead + front * sinking;
        let pressure = 0.5 * AIR * motion.length();
        Push {
            point,
            force: pressure * self.area * (square * lift - motion * drag),
        }
    }
}
