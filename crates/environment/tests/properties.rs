//! Laws that must hold for any seed and any place, tried on random ones with `proptest`.
//!
//! The pinned values and the fixed cases are tested in the generator itself; these say what is true
//! everywhere. A failing input is shrunk and kept in `proptest-regressions/` or next to this file:
//! keep it with the fix. See `docs/testing.md`.

use glam::DVec3;
use proptest::prelude::*;
use triphibian_environment::{
    AIR_DENSITY, COARSE_CELLS, EndlessWorld, Environment, LEVELS, Medium, SEA_LEVEL, SeaWorld,
    Tile, TileKey, WATER_DENSITY, Waves,
};

/// Positions near the origin, where the signs of the coordinates change, and far from it.
fn place() -> impl Strategy<Value = f64> {
    prop_oneof![-1000.0..1000.0_f64, -1.0e5..1.0e5_f64, -1.0e6..1.0e6_f64]
}

proptest! {
    #[test]
    fn a_seed_gives_the_same_ground_every_time(seed in any::<u64>(), x in place(), z in place()) {
        let (one, other) = (EndlessWorld::new(seed), EndlessWorld::new(seed));
        prop_assert_eq!(one.height(x, z).to_bits(), other.height(x, z).to_bits());
        let (a, b) = (one.surface(x, z), other.surface(x, z));
        prop_assert_eq!(a.friction.to_bits(), b.friction.to_bits());
        prop_assert_eq!(a.kind, b.kind);
    }

    /// The highest point found in 800 000 places over 40 seeds was 376 m and the lowest 40 m below
    /// the sea, so the limits are far outside what has been seen. They are there to catch a number
    /// that goes wrong far from the origin, not to say how high a mountain may be.
    #[test]
    fn the_ground_is_finite_and_not_absurd(seed in any::<u64>(), x in place(), z in place()) {
        let height = EndlessWorld::new(seed).height(x, z);
        prop_assert!(height.is_finite());
        prop_assert!((-500.0..1500.0).contains(&height), "{height} m at ({x}, {z})");
    }

    /// The old game's terrain jumped where a coordinate changed sign. The steepest slope over a
    /// metre in 800 000 places was 2.8, so a millimetre step may change the height by 1 cm at most:
    /// a larger change is a jump, not a slope.
    #[test]
    fn the_ground_has_no_jumps(seed in any::<u64>(), x in place(), z in place()) {
        let world = EndlessWorld::new(seed);
        let here = world.height(x, z);
        for (dx, dz) in [(1e-3, 0.0), (0.0, 1e-3), (-1e-3, 0.0), (0.0, -1e-3)] {
            let step = (world.height(x + dx, z + dz) - here).abs();
            prop_assert!(step <= 0.01, "a step of {step} m for a millimetre at ({x}, {z})");
        }
    }

    #[test]
    fn there_is_water_exactly_where_the_ground_is_below_the_surface(
        seed in any::<u64>(),
        x in place(),
        z in place(),
        waves in sea_state(),
        time in 0.0..1.0e4_f64,
    ) {
        let world = EndlessWorld::new(seed).with_waves(waves);
        // Over open sea, whatever the ground is, the surface is at the level of the waves.
        let open = SeaWorld { depth: 1000.0, waves: Waves::new(seed, waves, direction(&world)) };
        let level = world.water_level(x, z, time);
        if let Some(level) = level {
            prop_assert!(world.height(x, z) < level);
            prop_assert!(level <= world.highest_water());
            prop_assert_eq!(Some(level), open.water_level(x, z, time));
        } else {
            prop_assert!(world.height(x, z) >= open.water_level(x, z, time).unwrap());
        }
        if waves == 0.0 {
            prop_assert_eq!(level.is_some(), world.height(x, z) < SEA_LEVEL);
            prop_assert!(level.is_none_or(|level| level == SEA_LEVEL));
        }
    }

    /// A point is in water exactly when it is under the surface over a place with water, in air
    /// above it, and in air over the land at any height: under the ground there is nothing to ask
    /// about, and the answer for it is air.
    #[test]
    fn a_point_is_in_water_exactly_under_the_surface_over_water(
        seed in any::<u64>(),
        x in place(),
        z in place(),
        y in -60.0..60.0_f64,
        waves in sea_state(),
        time in 0.0..1.0e4_f64,
    ) {
        let world = EndlessWorld::new(seed).with_waves(waves);
        let fluid = world.fluid(DVec3::new(x, y, z), time);
        if world.water_level(x, z, time).is_some_and(|level| y < level) {
            prop_assert_eq!(fluid.medium, Medium::Water);
            prop_assert_eq!(fluid.density, WATER_DENSITY);
            if waves == 0.0 {
                prop_assert_eq!(fluid.flow, DVec3::ZERO);
            }
        } else {
            prop_assert_eq!(fluid.medium, Medium::Air);
            prop_assert_eq!(fluid.density, AIR_DENSITY);
        }
    }
}

