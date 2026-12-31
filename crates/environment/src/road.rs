//! Roads of flat worlds: straights joined by arcs of a circle.

use std::ops::RangeInclusive;

use glam::DVec2;
use serde::Deserialize;

use crate::SurfaceKind;

/// Points lie this near the origin along x and z, in metres.
const FARTHEST: f64 = 2500.0;

/// Straights are this much longer than they are, in metres, so that rounding leaves nothing between them and the bends.
const ROUNDING: f64 = 1e-6;
/// The widths there can be, in metres.
const WIDTHS: RangeInclusive<f64> = 2.0..=60.0;
/// The most points of a road.
const MOST_POINTS: usize = 100;
/// The sharpest turn at a point, as the cosine of its angle: 172 degrees. The bend would be endless at 180.
const SHARPEST: f64 = -0.99;

/// A strip of ground of another material along a line of points.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadConfig {
    /// What it is made of.
    pub surface: SurfaceKind,
    /// In metres.
    pub width: f64,
    /// Whether the last point is joined to the first: a circuit.
    #[serde(default)]
    pub closed: bool,
    /// Where it bends: x, z, and the radius of the bend along the middle of the road, in metres. The radius
    /// of the two ends of a road that is not closed means nothing.
    pub points: Vec<[f64; 3]>,
}

/// One piece of the middle line. Directions have length 1.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    Straight {
        from: DVec2,
        way: DVec2,
        length: f64,
    },
    Bend {
        centre: DVec2,
        radius: f64,
        /// Ways in and out.
        enter: DVec2,
        leave: DVec2,
        /// 1 if it turns to the right, seen from above with x to the right and z down, and -1 to the left.
        side: f64,
        /// In radians.
        angle: f64,
    },
}

impl Piece {
    fn length(self) -> f64 {
        match self {
            Self::Straight { length, .. } => length,
            Self::Bend { radius, angle, .. } => radius * angle,
        }
    }

    /// How far a point beside this piece is from its middle, or nothing if it is before or after it.
    fn beside(self, point: DVec2) -> Option<f64> {
        match self {
            Self::Straight { from, way, length } => {
                let to = point - from;
                (-ROUNDING..=length + ROUNDING)
                    .contains(&to.dot(way))
                    .then(|| to.perp_dot(way).abs())
            }
            Self::Bend {
                centre,
                radius,
                enter,
                leave,
                ..
            } => {
                let to = point - centre;
                (to.dot(enter) >= 0.0 && to.dot(leave) <= 0.0).then(|| (to.length() - radius).abs())
            }
        }
    }

    /// The place and the way after `along` metres of it.
    fn at(self, along: f64) -> (DVec2, DVec2) {
        match self {
            Self::Straight { from, way, .. } => (from + way * along, way),
            Self::Bend {
                centre,
                radius,
                enter,
                side,
                ..
            } => {
                let (sin, cos) = libm::sincos(side * along / radius);
                let turn = DVec2::new(cos, sin);
                let out = -enter.perp() * side;
                (centre + turn.rotate(out) * radius, turn.rotate(enter))
            }
        }
    }
}

/// A place on the middle of a road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Along {
    /// Position in metres: x and z.
    pub at: DVec2,
    /// Which way the road goes there: a direction of length 1.
    pub way: DVec2,
    /// From the first point, in metres.
    pub gone: f64,
    /// 1 over the radius of the bend, 0 on a straight; positive to the right.
    pub curve: f64,
}

/// A road worked out from its description.
#[derive(Clone, Debug, PartialEq)]
pub struct Road {
    half: f64,
    closed: bool,
    kind: SurfaceKind,
    pieces: Vec<Piece>,
    /// The least and the greatest x and z of it all.
    bounds: [DVec2; 2],
}

