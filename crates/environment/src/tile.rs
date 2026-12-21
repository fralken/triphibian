//! Square pieces of ground, for drawing and for colliders.
//!
//! Drawing covers the surroundings with a quadtree: small, finely sampled tiles near the eye and
//! ever larger, coarser ones further away. Colliders keep to the finest spacing.

use crate::{EndlessWorld, Environment, SurfaceKind};

/// Side of the smallest tile, in metres.
pub const TILE_SIDE: f64 = 128.0;
/// Number of tile sizes, each twice the last.
pub const LEVELS: u8 = 5;
/// A tile is split while it is closer than this share of its side.
const SPLIT: f64 = 0.9;

/// The triangles of a square grid of `cells` by `cells`, whose points are numbered row by row:
/// along x, then z. Every cell is cut along the same diagonal and both triangles face up.
///
/// Drawing and colliders share this, so that wheels stand exactly on what is seen.
pub fn grid_triangles(cells: usize) -> impl Iterator<Item = [u32; 3]> {
    let n = cells + 1;
    let id = move |i: usize, j: usize| (i * n + j) as u32;
    (0..cells)
        .flat_map(move |i| (0..cells).map(move |j| (i, j)))
        .flat_map(move |(i, j)| {
            [
                [id(i, j), id(i + 1, j), id(i, j + 1)],
                [id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)],
            ]
        })
}

/// A tile of the quadtree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileKey {
    /// 0 for the smallest tiles.
    pub level: u8,
    /// Index along x, in units of this level's side.
    pub x: i32,
    /// Index along z.
    pub z: i32,
}

impl TileKey {
    /// Length of a side in metres.
    pub fn side(self) -> f64 {
        TILE_SIDE * f64::from(1_u32 << self.level)
    }

    /// The corner with the smallest x and z.
    pub fn corner(self) -> (f64, f64) {
        (
            f64::from(self.x) * self.side(),
            f64::from(self.z) * self.side(),
        )
    }

    /// Grid cells along a side. The smallest tiles have one per metre.
    pub fn cells(self) -> usize {
        if self.level == 0 { 128 } else { 64 }
    }

    /// Distance between grid points, in metres.
    pub fn spacing(self) -> f64 {
        self.side() / self.cells() as f64
    }

    /// Whether the two tiles share any ground: only if one holds the other.
    pub fn overlaps(self, other: Self) -> bool {
        let (coarse, fine) = if self.level >= other.level {
            (self, other)
        } else {
            (other, self)
        };
        let shift = coarse.level - fine.level;
        fine.x >> shift == coarse.x && fine.z >> shift == coarse.z
    }

    /// Distance from a point to the square, 0 inside it.
    fn distance(self, x: f64, z: f64) -> f64 {
        let (west, north) = self.corner();
        let gap = |v: f64, from: f64| (from - v).max(v - from - self.side()).max(0.0);
        let (dx, dz) = (gap(x, west), gap(z, north));
        (dx * dx + dz * dz).sqrt()
    }

    fn split_into(self, x: f64, z: f64, tiles: &mut Vec<Self>) {
        if self.level == 0 || self.distance(x, z) >= SPLIT * self.side() {
            tiles.push(self);
            return;
        }
        for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let child = Self {
                level: self.level - 1,
                x: 2 * self.x + dx,
                z: 2 * self.z + dz,
            };
            child.split_into(x, z, tiles);
        }
    }
}

/// The tiles to draw for an eye above (x, z): they cover, without overlapping, at least `reach`
/// metres in every direction.
pub fn select_tiles(x: f64, z: f64, reach: f64) -> Vec<TileKey> {
    let level = LEVELS - 1;
    let side = TileKey { level, x: 0, z: 0 }.side();
    let index = |v: f64| (v / side).floor() as i32;
    let mut tiles = Vec::new();
    for ix in index(x - reach)..=index(x + reach) {
        for iz in index(z - reach)..=index(z + reach) {
            TileKey {
                level,
                x: ix,
                z: iz,
            }
            .split_into(x, z, &mut tiles);
        }
    }
    tiles
}

