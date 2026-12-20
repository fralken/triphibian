//! Shared fixtures for the Rapier checks.

use rapier3d_f64::prelude::*;

/// Physics step, in seconds.
pub const DT: f64 = 1.0 / 240.0;

/// An empty world with standard gravity and our fixed step.
pub fn world() -> PhysicsWorld {
    let mut world = PhysicsWorld::new();
    world.gravity = Vector::new(0.0, -9.81, 0.0);
    world.integration_parameters.dt = DT;
    world
}

/// Rolling ground with slopes up to roughly 20 degrees.
pub fn bumpy(x: f64, z: f64) -> f64 {
    1.2 * (x * 0.21).sin() * (z * 0.17).cos() + 0.15 * (x * 0.9 + z * 0.7).sin()
}

/// Flat ground at height zero.
pub fn flat(_x: f64, _z: f64) -> f64 {
    0.0
}

/// A square grid of heights, sampled the way the simulator will do it.
pub struct Terrain {
    /// World position of the centre (x, z).
    centre: (f64, f64),
    samples: usize,
    size: f64,
    /// Row `i` follows z, column `j` follows x.
    heights: Vec<f64>,
}

impl Terrain {
    /// Samples `f(x, z)` on `samples` x `samples` points covering `size` metres around the origin.
    pub fn new(samples: usize, size: f64, f: impl Fn(f64, f64) -> f64) -> Self {
        Self::around((0.0, 0.0), samples, size, f)
    }

    /// Like [`Terrain::new`], centred on `centre`.
    pub fn around(
        centre: (f64, f64),
        samples: usize,
        size: f64,
        f: impl Fn(f64, f64) -> f64,
    ) -> Self {
        let at = |k: usize| -size / 2.0 + size * k as f64 / (samples - 1) as f64;
        let heights = (0..samples)
            .flat_map(|i| (0..samples).map(move |j| (i, j)))
            .map(|(i, j)| f(centre.0 + at(j), centre.1 + at(i)))
            .collect();
        Self {
            centre,
            samples,
            size,
            heights,
        }
    }

    /// The grid as a triangle mesh: what soft bodies need in order to collide.
    pub fn trimesh(&self) -> ColliderBuilder {
        let n = self.samples;
        let at = |k: usize| -self.size / 2.0 + self.size * k as f64 / (n - 1) as f64;
        let vertices = (0..n * n)
            .map(|k| Vector::new(at(k % n), self.heights[k], at(k / n)))
            .collect();
        let id = |i: usize, j: usize| (i * n + j) as u32;
        // Each cell is split along the (x0, z1)-(x1, z0) diagonal, both triangles facing up.
        let triangles = (0..n - 1)
            .flat_map(|i| (0..n - 1).map(move |j| (i, j)))
            .flat_map(|(i, j)| {
                [
                    [id(i, j), id(i + 1, j), id(i, j + 1)],
                    [id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)],
                ]
            })
            .collect();
        ColliderBuilder::trimesh_with_flags(vertices, triangles, TriMeshFlags::FIX_INTERNAL_EDGES)
            .expect("a grid is a valid mesh")
            .translation(Vector::new(self.centre.0, 0.0, self.centre.1))
    }

    /// The grid as a Rapier heightfield.
    pub fn heightfield(&self) -> ColliderBuilder {
        let n = self.samples;
        let grid = Array2::from_fn(n, n, |i, j| self.heights[i * n + j]);
        ColliderBuilder::heightfield(grid, Vector::new(self.size, 1.0, self.size))
            .translation(Vector::new(self.centre.0, 0.0, self.centre.1))
    }

    /// Height at (x, z) inside the grid, following the same triangles as the mesh.
    pub fn height(&self, x: f64, z: f64) -> f64 {
        let cells = (self.samples - 1) as f64;
        let locate = |v: f64| {
            let g = ((v / self.size + 0.5) * cells).clamp(0.0, cells);
            let index = g.floor().min(cells - 1.0);
            (index as usize, g - index)
        };
        let ((j, u), (i, v)) = (locate(x - self.centre.0), locate(z - self.centre.1));
        let h = |i: usize, j: usize| self.heights[i * self.samples + j];
        if u + v <= 1.0 {
            h(i, j) + u * (h(i, j + 1) - h(i, j)) + v * (h(i + 1, j) - h(i, j))
        } else {
            let far = h(i + 1, j + 1);
            far + (1.0 - u) * (h(i + 1, j) - far) + (1.0 - v) * (h(i, j + 1) - far)
        }
    }
}

/// A car-sized soft box of 1000 kg built from Rapier's preset, centred at `centre`.
pub fn car_hull(centre: Vector) -> SoftBodyBuilder {
    SoftBodyBuilder::cuboid(centre, Vector::new(0.9, 0.35, 2.0), 3, 2, 5)
        .particle_mass(1000.0 / 30.0)
        .can_sleep(false)
}

/// The same box built from our own nodes, edges and surface: 8 corners, every pair joined.
pub fn lattice_box(centre: Vector) -> SoftBodyBuilder {
    // Corner `c` has bits (x, y, z) = (c & 1, c >> 1 & 1, c >> 2 & 1).
    let corner = |c: u32| {
        let side = |bit: u32, half: f64| if c >> bit & 1 == 1 { half } else { -half };
        centre + Vector::new(side(0, 0.9), side(1, 0.35), side(2, 2.0))
    };
    let edges = (0..8)
        .flat_map(|a| (a + 1..8).map(move |b| [a, b]))
        .collect();
    // Outward-facing triangles.
    let surface = vec![
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
    ];
    SoftBodyBuilder::new((0..8).map(corner).collect())
        .edges(edges)
        .surface(surface)
        .particle_mass(1000.0 / 8.0)
        .particle_radius(0.1)
        .can_sleep(false)
}
