//! Terrain colliders: square chunks of triangle mesh, kept around the vehicles.

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec3;
use rapier3d_f64::prelude::*;
use triphibian_environment::{Environment, grid_triangles};

/// Side of a chunk in metres, with one grid cell per metre.
const SIDE: usize = 32;
/// Chunks closer than this to a vehicle, along x or z, are loaded.
const LOAD_REACH: f64 = 24.0;
/// Chunks this close to a vehicle cannot wait.
const URGENT_REACH: f64 = 12.0;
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
    ///
    /// Building a chunk takes some milliseconds, so unless `all` is asked for, only those close
    /// to a vehicle are built at once, and of the others one per call: they are still far enough
    /// to wait a few steps.
    pub fn update(
        &mut self,
        world: &mut PhysicsWorld,
        environment: &dyn Environment,
        centres: &[DVec3],
        all: bool,
    ) -> bool {
        let urgent = covering(centres, URGENT_REACH);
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
        let mut spare = 1;
        for key in wanted {
            if self.chunks.contains_key(&key) {
                continue;
            }
            if !all && !urgent.contains(&key) {
                if spare == 0 {
                    continue;
                }
                spare -= 1;
            }
            let collider = world.insert_collider(chunk(environment, key), None);
            self.chunks.insert(key, collider);
            changed = true;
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
    // The same triangles as the drawn ground, so that wheels stand on what is seen.
    let triangles = grid_triangles(SIDE).collect();
    // Hull contacts use one friction value per chunk. Wheels ask for the surface point by point.
    let half = SIDE as f64 / 2.0;
    let friction = environment.surface(west + half, north + half).friction;
    ColliderBuilder::trimesh_with_flags(vertices, triangles, TriMeshFlags::FIX_INTERNAL_EDGES)
        .expect("a regular grid is a valid mesh")
        .translation(Vector::new(west, 0.0, north))
        .friction(friction)
}
