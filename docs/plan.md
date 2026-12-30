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
| M14 | Parts that hit and bend | done | [bodywork.md](bodywork.md#parts-that-bend) |
| M12 | Editor of vehicles and worlds | in progress | [below](#m12-editor-of-vehicles-and-worlds) |
| M13 | Objects that move | after M12 | [below](#m13-objects-that-move) |
| M9 | More extensions | not planned yet | [below](#m9-extensions-to-choose-from) |

M6 was put off until after M8: water needed only the three interfaces, and the reference results of M7 are
what M6 was checked against. M10 came before M6 because M6 bends the parts that are drawn: with those as
data, that was written once for every vehicle. M14 came before M12 and M13: objects that move are worth more when all of a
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
- **M14.** Wheels, wings and tail that hit what they meet and bend where they are fixed, with no bodies of their own; a bent wing that rolls the
  plane by itself; the same path to the bit as long as nothing is hit; the sound of what bends.

## M12. Editor of vehicles and worlds

**Aim.** A second program, `editor`, that opens or makes a vehicle, a generated world or a flat world, changes it on the
screen, tries it in the game, and saves the same pair of text files described in [assets.md](assets.md): what it writes can be changed by hand, and
the other way round.

**Before.** The files are read and checked, never written. The [parameters panel](interface.md#the-parameters-panel) changes the numbers of a vehicle
in the running game, with names, units and explanations; a [session](interface.md#sessions) can be built again in 0.13 s.

**What a trial showed**

| Question | Answer |
|---|---|
| Saving without losing comments | `toml_edit` gives all 36 shipped files back byte for byte. Each of their 4390 values was changed alone: always one line changed and no comment was lost |
| Adding and removing | a comment about all patches hangs on the first of them, and was lost or doubled with it; the rule below solves it |
| A second program that draws with the code of the game | works, with the crate as a library and hardly a change in the game |
| Speed | a changed number is applied in 0.6 to 2.8 ms; a flat world is built again when the mouse lets go, with no frame over 30 ms |
| Map of a generated world | 0.3 s for a coarse picture, 2 s for a good one, 5 s for the finest, while the window stays at 60 frames a second |
| Mistakes | the checks of the files say what is wrong, beside the field, and the picture keeps the last good version |

| Topic | Decision | Why |
|---|---|---|
| Programs | one library, whose modules stay private, and two programs that call it: the game, which `cargo run` still starts, and the editor | the same drawing, and the compiler still tells what nobody uses |
| What is edited | the text itself. What is drawn is read from it by the code that reads files | one way to read, and what is seen is what will be saved |
| Comments above a table | what stands above the last empty line belongs to the place and stays there; the lines that touch the table go with it, and a copy does not repeat them | found with the shipped files |
| Undo | the two texts before each change, in one history; a whole drag of the mouse is one step | files are small, and nothing can be forgotten |
| Fields | they follow the file, as in the parameters panel. Generated worlds and looks of worlds are laid over the shipped `endless`, which lists every key; a key is written only once it is changed | nothing is listed twice, and a new key appears by itself |
| Explanations | data in `assets/docs/`, one file for each kind of file: `parameters.toml` stays, new `world.toml`, `world-look.toml`, `vehicle-look.toml`, about 130 texts. They also give the words to choose from (`one_of`) and the value of a key that is not in the file (`usual`) | the same key means different things in different files |
| New | a generated world is a file with its kind alone; a flat one is a meadow with a start; a vehicle begins from any of the shipped ones and asks for the sizes of its hull and its mass, and the other numbers follow (`editor/proportions.rs`) | a world may leave everything out, a vehicle hardly anything. Beginning from any vehicle also gives floats, wheels or a jet without asking for them |
| Saving | only what the checks accept; it asks before writing over another file, or over one that has changed on disk since; written beside and then renamed | nobody loses work |
| Trying | the pair goes to a temporary folder and the game starts on it, without saving | it is tried with its real controls |
| Headings in flat worlds | those of the compass, 90 for east, as on the screen and in `--at`; the shipped files have only 0 and 180, so no number changes | today they count to the left |
| Screen | fields on the left with a camera of their own, the picture in the rest | otherwise the vehicle is not in the middle |

**No reference of the lab may change.** Commits when asked for.

1. **One library, two programs** (done). `lib.rs`, `game.rs`, `editor/`, `bin/editor.rs`, which only opens a window. `fields/` takes from `panel/` the
   rows, their explanations, letters and colours, and what keeps mouse and keys from the rest; keys outside any table go in one group.
2. **The document** (done). `editor/document.rs` (set, take out, copy, remove, move) and `editor/pair.rs` (open, undo, redo, save, save as); `files/library.rs` and
   `session.rs` read a vehicle or a world from texts.
   Tests: every shipped file unchanged by opening and writing; each value changed alone changes one line, keeps every comment and its column; the rule of the
   comments; undo; a refused file is not saved; one changed on disk is noticed.
3. **The window, and generated worlds** (done). List of files, *New*, *Save*, *Save as*, *Try in the game*, *Undo*, *Redo*, a question before closing with changes. The map: strips on
   other threads, coarse then finer; drag, wheel, place and height under the mouse, start, seed; *Try here*. `world.toml` and `world-look.toml`. **Stop and let the user try.**
4. **Flat worlds** (done). Seen from above, painted like the map rather than with the scene of the game: it follows every movement at once, and the game shows the rest. A click chooses an obstacle, a patch or the start; a drag moves it by half metres, with Shift it turns by 15 degrees; the edges of a patch can be dragged. *Copy*,
   *Remove*, *New box*, *New ramp*, *New patch*, order of the patches; a new name of obstacle gets a colour. *New* for the world itself. Headings of the compass.
   Tests: a drag changes one line; the obstacle under a point, also when turned or in a row; a heading of 90 looks east. **Stop and let the user try.**
5. **Vehicles** (done). The trial of *New* (done): numbers follow mass and sizes by a few rules, and the simulator drove, flew and sailed some 2000 vehicles of random sizes begun from the twelve shipped ones. Within 0.6 to
   1.6 times each size and a density up to 1.5 times higher or lower all kinds work; what drives or is a boat must also be at least 0.85 times as wide and not over 1.6 times as tall for its width, or it turns over.
   *New* allows only that much. The amphibious car hardly answers the helm afloat at speed, resized or as shipped. Then the vehicle on the proving ground, or at sea if it floats, with the camera of the game; its parts copied, removed, moved and added, the chosen one outlined; paints; *Add
   a part of another kind* for the optional tables. `vehicle-look.toml`. **Stop and let the user try.**
6. **Documents.** New `editor.md`; `assets.md`, `interface.md`, `architecture.md`, README with the options of the editor, decision 0022; this section to one line.

**Stop and go back to planning** if picture or speed of the game change after step 1, or if a file has to be written in a way that a person would not.
Not included: moving parts of a vehicle with the mouse, the ground of a generated world in 3D (it is tried in the game), several files at once.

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
- **World:** lakes and rivers (rivers are hard in a world without edges), gusts, earthquakes.
- **Flat worlds:** a paved circuit with bends, which needs patches that follow a line. Stretches of road in the generated
  worlds were tried and left out: they drive well, but a road that begins and ends in a meadow looks out of place there.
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
