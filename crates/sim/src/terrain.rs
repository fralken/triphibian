//! Terrain colliders: square chunks of triangle mesh, kept around the vehicles.

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec3;
use rapier3d_f64::prelude::*;
use triphibian_environment::Environment;

/// Side of a chunk in metres, with one grid cell per metre.
const SIDE: usize = 32;
/// Chunks closer than this to a vehicle, along x or z, are loaded.
const LOAD_REACH: f64 = 24.0;
/// Loaded chunks are dropped beyond this, so that driving along an edge does not reload them.
const KEEP_REACH: f64 = 40.0;

/// Index of a chunk along x and z.
type Key = (i64, i64);

#[derive(Default)]
pub(crate) struct Terrain {
    // Ordered, so that colliders are created in the same order in every run.
    chunks: BTreeMap<Key, ColliderHandle>,
}

impl Terrain {
    /// Loads the chunks within reach of any of the `centres` and drops those far from all of
    /// them. Returns whether anything changed.
    pub fn update(
        &mut self,
        world: &mut PhysicsWorld,
        environment: &dyn Environment,
        centres: &[DVec3],
    ) -> bool {
        let wanted = covering(centres, LOAD_REACH);
        let kept = covering(centres, KEEP_REACH);
        let mut changed = false;

        self.chunks.retain(|key, collider| {
            let keep = kept.contains(key);
            if !keep {
                world.remove_collider(*collider);
                changed = true;
            }
            keep
        });
        for key in wanted {
            self.chunks.entry(key).or_insert_with(|| {
                changed = true;
                world.insert_collider(chunk(environment, key), None)
            });
        }
        changed
    }

    /// Number of chunks currently loaded.
    pub fn len(&self) -> usize {
        self.chunks.len()
    }
}

/// The chunks overlapping a square of half side `reach` around each centre.
fn covering(centres: &[DVec3], reach: f64) -> BTreeSet<Key> {
    let index = |v: f64| (v / SIDE as f64).floor() as i64;
    let mut keys = BTreeSet::new();
    for c in centres {
        for x in index(c.x - reach)..=index(c.x + reach) {
            for z in index(c.z - reach)..=index(c.z + reach) {
                keys.insert((x, z));
            }
        }
    }
    keys
}

/// Builds the mesh of a chunk, sampling the environment at every grid point.
fn chunk(environment: &dyn Environment, (cx, cz): Key) -> ColliderBuilder {
    let n = SIDE + 1;
    let (west, north) = ((cx * SIDE as i64) as f64, (cz * SIDE as i64) as f64);
    // Vertex `i * n + j` is `j` metres towards +x and `i` towards +z from the corner.
    let vertices = (0..n * n)
        .map(|k| {
            let (x, z) = ((k % n) as f64, (k / n) as f64);
            Vector::new(x, environment.height(west + x, north + z), z)
        })
        .collect();
    let id = |i: usize, j: usize| (i * n + j) as u32;
    // Each cell is split along the same diagonal, with both triangles facing up.
    let triangles = (0..SIDE)
        .flat_map(|i| (0..SIDE).map(move |j| (i, j)))
        .flat_map(|(i, j)| {
            [
                [id(i, j), id(i + 1, j), id(i, j + 1)],
                [id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)],
            ]
        })
        .collect();
    // Hull contacts use one friction value per chunk. Wheels ask for the surface point by point.
    let half = SIDE as f64 / 2.0;
    let friction = environment.surface(west + half, north + half).friction;
    ColliderBuilder::trimesh_with_flags(vertices, triangles, TriMeshFlags::FIX_INTERNAL_EDGES)
        .expect("a regular grid is a valid mesh")
        .translation(Vector::new(west, 0.0, north))
        .friction(friction)
}