impl Road {
    /// Works out the bends, or says what is wrong.
    pub fn new(config: &RoadConfig) -> Result<Self, String> {
        let RoadConfig {
            surface,
            width,
            closed,
            points,
        } = config;
        let count = points.len();
        if !WIDTHS.contains(width) {
            return Err("width must be from 2 to 60 m".into());
        }
        if !(if *closed { 3 } else { 2 }..=MOST_POINTS).contains(&count) {
            return Err("it needs from 2 to 100 points, and at least 3 if it is closed".into());
        }
        let half = width / 2.0;
        let place = |i: usize| DVec2::new(points[i % count][0], points[i % count][1]);
        for i in 0..count {
            let at = place(i);
            if !(at.is_finite() && at.abs().max_element() <= FARTHEST) {
                return Err(format!(
                    "point {} must be within 2500 m of the origin",
                    i + 1
                ));
            }
        }
        // The way from each point to the next.
        let legs = if *closed { count } else { count - 1 };
        let mut ways = Vec::new();
        for i in 0..legs {
            let to = place(i + 1) - place(i);
            if to.length() < 0.1 {
                return Err(format!(
                    "points {} and {} are the same",
                    i + 1,
                    (i + 1) % count + 1
                ));
            }
            ways.push(to.normalize());
        }
        // How much of the legs before and after it each bend takes, and the bend.
        let mut bends = vec![(0.0, None); count];
        for i in 0..count {
            if !closed && (i == 0 || i == count - 1) {
                continue;
            }
            let (enter, leave) = (ways[(i + legs - 1) % legs], ways[i % legs]);
            let (sin, cos) = (enter.perp_dot(leave), enter.dot(leave));
            if sin.abs() < 1e-6 && cos > 0.0 {
                continue;
            }
            if cos < SHARPEST {
                return Err(format!("it turns back on itself at point {}", i + 1));
            }
            let radius = points[i][2];
            if !(radius.is_finite() && radius >= half) {
                return Err(format!(
                    "the radius of point {} must be at least half the width, {half} m",
                    i + 1
                ));
            }
            let takes = radius * sin.abs() / (1.0 + cos);
            let side = sin.signum();
            bends[i] = (
                takes,
                Some(Piece::Bend {
                    centre: place(i) - enter * takes + enter.perp() * side * radius,
                    radius,
                    enter,
                    leave,
                    side,
                    angle: libm::atan2(sin.abs(), cos),
                }),
            );
        }
        let mut pieces = Vec::new();
        for (i, way) in ways.iter().enumerate() {
            let next = (i + 1) % count;
            let whole = place(i).distance(place(next));
            let length = whole - bends[i].0 - bends[next].0;
            if length < 0.0 {
                return Err(format!(
                    "the bends at points {} and {} take {:.0} m, and there are {whole:.0} between them",
                    i + 1,
                    next + 1,
                    bends[i].0 + bends[next].0,
                ));
            }
            pieces.push(Piece::Straight {
                from: place(i) + *way * bends[i].0,
                way: *way,
                length,
            });
            pieces.extend(bends[next].1);
        }
        let mut road = Self {
            half,
            closed: *closed,
            kind: *surface,
            pieces,
            bounds: [DVec2::INFINITY, DVec2::NEG_INFINITY],
        };
        let [mut least, mut most] = road.bounds;
        for place in road.line(5.0) {
            least = least.min(place.at);
            most = most.max(place.at);
        }
        // A bend may go a little beyond the places looked at.
        let room = DVec2::splat(half + 1.0);
        road.bounds = [least - room, most + room];
        Ok(road)
    }

