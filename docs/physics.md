# Physics basics

How a step works, how vehicles see the world, and what a physics engine does inside, shown by
our own small one.

## The simulation

A `Simulation` owns an `Environment` and any number of vehicles. Each `step` advances exactly
1/240 s, whatever the frame rate, so on one machine the same controls always give the same trajectory.

A vehicle is a hull (a Rapier rigid body: a box, or lower where its [outline](bodywork.md#the-outline-of-the-top) says) plus a list of `ForceModel`s. If it is asked for, a
shell that can be dented goes around the hull, and wheels, wings and tail hang on attachments that can bend ([bodywork.md](bodywork.md)). In one step:

1. terrain chunks are loaded around the vehicles, and under what else can move;
2. every hull takes a snapshot of its motion;
3. every force model reads the snapshot and adds its forces;
4. the sums are handed to Rapier, which moves the bodies and resolves contacts;
5. what was hit harder than its attachment stands is bent, and its push is added to the forces of the next step.

No model sees what another did within the same step, so their order does not matter
([decision 0006](decisions/0006-forces-from-a-snapshot.md)).

A force model reaches the world only through what it is given each step:

| Interface | Answers |
|---|---|
| `Body` | where a mount is and how it moves; push it |
| `Ground` | what is solid along a ray: terrain, obstacles fixed or not, other vehicles |
| `Environment` | height, surface, water, wind |

A force taken from another vehicle, or from a thing that moves, such as that of a wheel standing on it, is given back with
`Step::push_back`.

### Terrain

Chunks are triangle meshes of 32 m with a point every metre, created within 24 m of a vehicle and
dropped beyond 40 m, unless something stands on them. Hull contacts use one friction value per chunk; ray queries report the
surface at the exact point. There is no terrain away from vehicles, so rays find nothing there.

### Ramps

Build them with `Obstacle::ramp`, which carries the slab below the ground. A slab whose edge is
flush with the ground [can stop a fast vehicle dead](rapier-spike.md#pitfalls-found).

### Things that move

An obstacle that is added with a mass, by `Simulation::add_thing`, is a body of Rapier like any other: it is pushed, falls, rolls, comes to
rest and then sleeps until something touches it. `Simulation::furnish` adds all that the file of a flat world lists, and
`restore_things` puts it back. Four things had to be added (`obstacle.rs`, `thing.rs`):

| What | Why |
|---|---|
| the ground under a thing is kept, asleep or not | ground that comes back under it would wake it |
| cylinders and cones have a hidden square foot, 4 mm longer than the round part | round ends that stand on each other tremble, and the pile falls |
| what rolls is slowed as if by 5% of its weight | nothing else stops a ball on level ground |
| a wheel does not stand on what is lighter than a tenth of the hull | the spring of the wheel would shoot it off |

What a car at 15 m/s loses to one that stands in its way (`crates/sim/tests/things.rs`):

| Mass of the thing | 3 kg | 20 kg | 60 kg | 180 kg | 600 kg |
|---|---|---|---|---|---|
| The car is slower by | 0.1 m/s | 0.3 m/s | 1.0 m/s | 1.8 m/s | 6.2 m/s |

Those of 600 kg also bend a wheel by 40°. Why it is done this way is in [decision 0023](decisions/0023-a-mass-makes-an-obstacle-move.md).

In a flat world [covered with water](water.md#flat-worlds-of-water) things float, sink or hang on a chain, as buoys do. Ramps high over the ground stand on posts (`Obstacle::posts`).

## The simulator in small: `miniphysics`

How a simulator like this one works, in about 650 lines, comments included. The game does not use them. Each file has one idea, and they
are best read in this order, next to the sections below: `body.rs`, `world.rs`, `wheel.rs`, `wing.rs`, `float.rs`, `soft.rs`.

A step is the same for every vehicle:

```rust
let pushes: Vec<Push> = strips.iter().map(|strip| strip.push(&body)).collect(); // forces from the state
body.push(&pushes, dt);                                                         // they change the velocities
world.step(dt);                                                                 // gravity, contacts, motion
```

A `Push` is a force at a point. All of them are worked out from the same state, so their order does not matter. In the game `ForceModel` and
`Body` do the same.

### A body that moves and turns

**Integration** is semi-implicit Euler: update velocities from forces, then positions from the new
velocities. It costs as little as the plain method, and in orbits and springs the energy stays bounded instead of growing.

**Rotation** adds the inertia tensor `I`, which differs from axis to axis. Without a torque the angular momentum `L = I ω` stays, but `I` turns with the
body, so `ω` has to change: a box spinning about its middle axis flips over and over. Stepped explicitly it gains energy until it blows up. Here the
body turns with the mean of `ω` before and after the step, the implicit midpoint rule. The one after is not known yet, and is found by trying four times.

### Contacts

Contacts are solved by sequential impulses. Every corner below a plane gets an impulse that
stops its approach, then a friction impulse limited to `μ` times the normal one. Solving one
contact disturbs the others, so the passes are repeated. A small share of the penetration is
corrected each step.

### A wheel

**The suspension** is a spring along a ray from the top of the strut to the ground: `load = k · squeeze + c · speed of squeezing`, and never less than
zero, because it cannot pull.

**The tyre** is a tread that bends. It sticks to the ground, so slipping sideways bends it, while rolling brings up tread that is not bent yet:
`du/dt = slip - u · |v| / relaxation`. That is why the force comes a little late. From how far it is bent follows the grip, `sin(C · atan(B · u))`: it grows, has a
best at about 8° of slip, and is less past it. That is why locked wheels stop later. Along and across share one limit,
`μ · load`: the friction circle.

### A wing

A strip meets the air at an angle, that of its own speed and not of the body, so that turning is damped. Up to the stall its lift coefficient is
`2π · A / (A + 2)` times the angle from that of no lift, where `A` is the aspect ratio. Lift costs drag, `lift² / (π · e · A)`. Past the stall it is a flat
plate. Forces are `½ ρ v² · area` times the coefficients. A plane is a rigid body with some of these: that it flies level by
itself follows from where they are.

### A box in the water

The box is cut into cells. Each one is pushed up by the weight of the water it takes the place of, in the middle of its wet part. The side that goes down has more
of it in the water, and that is what brings it back upright.

### A body that dents

Points with a mass, joined by springs. With forces a stiff spring needs tiny steps, or it throws its points away. So the points are moved instead (XPBD): first
as if there were no springs, then to where the springs want them, and the velocity is what they have really moved. A spring that gives more than it can take keeps
its new length: a dent. Ten short steps are better than ten passes over one step.

### What the game adds

| Idea | Here | In the game | Where |
|---|---|---|---|
| Contacts | boxes on planes | any shapes, against each other and the ground, and fast ones too | Rapier |
| Wheel | rolls or is locked | engine, gears, brakes, anti-lock, anti-roll bars, tyres that lose grip under load | `forces/wheel.rs`, `tyre.rs`, `running_gear.rs` |
| Wing | sudden stall | a stall that comes little by little, flaps that move, wind | `forces/foil.rs` |
| Water | calm | waves, and the push of the water on the faces of a hull that moves | `forces/floating.rs` |
| Dents | points and springs | a lattice of Rapier round a rigid core, with an outline | `shell.rs` |

Left out, because they are much code for few new ideas: engine and gears, aids to the driver, propeller, jet, rotor, waves, terrain, and parts that bend.

## Comparison with theory, Rapier and the game

`cargo test -p triphibian-miniphysics -- --nocapture --test-threads=1`

**Boxes** (`tests/against_rapier.rs`)

| Scenario | Ours | Rapier | Theory |
|---|---|---|---|
| fall after 2 s | 19.66 m | 19.63 m | 19.62 m |
| on a 20° slope, μ = 0.5, moved in 3 s | 0.2 mm | 0.1 mm | 0 |
| on a 35° slope, acceleration | 1.6088 m/s² | 1.6088 m/s² | 1.6088 m/s² |
| dropped box, resting height | 0.3492 m | 0.3499 m | 0.35 m |
| flipping box, momentum error after 8 s | 0.0000000001 % | 0.4 % | 0 |
| flipping box, energy change after 8 s | -0.0001 % | 0.000003 % | 0 |

The midpoint rule keeps the momentum by construction. With one step of Newton's method on the gyroscopic term `-ω × Iω`, which is
another common way, the same box lost 5.6 % of its energy.

**Models against theory** (`tests/theory.rs`)

| Scenario | Ours | Theory |
|---|---|---|
| a cart bouncing on its springs, period | 0.5818 s | 0.5817 s, `2π √(m / k)` |
| a box bobbing in the water, period | 1.1869 s | 1.1868 s, `2π √(draught / g)` |
| a chain of springs, stretched by its weight | 14.73 mm | 14.72 mm |
| a tonne at 15 m/s into a spring that yields at 300 kN | 0.355 m | 0.360 m, `m v² / 2F` |

**Models against the game** (`tests/against_the_game.rs`), with the numbers of the same vehicle files

| Scenario | Ours | The game |
|---|---|---|
| car at rest, height | 0.7459 m | 0.7459 m |
| locked wheels from 15 m/s | 11.2 m | 11.5 m |
| the same bend for 3 s, from 8, 15 and 25 m/s | | ends 0.7, 0.8 and 2.0 m away |
| the wings of the plane without an engine, 30 s | 1314 m | ends 6 mm away |
| a box at rest in the water, height | 0.211 m | 0.215 m |

For the car the game leaves out what the small one does not know: engine braking, anti-roll bars, and tyres that lose grip under load.

Where they differ:

- **In a stall**, between 14° and 25°, ours has much less lift.
- **A box dropped into the water** bobs for longer: the game also counts the push of the water on the faces.
- **Dents** are compared with theory only. Springs know nothing of volume, and above about 20 m/s the front of the soft box in the tests turns inside out.

## Running scenarios

`triphibian-lab` runs a scenario without graphics and writes one CSV row per step.

```sh
cargo run -p triphibian-lab -- ramp --out ramp.csv
cargo run -p triphibian-lab -- tumble --engine mini --seconds 8 --out tumble.csv
cargo run -p triphibian-lab -- float-calm --engine mini --seconds 8 --out float.csv
cargo run -p triphibian-lab -- --help
```

## Checks on the simulator

`cargo test -p triphibian-sim -- --nocapture --test-threads=1`

| Check | Result |
|---|---|
| free fall | about 1 cm from theory after 2 s |
| collision between two vehicles | momentum unchanged |
| box sliding on flat ground over 100 m of chunk seams | height within 0.12 mm |
| hull hitting the ground at 150 m/s | does not pass through |
| same controls twice | bit-identical |

A body that has just been put down takes about 20 ms to develop its full friction.
