//! Square pieces of ground, for drawing and for colliders.
//!
//! Drawing covers the surroundings with a quadtree: small, finely sampled tiles near the eye and
//! ever larger, coarser ones further away. Colliders keep to the finest spacing.

use crate::{EndlessWorld, Environment, SurfaceKind};

/// Side of the smallest tile, in metres.
pub const TILE_SIDE: f64 = 128.0;
/// Number of tile sizes, each twice the last.
pub const LEVELS: u8 = 5;
/// Cells of a parent tile's grid that lie over the footprint of one of its children.
pub const COARSE_CELLS: usize = 32;
/// How far past `sqrt(2)` sides a tile starts to morph, in sides: room for rounding and for the
/// frame it takes to see the eye move.
const START_MARGIN: f64 = 1.45;
/// Share of the closest distance of a coarser neighbour by which a tile is fully morphed.
const END_SHARE: f64 = 0.95;

/// A tile of this level is split while the eye is closer than this many of its sides.
///
/// The values keep neighbouring tiles within one level of each other, which morphing relies on:
/// a tile one level coarser than the next one needs `2 * k(L+2) >= k(L+1) + sqrt(2)`. See
/// `docs/graphics-notes.md`.
fn split(level: u8) -> f64 {
    if level <= 1 { 1.0 } else { 2.0 }
}

/// The distances from the eye, in metres, between which the vertices of a tile of this level move
/// from their own height, normal and colour to those of the parent tile: `(start, end)`.
///
/// A vertex must be unmorphed where a finer tile can border it (closer than `sqrt(2)` sides past
/// the distance at which it splits) and fully morphed where a coarser tile can border it (the
/// coarser tile is at least its split distance away). The tiles of the top level have no parent
/// and never morph: both ends are infinite.
pub fn morph_band(level: u8) -> (f64, f64) {
    if level + 1 >= LEVELS {
        return (f64::INFINITY, f64::INFINITY);
    }
    let side = TILE_SIDE * f64::from(1_u32 << level);
    // The nearest a tile of the next level that is not split can be.
    let coarser = split(level + 1) * 2.0 * side;
    let start = if level == 0 {
        0.7 * coarser
    } else {
        (split(level) + START_MARGIN) * side
    };
    (start, END_SHARE * coarser)
}

/// How far a vertex of a tile of this level has moved towards the parent tile, from 0 to 1, when
/// it is `distance` metres from the eye. See [`select_tiles`] for how the distance is measured.
pub fn morph(level: u8, distance: f64) -> f64 {
    let (start, end) = morph_band(level);
    if start.is_finite() {
        ((distance - start) / (end - start)).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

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

    /// The tile that holds this one, one level up; none at the top level.
    pub fn parent(self) -> Option<Self> {
        (self.level + 1 < LEVELS).then(|| Self {
            level: self.level + 1,
            x: self.x >> 1,
            z: self.z >> 1,
        })
    }

    /// Cells of this tile's grid for each cell of the parent's grid, along a side.
    pub fn coarse_ratio(self) -> usize {
        self.cells() / COARSE_CELLS
    }

    /// The three points of the parent's grid, over this tile's footprint, whose triangle holds
    /// point (`i`, `j`) of this tile's grid, with the weights that rebuild the point from them.
    /// Points are numbered as in [`Coarse`]. The triangles are those of [`grid_triangles`].
    pub fn coarse_corners(self, i: usize, j: usize) -> [(usize, f64); 3] {
        let ratio = self.coarse_ratio();
        let n = COARSE_CELLS + 1;
        let id = |row: usize, column: usize| row * n + column;
        let (row, column) = (
            (i / ratio).min(COARSE_CELLS - 1),
            (j / ratio).min(COARSE_CELLS - 1),
        );
        // Along z and along x inside the parent's cell: exact, the ratio is a power of two.
        let v = (i - row * ratio) as f64 / ratio as f64;
        let u = (j - column * ratio) as f64 / ratio as f64;
        if u + v <= 1.0 {
            [
                (id(row, column), 1.0 - u - v),
                (id(row + 1, column), v),
                (id(row, column + 1), u),
            ]
        } else {
            [
                (id(row + 1, column), 1.0 - u),
                (id(row + 1, column + 1), u + v - 1.0),
                (id(row, column + 1), 1.0 - v),
            ]
        }
    }

    /// Splits the tile while the eye is close: `distance` runs from the eye, `height` above the
    /// ground, to the square.
    fn split_into(self, x: f64, z: f64, height: f64, tiles: &mut Vec<Self>) {
        let close = self.distance(x, z).hypot(height) < split(self.level) * self.side();
        if self.level == 0 || !close {
            tiles.push(self);
            return;
        }
        for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let child = Self {
                level: self.level - 1,
                x: 2 * self.x + dx,
                z: 2 * self.z + dz,
            };
            child.split_into(x, z, height, tiles);
        }
    }
}

