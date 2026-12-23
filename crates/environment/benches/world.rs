//! How long the world takes to answer: one height, and the ground of a whole tile.
//!
//! `cargo bench -p triphibian-environment`. The budgets are in `docs/testing.md`.

use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use triphibian_environment::{EndlessWorld, Environment, Tile, TileKey};

const SEED: u64 = 42;

fn height(c: &mut Criterion) {
    let world = EndlessWorld::new(SEED);
    let mut group = c.benchmark_group("height");
    // A walk over land and sea, so that no branch is favoured and the answers differ.
    group.bench_function("one point", |b| {
        let mut at = 0.0_f64;
        b.iter(|| {
            at += 37.3;
            black_box(world.height(black_box(at), black_box(at * 0.61 - 400.0)))
        });
    });
    group.finish();
}

fn tiles(c: &mut Criterion) {
    let world = EndlessWorld::new(SEED);
    let mut group = c.benchmark_group("tile");
    // The finest tile has 129 by 129 points, a coarser one 65 by 65.
    for (name, level) in [("finest", 0), ("coarse", 4)] {
        let key = TileKey { level, x: 3, z: -2 };
        let points = (key.cells() + 1).pow(2) as u64;
        group.throughput(Throughput::Elements(points));
        group.bench_function(name, |b| b.iter(|| Tile::sample(&world, black_box(key))));
    }
    group.finish();
}

criterion_group!(benches, height, tiles);
criterion_main!(benches);
