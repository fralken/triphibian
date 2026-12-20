//! Plain data published by the force models, for effects, sound and instruments.
//!
//! The simulation never reads it back, so effects cannot change a trajectory. Impact events will
//! be added when the first effect needs them.

use glam::DVec3;
use triphibian_environment::Surface;

/// What the models of one vehicle reported during the last step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Telemetry {
    /// One entry per wheel.
    pub wheels: Vec<WheelTelemetry>,
    /// One entry per wing, rudder or keel.
    pub foils: Vec<FoilTelemetry>,
    /// One entry per engine or propeller.
    pub engines: Vec<EngineTelemetry>,
}

impl Telemetry {
    pub(crate) fn clear(&mut self) {
        self.wheels.clear();
        self.foils.clear();
        self.engines.clear();
    }
}

/// Where something touches a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// Contact point in world coordinates.
    pub point: DVec3,
    /// Unit normal of the surface.
    pub normal: DVec3,
    /// What the surface is made of.
    pub surface: Surface,
}

/// State of a wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelTelemetry {
    /// `None` while the wheel is in the air.
    pub contact: Option<Contact>,
    /// Force pressing the tyre on the ground, in newtons.
    pub load: f64,
    /// Longitudinal slip ratio.
    pub slip_ratio: f64,
    /// Lateral slip angle, in radians.
    pub slip_angle: f64,
    /// Angular speed of the wheel, in rad/s.
    pub spin: f64,
}

/// State of a lifting surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoilTelemetry {
    /// World positions of the two ends.
    pub tips: [DVec3; 2],
    /// Lift in newtons.
    pub lift: f64,
    /// Angle of attack, in radians.
    pub angle_of_attack: f64,
    /// Whether the flow has separated.
    pub stalled: bool,
}

/// State of an engine or propeller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineTelemetry {
    /// Angular speed, in rad/s.
    pub speed: f64,
    /// Thrust in newtons, zero for an engine that drives wheels.
    pub thrust: f64,
}
