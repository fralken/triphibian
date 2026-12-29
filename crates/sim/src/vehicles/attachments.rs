//! How much the attachments of a vehicle stand, as read from its file, and what hangs on each.

use std::f64::consts::FRAC_PI_2;

use glam::{DMat3, DQuat, DVec3};
use serde::Deserialize;

use crate::error::{positive, require};
use crate::{AttachmentSpec, ConfigError, Fixing, FoilSpec, GRAVITY, HullPart, PartShape, Touch};

/// The most the wheel of a car bends, in degrees: it then meets the bodywork.
const MOST_WHEEL: f64 = 40.0;
/// The most a leg of the landing gear bends, in degrees: it then lies under the belly.
const MOST_LEG: f64 = 80.0;
/// The most wing and tail bend, in degrees.
const MOST_SURFACE: f64 = 90.0;
/// Half thickness of a strip of wing or tail, in metres.
const HALF_THICKNESS: f64 = 0.04;
/// The force at which propellers and outboard engines give way, as a multiple of the weight of the
/// vehicle: a rigid one that touches the ground shakes the whole vehicle with 50 g and more.
const GIVES: f64 = 3.0;
/// Thickness of the disc in which the blades of a propeller turn, in metres.
const DISC_WIDTH: f64 = 0.1;

/// The moment, in N m, at which each kind of attachment yields.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachmentsConfig {
    /// Each wheel of a car, at the top of its strut, or each leg of the landing gear.
    pub wheels: Option<f64>,
    /// Each half of the wing, at its root.
    pub wing: Option<f64>,
    /// Each half of the tailplane, and the fin, at their roots.
    pub tail: Option<f64>,
}

impl AttachmentsConfig {
    /// Refuses values that make no sense for a vehicle that has, or has not, wheels, a wing and a tail.
    pub(crate) fn check(&self, wheels: bool, wing: bool, tail: bool) -> Result<(), ConfigError> {
        let given = [self.wheels, self.wing, self.tail];
        require(&[
            (
                given.map(|strength| strength.is_some()) == [wheels, wing, tail],
                "the attachments are wheels, wing and tail: all that the vehicle has, and no others",
            ),
            (
                given
                    .iter()
                    .flatten()
                    .all(|strength| positive(&[*strength])),
                "an attachment needs a positive strength",
            ),
        ])
    }

    /// One for each wheel, given the tops of the struts of a car.
    pub(crate) fn of_wheels(&self, tops: impl Iterator<Item = DVec3>) -> Vec<AttachmentSpec> {
        self.at(self.wheels, MOST_WHEEL, tops)
    }

    /// One for each leg of the landing gear, given the tops of their struts.
    pub(crate) fn of_legs(&self, tops: impl Iterator<Item = DVec3>) -> Vec<AttachmentSpec> {
        self.at(self.wheels, MOST_LEG, tops)
    }

    fn at(
        &self,
        strength: Option<f64>,
        most: f64,
        pivots: impl Iterator<Item = DVec3>,
    ) -> Vec<AttachmentSpec> {
        let Some(strength) = strength else {
            return Vec::new();
        };
        let attachment = |pivot| AttachmentSpec {
            pivot,
            strength,
            most: most.to_radians(),
        };
        pivots.map(attachment).collect()
    }
}

/// What a group of strips is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Wing,
    Tailplane,
    Fin,
}

/// The strips of wing and tail, gathered by what holds them: each half of the wing, whatever its number
/// of planes, each half of the tailplane, and the fin.
pub(crate) struct Roots {
    /// Kind and root of each group, in hull coordinates.
    groups: Vec<(Kind, DVec3)>,
    /// The group of each strip. A strip under the hull, such as a rudder in the water, has none.
    of: Vec<Option<usize>>,
}

