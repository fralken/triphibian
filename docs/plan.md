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
| M11 | User interface | in progress: all but the documents done | [below](#m11-user-interface) |
| M12 | Editor of vehicles and worlds | after M11 | [below](#m12-editor-of-vehicles-and-worlds) |
| M13 | Objects that move | after M12 | [below](#m13-objects-that-move) |
| M9 | More extensions | not planned yet | [below](#m9-extensions-to-choose-from) |

M6 was put off until after M8: water needed only the three interfaces, and the reference results of M7 are
what M6 was checked against. M10 came before M6 because M6 bends the parts that are drawn: with those as
data, that was written once for every vehicle. The numbers were kept.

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

## M11. User interface

Vehicle, world and conditions are options of the command line, given to the plugins once: nothing can be changed without
starting again. The instruments are lines of text. There is no way to try another number while driving.

**Outcome.** Vehicle, world and conditions are chosen on the screen, in the running program. The instruments are drawn. A panel
changes any number of the vehicle while it moves. The project stays a sandbox: no goals, no scores.

### What the trials measured

| Question | Answer |
|---|---|
| Can a session be taken down and built again? | Yes. 0.13 s in the generated world, 0.07 s on flat ground; reading the files takes 1 to 14 ms |
| Is it the same as a fresh start? | The pictures agree but for clouds and propeller, which move, and **the legend of the arrows, which came back**: `hud::legend` acts only when `ShowArrows` changes |
| Does it leak? | 100 changes: same number of entities, meshes, materials and images; about 0.5 MB each, levelling off |
| Can a vehicle be replaced while it moves? | Yes, in 0.4 to 0.6 ms. Ten times in a second: car 0.6 m off after 4 s, plane 0, helicopter 0.8 m |
| Where does it hurt? | **The jet**: its engine starts again from idle (0.9 g, 40 m). The state of the force models must be handed over |
| Menu in Bevy, panel in `egui` | 0.55 ms and 0.27 ms per frame while shown |

### Decisions

| Topic | Decision | Why |
|---|---|---|
| Menu, pause, **all instruments** | Bevy: `bevy_ui`, `bevy_ui_widgets`, scenes with `bsn!` | our own look, gamepad; games made from this can copy it |
| Parameters panel, later the editor | `bevy_egui` 0.43, `default-features = false`, features `default_fonts`, `render` | many fields, a third of the code |
| Feathers | not used | made for editors, which `egui` covers |
| Session | a schedule `NewSession` runs every system that builds something, at the start and at each change. Before it, all that was drawn is despawned | the systems stay as they are, only their schedule changes |
| What is despawned | every root entity with `Transform`, `Node` or `AudioPlayer` | new code is right by default. The menu is built when it opens and gone before the change |
| State inside systems | `Kept<T>` in place of `Local<T>` where the value is about the session | it begins anew by itself |
| Vehicle only | a second schedule, `NewVehicle`, run at the end of `NewSession`: the drawn vehicle, its wake, trails and instruments | the panel must not build the world again |
| Refused choices | everything is read and checked **before** anything is taken down; the message is shown in the menu and the old session goes on | a wrong file must not end the game |
| Keys | `Esc` and `Start` open and close the menu. `Start` no longer pauses by itself; `P` still does. No other key | the user does not want more driving keys |
| While the menu is open | time stands still; vehicle, camera and one-key commands do not listen. Closing it always resumes | |
| Parameters panel | opened from the menu, closed with its own cross; the game runs. It takes the mouse when over it and the keyboard only while a number is typed. Mouse only | to drive and change at once |
| Its fields | made from the TOML table of the vehicle, not listed by hand; each change goes through `VehicleConfig::from_toml` | new keys appear by themselves; the checks and messages exist |
| Saving | not here: M12 | writing files with their comments is its subject |
| Program without options | opens with the menu over the usual car and world. With any option it starts as today | existing commands keep working |
| Options | they become the first values of the menu. New: `--open menu` or `--open parameters`, for screenshots | |
| Hour and place | shown in one line for every vehicle and world: `x 1240   z -3560   heading 312 deg   time 10:30   seed 42` | the user wants to note places to start from |
| Starting from a place found | menu row **Start at**: the usual place, or *here*, where the vehicle is now with its heading | no numbers to type, also with a gamepad: fly over the land, then start there with the car |
| Heading of `--at` | becomes that of the compass, clockwise from north, as the instruments write it. Today it is counted to the **left** of north, so 90 is west there and east on the screen | what is read on the screen must be usable as it is |
| Not included | sound volume, choice of keys, menu languages, preview of the vehicle in the menu, world parameters in the panel | later, if wanted |

### Steps

`sh scripts/check.sh` passes at the end of each; `git diff --stat -- crates/lab/reference` stays empty. Before step 1 keep a
copy of the release game, as the "before". Commits: after 1, 2, 3, 4 and 5 together, 6.

**1. Sessions (done).** New `crates/game/src/session.rs`. Nothing changes on the screen.
- `Choice { vehicle, world, seed, at, altitude, hour, wind, waves, rigid }`: strings and numbers, `None` meaning "as the file says".
  `load(&Choice, assets) -> Result<Loaded, String>` takes over that part of `main::play`, the check for open water included.
- `NewSession`, `NewVehicle`, `Kept<T>` (a `SystemParam`: `Local<(u32, T)>` and the number of the session), `change(world, Loaded)`.
- `change` resets `Physics`, `Scene`, `WorldLook`, `VehicleLook`, `TimeOfDay`, `Origin`, `Lights`, `Pedals`, `Stick`, `Orbit`; removes `Ground` and `Trails`;
  clears the messages `OriginMoved`; resumes `Time<Virtual>`. Not reset: `ShowArrows`, sound on or off, whether the help is shown.
- `add_systems(Startup, …)` becomes `NewSession` or `NewVehicle` in: `audio`, `camera`, `hud`, `effects/{particles,skid,trails,sparks,spray,vapour,wake}`,
  `world/{sky,clouds,water,flat,terrain}`, `view/mod`. `build.after(sky::build)` of the clouds stays.
- `Kept` in: `camera` (`chase`, `heading`, `blown`), `view/dents` (`shown`), `view/lights` (`last`), `view/propeller` (`shown`), `view/surfaces` (`open`), `input` (`line`, `turned_at`),
  `effects/{sparks,spray}` (`store`). The others stay `Local`: `muted`, `shifting`, `angle`, those of `screenshot`.
- `hud::legend` compares instead of asking `is_changed`; the same for the visibility of the help.

  Tests: `load` for every shipped vehicle in every shipped world gives a session or a message; a boat on flat ground is refused; `Kept` starts anew; a scan of the sources finds no
  `Startup` outside `session.rs` and no `Local<` outside a list. In a trial copy: ten different changes without errors, then 100 changes with constant counts, and pictures
  against a fresh start for car, plane, boat and helicopter.

**2. Menu (done).** New `crates/game/src/menu/{mod,widgets}.rs`.
- One screen: Resume; Vehicle; World; Seed; Start at; Hour; Wind; Waves; Height; **New session**; Parameters (hidden until step 5); Quit. A row is changed with left and right, the mouse, or the stick.
  Names come from `library::names`, made public. Choices take effect with New session. Rows that mean nothing (seed, wind, waves on flat ground) are dimmed and skipped.
- *Start at* has two or three values: usual place; here; the place given with `--at`, if there is one. *Here* is taken when the menu opens (x, z and heading of the vehicle) and written in the row with its numbers. Another world
  or seed puts the row back to the usual place, since the numbers would mean another spot. What floats still starts on the nearest open water. *Height* works with it: on the ground, or 100, 300, 800 or 2000 m up.
- `main::place` turns the heading of the compass into the yaw of the simulator (`-heading`), and its help says so; the inverse is `hud::bearing`. The headings in the examples of README and `docs/world.md` change sign, so that they lead where they do today. The headings in world files stay as they are, to the left, for the start as for the obstacles: M12 decides on them, with the editor.
- Hour, wind and waves show the values of the chosen world's file until touched.
- Navigation up and down is a list of our own, in order, not the automatic one: in a trial the focus strayed out of the menu.
- `menu_closed`, a run condition, on the readers of `input`, `reset_vehicle`, `look_round`, `toggle` of `hud`, `M` and `N`.
- `UiScale` follows the height of the window (1 at 720, the window it opens with, from 0.75 to 2).

  Tests, in an `App` without a window: `Esc` opens and stops time, and closes; down goes through all rows and round; `W` does not reach the vehicle; a refused choice keeps the session and shows the message;
  New session changes the vehicle; *here* starts within 1 m and 1 degree of where the vehicle stood, and another world or seed forgets it; the numbers on the screen given to `--at` lead to the same place and heading. Screenshots with `--open menu`, by day, at night, over snow, at 1280×720 and 2560×1440.
  **Stop and show the user**, who tries mouse, keyboard and a real gamepad.

**3. Instruments (done).** `hud.rs` becomes `hud/{mod,readings,instruments,help,arrows}.rs`; `help` and `arrows` are moved as they are. All of it is hidden while the menu is open.
- **Main dial**, bottom left: the speed as a large number, round it an arc with the engine speed from idle to maximum and its last tenth in red. The arc is a `ConicGradient` in a round `Node` with a dark disc over it.
- **Cells** beside it, a small label over a number, and **bars** for throttle or power. A dark, half transparent ground, so that they read over snow and sky.
- **Compass** for what flies: a strip that slides, with a mark for where the wind comes from. The heading stays written in degrees, as the user asked.
- **Hour and place**, top right, small, the same for all: x and z in whole metres, heading in degrees, hour and minutes, and the seed, without which the place means nothing. x grows to the east and z to the south, as in `--at` and on the map. They are the coordinates of the world, not those
  of the drawing, whose origin moves. The hour follows `TimeOfDay`, which stands still and only `N` moves on. The legend of the arrows moves below this line.
- `STALL` stays bottom right and red; `PAUSED` in the middle at the top.
- **Help**: a table of controls, keys and buttons, on the same ground as the instruments and in small letters, as the legend of the arrows.
- **`H`** goes through help and instruments, instruments, nothing, help. The legend goes with `F` alone.

  | Vehicle | Speed | Arc | Cells and bars |
  |---|---|---|---|
  | car | over the ground | rpm | gear, altitude |
  | plane, seaplane, jet | through the air | rpm | throttle bar, altitude, above ground, climb, angle of attack, g |
  | helicopter | over the ground | engine power | rotor %, altitude, above ground, climb |
  | boat, car afloat | over the ground | rpm | throttle bar, gear F or R |
  | all | | | x, z, heading, hour, seed (the line at the top right) |
  | all, when they matter | | | wind, waves |

  - What is shown is a pure function `readings(&Physics, &Scene) -> Readings`; drawing only copies it, writing a node only when its text changes. The amphibious car changes from one set to the other in the water, as today.
  - Nothing shown today is lost.

  Tests: `readings` for each kind, afloat and not; no "-0", also for x and z; 23:59 is followed by 00:00 and never by 24:00; the place is right after the origin has moved; the arc at idle and at maximum. Cost: at most 0.3 ms per frame more than the text of today, measured with `--no-vsync`.
  **Stop and show the user** pictures of the six kinds: this is a matter of taste.

**4. A vehicle replaced while it moves (done).** In `sim`, no Bevy.
- `ForceModel` gets `take_over(&mut self, before: &dyn ForceModel)`, which does nothing by default, beside `reset`. Implemented wherever there is a `reset`: a model that finds one of its own type copies the
  state it needs. Simpler than saving to numbers and loading them, and the types are checked.
- `Simulation::replace(id, VehicleSpec)`: add the new one first, then remove the old body, colliders, surfaces and shell. Position, velocity, rotation speed, controls and state are kept; dents are not.
  Rapier must not look for contacts in between (it only knows new bodies after a step, and says so in debug builds), so the ground is loaded before.
- The telemetry is that of the old one until the next step, or the instruments would flicker.
- A new shell takes some steps to hang its weight on the hull. A number dragged for a second lifts a jet by 11 cm; without a shell the motion is the same to the last bit.
- `Physics::revise(VehicleConfig)` in `game`: `replace`, then `config` and `strips`.

  Tests: **replaced by itself, every shipped vehicle goes on as if nothing had happened** (within 1 cm after 4 s: car in a turn, plane, jet, helicopter hovering, boat on waves); twice the mass is felt; a wheel 20 % larger
  does not throw a car standing still more than 0.3 m up; the reference results do not change; less than 1 ms.

**5. Parameters panel (done).** New `crates/game/src/panel/{mod,table,meaning}.rs`; `bevy_egui` in the workspace.
- One group that folds for each table of the file, one row for each line of the file. Names, units and explanations are read from [parameters.toml](../assets/docs/parameters.toml), and a test checks that they cover every number of every shipped vehicle. The row pointed at is explained at the foot. A number is dragged or typed; whole numbers stay whole. It goes up to ten times the largest of its line: every number of every vehicle was tried
  up to there without a panic, while a slip a million times too large keeps the simulator busy for minutes. What differs from the file is in another colour, with a button to put it back, and one for all.
- A change is written in the table, which is read by `from_toml`. If it is refused, the message is shown under the row and the last good vehicle stays.
- While a number is dragged only the physics follows, once per frame. When it is let go, `VehicleLook` is read again for the new sizes (`Redraw`), what `NewVehicle` had built is taken down and it runs again.
- `hush` clears the keys while a number is typed, and the mouse while it is over the panel, right after Bevy has read them: no system that listens has to know of the panel. The gamepad goes on driving.
- `bevy_egui` finds only the first camera by itself; `attach` gives its context to that of each session.
- It has the letters, sizes, colours and ground of the other boxes, from `style.rs`; `dress` gives them to `egui`.
- The menu shows Parameters. A new session closes the panel.

  Tests: the rows of every shipped file; each number written back unchanged gives the same configuration; a wrong value is refused and the vehicle stays; a typed `w` does not accelerate. Cost: at most 0.1 ms
  closed, 0.6 ms open. **Stop and show the user**: change grip and mass of the car in a bend, wing and thrust of the jet in flight.

**6. Documents.** `docs/interface.md` (menu, instruments, panel, how to add a row or an instrument); decision `0020` (Bevy for the game, `egui` for tools, sessions; the alternatives and what was measured);
README (keys, `--open`, `--at` with the heading of the compass, starting without options), `architecture.md` (sessions, diagram), `testing.md` (budgets), `assets.md` (trying numbers in the panel), `CLAUDE.md`, `plan.md` (M11 to one line, M12 next).

**Stop and go back to planning** if a session after a change differs from a fresh one for a reason that `Kept` or the list of resources does not cover, or if the state of a force model cannot be handed over.

## M12. Editor of vehicles and worlds

**Aim.** Make and change vehicles, generated worlds and flat worlds on the screen, and try them at once. The result is the
same pair of text files described in [assets.md](assets.md): what the editor writes can be changed by hand, and the other way round.

**Today.** The files are read and checked, never written, and only at the start. The checks already say which key is wrong,
so the editor can show the same messages.

**To include**
- **Vehicles:** the numbers of the physics and the parts of the look, with the vehicle in view and rebuilt at each change.
- **Generated worlds:** the numbers of the land, colours and conditions, with a map like that of `examples/map.rs`.
- **Flat worlds:** patches, obstacles and the start placed with the mouse. Bevy has a gizmo to move and turn things.
- Start from an existing file, save under another name, undo.

The fields are drawn with `egui`, like the parameters panel of M11; menus and instruments stay with Bevy.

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
- **Bodywork:** damage that changes the driving and the flying, with wheels and wings that bend in the physics and
  so in the drawing; parts that come off, which needs meshes that can split; a cabin that dents.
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
