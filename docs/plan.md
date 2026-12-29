# Work plan

What the project is for, how it is built, what is done and what could come next. A milestone that has
been chosen is planned here in enough detail to be carried out without redesigning it. How each part works is in its own
page, and why it was made so in [decisions/](decisions/); this page only points there.

## Purpose

An educational project of production quality: to understand in depth how a simulator of vehicles on
**land, in the air and on water** works, on a random world without edges. The name means "able to
operate on land, on water and in the air".

It is a **sandbox**: features are built and tried here, and games are separate projects that take over the ideas, the
choices and, where it helps, a copy of the code. So there are no goals of play here, such as races, deliveries or scores,
and the program need not become a library.

| Topic | Choice |
|---|---|
| Physics core | Rapier, plus a tiny core of our own as an exercise (`miniphysics`) |
| Force models | ours: tyres, suspension, drivetrain, lifting surfaces, propellers, water |
| Engine | Bevy, for presentation only; physics and world are libraries that do not know it |
| Vehicles | car, airplane, helicopter, boat; each a pair of text files in `assets/vehicles` |
| World | ours: infinite, made from a seed and a text file, reproducible, with sea; or a flat course |
| Handling | lively rather than strictly realistic |
| Looks | clean, simple shapes in good light rather than photorealism |

The architecture, the three interfaces that hold it together and the conventions are in
[architecture.md](architecture.md). The rule that has kept it simple: **a new medium or vehicle adds
modules and data; it does not change the force models that exist.**

## Milestones