/// A flat sea or one with waves of any size.
fn sea_state() -> impl Strategy<Value = f64> {
    prop_oneof![Just(0.0), 0.05..4.0_f64]
}

/// The way the waves of a world run, which is the way its wind blows.
fn direction(world: &EndlessWorld) -> DVec3 {
    world.with_wind(1.0).wind()
}

/// A tile of any level at any place within a few tiles of the origin.
fn tile_key() -> impl Strategy<Value = TileKey> {
    (0..LEVELS, -40..40_i32, -40..40_i32).prop_map(|(level, x, z)| TileKey { level, x, z })
}

proptest! {
    // A tile of 129 by 129 points takes some 30 ms, so these run fewer cases.
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// What is drawn and what the wheels stand on must be the same ground, bit for bit.
    #[test]
    fn a_tile_holds_the_heights_the_world_gives(
        seed in any::<u64>(),
        key in tile_key(),
        points in prop::collection::vec((0.0..1.0_f64, 0.0..1.0_f64), 8),
    ) {
        let world = EndlessWorld::new(seed);
        let tile = Tile::sample(&world, key);
        let (west, north) = key.corner();
        let n = key.cells() + 1;
        prop_assert_eq!(tile.heights.len(), n * n);
        for (a, b) in points {
            let (i, j) = ((a * (n - 1) as f64) as usize, (b * (n - 1) as f64) as usize);
            let expected = world.height(west + j as f64 * key.spacing(), north + i as f64 * key.spacing());
            prop_assert_eq!(tile.heights[i * n + j].to_bits(), expected.to_bits(), "point ({}, {})", i, j);
        }
    }

    #[test]
    fn the_normals_of_a_tile_are_unit_vectors_pointing_up(seed in any::<u64>(), key in tile_key()) {
        let tile = Tile::sample(&EndlessWorld::new(seed), key);
        for normal in &tile.normals {
            let length = normal.iter().map(|v| v * v).sum::<f32>().sqrt();
            prop_assert!((length - 1.0).abs() < 1e-5, "{normal:?}");
            prop_assert!(normal[1] > 0.0, "{normal:?}");
        }
    }

    /// The parent's grid, seen over the footprint of a tile, is what the parent itself holds there:
    /// this is what lets a tile's vertex be moved onto the parent's surface without a crack.
    #[test]
    fn the_grid_a_tile_borrows_from_its_parent_is_the_parents_own(
        seed in any::<u64>(),
        key in tile_key().prop_filter("the top level has no parent", |k| k.level + 1 < LEVELS),
    ) {
        let world = EndlessWorld::new(seed);
        let coarse = Tile::sample_coarse(&world, key).expect("it has a parent");
        let parent = Tile::sample(&world, key.parent().expect("it has a parent"));
        let (across, row) = (COARSE_CELLS + 1, parent.key.cells() + 1);
        // Which half of the parent the tile covers, in cells of the parent's grid.
        let (dj, di) = ((key.x & 1) as usize * COARSE_CELLS, (key.z & 1) as usize * COARSE_CELLS);
        for i in 0..across {
            for j in 0..across {
                prop_assert_eq!(
                    coarse.heights[i * across + j].to_bits(),
                    parent.heights[(di + i) * row + dj + j].to_bits(),
                    "point ({}, {})", i, j
                );
            }
        }
    }
}

#[test]
fn the_top_level_has_no_parent_grid() {
    let world = EndlessWorld::new(1);
    let key = TileKey {
        level: LEVELS - 1,
        x: 0,
        z: 0,
    };
    assert!(Tile::sample_coarse(&world, key).is_none());
}
