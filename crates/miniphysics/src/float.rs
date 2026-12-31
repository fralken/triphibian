//! A box in the water.

use glam::DVec3;

use crate::{Push, RigidBody};

const GRAVITY: f64 = 9.81;
/// Kilograms in a cubic metre of water.
const WATER: f64 = 1000.0;

/// A box cut into cells. The water pushes each one up by the weight of the water it takes the place
/// of (Archimedes), in the middle of its wet part. That is all it takes to come back upright: the
/// side that goes down has more cells in the water.
#[derive(Clone, Copy, Debug)]
pub struct Float {
    /// Half its width, height and length.
    pub half: DVec3,
    /// How many cells across, up and along.
    pub cells: [usize; 3],
    /// How soon it stops bobbing: never at 0, while at 2 a box that sinks in halfway does not bob.
    pub damping: f64,
}

impl Float {
    /// What calm water, with its surface at height 0, does to the body.
    pub fn pushes(&self, body: &RigidBody) -> Vec<Push> {
        let count = DVec3::from_array(self.cells.map(|n| n as f64));
        let half = self.half / count;
        // How far a cell reaches above and below its middle, as it is turned now.
        let up = body.orientation.inverse() * DVec3::Y;
        let tall = (half * up).abs().element_sum();

        let weight = WATER * GRAVITY * 8.0 * half.element_product();
        // Newtons for each m/s. The spring of a box in the water is `water * g * area` and its mass
        // `water * area * depth`; twice the root of their product just stops the bobbing. Only the wet
        // share of this acts: half of it, on a box that sinks in halfway.
        let area = 4.0 * half.x * half.z;
        let slow = 2.0 * self.damping * WATER * area * (GRAVITY * self.half.y).sqrt() / count.y;

        let mut pushes = Vec::new();
        for i in 0..self.cells[0] {
            for j in 0..self.cells[1] {
                for k in 0..self.cells[2] {
                    let index = DVec3::new(i as f64, j as f64, k as f64);
                    let middle = body.place(half * (2.0 * index + 1.0) - self.half);
                    let wet = ((tall - middle.y) / (2.0 * tall)).clamp(0.0, 1.0);
                    let point = middle - DVec3::Y * tall * (1.0 - wet);
                    let lift = weight - slow * body.velocity_at(point).y;
                    let force = DVec3::Y * lift * wet;
                    pushes.push(Push { point, force });
                }
            }
        }
        pushes
    }
}