/// The tiles to draw for an eye `height` metres above the ground at (x, z): they cover, without
/// overlapping, at least `reach` metres in every direction.
///
/// A tile counts as close by its distance from the eye as a straight line, taking the ground to be
/// level at `height` below the eye: high up, the ground below is coarse. Any `height` that is the
/// same for all tiles of a frame keeps neighbours within one level of each other.
pub fn select_tiles(x: f64, z: f64, height: f64, reach: f64) -> Vec<TileKey> {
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
            .split_into(x, z, height, &mut tiles);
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

/// The ground of the parent of a tile over the footprint of that tile, on the parent's coarser
/// grid: `COARSE_CELLS + 1` points along each side, numbered row by row as in [`grid_triangles`].
///
/// These are the values the parent tile itself holds at those points, bit for bit, so a vertex of
/// the tile can be moved onto the parent's surface.
#[derive(Clone, Debug)]
pub struct Coarse {
    /// Height of each grid point.
    pub heights: Vec<f64>,
    /// Upward unit normal at each grid point.
    pub normals: Vec<[f32; 3]>,
    /// Material at each grid point.
    pub kinds: Vec<SurfaceKind>,
}

/// Heights, normals and materials on a square grid of `cells` by `cells`, whose corner with the
/// smallest x and z is (`west`, `north`).
fn sample_lattice(
    world: &EndlessWorld,
    west: f64,
    north: f64,
    spacing: f64,
    cells: usize,
) -> (Vec<f64>, Vec<[f32; 3]>, Vec<SurfaceKind>) {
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
    let mut heights = Vec::with_capacity(n * n);
    let mut normals = Vec::with_capacity(n * n);
    let mut kinds = Vec::with_capacity(n * n);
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
            heights.push(height);
            normals.push([-rise_x, 1.0, -rise_z].map(|v| (v / length) as f32));
            kinds.push(world.classify(x, z, height, slope).kind);
        }
    }
    (heights, normals, kinds)
}

impl Tile {
    /// Samples the world on the grid of a tile.
    pub fn sample(world: &EndlessWorld, key: TileKey) -> Self {
        let (west, north) = key.corner();
        let (heights, normals, kinds) =
            sample_lattice(world, west, north, key.spacing(), key.cells());
        Self {
            key,
            heights,
            normals,
            kinds,
        }
    }

