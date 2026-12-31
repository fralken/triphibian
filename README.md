# triphibian

A vehicle simulator for land, air and water on a random, reproducible world, written in Rust.
It is an educational project: the goal is to show how such a simulator works, in code that is
documented and tested. It is a sandbox: features are built and tried here, for games made in projects of their own.

## Status

A car can be driven, and a light aeroplane, a jet or a helicopter flown, across a world without edges, made from a seed:
coasts, hills, mountains and airstrips, under a sky with a time of day, and with a wind if asked.
At night every vehicle turns on its headlights.
Vehicles and worlds are text files: [make your own](docs/assets.md) without building anything.
A motorboat can be taken out on a sea with waves, a seaplane takes off from it and an amphibious car drives into it
and out again; any car, plane or helicopter that reaches the water floats.
What hits a wall is dented, and wheels, wings and tail bend; it stays so until it goes back to the start, and drives accordingly.
In the `yard` there are cones, barrels, crates and balls to knock about, and the `regatta` is a course of buoys on the water, with a ramp; going back to the start puts all in place again.
The `circuit` is 2.2 km of asphalt with kerbs, gravel and tyres outside its bends.
Skid marks, smoke, dust, sparks, wing-tip trails, mist over the wing, wake, spray and sound follow
from the physics.
Suspension, tyres, drivetrain, wings and terrain are our own: [how the car works](docs/car.md),
[how the airplane flies](docs/airplane.md), [the helicopter](docs/helicopter.md), [the boat](docs/boat.md), [how the world is made](docs/world.md),
[the physics underneath](docs/physics.md), [water and floating](docs/water.md),
[bodywork that dents and parts that bend](docs/bodywork.md), [menu and instruments](docs/interface.md), [how it is tested](docs/testing.md).

Vehicle, world and conditions are chosen in a menu, and every number of a vehicle can be changed while driving it.

