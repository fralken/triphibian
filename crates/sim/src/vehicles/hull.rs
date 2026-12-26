//! The hull of a vehicle: what it weighs, how large it is and where its weight sits.

use serde::Deserialize;

use crate::ConfigError;
use crate::error::{finite, not_negative, positive, require};

/// Hull of a car or a boat. It turns as an even box of its size and mass would.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyConfig {
    /// Mass in kg.
    pub mass: f64,
    /// Half width, half height and half length, in metres.
    pub half_extents: [f64; 3],
    /// Centre of mass relative to the centre of the hull.
    pub centre_of_mass: [f64; 3],
    /// Drag coefficient times frontal area, in m².
    pub drag_area: f64,
    /// Friction of the hull when it scrapes.
    pub friction: f64,
}

impl BodyConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        require(&[
            (
                positive(&[self.mass]) && positive(&self.half_extents),
                "the hull needs a positive mass and size",
            ),
            (
                finite(&self.centre_of_mass) && not_negative(&[self.drag_area, self.friction]),
                "the centre of mass must be finite, and drag and friction not negative",
            ),
        ])
    }
}

/// Fuselage of an aircraft.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaneBodyConfig {
    /// Mass in kg, everything included.
    pub mass: f64,
    /// Half width, half height and half length of the fuselage, in metres.
    pub half_extents: [f64; 3],
    /// Centre of mass relative to the centre of the fuselage.
    pub centre_of_mass: [f64; 3],
    /// Moments of inertia about the x (pitch), y (yaw) and z (roll) axes, in kg m². Wings and
    /// tail weigh far from the centre, so a box of the size of the fuselage would not do.
    pub inertia: [f64; 3],
    /// Drag coefficient times area of fuselage and legs, in m².
    pub drag_area: f64,
    /// Friction of the hull when it scrapes.
    pub friction: f64,
}

impl PlaneBodyConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        let hull = BodyConfig {
            mass: self.mass,
            half_extents: self.half_extents,
            centre_of_mass: self.centre_of_mass,
            drag_area: self.drag_area,
            friction: self.friction,
        };
        hull.check()?;
        require(&[(
            positive(&self.inertia),
            "the fuselage needs positive moments of inertia",
        )])
    }
}
