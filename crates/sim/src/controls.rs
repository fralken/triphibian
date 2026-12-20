//! What the driver or pilot asks of a vehicle.

/// Control positions for one step. Recording them step by step is enough to replay a run.
///
/// Every vehicle reads the axes it has a use for and ignores the others.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    /// Engine power asked for, from 0 to 1.
    pub throttle: f64,
    /// Brake pedal, from 0 to 1.
    pub brake: f64,
    /// Parking brake, from 0 to 1.
    pub handbrake: f64,
    /// Steering wheel or helm, from -1 (left) to 1 (right).
    pub steering: f64,
    /// Elevator, from -1 (nose down) to 1 (nose up).
    pub pitch: f64,
    /// Ailerons, from -1 (roll left) to 1 (roll right).
    pub roll: f64,
    /// Rudder, from -1 (left) to 1 (right).
    pub yaw: f64,
    /// Gear selector: reverse instead of forward. A gearbox obeys only when nearly stopped.
    pub reverse: bool,
}

impl Controls {
    /// The same controls with every axis inside its range. Values that are not numbers become 0.
    pub fn clamped(self) -> Self {
        let limit = |v: f64, low: f64| {
            if v.is_nan() { 0.0 } else { v.clamp(low, 1.0) }
        };
        Self {
            throttle: limit(self.throttle, 0.0),
            brake: limit(self.brake, 0.0),
            handbrake: limit(self.handbrake, 0.0),
            steering: limit(self.steering, -1.0),
            pitch: limit(self.pitch, -1.0),
            roll: limit(self.roll, -1.0),
            yaw: limit(self.yaw, -1.0),
            reverse: self.reverse,
        }
    }
}