    /// Samples the parent tile's grid over the footprint of a tile; none at the top level.
    pub fn sample_coarse(world: &EndlessWorld, key: TileKey) -> Option<Coarse> {
        let parent = key.parent()?;
        let (west, north) = key.corner();
        let (heights, normals, kinds) =
            sample_lattice(world, west, north, parent.spacing(), COARSE_CELLS);
        Some(Coarse {
            heights,
            normals,
            kinds,
        })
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
            let tiles = select_tiles(x, z, 0.0, 3000.0);
            assert!(tiles.len() < 300, "{}", tiles.len());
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

    /// Points along the edge two tiles share, `step` metres apart; none if they do not touch.
    fn shared_edge(a: TileKey, b: TileKey, step: f64) -> Vec<(f64, f64)> {
        let ((ax, az), (bx, bz)) = (a.corner(), b.corner());
        let (a_side, b_side) = (a.side(), b.side());
        let mut points = Vec::new();
        let mut along = |fixed: f64, low: f64, high: f64, vertical: bool| {
            let mut at = low;
            while at <= high {
                points.push(if vertical { (fixed, at) } else { (at, fixed) });
                at += step;
            }
        };
        for x in [ax, ax + a_side] {
            let (low, high) = (az.max(bz), (az + a_side).min(bz + b_side));
            if (x == bx || x == bx + b_side) && high > low {
                along(x, low, high, true);
            }
        }
        for z in [az, az + a_side] {
            let (low, high) = (ax.max(bx), (ax + a_side).min(bx + b_side));
            if (z == bz || z == bz + b_side) && high > low {
                along(z, low, high, false);
            }
        }
        points
    }

    const EYES: [(f64, f64); 5] = [
        (0.0, 0.0),
        (1234.0, -77.0),
        (-5000.5, -3000.5),
        (127.9, 128.1),
        (-300.3, 4096.0),
    ];

    #[test]
    fn neighbours_differ_by_one_level_at_most_and_agree_on_the_morph_along_their_edge() {
        let mut touching = 0;
        for (x, z) in EYES {
            for height in [0.0, 3.0, 300.0, 1500.0] {
                let tiles = select_tiles(x, z, height, 3500.0);
                for (i, a) in tiles.iter().enumerate() {
                    for b in &tiles[i + 1..] {
                        let (fine, coarse) = if a.level <= b.level {
                            (*a, *b)
                        } else {
                            (*b, *a)
                        };
                        let points = shared_edge(fine, coarse, fine.spacing());
                        if points.is_empty() {
                            continue;
                        }
                        touching += 1;
                        assert!(
                            coarse.level - fine.level <= 1,
                            "{fine:?} next to {coarse:?}"
                        );
                        if fine.level == coarse.level {
                            continue;
                        }
                        for (px, pz) in points {
                            let distance = (px - x).hypot(pz - z).hypot(height);
                            let (moved, still) =
                                (morph(fine.level, distance), morph(coarse.level, distance));
                            assert_eq!(moved, 1.0, "{fine:?} at {distance} m from the eye");
                            assert_eq!(still, 0.0, "{coarse:?} at {distance} m from the eye");
                        }
                    }
                }
            }
        }
        assert!(touching > 1000, "{touching}");
    }

    #[test]
    fn a_split_hides_in_the_morph() {
        // The children of a tile that has just been split start fully morphed.
        for level in 0..LEVELS - 1 {
            let (start, end) = morph_band(level);
            assert!(start < end, "level {level}");
            // The finer level next below must not have started before the tile above ends.
            if level + 1 < LEVELS - 1 {
                assert!(end < morph_band(level + 1).1);
            }
        }
        assert_eq!(morph_band(LEVELS - 1).0, f64::INFINITY);
        assert_eq!(morph(LEVELS - 1, 1.0e9), 0.0);
        assert_eq!(morph(0, 0.0), 0.0);
        assert_eq!(morph(0, 1.0e9), 1.0);
    }

    #[test]
    fn coarse_corners_rebuild_the_point_and_weigh_one() {
        for level in 0..LEVELS - 1 {
            let key = TileKey { level, x: 0, z: 0 };
            let (cells, ratio) = (key.cells(), key.coarse_ratio());
            let n = COARSE_CELLS + 1;
            for i in (0..=cells).step_by(1) {
                for j in (0..=cells).step_by(1) {
                    let corners = key.coarse_corners(i, j);
                    let weight: f64 = corners.iter().map(|c| c.1).sum();
                    assert!((weight - 1.0).abs() < 1e-12);
                    let at = |axis: usize| -> f64 {
                        corners
                            .iter()
                            .map(|&(id, w)| {
                                w * if axis == 0 {
                                    (id / n) as f64
                                } else {
                                    (id % n) as f64
                                }
                            })
                            .sum()
                    };
                    assert!((at(0) - i as f64 / ratio as f64).abs() < 1e-12, "{i} {j}");
                    assert!((at(1) - j as f64 / ratio as f64).abs() < 1e-12, "{i} {j}");
                    assert!(corners.iter().all(|c| c.1 >= 0.0 && c.0 < n * n));
                    if i % ratio == 0 && j % ratio == 0 {
                        assert_eq!(corners[0].1.max(corners[1].1).max(corners[2].1), 1.0);
                    }
                }
            }
        }
    }

    #[test]
    fn the_coarse_samples_are_what_the_parent_holds() {
        let world = EndlessWorld::new(5);
        for key in [
            TileKey {
                level: 0,
                x: -3,
                z: 2,
            },
            TileKey {
                level: 1,
                x: 1,
                z: -1,
            },
            TileKey {
                level: 3,
                x: -1,
                z: 0,
            },
        ] {
            let coarse = Tile::sample_coarse(&world, key).expect("has a parent");
            let parent = Tile::sample(&world, key.parent().expect("parent"));
            let n = COARSE_CELLS + 1;
            let wide = parent.key.cells() + 1;
            let (row0, column0) = (
                (key.z & 1) as usize * COARSE_CELLS,
                (key.x & 1) as usize * COARSE_CELLS,
            );
            assert_eq!(coarse.heights.len(), n * n);
            for i in 0..n {
                for j in 0..n {
                    let (mine, theirs) = (i * n + j, (row0 + i) * wide + column0 + j);
                    assert_eq!(coarse.heights[mine], parent.heights[theirs]);
                    assert_eq!(coarse.normals[mine], parent.normals[theirs]);
                    assert_eq!(coarse.kinds[mine], parent.kinds[theirs]);
                }
            }
        }
        let top = TileKey {
            level: LEVELS - 1,
            x: 0,
            z: 0,
        };
        assert!(Tile::sample_coarse(&world, top).is_none());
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