| | Milestone | State | Read |
|---|---|---|---|
| M0 | Scaffolding | done | [README](../README.md) |
| M1 | Trial of Rapier | done | [rapier-spike.md](rapier-spike.md) |
| M2 | Physics basics | done | [physics.md](physics.md) |
| M3 | Car | done | [car.md](car.md) |
| M4 | Infinite world | done | [world.md](world.md) |
| M5 | Airplane, terrain detail, cloud shadows | done | [airplane.md](airplane.md), [graphics-notes.md](graphics-notes.md) |
| M7 | Consolidation | done | [testing.md](testing.md) |
| M8 | Water and boat | done | [water.md](water.md), [boat.md](boat.md) |
| M10 | Vehicles and worlds from files | done | [assets.md](assets.md) |
| M6 | Bodywork that deforms | done | [bodywork.md](bodywork.md) |
| M9a | Seaplane and amphibious car | done | [airplane.md](airplane.md#on-floats), [car.md](car.md#a-car-that-swims) |
| M9b | Jet | done | [airplane.md](airplane.md#a-jet) |
| M9c | Helicopter | done | [helicopter.md](helicopter.md) |
| M11 | User interface | done | [interface.md](interface.md) |
| M14 | Parts that hit and bend | in progress | [below](#m14-parts-that-hit-and-bend) |
| M12 | Editor of vehicles and worlds | after M14 | [below](#m12-editor-of-vehicles-and-worlds) |
| M13 | Objects that move | after M12 | [below](#m13-objects-that-move) |
| M9 | More extensions | not planned yet | [below](#m9-extensions-to-choose-from) |

M6 was put off until after M8: water needed only the three interfaces, and the reference results of M7 are
what M6 was checked against. M10 came before M6 because M6 bends the parts that are drawn: with those as
data, that was written once for every vehicle. M14 comes before M12 and M13: objects that move are worth more when all of a
vehicle can hit them. The numbers were kept.

### What each one gave

- **M0 to M2.** The workspace, `scripts/check.sh`, the answers about Rapier (soft bodies do not collide with
  heightfields, so the ground is made of triangle meshes), the simulation loop, the `Environment`,
  `Ground` and `Body` interfaces, the `lab`, and `miniphysics` compared with Rapier.
- **M3.** Suspension on rays, tyres with slip, load and a friction circle, engine, gearbox, brakes, driver
  aids that can be turned off, keyboard and gamepad, skid marks, smoke, dust, sound.
- **M4.** Seeded noise, regions, airstrips, coasts and sea floor, a quadtree of tiles, colliders around the
  vehicles, a floating origin, sky and time of day.
- **M5.** Strips of wing with stall, control surfaces, propeller, landing gear, wind, instruments, trails and mist;
  tiles that slide between levels, shadows of the clouds; a camera that can look round the vehicle.
- **M7.** Reference results for every scenario, benchmarks with budgets, property tests, a review of the
  interfaces before water.
- **M8.** Waves as a function of place and time, hulls that float in cells, forces on the faces of a hull, an
  outboard engine, vehicles that stay in the water until `T` takes them to land; the sea as drawn, wake,
  spray, foam, sound; clouds lit by the sun.
- **M10.** Two text files for each vehicle and world, one for the physics and one for the look; parts made of
  basic shapes; a van, an off-roader, a biplane, a trawler, three generated worlds and a slalom made of files alone.
- **M6.** A rigid core in a shell of springs that takes dents, the same handling to the centimetre, crashes that
  grow with the speed; dents as drawn, a report of what the hull hits, sparks, dust, crunch and scrape.
- **M9a.** Kinds of vehicle that take parts of another: floats with a step and rudders in the water for a plane, a
  propeller for a car, with no mode to change; the game asks what a vehicle has and not what it is called.
- **M9b.** Another engine for a plane, an aid that turns the stick into a rate of turning, an air brake, wheels that fold by
  themselves; no ground built for a vehicle high above it; ground drawn further from high up. The tiles kept up at 750 km/h as they were.
- **M9c.** A fourth kind of vehicle; a rotor as a disc, with ground effect and a descent without an engine that follows by itself; an aid that
  stops over the spot when the keys are let go, chosen by giving a simulated pilot four levels of help. A larger one on floats.
- **M11.** A menu for vehicle, world and conditions, and sessions that are built again without starting the program anew; starting from a
  place found while driving; instruments that are drawn, with a compass, the place and the hour; a panel that changes any number of a
  vehicle while it moves, each with its name, unit and explanation.

## M14. Parts that hit and bend

**Aim.** What is drawn on a vehicle hits what it meets. Wheels, legs of the landing gear, wings and tail bend about the point where they
are fixed, and stay bent in the physics and so in the drawing: a bent wing rolls the plane, a wheel out of line pulls the car aside.

**Before.** Wings, tail, floats, skids, boom and main rotor collide as rigid boxes of the hull. Wheels only feel the ground under them, by a
ray. Propeller, outboard and tail rotor touch nothing. Nose and tail of the hull are dented by a soft shell ([decision 0016](decisions/0016-rigid-core-in-a-shell.md)).

**What a trial showed.** A gentle contact is left to Rapier. One that closes faster than the attachment can stop in one step is taken away from
the solver: the part turns about its attachment until it is out of the way, and the hull gets the force `strength / arm`, constant while it yields.

| Trial | Before | Hits, does not bend | Hits and bends |
|---|---|---|---|
| pole 3 m out on the wing, 30 m/s | 162 g | 162 g | 9 g, wing 37 degrees back |
| post at a main wheel of the plane, 15 m/s | passes through | 162 g | 3 g, leg 66 degrees back |
| post of 35 cm at a front wheel of the car, 10 m/s | climbed | 233 g | 3 g, wheel 41 degrees back |
| kerb up to 25 cm | climbed | the same | the same |

Without contact 20 s of driving are the same to the bit (within 1e-9 m with an outboard: Rapier rounds the centre of mass of a body with
one more collider otherwise), and the cost of a step is within the noise. Hitting without bending is not worth having by itself.

| Topic | Decision | Why |
|---|---|---|
| Method | attachments that yield, no further bodies and no joints | the handling stays the same to the bit; no mass to share out |
| What bends | wheels of cars, legs of gear, each half of the wing, each half of the tailplane, the fin | one attachment each |
| What gives way and does not stay bent | propeller, outboard, tail rotor: past three times the weight of the vehicle they let through what they hit | rigid, a propeller that brushed the ground shook the plane with 50 to 70 g; now 7 to 10 g |
| What only hits | floats, skids, boom, main rotor | they stay as they are |
| Propeller and outboard | what pushes them towards the hull they are in front of, or behind, is left to the hull | a rigid propeller would stop the core before the nose is dented |
| Legs of floats and skids | touch nothing | whatever could reach them meets a float, a skid or the cabin |
| Wheels and ground | wheels do not collide with terrain at all: its colliders have a group of their own | they caught on the seams between tiles, and the springs carry them already |
| Wheels and obstacles | a contact counts only if it reaches the height of the hub, within a tenth of the radius, does not point up along the strut by more than 0.2, and the wheel is not already deep in the obstacle | lower things are climbed as before; a wheel half way up a kerb is not hit by it |
| Continuous detection | refused to these parts | Rapier holds back the core and not the shell, and the two jerk: false peaks of 20 to 30 g |
| At the end of the bend | the part goes on pushing with the same force and stops nothing more | a rigid stop gives hundreds of g. A thin post then goes through a wheel bent all the way: the price until parts can come off |
| Pushed end on | the arm counts as at least half the distance from the attachment | a leg lying flat was as stiff as a rod: 23 g; now 6 g |
| Bent wheels | they stand on the ground by their true lowest point, and the spring works by how far the hull sinks | measured along a slanting strut, a wheel sank a quarter of its radius into the ground |
| When | as the shell: only if asked for. The game asks, tests and `lab` stay rigid, `--rigid` turns both off | no reference moves |
| Numbers | optional table `[attachments]` with `wheels`, `wing`, `tail`, in N m; the most they bend is a constant: wheels 40 degrees, legs 80, wing and tail 90 | a new key changes nothing by default |
| Repair | `R` straightens, `T` does not; a change in the parameters panel straightens | as for dents |

**No reference of the lab and no pinned value may change.** Commits when asked for.

1. **The physics** (done). `crates/sim/src/attachment.rs`; mounts, strips, wheels and parts know which attachment they hang on; `WheelTelemetry` gives the bent hub
   and strut; `Simulation::bends`; `repair` straightens, `replace` starts straight, `take_impacts` tells of yielding contacts too.
   Tests: the table above as bounds; the same path without contact; the same twice; a wing tip that touches; a hard landing.
2. **The files** (done). `[attachments]`, the width of a wheel, the radius of propeller and tail rotor; explanations in `assets/docs/parameters.toml`; values in the shipped files.
   Tests: every shipped vehicle is driven, flown or sailed, and lands hard, without bending.
3. **The drawing** (done). Strips of one attachment hang on one entity at its pivot; the middle piece over the cabin stays on the hull; wheels and struts follow the bent hub.
   Parts with `mount = "wing"`, such as the struts of the biplane, bend with the wing; vapour and trails start from where it is.
   The game asks for vehicles that bend. **Stop and let the user try**: the strengths are a matter of taste.
4. **Effects** (done). Sparks and scrapes come from `take_impacts`. A part that yields pushes too little for a crunch, so it is heard by
   the work that bends it, for each newton of weight: strong at first and then fading, so one blow is one crunch, and a part dragged along makes none.
5. **Documents.** `bodywork.md`, `car.md`, `airplane.md`, `assets.md`, `architecture.md`, `testing.md`, `rapier-spike.md`, decision 0021; this section to one line.

**Stop and go back to planning** if the path without contact is not the same but for rounding, if a reference moves, or if a sound vehicle bends in ordinary use.
Not included: parts that come off, blades that break, floats and skids that bend, a cabin that dents.

## M12. Editor of vehicles and worlds

**Aim.** Make and change vehicles, generated worlds and flat worlds on the screen, and try them at once. The result is the
same pair of text files described in [assets.md](assets.md): what the editor writes can be changed by hand, and the other way round.

**Today.** The files are read and checked, never written. The checks already say which key is wrong, so the editor can show the same messages.
The [parameters panel](interface.md#the-parameters-panel) changes the numbers of a vehicle in the running game, with names, units and explanations;
a [session](interface.md#sessions) can be built again in 0.13 s, and a vehicle replaced while it moves.

**To include**
- **Vehicles:** the numbers of the physics and the parts of the look, with the vehicle in view and rebuilt at each change.
- **Generated worlds:** the numbers of the land, colours and conditions, with a map like that of `examples/map.rs`.
- **Flat worlds:** patches, obstacles and the start placed with the mouse. Bevy has a gizmo to move and turn things.
- Start from an existing file, save under another name, undo.

The fields are drawn with `egui`, like the parameters panel; menus and instruments stay with Bevy ([decision 0020](decisions/0020-menu-instruments-and-panel.md)).

**To decide, with a trial**
- How to write a file without losing its comments, for which `toml_edit` is a candidate.
- Whether the fields are listed by hand or follow from the structures that read the files, so that a new key appears by itself.
- Whether it is a mode of the same program (likely) or a program of its own.
- Whether the headings in the files of flat worlds follow the compass, like those on the screen; today they count to the left.

**Order.** Worlds from numbers first, being the simplest, then flat worlds, then vehicles.

## M13. Objects that move

**Aim.** Things in the world that have mass: they are pushed, knocked over, roll, fall and float. They can be placed in flat
worlds and in generated ones.

**Today.** `Simulation::add_obstacle` adds boxes that never move, and only flat worlds have them.

**To include**
- Boxes, cylinders and spheres with a mass, a surface and a colour, described in the file of the world: crates, barrels, cones, balls.
- Floating, with the model of hulls that vehicles use.
- Dents, sparks and sounds of a vehicle that hits them, as with fixed obstacles.
- Placing them in the editor.

**To decide, with a trial**
- **Ground far from the vehicle.** The ground is solid only around vehicles, so an object left behind would fall through it.
  Either it is held still while there is no ground under it, or it has ground of its own.
- **Generated worlds.** Objects placed one by one near the start, or scattered from the seed as the airstrips are.
- **How many.** A step has to stay under 1 ms; objects at rest should cost almost nothing.
- **Same input, same path.** It has to stay true with objects that touch each other.

## M9. Extensions to choose from

- **Vehicles:** a flying boat with one central hull; for the helicopter, loads on a rope and dust under the rotor.
- **Bodywork:** parts that come off, which needs meshes that can split; a cabin that dents; floats and skids that bend.
- **World:** lakes, rivers and roads (rivers and roads are hard in a world without edges), gusts, earthquakes.
- **Several vehicles** at once, and several players.
- **Watching:** replay, with a second vehicle that repeats an earlier drive, replay cameras, slow motion, photo mode.
- **Sea:** foam on the crests, waves bent by the wake, refraction, a view from under water.
- **Clouds:** an effect when crossing the layer, breaking the 4 km repeat.
- **Learning:** soft bodies in `miniphysics` (a few points with XPBD constraints), compared with Rapier.

## Small things left open

- No scenario of the lab drives on the generated world, or in the wind.
- No plane with both wheels and floats has been tuned.
- The instruments and sound of the amphibious car change at once: wheels that touch and leave the bottom in the
  shallows could make them flicker.
- The helicopter afloat drifts at 0.5 m/s, pushed by its tail rotor, and its rotor turns on unharmed after it has turned over.

## Quality

- `#![forbid(unsafe_code)]` and warnings for missing documentation in the libraries; clippy with
  warnings as errors; `scripts/check.sh` runs formatting, lints, tests and one round of the benchmarks.
- Each part has unit tests, laws checked on random input where there is one, and a reference result for
  each scenario ([testing.md](testing.md)).
- The same input on the same seed gives the same path, to the bit, on the same machine and build.
- A step of physics takes under 1 ms, and the game keeps 60 frames a second while ground is loading.
- Driving, flying, sailing, looks and sound are judged by hand at the end of each milestone.

```sh
sh scripts/check.sh
cargo run -p triphibian-lab -- <scenario> --out run.csv
cargo run --release -p triphibian-game -- --seed 42
```

## How a milestone is planned

What has worked so far:

- Try the uncertain part first, in throw-away code, and put what was measured in the plan.
- Write down the decisions with their reasons, then steps that name files and end with tests.
- Say where to stop and ask: matters of taste, or a result that contradicts the plan.
- Finish with the documents and a decision record, and shorten the plan of the milestone to a line here.
