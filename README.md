# triphibian

A vehicle simulator for land, air and water on a random, reproducible world, written in Rust.
It is an educational project: the goal is to show how such a simulator works, in code that is
documented and tested.

## Status

A car can be driven across a world without edges, made from a seed: coasts, hills, mountains and
airstrips, under a sky with a time of day. Skid marks, smoke, dust and sound follow from the
physics. Suspension, tyres, drivetrain and terrain are our own:
[how the car works](docs/car.md), [how the world is made](docs/world.md),
[the physics underneath](docs/physics.md).

Planned, in order: ~~physics basics~~, ~~car~~, ~~infinite world~~, airplane, deformable body, water
and boat. Each vehicle comes with its visual effects, driven by the physics: skid marks, dust,
wing-tip trails, spray.

## Running

A recent stable Rust toolchain is needed (edition 2024). The first build takes several minutes and
several gigabytes of disk space. On Linux the ALSA and udev development files are needed too.

```sh
cargo run -p triphibian-game                                           # drive
cargo run --release -p triphibian-game -- --seed 7                     # another world, optimised
cargo run -p triphibian-game -- --world proving                        # ramp, slalom and obstacles
cargo run -p triphibian-game -- --at 5000,-2000,90 --time 18           # elsewhere, at sunset
cargo run -p triphibian-game -- --msaa 1                               # for slower graphics cards
cargo run -p triphibian-game -- --demo --arrows                        # a short stunt, with forces
cargo run -p triphibian-game -- --vehicle assets/vehicles/car.toml     # a car file of your own
cargo run -p triphibian-game -- --demo --screenshot car.png --after 4  # capture one frame and exit
cargo run -p triphibian-lab -- car-brake --seconds 6 --out brake.csv   # without graphics
cargo run -p triphibian-environment --example map -- 42 map.ppm 20     # 20 km of a world, from above
```

## Driving

| Action | Keyboard | Gamepad |
|---|---|---|
| throttle | W / Up | right trigger |
| brake; again when stopped for reverse | S / Down | left trigger |
| steer | A, D / Left, Right | left stick |
| handbrake; with the throttle, revs the engine | Space | A |
| back to the start | R | Select |
| back on the wheels | T | Y |
| pause | P | Start |
| two hours later | N | |
| force arrows, sound, help | F, M, H | |

Steering keys turn the wheel gradually: `--steer-time 0.8` makes them gentler, `0.2` quicker (the
default is 0.5 seconds to full lock).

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
| `assets/vehicles` | vehicle descriptions |
| `docs` | how it works, and why |

See [docs/architecture.md](docs/architecture.md).

## Licence

Not chosen yet.
