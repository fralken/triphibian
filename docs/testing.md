# Tests and reference results

`scripts/check.sh` runs everything a change must pass: formatting, clippy with warnings as errors,
and `cargo test --workspace`. This page says what the tests are for, and how to change them when
the physics changes on purpose.

## Where the tests are

| Kind | Where | What it protects |
|---|---|---|
| Unit tests | next to the code, in `mod tests` | one function or model at a time |
| Scenario tests | `crates/sim/tests/` | a vehicle on a world: a car climbs a ramp, a plane stalls near the speed the formula gives, a boat does not capsize at full helm in waves, a seaplane takes off and lands among them, a jet stays within its loads at every speed and folds its wheels, a helicopter let go stays over its spot and a simulated pilot holds it there with keys, an amphibious car goes into the sea and comes back up the beach, a car and a van go round the circuit without leaving the asphalt, a harder crash leaves a deeper dent, a pole bends the wing it meets and ordinary use bends nothing; a vehicle file with a wrong value is refused, in the same words for every kind |
| Comparisons | `crates/miniphysics/tests/` | the [small models](physics.md#comparison-with-theory-rapier-and-the-game) against theory, Rapier and the simulator of the game |
| Property tests | `crates/sim/src/forces/tyre.rs`, `crates/sim/tests/properties.rs`, `crates/environment/src/road.rs`, `crates/environment/tests/properties.rs` | laws that hold for any input, tried on random ones |
| Reference results | `crates/lab/tests/reference.rs` | the whole behaviour of every `lab` scenario, so that nothing moves by accident |
| Timing tests | `a_car_step_is_cheap`, `a_plane_step_is_cheap`, `ten_kilometres_of_terrain_load_without_stutters` | the budgets below that the frame depends on |
| Benchmarks | `crates/*/benches/`, run by `cargo bench` | what the budgets are measured with |

## What is drawn and heard

The shaders cannot run in a test, so the rules they follow are tested in Rust: a copy of the sum of
the waves, in `f32`, agrees with `water_level` within 1 cm at the start and 1000 km away; ripples
do not jump when the drawing origin moves; the floor only gets darker with depth. Wake, spray and
sound are tested as functions of the state (ages and limits, how many drops or sparks, how loud), not as
pictures. Dents are tested on the corners: nothing moves without a dent, a corner on a node moves as the node, and
parts that touch still do. One blow that bends a part must be heard as one crunch, as loud at any frame rate. How they look and sound is judged by hand. Four ignored tests write the sounds of the boat,
of the jet, of the helicopter and of a few crashes to a file to listen to:

```sh
SAMPLE=/tmp/boat.wav cargo test --release -p triphibian-game -- sample_of_a_boat --ignored
SAMPLE=/tmp/jet.wav cargo test --release -p triphibian-game -- sample_of_a_jet --ignored
SAMPLE=/tmp/helicopter.wav cargo test --release -p triphibian-game -- sample_of_a_helicopter --ignored
SAMPLE=/tmp/crash.wav cargo test --release -p triphibian-game -- sample_of_accidents --ignored
```

## Menu, instruments and panel

They are tested in an app without a window: keys are sent as Bevy would send them, and what follows is read from the
resources. Every shipped vehicle is put in every shipped world and must start or be refused with a reason; a refused choice
leaves the session as it was; the coordinates on the screen lead back to the same place. What the instruments say is a function
of the simulation (`hud/readings.rs`), tested for each kind of vehicle.

Every number of every file is written back unchanged by the panel and must give the same vehicle. The editor changes every row of
every shipped file: that line alone may differ, and no comment may be lost or leave its column. In
`crates/sim/tests`, every shipped vehicle is replaced by itself while it moves and must go on as if nothing had happened, within 1 cm after 4 s.

One test reads the sources of the game: a system in `Startup`, or a `Local` that is not in its list, would show only when somebody
changes the session ([interface.md](interface.md#sessions)). How it all looks is judged by hand; `--open menu` and `--open parameters` with
`--screenshot` take the pictures.

## Editor

Most of it is tested without a window, on copies of the shipped files in a temporary folder: undo, saving, what is refused, copying and removing. `egui` is
run without a screen too, and its buttons are pressed where their text is drawn. What is about the mouse goes through presses and releases as they come from the
system, on the map, on the course and on the vehicle. Everything that is drawn of every shipped vehicle must be found by a click and have fields. The rules for
[new vehicles](editor.md#a-new-vehicle) are applied to every shipped one at the edges of their limits, and what comes out must stand or float upright.

`--screenshot` of the editor takes a picture of its window.

## Files

The shipped files are data, but they are tested like code: all of them must be read without a
complaint, `endless` must list every key at its default, and random worlds
within the limits must have no walls and a dry, level start. For each kind of file a list of mistakes is
tried, and the message must name the key. Tests also drive the van and the off-roader, fly the biplane and
take the trawler out in big waves, fly the seaplane, the jet and the helicopter on floats, swim with the amphibious car, and drive the slalom both weaving and straight on.
The yard must stand for as long as nobody touches it, be knocked over, and stand again after `R`. On the water, things must lie as deep as their mass says,
buoys come back after each hull that can hit them, and the boat and the amphibious car get off the ramp upright.
The roads must be drawn where the grip changes, face up, with kerbs only in the bends.
How a new vehicle or world looks and drives is judged by hand.

## Reference results

The `lab` has a scenario for every situation the vehicles have been tuned on (free fall, slope,
tumble, ramp, five of the car, take-off and glide of the plane, take-off of the seaplane and of the jet, a climb and a stop of the helicopter, a box floating on a calm sea and on
waves, a run, a turn and a run over waves of the boat), and three crashes of the car with bodywork
that dents: into a wall, into a pole and on its roof. In all the others the hull is rigid, and in all of them so are the parts. A test drives vehicles with and without [parts that
bend](bodywork.md#parts-that-bend): as long as nothing is hit the paths must be the same to the bit.
`crates/lab/reference/` keeps one CSV for each scenario and engine that can run it, 25 in all,
recorded with the standard vehicles.

`cargo test -p triphibian-lab --test reference` runs every scenario again and compares it with its
file, column by column. A value may differ by `1e-6` plus `1e-6` of the reference value. That is
far below what a change to a tuning constant causes (a friction coefficient changed by 0.01 moves a
box by millimetres within a second), and above the last digits that another compiler or processor
might change. The failure names the scenario, the time, the column and both values.

Each file lasts as long as its manoeuvre does (`Scenario::reference_seconds`) and keeps one sample
in 60, which is a quarter of a second. Values are written in full, so a run on the same binary and
machine gives the same bits: a test checks this on three scenarios.

### When the result changes on purpose

A change to a tyre, a wing, the suspension or the solver will fail this test, and that is its job.
Decide whether the new behaviour is the one meant, then:

```sh
TRIPHIBIAN_UPDATE_REFERENCE=1 cargo test -p triphibian-lab --test reference
git diff crates/lab/reference
```

Read the difference before committing it: the files are the record of what the vehicles did. A new
scenario or engine gets its file the same way, and a file with no scenario fails a test.

The files are in `.gitignore`'s exception list because CSV output of the `lab` is otherwise
ignored.

### Limits

The references were made on one machine. The physics has not been run on another platform, so
whether the tolerance is enough there is not known; if it is not, regenerate the files there and
look at how far they move before widening it.

## Benchmarks and budgets

`cargo bench -p triphibian-sim` and `cargo bench -p triphibian-environment` measure, with
`criterion`, what the game spends its time on. `scripts/check.sh` also runs each benchmark once in
test mode (`cargo test --workspace --benches`), so that they keep compiling and running; that
measures nothing.

Measured on an Intel i9-8950HK laptop, release profile, seed 42, with the machine doing other
things. The spread of one run is wide (the interval of the finest tile below was 30 to 38 ms), so a
difference under about a third is noise on this machine.

| What | Measured | Budget | Guard |
|---|---|---|---|
| One physics step, car, terrain colliders included | 45 µs | 1 ms | `a_car_step_is_cheap` fails above the budget |
| One physics step, car with bodywork that dents and parts that bend | 0.21 ms | 0.4 ms | by hand |
| The same car lying on its roof | 0.5 ms | 1 ms | by hand |
| One physics step, plane, the same | 63 µs | 1 ms | `a_plane_step_is_cheap` |
| One physics step, helicopter, rigid | 10 to 20 µs, 0.19 ms with bodywork | 0.1 ms, 0.4 ms with bodywork | `a_step_is_cheap` for the rigid one; the other by hand |
| One physics step, car afloat on waves | 114 µs | 1 ms | by hand |
| One physics step, boat at full throttle on waves | 145 µs | 1 ms | by hand |
| One physics step, seaplane, floats and fuselage in the water | 56 µs, 0.25 ms with bodywork | 0.2 ms, 0.5 ms with bodywork | by hand, not in `cargo bench` |
| One physics step, car standing among 200 things that can move | 46 µs at rest, 0.44 ms if all are kept awake | 1 ms | by hand |
| One physics step, boat among 200 things afloat | 0.65 to 0.95 ms | 1 ms | by hand |
| Slowest step while crossing new ground (10 km at 200 km/h) | 5 to 6 ms on a quiet machine | 25 ms | `ten_kilometres_of_terrain_load_without_stutters` |
| Height of the world at one point | 1.9 µs | 4 µs | by hand |
| One finest tile (129 by 129 points: heights, normals, materials) | 34 ms | 70 ms | by hand |
| One coarse tile (65 by 65 points) | 8 ms | 16 ms | by hand |
| Another session, generated world | 0.14 s | none set: the game waits anyway | by hand |
| A vehicle replaced while it moves | under 0.5 ms | 1 ms | by hand |
| Parameters panel, in a frame of some 11 ms | no measurable difference, open or closed | 0.6 ms | by hand |

**Where the budgets come from.** The physics runs four steps of 1/240 s in each frame of a 60 Hz
game, so one step must stay well under 1 ms to leave most of the frame to drawing: that is the
1 ms of the plan, and the measure is about twenty times below it. A single step in the loading of
terrain must not take a frame, hence the 25 ms of the stutter test, which allows for a busy
machine. Tiles are built on background threads and never take frame time, so their budgets are not
derived from the frame: they are twice the measure, a guard against a slowdown of the noise or of
the generator and nothing more. Redo the measure, and say so here, when the machine or the
generator changes.

The benchmarks give the time of a second of simulation (240 steps), so divide by 240 for a step.
They start from rest on the home airstrip, with the first terrain loaded; the car has full
throttle and the plane flies at 45 m/s, 300 m up. Only the mean is measured. The slowest step is
what a player feels, and the stutter test is what watches it.

To see what a change does, on one machine:

```sh
cargo bench -p triphibian-sim -- --save-baseline before
# change the code
cargo bench -p triphibian-sim -- --baseline before
```

### Timing tests and noise

A timing test fails when the machine is busy, not only when the code is slow. The two step tests
average over 2400 steps with a limit twenty times above the measure, which noise cannot reach. The
stutter test looks at the slowest of 43 000 steps, which a program taking the core for a moment can
make ten times worse than usual, so it repeats the traverse up to three times and fails only if none
stays under the limit: a slowdown of the code shows every time, an accident of scheduling does not.
When adding a timing test, average over many steps, or repeat it in the same way.

## Property tests

An example test pins one case. A property test says what must hold for every case and lets
`proptest` look for a counter-example: it draws random inputs (256 by default), and when one fails
it shrinks it to a small one. They are for the laws a model cannot break whatever its tuning.

| Where | Law |
|---|---|
| Tyre (`forces/tyre.rs`) | the push along and across together never exceeds load times friction; the deflection stays within what the tyre holds; a tyre dragged sideways pushes back; a tyre that does not move does not push; the grip curve is odd, at most 1, and rises up to its peak |
| Lifting strip (`tests/properties.rs`) | lift and drag are finite, drag is never below its base, lift stays inside the curve; a symmetric strip gives opposite lift and equal drag for opposite angles; lift rises with the angle while the flow is attached; the force grows with the density and with the square of the speed (on a hull so heavy that the limit for stiff forces does not act); in a dense fluid a strip cannot change the velocity of a light hull by more than half the speed of the flow in one step; a wind is the same as moving through still air |
| Free box | momentum is kept to a part in a billion (it came out exact in every box tried); angular momentum and energy within 2 % |
| Road (`environment/src/road.rs`) | on roads of random points, pieces meet without a jump in place or direction, and a place is on the road exactly when it is not farther from its middle than half the width |
| World (`environment/tests/properties.rs`) | a seed gives the same ground every time; heights are finite and in a sane range, out to a million metres; no jumps anywhere, in particular where a coordinate changes sign; there is water exactly where the ground is below the surface, calm or with waves; a point is in water exactly when it is under the surface over such a place; a tile holds the heights the world gives, bit for bit; its normals are unit vectors pointing up; the grid a tile borrows from its parent is the parent's own |

Where a bound comes from a measurement and not from the law, the test says so beside it, with what
was measured: 2 % for the box is a little over twice the largest drift in 4000 random boxes for
two seconds (0.9 % of the angular momentum, 0.4 % of the energy), because Rapier does not keep
those two exactly while a box tumbles. The bounds on the height of the ground and on a step of a
millimetre are likewise far outside the 800 000 places over 40 seeds that were measured. They are
there to catch a value that goes wrong, not to describe the terrain.

**A property fails.** The inputs are random on every run, so a failure on a change that seems
unrelated is a counter-example the last run did not draw, not a flaky test. `proptest` writes it to
a `.proptest-regressions` file (`proptest-regressions/<module>.txt` beside `src` for a test inside
a crate, `tests/<name>.proptest-regressions` for a test in `tests/`) and tries it first on every
later run. Fix the code, and commit that file with the fix. `PROPTEST_CASES=5000 cargo test` looks
harder.

The tile tests run 24 cases, not 256, because sampling a tile takes some milliseconds.