impl Roots {
    /// Gathers the strips of a hull whose bottom is at height `bottom`. Level ones whose centre is ahead
    /// of `tail` are the wing.
    pub fn new(strips: &[FoilSpec], bottom: f64, tail: f64) -> Self {
        let mut found: Vec<((Kind, i8), Vec<&FoilSpec>)> = Vec::new();
        let mut of = Vec::new();
        for strip in strips {
            let place = strip.position;
            if place.y < bottom {
                of.push(None);
                continue;
            }
            let kind = if strip.normal.y <= 0.5 {
                Kind::Fin
            } else if place.z < tail {
                Kind::Wing
            } else {
                Kind::Tailplane
            };
            // Right, left, or across the middle.
            let side = if place.x.abs() < 1e-6 {
                0
            } else {
                place.x.signum() as i8
            };
            let group = (kind, side);
            let index = found.iter().position(|(known, _)| *known == group);
            let index = index.unwrap_or_else(|| {
                found.push((group, Vec::new()));
                found.len() - 1
            });
            found[index].1.push(strip);
            of.push(Some(index));
        }
        let root = |((kind, side), strips): &((Kind, i8), Vec<&FoilSpec>)| {
            let count = strips.len() as f64;
            // The middle of the chord: strips are placed at a quarter of it.
            let mut root = strips
                .iter()
                .map(|s| s.position + DVec3::Z * (s.chord / 4.0))
                .sum::<DVec3>()
                / count;
            // From there to the end that is fixed.
            let ends = |axis: DVec3| {
                strips
                    .iter()
                    .map(move |s| s.position.dot(axis) - s.span / 2.0 * s.across().dot(axis).abs())
            };
            if *kind == Kind::Fin {
                root.y = ends(DVec3::Y).fold(f64::MAX, f64::min);
            } else {
                let side = f64::from(*side);
                root.x = side * ends(DVec3::X * side).fold(f64::MAX, f64::min).max(0.0);
            }
            (*kind, root)
        };
        Self {
            groups: found.iter().map(root).collect(),
            of,
        }
    }

    pub fn has_wing(&self) -> bool {
        self.groups.iter().any(|(kind, _)| *kind == Kind::Wing)
    }

    pub fn has_tail(&self) -> bool {
        self.groups.iter().any(|(kind, _)| *kind != Kind::Wing)
    }

    /// The attachment of each strip, given how many the vehicle has before those of the strips.
    pub fn on(&self, before: usize) -> impl Iterator<Item = Option<usize>> {
        self.of.iter().map(move |on| on.map(|on| on + before))
    }

    /// One attachment for each group.
    pub fn attachments(&self, config: &AttachmentsConfig) -> Vec<AttachmentSpec> {
        let one = |(kind, root): &(Kind, DVec3)| {
            let strength = match kind {
                Kind::Wing => config.wing,
                Kind::Tailplane | Kind::Fin => config.tail,
            };
            Some(AttachmentSpec {
                pivot: *root,
                strength: strength?,
                most: MOST_SURFACE.to_radians(),
            })
        };
        self.groups.iter().filter_map(one).collect()
    }
}

/// The box of a strip of wing or tail, so that its tip can touch the ground.
pub(crate) fn strip_part(strip: &FoilSpec, on: Option<usize>) -> HullPart {
    let half_extents = DVec3::new(strip.span / 2.0, HALF_THICKNESS, strip.chord / 2.0);
    // The strip is placed at a quarter of the chord; the box is in the middle.
    let position = strip.position + DVec3::Z * (strip.chord / 4.0);
    let axes = DMat3::from_cols(strip.across(), strip.normal, DVec3::Z);
    HullPart {
        fixing: on.map_or(Fixing::Rigid, Fixing::Attachment),
        ..HullPart::solid(half_extents, position, DQuat::from_mat3(&axes))
    }
}

/// The solid wheels, each on the attachment of the same number.
pub(crate) fn wheel_parts(count: usize, radius: f64, width: f64) -> impl Iterator<Item = HullPart> {
    (0..count).map(move |index| HullPart {
        shape: PartShape::Disc { radius, width },
        // The telemetry tells where it is.
        position: DVec3::ZERO,
        rotation: DQuat::IDENTITY,
        fixing: Fixing::Attachment(index),
        touch: Touch::Wheel(index),
    })
}

/// How propellers and outboard engines of a vehicle of this mass are fixed.
pub(crate) fn giving(mass: f64) -> Fixing {
    Fixing::Gives(GIVES * GRAVITY * mass)
}

/// The disc of a propeller in front of the hull. What it meets head on is left to the nose.
pub(crate) fn propeller_part(radius: f64, position: DVec3, mass: f64) -> HullPart {
    HullPart {
        shape: PartShape::Disc {
            radius,
            width: DISC_WIDTH,
        },
        fixing: giving(mass),
        touch: Touch::Except(DVec3::Z),
        ..HullPart::solid(DVec3::ZERO, position, DQuat::from_rotation_y(FRAC_PI_2))
    }
}

/// The disc of a tail rotor, which turns about an axis across the hull.
pub(crate) fn tail_rotor_part(radius: f64, position: DVec3, mass: f64) -> HullPart {
    HullPart {
        shape: PartShape::Disc {
            radius,
            width: DISC_WIDTH,
        },
        fixing: giving(mass),
        ..HullPart::solid(DVec3::ZERO, position, DQuat::IDENTITY)
    }
}
