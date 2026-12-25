# triphibian

A vehicle simulator for land, air and water on a random, reproducible world, written in Rust.
It is an educational project: the goal is to show how such a simulator works, in code that is
documented and tested.

## Status

A car can be driven, and a light aeroplane flown, across a world without edges, made from a seed:
coasts, hills, mountains and airstrips, under a sky with a time of day, and with a wind if asked.
Vehicles and worlds are text files: [make your own](docs/assets.md) without building anything.
A motorboat can be taken out on a sea with waves, and a car or a plane that reaches the water floats.
What hits a wall is dented, and stays so until it goes back to the start.
Skid marks, smoke, dust, sparks, wing-tip trails, mist over the wing, wake, spray and sound follow
from the physics.
Suspension, tyres, drivetrain, wings and terrain are our own: [how the car works](docs/car.md),
[how the airplane flies](docs/airplane.md), [the boat](docs/boat.md), [how the world is made](docs/world.md),
[the physics underneath](docs/physics.md), [water and floating](docs/water.md),
[bodywork that dents](docs/bodywork.md), [how it is tested](docs/testing.md).

What was planned at the start is done; the [work plan](docs/plan.md) lists what could come next.

## Running

A recent stable Rust toolchain is needed (edition 2024). The first build takes several minutes and
several gigabytes of disk space. On Linux the ALSA and udev development files are needed too.

```sh
cargo run -p triphibian-game                                           # drive
cargo run --release -p triphibian-game -- --vehicle plane              # fly, from the runway
cargo run --release -p triphibian-game -- --vehicle plane --altitude 300 --wind 8   # in the air
cargo run --release -p triphibian-game -- --vehicle boat               # on the sea
cargo run --release -p triphibian-game -- --vehicle boat --waves 1     # higher waves (0 to 2 m)
cargo run --release -p triphibian-game -- --seed 7                     # another world, optimised
cargo run --release -p triphibian-game -- --world alps --vehicle plane # also archipelago, desert
cargo run -p triphibian-game -- --world proving                        # ramp and obstacles; also slalom
cargo run -p triphibian-game -- --at 5000,-2000,90 --time 18           # elsewhere, at sunset
cargo run --release -p triphibian-game -- --rigid                      # bodywork that does not dent
cargo run -p triphibian-game -- --msaa 1                               # for slower graphics cards
cargo run --release -p triphibian-game -- --no-vsync                  # as many frames as it can, to measure
cargo run -p triphibian-game -- --demo --arrows                        # a short stunt, with forces
cargo run --release -p triphibian-game -- --vehicle van                # any file in assets/vehicles
cargo run -p triphibian-game -- --vehicle my/truck.toml                # or anywhere else
cargo run -p triphibian-game -- --demo --screenshot car.png --after 4  # capture one frame and exit
cargo run -p triphibian-lab -- car-brake --seconds 6 --out brake.csv   # without graphics
cargo run -p triphibian-lab -- plane-takeoff --out takeoff.csv         # the same for the plane
cargo run -p triphibian-environment --example map -- 42 map.ppm 20     # 20 km of a world, from above
```

## Driving

| Action | Keyboard | Gamepad |
|---|---|---|
| throttle | W / Up | right trigger |
| brake; again when stopped for reverse | S / Down | left trigger |
| steer | A, D / Left, Right | left stick |
| handbrake; with the throttle, revs the engine | Space | A |
| back to the start, repaired | R | Select |
| back on the wheels, with its dents; from the water, to dry land | T | Y |
| pause | P | Start |
| two hours later | N | |
| force arrows, sound, help | F, M, H | |

Steering keys turn the wheel gradually: `--steer-time 0.8` makes them gentler, `0.2` quicker (the
default is 0.5 seconds to full lock).

## Flying

`--vehicle plane` flies the aeroplane. It starts on the runway: full throttle (hold W), keep it
straight with A and D, and pull the stick back (Down) at about 115 km/h.

| Action | Keyboard | Gamepad |
|---|---|---|
| throttle lever up, down; it stays where it is left | W, S | right, left trigger |
| pitch: pull the nose up, push it down | Down, Up | left stick, back and forward |
| roll | Left, Right | left stick, sideways |
| rudder, and the nose wheel on the ground | A, D | right stick, sideways |
| wheel brakes | Space | A |
| back to the start | R | Select |
| back on the wheels, where it is; from the water, to dry land | T | Y |
| force arrows, sound, help, pause | F, M, H, P | Start for pause |

Like steering keys, the stick keys move gradually. `--altitude 300` starts in the air at 45 m/s,
`--wind 8` blows a breeze of 8 m/s, from a direction that follows from the seed. Below about
25 m/s (90 km/h) the wing stalls and the nose drops; a red `STALL` appears in the bottom right corner a little before. Pushing the
nose down gets the flow back.

## Boating

`--vehicle boat` puts a motorboat on the open water nearest to the start, which on some seeds is
nearly 2 km from the airstrip. More in [docs/boat.md](docs/boat.md).

| Action | Keyboard | Gamepad |
|---|---|---|
| throttle | W / Up | right trigger |
| take it off; again when stopped to go astern | S / Down | left trigger |
| helm | A, D / Left, Right | left stick |
| back to the start | R | Select |
| upright; if aground, out to open water | T | Y |
| force arrows, sound, help, pause | F, M, H, P | Start for pause |

## Camera

The camera chases the vehicle: the car's follows the slope it is on, so on a hill you still look
down on the roof, the aeroplane's follows the nose with the horizon level, and the boat's stays
level and further back. To see the vehicle
from another side, look round it and then go back to the chase view.

| Action | Keyboard and mouse | Gamepad |
|---|---|---|
| look round the vehicle | hold the left or the right mouse button and drag | hold the right bumper and move the right stick |
| closer, farther | mouse wheel, or two fingers scrolling on a touchpad | D-pad up, down |
| back to the chase view | C | click the right stick |

On a touchpad, press and drag for looking round: the left button is as good as the right one.
While the right bumper is held, the right stick does not steer the rudder of the aeroplane.

## Screen

While the game runs it asks the desktop not to dim or lock the screen: a gamepad does not count as
activity for the desktop, so the screen would go dark in the middle of a drive. Bevy and its window
library have no call for this, so the game uses the `keepawake` crate (on Linux it asks
`org.freedesktop.ScreenSaver` over D-Bus; the request ends with the game, even if it crashes). If
the desktop cannot be asked, the game says so in the log and goes on.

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
| `assets/vehicles` | vehicles: physics and look |
| `assets/worlds` | worlds: what they are made of and their look |
| `docs` | how it works, and why |

See [docs/architecture.md](docs/architecture.md).

## Licence

Licensed under either of

- [MIT licence](LICENSE-MIT)
- [Apache License, version 2.0](LICENSE-APACHE)

at your option.

Unless you say otherwise, any contribution you submit to be included in this project, as defined in
the Apache-2.0 licence, is dual licensed as above, without any additional terms or conditions.