/// The ground of one tile, sampled on its grid. Points are numbered as in [`grid_triangles`].
#[derive(Clone, Debug)]
pub struct Tile {
    /// Which tile.
    pub key: TileKey,
    /// Height of each grid point.
    pub heights: Vec<f64>,
    /// Upward unit normal at each grid point.
    pub normals: Vec<[f32; 3]>,
    /// Material at each grid point.
    pub kinds: Vec<SurfaceKind>,
}

impl Tile {
    /// Samples the world on the grid of a tile.
    pub fn sample(world: &EndlessWorld, key: TileKey) -> Self {
        let (cells, spacing) = (key.cells(), key.spacing());
        let (west, north) = key.corner();
        // One point more on every side, for the slopes at the edges to match the next tile.
        let wide = cells + 3;
        let around: Vec<f64> = (0..wide * wide)
            .map(|k| {
                let x = west + ((k % wide) as f64 - 1.0) * spacing;
                let z = north + ((k / wide) as f64 - 1.0) * spacing;
                world.height(x, z)
            })
            .collect();

        let n = cells + 1;
        let mut tile = Self {
            key,
            heights: Vec::with_capacity(n * n),
            normals: Vec::with_capacity(n * n),
            kinds: Vec::with_capacity(n * n),
        };
        for i in 0..n {
            for j in 0..n {
                let at = (i + 1) * wide + j + 1;
                let height = around[at];
                let rise_x = (around[at + 1] - around[at - 1]) / (2.0 * spacing);
                let rise_z = (around[at + wide] - around[at - wide]) / (2.0 * spacing);
                let length = (rise_x * rise_x + rise_z * rise_z + 1.0).sqrt();
                let slope = (rise_x * rise_x + rise_z * rise_z).sqrt();
                let x = west + j as f64 * spacing;
                let z = north + i as f64 * spacing;
                tile.heights.push(height);
                tile.normals
                    .push([-rise_x, 1.0, -rise_z].map(|v| (v / length) as f32));
                tile.kinds.push(world.classify(x, z, height, slope).kind);
            }
        }
        tile
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_tiles_cover_the_surroundings_once_and_are_finest_underfoot() {
        for (x, z) in [
            (0.0, 0.0),
            (1234.0, -77.0),
            (-5000.5, -3000.5),
            (127.9, 128.1),
        ] {
            let tiles = select_tiles(x, z, 3000.0);
            assert!(tiles.len() < 200, "{}", tiles.len());
            for (i, a) in tiles.iter().enumerate() {
                assert!(tiles[i + 1..].iter().all(|b| !a.overlaps(*b)), "{a:?}");
            }
            for i in -29..30 {
                for j in -29..30 {
                    let (px, pz) = (x + f64::from(i) * 100.0, z + f64::from(j) * 100.0);
                    let covering = tiles.iter().filter(|t| t.distance(px, pz) == 0.0);
                    assert!(covering.count() >= 1, "hole at {px} {pz}");
                }
            }
            let under: Vec<_> = tiles.iter().filter(|t| t.distance(x, z) == 0.0).collect();
            assert!(under.iter().all(|t| t.level == 0));
        }
    }

    #[test]
    fn neighbouring_tiles_agree_on_their_shared_edge() {
        let world = EndlessWorld::new(3);
        let west = Tile::sample(
            &world,
            TileKey {
                level: 1,
                x: -1,
                z: -1,
            },
        );
        let east = Tile::sample(
            &world,
            TileKey {
                level: 1,
                x: 0,
                z: -1,
            },
        );
        let n = west.key.cells() + 1;
        for row in 0..n {
            let (a, b) = (row * n + n - 1, row * n);
            assert_eq!(west.heights[a], east.heights[b]);
            assert_eq!(west.normals[a], east.normals[b]);
            assert_eq!(west.kinds[a], east.kinds[b]);
        }
    }

    #[test]
    fn a_tile_samples_the_world_it_covers() {
        let world = EndlessWorld::new(3);
        let tile = Tile::sample(
            &world,
            TileKey {
                level: 0,
                x: 2,
                z: -3,
            },
        );
        assert_eq!(tile.heights.len(), 129 * 129);
        // Row 10 is 10 m towards +z, column 20 is 20 m towards +x.
        assert_eq!(tile.heights[10 * 129 + 20], world.height(276.0, -374.0));
        assert_eq!(grid_triangles(128).count(), 2 * 128 * 128);
    }
}
