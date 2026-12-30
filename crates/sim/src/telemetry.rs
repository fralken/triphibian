//! Plain data published by the force models, for effects, sound and instruments.
//!
//! No force model reads it back, so effects cannot change a trajectory. The simulation itself only takes
//! from it where the wheels are, to know what they touch.

use glam::{DQuat, DVec3};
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
    /// The main rotor of a helicopter.
    pub rotor: Option<RotorTelemetry>,
    /// One entry per buoyancy cell that is in the water.
    pub water: Vec<WaterTelemetry>,
    /// Whether the brake pedal is pressed, for brake lights.
    pub braking: bool,
}

impl Telemetry {
    pub(crate) fn clear(&mut self) {
        self.wheels.clear();
        self.foils.clear();
        self.engines.clear();
        self.rotor = None;
        self.water.clear();
        self.braking = false;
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
    /// Whether it is that of a thing or a vehicle, which may move away.
    pub loose: bool,
}

/// State of a wheel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelTelemetry {
    /// `None` while the wheel is in the air.
    pub contact: Option<Contact>,
    /// Force pressing the tyre on the ground, in newtons.
    pub load: f64,
    /// Whole force of the ground on the wheel, in newtons and world coordinates.
    pub force: DVec3,
    /// Longitudinal slip ratio: negative while braking, positive while spinning.
    pub slip_ratio: f64,
    /// Lateral slip angle, in radians.
    pub slip_angle: f64,
    /// Combined slip relative to the slip of best grip: above 1 the tyre is sliding.
    pub saturation: f64,
    /// Speed of the tread over the ground, in m/s.
    pub slide_speed: f64,
    /// Angular speed of the wheel, in rad/s.
    pub spin: f64,
    /// Angle the wheel has turned through, for drawing.
    pub rotation: f64,
    /// Steering angle in radians, positive to the right.
    pub steer: f64,
    /// Centre of the wheel in hull coordinates.
    pub hub: DVec3,
    /// How its strut is turned, in hull coordinates: not at all until it is bent.
    pub strut: DQuat,
    /// Radius of the wheel, in metres.
    pub radius: f64,
}

impl WheelTelemetry {
    /// How strong a skid mark, smoke or squeal this wheel should make, from 0 to 1. Zero unless
    /// the tyre is past its grip and actually sliding; stronger when heavily loaded.
    pub fn skid_intensity(&self) -> f64 {
        if self.contact.is_none() {
            return 0.0;
        }
        let beyond = (self.saturation - 1.0).clamp(0.0, 1.0);
        let sliding = ((self.slide_speed - 1.0) / 3.0).clamp(0.0, 1.0);
        let pressed = (self.load / 2500.0).clamp(0.0, 1.0);
        beyond * sliding * pressed
    }
}

/// State of a strip of a lifting surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoilTelemetry {
    /// World positions of the two ends.
    pub tips: [DVec3; 2],
    /// Whole force of the fluid on the strip, in newtons and world coordinates.
    pub force: DVec3,
    /// Lift in newtons.
    pub lift: f64,
    /// Angle of attack, in radians.
    pub angle_of_attack: f64,
    /// Whether the flow has separated.
    pub stalled: bool,
}

/// State of an engine or propeller.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineTelemetry {
    /// Angular speed, in rad/s.
    pub speed: f64,
    /// Thrust in newtons, zero for an engine that drives wheels.
    pub thrust: f64,
    /// Engaged gear: 1 upwards, -1 for reverse, 0 without a gearbox.
    pub gear: i8,
    /// How much power is asked of the engine, from 0 to 1.
    pub throttle: f64,
}

/// State of the main rotor of a helicopter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RotorTelemetry {
    /// How fast it turns, over its usual speed.
    pub speed: f64,
    /// How far its disc leans against the mast, ahead and to the right, in radians.
    pub tilt: [f64; 2],
    /// Push along the axis of the disc, in newtons.
    pub thrust: f64,
}

/// How far the bodywork of a vehicle is from where it belongs.
#[derive(Clone, Debug, PartialEq)]
pub struct Dents<'a> {
    /// Nodes across, up and along. They are listed along first, then up, then across, each from
    /// the lowest coordinate.
    pub nodes: [usize; 3],
    /// Where each node belongs, in hull coordinates.
    pub rest: &'a [DVec3],
    /// How far each has moved from there, in hull coordinates.
    pub moved: Vec<DVec3>,
    /// Goes up whenever a node has moved by more than a millimetre since it last did, so that
    /// whoever draws the dents knows when to look at them again.
    pub changes: u64,
}

/// The hull of a vehicle, bodywork, core, wings and wheels together, against one solid thing, over all the
/// steps since the impacts were last taken. Kept until then, as a [`Splash`] is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    /// Middle of the contact in the step with the strongest push, in world coordinates.
    pub point: DVec3,
    /// Unit normal there, towards the vehicle.
    pub normal: DVec3,
    /// Sum over the steps of the push along the normal times the step, in newton seconds.
    pub impulse: f64,
    /// The strongest push of a single step, in newtons.
    pub peak: f64,
    /// Velocity of the vehicle along the surface at `point`, in m/s: that of its core, which a
    /// crushed nose does not share.
    pub slip: DVec3,
    /// What was hit.
    pub surface: Surface,
}

/// State of a buoyancy cell that is in the water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterTelemetry {
    /// Which cell of the hull, counted from 0.
    pub cell: usize,
    /// Centre of the part under water, in world coordinates.
    pub point: DVec3,
    /// Share of the cell under water, from 0 to 1.
    pub wet: f64,
    /// Force of the water on the cell, in newtons and world coordinates.
    pub force: DVec3,
    /// The part of `force` that comes from the water meeting the faces of the cell, without
    /// buoyancy and damping: what throws spray.
    pub push: DVec3,
}

/// The water meeting one cell of a hull over all the steps since the splashes were last taken.
/// The telemetry is cleared at every step and a game reads about one step in four, so a slam that
/// lasts a step or two would be missed; these are kept until taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splash {
    /// Which cell of the hull, as [`WaterTelemetry::cell`].
    pub cell: usize,
    /// Where the water was under the cell when the push was strongest, in world coordinates.
    pub point: DVec3,
    /// Sum of the push times the step, in newton seconds.
    pub impulse: DVec3,
    /// The strongest push of a single step, in newtons.
    pub peak: f64,
}
