//! A body that is not rigid: points joined by springs, which can stay bent.

use glam::DVec3;

use crate::Plane;

/// The least that is left of a crushed spring, as a share of its first length.
const CRUSHED: f64 = 0.5;

/// A small part of the body, with all its mass in one place.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    /// Where it is, in metres.
    pub at: DVec3,
    /// In m/s.
    pub velocity: DVec3,
    /// 1 over its mass, or 0 for a point that nothing can move.
    pub lightness: f64,
}

/// A spring between two points.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    /// The two points, by number.
    pub ends: [usize; 2],
    /// Its length without a force. It changes when the spring yields.
    pub rest: f64,
    /// Its length when it was new.
    pub new: f64,
    /// Metres that it gives for each newton: 1 over the stiffness.
    pub compliance: f64,
    /// By how much it can be stretched or squeezed and still come back, as a share of `new`.
    pub yields: f64,
}

/// Points and springs.
#[derive(Clone, Debug, Default)]
pub struct Soft {
    /// The points.
    pub points: Vec<Point>,
    /// The springs between them.
    pub springs: Vec<Spring>,
}

impl Soft {
    /// Joins two points with a spring that is at rest as they are now.
    pub fn join(&mut self, a: usize, b: usize, compliance: f64, yields: f64) {
        let length = self.points[a].at.distance(self.points[b].at);
        self.springs.push(Spring {
            ends: [a, b],
            rest: length,
            new: length,
            compliance,
            yields,
        });
    }

    /// Advances by `dt` seconds, in `parts` short steps.
    ///
    /// Forces would need tiny steps here, or a stiff spring throws its points away. So the points
    /// are moved instead (XPBD): first as if there were no springs, then to where the springs want
    /// them, and the velocity is what they have really moved. This never blows up. Each spring undoes
    /// a little of what the one before it did, and many short steps make that small.
    pub fn step(&mut self, gravity: DVec3, planes: &[Plane], dt: f64, parts: usize) {
        let dt = dt / parts as f64;
        for _ in 0..parts {
            let before: Vec<DVec3> = self.points.iter().map(|point| point.at).collect();
            for point in self.points.iter_mut().filter(|p| p.lightness > 0.0) {
                point.velocity += gravity * dt;
                point.at += point.velocity * dt;
            }
            for spring in &mut self.springs {
                spring.pull(&mut self.points, dt);
            }
            for (point, before) in self.points.iter_mut().zip(before) {
                if point.lightness > 0.0 {
                    for plane in planes {
                        point.keep_out(plane, before);
                    }
                }
                point.velocity = (point.at - before) / dt;
            }
        }
    }
}

impl Spring {
    /// Moves the two points towards the length the spring wants.
    fn pull(&mut self, points: &mut [Point], dt: f64) {
        let [a, b] = self.ends;
        let way = points[b].at - points[a].at;
        let length = way.length();

        // What gives too much does not come back: the rest length follows. This is a dent.
        let stretch = length - self.rest;
        let most = self.yields * self.new;
        if stretch.abs() > most {
            let rest = self.rest + stretch - most.copysign(stretch);
            self.rest = rest.clamp(CRUSHED * self.new, (2.0 - CRUSHED) * self.new);
        }

        // A hard spring closes the whole gap, a soft one a share of it. The lighter point moves more.
        let lightness = points[a].lightness + points[b].lightness;
        let share = 1.0 / (lightness + self.compliance / (dt * dt));
        let pull = way.normalize_or_zero() * (length - self.rest) * share;
        points[a].at += pull * points[a].lightness;
        points[b].at -= pull * points[b].lightness;
    }
}

impl Point {
    /// Puts a point that has gone into a plane back on its surface. Friction takes back some of what
    /// it has slid since `before`: the deeper it went, the harder it was pressed.
    fn keep_out(&mut self, plane: &Plane, before: DVec3) {
        let depth = plane.offset - plane.normal.dot(self.at);
        if depth > 0.0 {
            self.at += plane.normal * depth;
            let moved = self.at - before;
            let slid = moved - plane.normal * moved.dot(plane.normal);
            self.at -= slid.clamp_length_max(plane.friction * depth);
        }
    }
}
