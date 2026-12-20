# triphibian

A vehicle simulator for land, air and water on a random, reproducible world, written in Rust.
It is an educational project: the goal is to show how such a simulator works, in code that is
documented and tested.

## Status

The physics basics work: rigid vehicles on terrain with obstacles, without engines or wheels yet
([how it works](docs/physics.md)). They run in tests and in a headless runner. The game still opens
a static scene, and nothing can be driven.

Planned, in order: physics basics, car, infinite world, airplane, deformable body, water and boat.
Each vehicle comes with its visual effects, driven by the physics: skid marks, dust, wing-tip trails,
spray.

## Running

A recent stable Rust toolchain is needed (edition 2024). The first build takes several minutes and
several gigabytes of disk space.

```sh
cargo run -p triphibian-game
cargo run -p triphibian-game -- --screenshot scene.png   # capture one frame and exit
cargo run -p triphibian-lab -- ramp --out ramp.csv       # simulate without graphics
```

## Checks

```sh
./scripts/check.sh   # formatting, lints and tests
```

## Layout

| Path | Content |
|---|---|
| `crates/sim` | vehicle physics, built on Rapier |
| `crates/environment` | world generation |
| `crates/miniphysics` | a small physics core of our own, as a learning exercise |
| `crates/lab` | headless scenarios |
| `crates/game` | the game, built on Bevy |
| `docs` | how it works, and why |

See [docs/architecture.md](docs/architecture.md).

## Licence

Not chosen yet.
