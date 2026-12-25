//! The two floats of a seaplane, side by side under the fuselage.
//!
//! The bottom of each is cut across at a step, a little behind the centre of mass. In front of the
//! step it rises gently forwards; behind it the bottom starts higher and rises towards the back. At
//! speed the plane slides on the front part alone while the back is dry, so that there is little
//! friction and nothing holds the tail up. A float with a straight bottom never gets that far.

use glam::{DQuat, DVec3};
use serde::Deserialize;

use crate::{
    BowConfig, BuoyancyConfig, ConfigError, FloatPiece, HullPart, HullShape, WATER_DENSITY,
};

/// A pair of floats, as read from a vehicle file. Positions are in hull coordinates.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloatsConfig {
    /// From the middle of the vehicle to the middle of each float, in metres.
    pub track: f64,
    /// Height of the bottom in front of the step.
    pub bottom: f64,
    /// Where the step is, along the hull.
    pub step: f64,
    /// The front end.
    pub front: f64,
    /// The back end.
    pub back: f64,
    /// Width of each float, in metres.
    pub width: f64,
    /// Height of each float at the step, in metres.
    pub height: f64,
    /// How much higher the bottom is just behind the step, in metres.
    pub step_height: f64,
    /// Angle at which the bottom rises forwards from the step, in degrees.
    pub front_angle: f64,
    /// Angle at which the bottom rises backwards from the step, in degrees.
    pub back_angle: f64,
    /// Share of the volume that keeps water out, as in [`BuoyancyConfig`]. The next five are also
    /// those of a hull.
    pub share: f64,
    /// Number of cells across, up and along each of the two halves of a float.
    pub cells: [usize; 3],
    /// Damping of the up and down motion.
    pub damping: f64,
    /// Angle of the V bottom, in degrees.
    pub deadrise: f64,
    /// Friction coefficient of the wet faces.
    pub skin: f64,
    /// How the front narrows.
    pub bow: BowConfig,
}

impl FloatsConfig {
    /// The front and back halves of a float as hulls, with their bow.
    fn hulls(&self) -> [BuoyancyConfig; 2] {
        let back = BuoyancyConfig {
            share: self.share,
            cells: self.cells,
            damping: self.damping,
            deadrise: self.deadrise,
            skin: self.skin,
            bow: None,
        };
        let front = BuoyancyConfig {
            bow: Some(self.bow),
            ..back
        };
        [front, back]
    }

    /// Refuses values that make no physical sense for a vehicle of this mass.
    pub(crate) fn check(&self, mass: f64) -> Result<(), ConfigError> {
        self.hulls()[0].check()?;
        let positive = |values: &[f64]| values.iter().all(|v| v.is_finite() && *v > 0.0);
        let rules = [
            (
                positive(&[self.width, self.height, self.track]) && self.bottom.is_finite(),
                "floats need a positive width, height and track",
            ),
            (
                self.track >= self.width / 2.0,
                "the floats overlap: the track is less than half their width",
            ),
            (
                self.front.is_finite()
                    && self.back.is_finite()
                    && self.front < self.step
                    && self.step < self.back,
                "the step of a float is between its front and its back",
            ),
            (
                (0.0..self.height).contains(&self.step_height),
                "the step of a float is from 0 up to less than its height",
            ),
            (
                [self.front_angle, self.back_angle]
                    .iter()
                    .all(|angle| (0.0..=15.0).contains(angle)),
                "the bottom of a float rises by 0 to 15 degrees",
            ),
            (
                self.bow.length <= self.step - self.front,
                "the bow of a float ends in front of the step",
            ),
            (
                self.draught(mass) < self.height,
                "a seaplane must float: it is too heavy for its floats",
            ),
        ];
        match rules.iter().find(|(holds, _)| !holds) {
            Some((_, what)) => Err(ConfigError::Invalid(what)),
            None => Ok(()),
        }
    }

    /// The four halves: front and back of the right float, then of the left.
    pub(crate) fn pieces(&self) -> Vec<FloatPiece> {
        let [front, back] = self.hulls();
        let (tilt, rise) = (self.front_angle.to_radians(), -self.back_angle.to_radians());
        let (ahead, behind) = (
            (self.step - self.front) / 2.0,
            (self.back - self.step) / 2.0,
        );
        let (wide, high) = (self.width / 2.0, self.height / 2.0);
        let low = high - self.step_height / 2.0;
        let mut pieces = Vec::with_capacity(4);
        for side in [1.0, -1.0] {
            // The bottom at the step, about which each half is turned.
            let foot = DVec3::new(side * self.track, self.bottom, self.step);
            pieces.push(FloatPiece {
                centre: foot + DQuat::from_rotation_x(tilt) * DVec3::new(0.0, high, -ahead),
                half_extents: DVec3::new(wide, high, ahead),
                tilt,
                config: front,
                behind_step: false,
            });
            pieces.push(FloatPiece {
                centre: foot
                    + DVec3::Y * self.step_height
                    + DQuat::from_rotation_x(rise) * DVec3::new(0.0, low, behind),
                half_extents: DVec3::new(wide, low, behind),
                tilt: rise,
                config: back,
                behind_step: true,
            });
        }
        pieces
    }

