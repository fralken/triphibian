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

## A physics engine in small: `miniphysics`

About 300 lines that move boxes and keep them out of planes. The game does not use them.

**Integration** is semi-implicit Euler: update velocities from forces, then positions from the new
velocities. It costs as little as the plain method, and in orbits and springs the energy stays bounded instead of growing.

**Rotation** adds the inertia tensor, which differs from axis to axis, and the gyroscopic term
`-ω × Iω`. That term makes a box spinning about its middle axis flip over and over. Stepped
explicitly it gains energy until it blows up; here it is solved implicitly, with one step of
Newton's method.

**Contacts** are solved by sequential impulses. Every corner below a plane gets an impulse that
stops its approach, then a friction impulse limited to `μ` times the normal one. Solving one
contact disturbs the others, so the passes are repeated. A small share of the penetration is
corrected each step.

It has no collisions between boxes, no memory of impulses from one step to the next, and no
continuous collision detection.

## Comparison with Rapier and theory

`cargo test -p triphibian-miniphysics -- --nocapture --test-threads=1`

| Scenario | Ours | Rapier | Theory |
|---|---|---|---|
| fall after 2 s | 19.66 m | 19.63 m | 19.62 m |
| on a 20° slope, μ = 0.5, moved in 3 s | 0.2 mm | 0.1 mm | 0 |
| on a 35° slope, acceleration | 1.6088 m/s² | 1.6088 m/s² | 1.6088 m/s² |
| dropped box, resting height | 0.3495 m | 0.3499 m | 0.35 m |
| flipping box, momentum error after 8 s | 3.1 % | 0.4 % | 0 |
| flipping box, energy change after 8 s | -5.6 % | 0.000003 % | 0 |

The last row is the clearest difference. Our implicit step is stable but drains energy when the
spin axis moves fast. An implicit midpoint step would keep it, and would be a good exercise.

## Running scenarios

`triphibian-lab` runs a scenario without graphics and writes one CSV row per step.

```sh
cargo run -p triphibian-lab -- ramp --out ramp.csv
cargo run -p triphibian-lab -- tumble --engine mini --seconds 8 --out tumble.csv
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
