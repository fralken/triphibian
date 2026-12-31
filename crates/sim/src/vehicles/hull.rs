//! The hull of a vehicle: what it weighs, how large it is and where its weight sits.

use glam::DVec3;
use serde::Deserialize;

use crate::BowConfig;
use crate::ConfigError;
use crate::error::{finite, not_negative, positive, require};

/// How high the top of a hull is from nose to tail: points joined by straight lines, each with its
/// place along, from -1 at the nose to 1 at the tail, and its height, from -1 at the underside to 1 at
/// the half height of the hull. They are shares and not metres so that the outline is stretched with
/// the hull, as what is drawn is.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(from = "Vec<[f64; 2]>")]
pub struct Outline {
    points: Vec<[f64; 2]>,
    /// How the hull narrows, seen from above.
    bow: Option<BowConfig>,
}

impl From<Vec<[f64; 2]>> for Outline {
    fn from(points: Vec<[f64; 2]>) -> Self {
        Self { points, bow: None }
    }
}

impl Outline {
    /// The same on a hull with a bow.
    pub(crate) fn with_bow(mut self, bow: Option<BowConfig>) -> Self {
        self.bow = bow;
        self
    }

    /// Width at `z` as a share of the full one.
    pub(crate) fn breadth(&self, z: f64, half_extents: DVec3) -> f64 {
        self.bow.map_or(1.0, |bow| bow.breadth(half_extents.z, z))
    }

    /// Where a bow made of straight pieces bends, in metres along the hull.
    pub(crate) fn stations(&self, half_extents: DVec3) -> Vec<f64> {
        self.bow.map_or(Vec::new(), |bow| {
            (1..=4)
                .map(|k| bow.length * f64::from(k) / 4.0 - half_extents.z)
                .collect()
        })
    }
}

impl Default for Outline {
    /// That of a box.
    fn default() -> Self {
        vec![[-1.0, 1.0], [1.0, 1.0]].into()
    }
}

impl Outline {
    /// Refuses points that are out of order or out of reach.
    fn check(&self) -> Result<(), ConfigError> {
        let points = &self.points;
        let ends = points.first().zip(points.last());
        require(&[
            (
                points.len() <= 8 && ends.is_some_and(|(a, b)| a[0] == -1.0 && b[0] == 1.0),
                "the top of the hull has 2 to 8 points, the first at -1 and the last at 1",
            ),
            (
                points.windows(2).all(|two| two[1][0] - two[0][0] >= 0.02),
                "the points of the top go from nose to tail, at least 0.02 apart",
            ),
            (
                points.iter().all(|point| (-0.8..=2.0).contains(&point[1])),
                "the heights of the top are from -0.8 to 2",
            ),
        ])
    }

    /// The points on a hull with these half sizes, in metres.
    pub(crate) fn points(&self, half_extents: DVec3) -> impl Iterator<Item = [f64; 2]> {
        let to_metres = move |[z, y]: &[f64; 2]| [z * half_extents.z, y * half_extents.y];
        self.points.iter().map(to_metres)
    }

    /// Where along the hull it bends, as shares of the half length.
    pub(crate) fn bends(&self) -> impl Iterator<Item = f64> {
        self.points[1..self.points.len() - 1]
            .iter()
            .map(|point| point[0])
    }

    /// Height above the centre of the hull at a distance along it, both in metres.
    pub fn at(&self, z: f64, half_extents: DVec3) -> f64 {
        let z = z / half_extents.z;
        let after = self.points.partition_point(|point| point[0] <= z);
        let after = after.clamp(1, self.points.len() - 1);
        let ([a, low], [b, high]) = (self.points[after - 1], self.points[after]);
        (low + (high - low) * ((z - a) / (b - a)).clamp(0.0, 1.0)) * half_extents.y
    }

    /// The least height within a distance of the middle, in metres.
    pub(crate) fn lowest(&self, reach: f64, half_extents: DVec3) -> f64 {
        let points = self.points(half_extents);
        let inside = points.filter(|[z, _]| z.abs() < reach).map(|[_, y]| y);
        let ends = [-reach, reach].map(|z| self.at(z, half_extents));
        inside.chain(ends).fold(f64::INFINITY, f64::min)
    }
}

/// Hull of a car or a boat. It turns as an even box of its size and mass would.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyConfig {
    /// Mass in kg.
    pub mass: f64,
    /// Half width, half height and half length, in metres.
    pub half_extents: [f64; 3],
    /// How high its top is from nose to tail: a box if it is left out.
    #[serde(default)]
    pub top: Outline,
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
        self.top.check()?;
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
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaneBodyConfig {
    /// Mass in kg, everything included.
    pub mass: f64,
    /// Half width, half height and half length of the fuselage, in metres.
    pub half_extents: [f64; 3],
    /// How high its top is from nose to tail: a box if it is left out.
    #[serde(default)]
    pub top: Outline,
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
            top: self.top.clone(),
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