    /// The right and the left float, seen from outside.
    pub(crate) fn outlines(&self) -> [HullShape; 2] {
        [1.0, -1.0].map(|side| HullShape {
            centre: DVec3::new(
                side * self.track,
                self.bottom + self.height / 2.0,
                (self.front + self.back) / 2.0,
            ),
            half_extents: DVec3::new(self.width, self.height, self.back - self.front) / 2.0,
            bow: Some(self.bow),
        })
    }

    /// The boxes of the floats, for collisions.
    pub(crate) fn parts(&self) -> impl Iterator<Item = HullPart> {
        self.pieces().into_iter().map(|piece| HullPart {
            half_extents: piece.half_extents,
            position: piece.centre,
            rotation: DQuat::from_rotation_x(piece.tilt),
        })
    }

    /// How deep the bottom at the step is, level and at rest on calm water, for a vehicle of this
    /// mass, in metres.
    pub(crate) fn draught(&self, mass: f64) -> f64 {
        let (ahead, behind) = (self.step - self.front, self.back - self.step);
        // The bow loses, on average over its length, a third of what its tip does.
        let long = ahead - self.bow.length * (1.0 - self.bow.width) / 3.0;
        // Mean height of each half of the bottom above that at the step.
        let rise = self.front_angle.to_radians().tan() * ahead / 2.0;
        let raised = self.step_height + self.back_angle.to_radians().tan() * behind / 2.0;
        let section = mass / (WATER_DENSITY * self.share * 2.0 * self.width);
        (section + long * rise + behind * raised) / (long + behind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOATS: FloatsConfig = FloatsConfig {
        track: 1.1,
        bottom: -1.8,
        step: 0.15,
        front: -3.4,
        back: 2.4,
        width: 0.7,
        height: 0.6,
        step_height: 0.1,
        front_angle: 2.0,
        back_angle: 5.0,
        share: 0.8,
        cells: [2, 2, 4],
        damping: 0.3,
        deadrise: 30.0,
        skin: 0.003,
        bow: BowConfig {
            length: 1.2,
            width: 0.2,
        },
    };

    #[test]
    fn the_bottom_is_cut_at_the_step_and_rises_both_ways() {
        let pieces = FLOATS.pieces();
        // A point of the bottom, `along` from -1 at the front to 1 at the back of a piece.
        let bottom = |piece: &FloatPiece, along: f64| {
            let half = piece.half_extents;
            piece.centre
                + DQuat::from_rotation_x(piece.tilt) * DVec3::new(0.0, -half.y, along * half.z)
        };
        let (front, back) = (&pieces[0], &pieces[1]);
        let step = DVec3::new(1.1, -1.8, 0.15);
        assert!(bottom(front, 1.0).distance(step) < 1e-12);
        assert!(bottom(back, -1.0).distance(step + DVec3::Y * 0.1) < 1e-12);
        assert!(bottom(front, -1.0).y > step.y + 0.1);
        assert!(bottom(back, 1.0).y > step.y + 0.25);
        // The left float mirrors the right one.
        for (right, left) in pieces[..2].iter().zip(&pieces[2..]) {
            assert_eq!(right.centre * DVec3::new(-1.0, 1.0, 1.0), left.centre);
            assert_eq!(right.half_extents, left.half_extents);
        }
    }

    #[test]
    fn values_without_physical_sense_are_refused() {
        assert!(FLOATS.check(1000.0).is_ok());
        assert!(FLOATS.check(5000.0).is_err(), "too heavy");
        let cases = [
            FloatsConfig {
                width: 0.0,
                ..FLOATS
            },
            FloatsConfig {
                track: 0.3,
                ..FLOATS
            },
            FloatsConfig {
                step: -3.5,
                ..FLOATS
            },
            FloatsConfig {
                step: 2.4,
                ..FLOATS
            },
            FloatsConfig {
                step_height: 0.6,
                ..FLOATS
            },
            FloatsConfig {
                back_angle: 16.0,
                ..FLOATS
            },
            FloatsConfig {
                front: -1.0,
                ..FLOATS
            },
            FloatsConfig {
                share: 0.0,
                ..FLOATS
            },
            FloatsConfig {
                bottom: f64::NAN,
                ..FLOATS
            },
        ];
        for bad in cases {
            assert!(bad.check(1000.0).is_err(), "{bad:?}");
        }
    }
}