Vehicles and worlds are text files, and an [editor](#the-editor) makes and changes them.

What was planned at the start is done. What could come next is in the [work plan](docs/plan.md).

## Running

A recent stable Rust toolchain is needed (edition 2024). The first build takes several minutes and
several gigabytes of disk space. On Linux the ALSA and udev development files are needed too.

There are four programs, all started from the root of the repository:

| Program | What it does | Start it with |
|---|---|---|
| [the game](#the-game) | drive, fly and sail | `cargo run --release -p triphibian-game -- [options]` |
| [the editor](#the-editor) | makes and changes vehicles and worlds | `cargo run --release -p triphibian-game --bin editor -- [options]` |
| [the lab](#the-lab) | runs a scenario without graphics and writes its numbers | `cargo run --release -p triphibian-lab -- <scenario> [options]` |
| [the map](#the-map) | draws a generated world from above | `cargo run --release -p triphibian-environment --example map -- [arguments]` |

What comes before the lone `--` is for cargo, what comes after is for the program. `--release` takes
longer to build and runs faster; without it everything works the same. `--help` after the `--` lists
the options of the game, of the editor and of the lab.

### The game

Without options the [menu](#the-menu) opens, over the car on the home airstrip of the generated world of seed 42. With
any option the game starts at once, and the menu is a key away: the options are its first values.

**What to drive, and where**

| Option | Default | Meaning |
|---|---|---|
| `--vehicle <name or path>` | `car` | `car`, `van`, `offroader`, `amphibian`, `plane`, `biplane`, `jet`, `seaplane`, `helicopter`, `seacopter`, `boat`, `trawler`, or a [file of your own](docs/assets.md#vehicles) |
| `--world <name or path>` | `endless` | generated: `endless`, `archipelago`, `desert`, `alps`; flat, with obstacles: `proving`, `slalom`, `yard`, full of things to knock over, `circuit`, a paved road with bends, and `regatta`, on the water; or a [file of your own](docs/assets.md#worlds) |
| `--seed <number>` | 42 | which generated world: the same number always gives the same one |
| `--assets <folder>` | `assets` | where the names of vehicles and worlds are looked up |
| `--rigid` | off | a vehicle that [neither dents nor bends](docs/bodywork.md) |

**How to start**

| Option | Default | Meaning |
|---|---|---|
| `--at <x,z>` or `<x,z,heading>` | the usual start | place in metres, x to the east and z to the south; heading of the compass in degrees, so `0` is north and `90` east. A boat, a seaplane or a seacopter starts in the nearest open water |
| `--altitude <metres>` | on the ground | start this high above the ground or the sea. A plane starts flying, at 45 m/s or, if it needs more, well above its stall; a helicopter stands still in the air; anything else falls |

**Weather and time**

| Option | Default | Meaning |
|---|---|---|
| `--time <hours>` | from the file of the world | time of day: `6` is dawn, `18` sunset, `21.5` half past nine in the evening |
| `--wind <m/s>` | from the file of the world, 0 in `endless` | speed of the wind; its direction follows from the seed. Generated worlds only |
| `--waves <metres>` | from the file of the world, 0.3 in `endless` | height of the waves, from 0 to 2. Hulls are tested up to 1. Generated worlds only |

**Controls and screen**

| Option | Default | Meaning |
|---|---|---|
| `--steer-time <seconds>` | 0.5 | how long a steering or stick key takes to reach its end: 0.8 is gentler, 0.2 quicker. Gamepad sticks are not affected |
| `--arrows` | off | start with the force arrows shown, as `F` does |
| `--open <what>` | off | `menu`: start with the menu open, even when other options are given; without any option it opens by itself. `parameters`: start with the [parameters panel](#the-parameters-panel) open |
| `--msaa <1, 2 or 4>` | 2 | samples per pixel to smooth the edges; `1` is the fastest |
| `--no-vsync` | off | draw as many frames as possible, to measure |

**Demonstration and pictures**

| Option | Default | Meaning |
|---|---|---|
| `--demo` | off | the vehicle drives, flies or sails a short stunt by itself; the driving keys do nothing |
| `--screenshot <file>` | none | save one frame to this image, such as `car.png`, and quit |
| `--after <seconds>` | 2 | how long to play before `--screenshot`; at least 120 frames are drawn first |

Some to try:

```sh
cargo run --release -p triphibian-game -- --vehicle plane --altitude 300 --wind 8         # flying in the wind
cargo run --release -p triphibian-game -- --vehicle boat --world archipelago --waves 1    # rough sea among islands
cargo run --release -p triphibian-game -- --vehicle boat --world regatta                  # between buoys, and off a ramp
cargo run --release -p triphibian-game -- --world alps --seed 7 --time 18                 # mountains at sunset
cargo run --release -p triphibian-game -- --vehicle seaplane --world archipelago           # off the water, among islands
cargo run --release -p triphibian-game -- --vehicle amphibian --at 1262,2718,185          # on a beach, facing the sea
cargo run --release -p triphibian-game -- --vehicle helicopter --world alps               # to land where nothing else can
cargo run --release -p triphibian-game -- --vehicle offroader --world alps --at 300,-2000,31   # up a slope of snow
cargo run --release -p triphibian-game -- --world slalom --arrows                         # poles, with forces
cargo run --release -p triphibian-game -- --world yard --vehicle van                      # through a wall of crates
cargo run --release -p triphibian-game -- --vehicle my/truck.toml --at 5000,-2000,270     # your own, elsewhere
cargo run --release -p triphibian-game -- --demo --screenshot car.png --after 4           # a picture
```

### The menu

`Esc`, or Start on a gamepad, opens the menu and stops time; the same again closes it. Up and down choose a row, left and
right change it, Enter or A does it; the mouse works too, and the bars can be dragged. Nothing changes until
**New session**, which starts over with what was chosen. If that cannot be, such as a boat where there is no water, the menu
says why and the game goes on as it was.

| Row | Meaning |
|---|---|
| Resume | closes the menu and goes on as before; changes made in the menu are dropped |
| Parameters | goes on, with the [panel of the numbers](#the-parameters-panel) of the vehicle |
| Vehicle | those in `assets`, your own included |
| Damage | on, or off for a vehicle that [neither dents nor bends](docs/bodywork.md), as with `--rigid` |
| World | those in `assets`, your own included |
| Seed | which generated world; it can be typed |
| Start at | the usual place, or *here*: where the vehicle is now. Fly over the land, find a place, and start there with a car |
| Height | on the ground, or how high above it |
| Time of day, Wind, Waves | as the file of the world says, until they are changed |
| New session | starts over with the choices above |
| Quit | leaves the game |

### The parameters panel

**Parameters** in the menu opens a panel with every number of the file of the vehicle, to be changed with the mouse while
driving. Drag a number to change it little by little, or click it to type one; the vehicle follows at once, and its body is
drawn anew when the mouse lets go. What differs from the file is in amber, with an arrow to put it back. A number goes up to
ten times the largest of its line (a zero up to 1000), and one that cannot be is refused with the reason below it.

Every number has its unit. Point at a name and the foot of the panel says what it is, what changing it does and what it is
called in the file. The panel keeps to its corner of the window; drag its lower left corner to change its size. All the explanations are in [one file](assets/docs/parameters.toml).

Nothing is written to the file: a new session begins with its numbers again. A vehicle that is changed loses its dents, and what was bent is straight.

### The editor

Opens a vehicle or a world, or begins a new one, and saves the [text files](docs/assets.md) that the game reads: they can be changed by hand as well, and
their comments stay. The menu at the top left asks for the kind, then for the vehicle or the world. Below it are the numbers and the colours, in sections: those
of the look of a vehicle are its parts, its paints, and the fixed parts whose places come from the physics. They are orange where they are not
as saved, and an arrow puts them back; point at a name to read what it is, and its default if it has one. The rest is the world seen from above, or the vehicle. *Try it in the game* starts the game on it as it is, without saving it. `Ctrl+S` saves, `Ctrl+Z` undoes and `Ctrl+Shift+Z` does it again.

- A generated world is a map: drag it, turn the wheel to come closer, click to choose a place to try it from.
- In a flat world a click chooses an obstacle, a road, a patch of ground or the start. A drag moves it by half metres, with `Shift` it turns by 15 degrees; a patch is
  moved, or stretched by its edges, once it is chosen. A road that is chosen shows its points: drag one to move a bend, or the asphalt to move it all, and *Add a bend* after the point that is chosen.
  New boxes, ramps, barrels, cones, balls, roads, patches and, on the water, buoys appear in the middle of the picture; what has a mass moves when it is hit; `Delete` removes what is chosen.
- A vehicle stands on the proving ground, or lies on the sea if it needs water. It follows its fields while they are dragged. Drag to look round it, click
  anything on it to find its numbers, `C` puts the view back. Parts, paints, axles and wings can be copied and removed; *Add from another* gives it what other vehicles of its
  kind have, such as floats.

*New* makes a world, generated, flat or of water, or a vehicle from one there is: choose its sizes and its mass, and springs, engine, brakes and wings follow. How it all works is in [the editor](docs/editor.md).

| Option | Default | Meaning |
|---|---|---|
| `--world <name or path>` | `endless` | the world to open |
| `--vehicle <name or path>` | none | the vehicle to open instead of a world |
| `--seed <number>` | 42 | seed to look at a generated world with. It is not part of the file |
| `--assets <folder>` | `assets` | where vehicles and worlds are looked up and saved |
| `--screenshot <file>` | none | save one frame to this image and quit |
| `--after <seconds>` | 2 | how long to wait before `--screenshot` |

### The lab

| Argument | Default | Meaning |
|---|---|---|
| `<scenario>` | needed | one of those below |
| `--seconds <seconds>` | 4 | simulated time, up to 3600 |
| `--out <file>` | the terminal | where to write the CSV: one row for each step of 1/240 s |
| `--vehicle <path>` | the shipped one | vehicle file for the scenarios of a car, a plane, a helicopter or a boat. A path, not a name, and of the same kind |
| `--engine <rapier or mini>` | `rapier` | `rapier` is the physics of the game, `mini` our [own small core](docs/physics.md#the-simulator-in-small-miniphysics), for `free-fall`, `slope`, `tumble` and `float-calm` only |

| Scenario | What happens |
|---|---|
| `free-fall` | a box thrown sideways from 100 m |
| `slope` | a box on a 35 degree slope, too steep to hold it |
| `tumble` | a box spinning without gravity, which keeps flipping |
| `ramp` | a box sliding at 25 m/s up a ramp and off its end |
| `car-accelerate` | full throttle from rest |
| `car-brake` | hard braking from 30 m/s |
| `car-turn` | a steady turn at 15 m/s |
| `car-skid` | the handbrake pulled in a turn at 22 m/s |
| `car-jump` | a jump from a ramp at 18 m/s |
| `crash-wall` | a car that dents, into a wall at 15 m/s |
| `crash-pole` | the same into a pole at 20 m/s |
| `roof-slide` | the same sliding on its roof from 20 m/s |
| `plane-takeoff` | a take-off at full throttle |
| `plane-glide` | a glide from 300 m with the engine off |
| `seaplane-takeoff` | the seaplane leaving a flat sea at full throttle |
| `jet-takeoff` | the jet taking off at full throttle |
| `helicopter-hover` | the helicopter climbing, flying forwards, then stopping by itself |
| `float-calm` | a box dropped into a flat sea |
| `float-waves` | a box on waves of half a metre |
| `boat-run` | full throttle from rest |
| `boat-turn` | the helm hard over at full speed |
| `boat-waves` | full throttle with waves of half a metre from the side |

```sh
cargo run --release -p triphibian-lab -- car-brake --seconds 6 --out brake.csv
cargo run --release -p triphibian-lab -- car-turn --seconds 10 --vehicle assets/vehicles/van.toml --out van.csv
cargo run --release -p triphibian-lab -- tumble --engine mini --out tumble.csv
```

### The map

It takes up to four arguments, in this order; to give one, give those before it too.

| Argument | Default | Meaning |
|---|---|---|
| 1. seed | 42 | as `--seed` of the game |
| 2. image | `map.ppm` | file to write, a PPM image of 1000 by 1000 pixels |
| 3. side | 20 | length of the side, in km |
| 4. world | the `endless` world | path of the file of a generated world |

North is up. The start is the red mark in the middle and airstrips are black. The coordinates of the start
are printed, so that a place on the map can be given to `--at`.

```sh
cargo run --release -p triphibian-environment --example map -- 7 alps.ppm 40 assets/worlds/alps.toml
```

## Driving

| Action | Keyboard | Gamepad |
|---|---|---|
| throttle | W / Up | right trigger |
| brake; again when stopped for reverse | S / Down | left trigger |
| steer | A, D / Left, Right | left stick |
| handbrake; with the throttle, revs the engine | Space | A |
| back to the start, repaired | R | Select |
| back on the wheels, with its damage; from the water, to dry land | T | Y |
| pause | P | |
| menu | Esc | Start |
| two hours later | N | |
| force arrows, sound, [help and instruments](#screen) | F, M, H | |

Steering keys turn the wheel gradually: `--steer-time 0.8` makes them gentler, `0.2` quicker (the
default is 0.5 seconds to full lock).

`--vehicle offroader` drives all four wheels: it climbs snow on which the car, driven by the rear ones, slides back.

`--vehicle amphibian` is a car that swims: drive it into the sea and out again with the same controls. In the water a
propeller pushes and steers it, and the instruments show the engine of that. [How it works](docs/car.md#a-car-that-swims).

## Flying

`--vehicle plane` flies the aeroplane. It starts on the runway: full throttle (hold W), keep it
straight with A and D, and pull the stick back (Down) at about 115 km/h.

| Action | Keyboard | Gamepad |
|---|---|---|
| throttle lever up, down; it stays where it is left | W, S | right, left trigger |
| pitch: pull the nose up, push it down | Down, Up | left stick, back and forward |
| roll | Left, Right | left stick, sideways |
| rudder, and the nose wheel on the ground | A, D | right stick, sideways |
| wheel brakes, and the air brake of the jet | Space | A |
| back to the start | R | Select |
| back on the wheels, where it is; from the water, to dry land | T | Y |
| force arrows, sound, [help and instruments](#screen), pause | F, M, H, P | |
| menu | Esc | Start |

Like steering keys, the stick keys move gradually. `--altitude 300` starts in the air, at 45 m/s
(70 with the jet), `--wind 8` blows a breeze of 8 m/s, from a direction that follows from the seed. Below about
25 m/s (90 km/h) the wing stalls and the nose drops; a red `STALL` appears in the bottom right corner a little before. Pushing the
nose down gets the flow back.

`--vehicle seaplane` starts on the open sea. Hold W until the throttle is full, then hold the stick back (Down)
**until it flies**, after some 20 seconds: let go between one wave and the next, and it turns over. To land, come down slowly
with the nose a little up. On the water A and D steer it, and `T` puts it upright, or back on the
water if it is aground. [More](docs/airplane.md#on-floats).

`--vehicle jet` is nearly four times as fast. Hold W, and pull the stick back at about 180 km/h. The stick asks for a rate of turning, so it answers
alike at every speed. The wheels fold and come out by themselves. To land, close the throttle and hold Space: without the
air brake it hardly slows down. Below 250 km/h the wheels are on their way out; touch down at some 210. [More](docs/airplane.md#a-jet).

## Flying the helicopter

`--vehicle helicopter` lifts off from where it stands: hold W. Let go of everything and it stops over the ground and holds its height, in
wind too. To land, hold S: it slows down by itself near the ground.

| Action | Keyboard | Gamepad |
|---|---|---|
| climb, sink | W, S | right, left trigger |
| forwards, backwards | Up, Down | left stick, forward and back |
| sideways, or into a turn when fast | Left, Right | left stick, sideways |
| turn on the spot | A, D | right stick, sideways |
| back to the start | R | Select |
| upright, where it is; from the water, to dry land | T | Y |
| force arrows, sound, [help and instruments](#screen), pause | F, M, H, P | |
| menu | Esc | Start |

It reaches 220 km/h, and from there takes 750 m to stop when let go; less with the stick pulled back. [More](docs/helicopter.md).

`--vehicle seacopter` is a larger one on floats. It starts on the open sea, lands on the water or anywhere else, and `T` puts it
upright or, if it is aground, back on the water. [More](docs/helicopter.md#on-floats).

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
| force arrows, sound, [help and instruments](#screen), pause | F, M, H, P | |
| menu | Esc | Start |

## Camera

The camera chases the vehicle: the car's follows the slope it is on, so on a hill you still look
down on the roof, the aeroplane's follows the nose with the horizon level, and those of the boat and the helicopter
stay level and further back. To see the vehicle
from another side, look round it and then go back to the chase view.

| Action | Keyboard and mouse | Gamepad |
|---|---|---|
| look round the vehicle | hold the left or the right mouse button and drag | hold the right bumper and move the right stick |
| closer, farther | mouse wheel, or two fingers scrolling on a touchpad | D-pad up, down |
| back to the chase view | C | click the right stick |

On a touchpad, press and drag for looking round: the left button is as good as the right one.
While the right bumper is held, the right stick does not steer the rudder of the aeroplane or turn the helicopter.

## Screen

The dial in the bottom left corner shows the speed; the arc round it is the speed of the engine from idle to its
fastest, the last tenth in red, or the power of the engine in a helicopter. Beside it are the other instruments of the vehicle. What
flies has a strip of compass, where a cyan drop marks where the wind comes from. In the top right corner are the coordinates, the
heading, the time of day and the seed: what `--at`, `--time` and `--seed` need to come back to a place.

`H` goes through what is on the screen: help and instruments, instruments alone, nothing, help alone. With nothing the
view is clear for a picture. The arrows of the forces and their legend come and go with `F` only.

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
| `crates/miniphysics` | the simulator in small, for learning: a rigid body, a wheel, a wing, a floating box, a body that dents |
| `crates/lab` | headless scenarios |
| `crates/game` | the game, built on Bevy |
| `assets/vehicles` | vehicles: physics and look |
| `assets/worlds` | worlds: what they are made of and their look |
| `assets/docs` | names, units and explanations of the numbers of a vehicle, shown in the game |
| `assets/fonts` | the letters on the screen |
| `docs` | how it works, and why |

See [docs/architecture.md](docs/architecture.md).

## Licence

Licensed under either of

- [MIT licence](LICENSE-MIT)
- [Apache License, version 2.0](LICENSE-APACHE)

at your option. The letters on the screen, [Fira Sans](assets/fonts), are under the
[SIL Open Font License](assets/fonts/FiraSans-License.txt).

Unless you say otherwise, any contribution you submit to be included in this project, as defined in
the Apache-2.0 licence, is dual licensed as above, without any additional terms or conditions.