    /// Where the straight after each point begins and ends, in the order of the points.
    pub fn straights(&self) -> impl Iterator<Item = [DVec2; 2]> + '_ {
        self.pieces.iter().filter_map(|piece| match *piece {
            Piece::Straight { from, way, length } => Some([from, from + way * length]),
            Piece::Bend { .. } => None,
        })
    }

    /// Half its width, in metres.
    pub fn half_width(&self) -> f64 {
        self.half
    }

    /// What it is made of.
    pub fn kind(&self) -> SurfaceKind {
        self.kind
    }

    /// Whether its end is its beginning.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Length along the middle, in metres.
    pub fn length(&self) -> f64 {
        self.pieces.iter().map(|piece| piece.length()).sum()
    }

    /// Whether (x, z) is on it.
    pub fn holds(&self, x: f64, z: f64) -> bool {
        let point = DVec2::new(x, z);
        let [least, most] = self.bounds;
        point.cmpge(least).all()
            && point.cmple(most).all()
            && (self.pieces.iter())
                .any(|piece| piece.beside(point).is_some_and(|far| far <= self.half))
    }

    /// Places along it, each piece from its beginning to its end, at most `step` metres apart. Where two
    /// pieces meet there are two places, one of each.
    pub fn line(&self, step: f64) -> Vec<Along> {
        let mut line = Vec::new();
        let mut before = 0.0;
        for piece in &self.pieces {
            let length = piece.length();
            // Within a centimetre of the arc.
            let (step, curve) = match *piece {
                Piece::Straight { .. } => (step, 0.0),
                Piece::Bend { radius, side, .. } => {
                    (step.min((0.08 * radius).sqrt()), side / radius)
                }
            };
            let parts = (length / step).ceil().max(1.0);
            for k in 0..=parts as u32 {
                let along = length * f64::from(k) / parts;
                let (at, way) = piece.at(along);
                line.push(Along {
                    at,
                    way,
                    gone: before + along,
                    curve,
                });
            }
            before += length;
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use proptest::prelude::*;

    use super::*;

    fn road(closed: bool, points: &[[f64; 3]]) -> Result<Road, String> {
        Road::new(&RoadConfig {
            surface: SurfaceKind::Asphalt,
            width: 10.0,
            closed,
            points: points.to_vec(),
        })
    }

    #[test]
    fn a_circuit_closes_and_knows_what_is_on_it() {
        for z in [100.0, -100.0] {
            // Both ways round.
            let road = road(
                true,
                &[
                    [0.0, 0.0, 30.0],
                    [200.0, 0.0, 20.0],
                    [200.0, z, 25.0],
                    [0.0, z, 40.0],
                ],
            )
            .unwrap();
            let straights = 600.0 - 2.0 * (30.0 + 20.0 + 25.0 + 40.0);
            let bends = PI / 2.0 * (30.0 + 20.0 + 25.0 + 40.0);
            assert!((road.length() - straights - bends).abs() < 1e-9);
            let line = road.line(1.0);
            for pair in line
                .windows(2)
                .chain([&[line[line.len() - 1], line[0]][..]])
            {
                assert!(pair[0].at.distance(pair[1].at) < 1.001, "{pair:?}");
                assert!(pair[0].way.dot(pair[1].way) > 0.99);
            }
            for place in line {
                let across = place.way.perp();
                for (far, on) in [
                    (0.0, true),
                    (4.9, true),
                    (-4.9, true),
                    (5.1, false),
                    (-5.1, false),
                ] {
                    let at = place.at + across * far;
                    assert_eq!(road.holds(at.x, at.y), on, "{place:?} {far}");
                }
            }
        }
    }

    proptest! {
        /// Any road there can be is made of pieces that meet, and holds what is near the points of its middle.
        #[test]
        fn a_road_is_as_wide_as_it_says_wherever_it_goes(
            turns in prop::collection::vec((20.0..150.0, -2.5..2.5, 5.0..40.0), 2..8),
            closed in any::<bool>(),
            (x, z) in (-1.0..1.0, -1.0..1.0),
        ) {
            let (mut at, mut way) = (DVec2::ZERO, 0.0);
            let points: Vec<_> = turns
                .iter()
                .map(|&(length, turn, radius)| {
                    way += turn;
                    at += DVec2::from_angle(way) * length;
                    [at.x, at.y, radius]
                })
                .collect();
            let road = road(closed, &points);
            prop_assume!(road.is_ok());
            let road = road.unwrap();
            let line = road.line(0.1);
            for pair in line.windows(2) {
                prop_assert!(pair[0].at.distance(pair[1].at) < 0.101, "{pair:?}");
                prop_assert!(pair[0].way.dot(pair[1].way) > 0.999, "{pair:?}");
            }
            let [least, most] = road.bounds;
            let point = (least + most) / 2.0 + (most - least) / 2.0 * DVec2::new(x, z);
            let near = line.iter().map(|place| place.at.distance(point));
            let far = near.fold(f64::INFINITY, f64::min);
            // Not beyond the ends, which are square, nor where the places looked at are too far apart to tell.
            let open = !closed && [line[0], line[line.len() - 1]].iter().any(|end| end.at.distance(point) < 6.0);
            prop_assume!(!open && (far - 5.0).abs() > 1e-3);
            prop_assert_eq!(road.holds(point.x, point.y), far < 5.0, "{} m away", far);
        }
    }

    #[test]
    fn what_cannot_be_is_refused() {
        for (closed, points, said) in [
            (true, vec![[0.0; 3], [9.0, 0.0, 9.0]], "at least 3"),
            (
                true,
                vec![[0.0, 0.0, 30.0], [50.0, 0.0, 30.0], [50.0, 200.0, 30.0]],
                "the bends at points 1 and 2 take",
            ),
            (
                false,
                vec![[0.0; 3], [50.0, 0.0, 3.0], [50.0, 50.0, 0.0]],
                "radius of point 2",
            ),
            (false, vec![[0.0; 3], [0.0; 3]], "are the same"),
            (
                false,
                vec![[0.0; 3], [50.0, 0.0, 9.0], [0.0, 0.0, 0.0]],
                "turns back on itself at point 2",
            ),
        ] {
            let error = road(closed, &points).unwrap_err();
            assert!(error.contains(said), "{error}");
        }
    }
}
