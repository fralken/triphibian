//! Terrain colliders: square chunks of triangle mesh, kept around the vehicles and under the things that
//! move.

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
/// Chunks are not built while every vehicle is this much higher than them, in metres. It leaves
/// time to build them for one that dives, and room for what lies between the points at which the
/// height of a chunk is taken.
const CLEAR_ABOVE: f64 = 50.0;

/// Cells along each side of a chunk that is level, under a thing and not under a vehicle. It is built in
/// a small part of the time. With fewer, piles of crates are not steady.
const LEVEL_CELLS: usize = 4;

/// What the terrain belongs to, so that wheels, which their springs carry over it, can leave it out.
pub(crate) const TERRAIN_GROUP: Group = Group::GROUP_4;

/// Index of a chunk along x and z.
type Key = (i64, i64);

#[derive(Default)]
pub(crate) struct Terrain {
    // Ordered, so that colliders are created in the same order in every run.
    chunks: BTreeMap<Key, ColliderHandle>,
    /// The tops of the chunks around the vehicles that have been asked for.
    tops: BTreeMap<Key, f64>,
}

impl Terrain {
    /// Loads the chunks within reach of any of the `centres` of vehicles, and those under the `things`, each
    /// given with how far round it there must be ground. Drops those far from all of them. Returns whether
    /// anything changed.
    ///
    /// Chunks far below every vehicle are left out: nothing can touch them.
    ///
    /// Building a chunk takes some milliseconds, so unless `all` is asked for, only those close
    /// to a vehicle are built at once, and of the others one per call: they are still far enough
    /// to wait a few steps.
    pub fn update(
        &mut self,
        world: &mut PhysicsWorld,
        environment: &dyn Environment,
        centres: &[DVec3],
        things: &[(DVec3, f64)],
        all: bool,
    ) -> bool {
        let mut under = BTreeSet::new();
        for (thing, reach) in things {
            cover(&mut under, *thing, *reach);
        }
        let urgent = covering(centres, URGENT_REACH);
        let mut wanted = covering(centres, LOAD_REACH);
        let mut kept = covering(centres, KEEP_REACH);
        wanted.extend(&under);
        kept.extend(&under);
        let mut changed = false;

        self.chunks.retain(|key, collider| {
            let keep = kept.contains(key);
            if !keep {
                // Nothing rests on it, so there is nothing to wake.
                world.colliders.remove(
                    *collider,
                    &mut world.islands,
                    &mut world.bodies,
                    &mut world.soft_bodies,
                    false,
                );
                changed = true;
            }
            keep
        });
        self.tops.retain(|key, _| kept.contains(key));
        let heights = centres.iter().chain(things.iter().map(|(at, _)| at));
        let lowest = heights.map(|c| c.y).fold(f64::INFINITY, f64::min);
        let mut spare = 1;
        for key in wanted {
            if self.chunks.contains_key(&key) {
                continue;
            }
            let top = *self
                .tops
                .entry(key)
                .or_insert_with(|| top(environment, key));
            if lowest > top + CLEAR_ABOVE {
                continue;
            }
            let held = under.contains(&key);
            if !all && !urgent.contains(&key) && !held {
                if spare == 0 {
                    continue;
                }
                spare -= 1;
            }
            let collider = world.insert_collider(
                chunk(environment, key, held && !urgent.contains(&key)),
                None,
            );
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
    let mut keys = BTreeSet::new();
    for centre in centres {
        cover(&mut keys, *centre, reach);
    }
    keys
}

/// Adds the chunks overlapping a square of half side `reach` around a centre.
fn cover(keys: &mut BTreeSet<Key>, centre: DVec3, reach: f64) {
    let index = |v: f64| (v / SIDE as f64).floor() as i64;
    for x in index(centre.x - reach)..=index(centre.x + reach) {
        for z in index(centre.z - reach)..=index(centre.z + reach) {
            keys.insert((x, z));
        }
    }
}

/// The greatest height of a chunk at nine points: its corners, the middles of its sides and its
/// centre.
fn top(environment: &dyn Environment, (cx, cz): Key) -> f64 {
    let at = |index: i64, half: usize| (index * SIDE as i64) as f64 + (half * SIDE / 2) as f64;
    (0..9)
        .map(|k| environment.height(at(cx, k % 3), at(cz, k / 3)))
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Builds the mesh of a chunk, sampling the environment at every grid point; `simple` for one that can do
/// with larger triangles if it is level.
fn chunk(environment: &dyn Environment, (cx, cz): Key, simple: bool) -> ColliderBuilder {
    let (west, north) = ((cx * SIDE as i64) as f64, (cz * SIDE as i64) as f64);
    // Vertex `i * (cells + 1) + j` is `j` cells towards +x and `i` towards +z from the corner.
    let grid = |cells: usize| -> Vec<Vector> {
        let (n, cell) = (cells + 1, (SIDE / cells) as f64);
        (0..n * n)
            .map(|k| {
                let (x, z) = ((k % n) as f64 * cell, (k / n) as f64 * cell);
                Vector::new(x, environment.height(west + x, north + z), z)
            })
            .collect()
    };
    let mut cells = SIDE;
    let mut vertices = grid(cells);
    if simple && vertices.iter().all(|v| v.y == vertices[0].y) {
        cells = LEVEL_CELLS;
        vertices = grid(cells);
    }
    // The same triangles as the drawn ground, so that wheels stand on what is seen.
    let triangles = grid_triangles(cells).collect();
    // Hull contacts use one friction value per chunk. Wheels ask for the surface point by point.
    let half = SIDE as f64 / 2.0;
    let friction = environment.surface(west + half, north + half).friction;
    ColliderBuilder::trimesh_with_flags(vertices, triangles, TriMeshFlags::FIX_INTERNAL_EDGES)
        .expect("a regular grid is a valid mesh")
        .translation(Vector::new(west, 0.0, north))
        .friction(friction)
        .collision_groups(InteractionGroups::new(
            TERRAIN_GROUP,
            Group::ALL,
            InteractionTestMode::And,
        ))
}

#[cfg(test)]
mod tests {
    use triphibian_environment::{EndlessWorld, WorldConfig};

    use super::*;

    #[test]
    fn nine_points_miss_little_of_the_height_of_a_chunk_even_in_the_alps() {
        let alps = include_str!("../../../assets/worlds/alps.toml");
        let alps = WorldConfig::from_toml(alps).expect("the shipped world is valid");
        let world = EndlessWorld::from_config(42, &alps);
        let mut missed = 0.0_f64;
        for k in 0..200_i64 {
            let key = (k * 37 % 211 - 105, k * 53 % 197 - 98);
            let (west, north) = ((key.0 * 32) as f64, (key.1 * 32) as f64);
            let highest = (0..33 * 33)
                .map(|i| world.height(west + f64::from(i % 33), north + f64::from(i / 33)))
                .fold(f64::NEG_INFINITY, f64::max);
            missed = missed.max(highest - top(&world, key));
        }
        println!("the nine points miss {missed:.1} m at most");
        assert!(missed < CLEAR_ABOVE / 4.0, "{missed}");
    }
}
