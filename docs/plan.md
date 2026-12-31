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
| M15 | Stretches of road in the generated worlds | tried, left out | [below](#what-each-one-gave) |
| M12 | Editor of vehicles and worlds | done | [editor.md](editor.md) |
| M13 | Objects that move | done | [physics.md](physics.md#things-that-move) |
| M16 | Hulls as high as they are drawn | done | [bodywork.md](bodywork.md#the-outline-of-the-top) |
| M17 | Flat worlds of water | done | [water.md](water.md#flat-worlds-of-water) |
| M18 | Roads in flat worlds | done | [world.md](world.md#roads-in-flat-worlds) |
| M19 | The simulator in small | in progress | [below](#m19-the-simulator-in-small) |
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
- **M15.** Nothing that is in the game. A trial laid stretches of paved road in the generated worlds, as the generator lays airstrips: straights, wide bends, winding roads and
  circuits, on ground smoothed for them. Everything measured was good: cars at 130 km/h stayed on the asphalt with a tenth of the shaking or less, and a height cost at most 2.2 µs of its 4. What was not good
  was the look: a road that begins and ends in a meadow seems out of place in a natural landscape, and one network without ends would be far more work. The idea of straights joined by arcs came back in M18.
- **M12.** A second program that changes the text of the files and keeps their comments; a map of a generated world, a course moved with the mouse, a vehicle
  whose every piece leads to its numbers; new vehicles of other sizes, with limits found by driving some 2000 of them.
- **M13.** Crates, barrels, cones and balls in flat worlds, from one more number in the file; piles that stand until they are hit, and again after `R`; a yard full of
  them. A misuse of Rapier found by its debug assertions and removed. Generated worlds and floating were tried and left out.
- **M16.** Hulls as high as they are drawn, from one line in the file: a crate on the bonnet rests on it. The rows of the bodywork stand where the outline
  bends; the same handling, softer noses.
- **M17.** Water over a flat world: things that float or sink by their mass and size, buoys on chains that come back when a boat runs into them, a ramp to jump
  from; bows that push aside what they meet; worlds of water in the editor.
- **M18.** Roads with bends in flat worlds, from points and radii in the file, with lines and kerbs; a paved circuit that a simulated driver laps; roads drawn with the
  mouse in the editor.

## M19. The simulator in small

**Aim.** `miniphysics` explains how a simulator like ours works, in code short enough to read at one sitting. It knew only rigid boxes and
contacts, which is what Rapier does for us; it gets one small model for each main idea of `crates/sim`. The game never uses it.

| Topic | Decision | Why |
|---|---|---|
| Models | wheel, wing, floating box, body that dents: a file each, about 100 lines at most | one idea at a time |
| Interface | a model looks at the body and answers with pushes (`point`, `force`), without traits | the idea of `ForceModel`, in less code |
| Turning | implicit midpoint in place of a Newton step on the gyroscopic term | shorter, and the energy stays |
| Comparison | with theory, Rapier, and the simulator of the game with the same vehicle files | the same numbers, so a difference is one of the models |
| Dents | compared with theory only | points and springs are not the solver of Rapier: depths would not match, and should not |

**Not included:** collisions between bodies, which are the work of Rapier; engine and gears, driver aids, propeller, jet, rotor, waves, terrain and parts
that bend, which are much code for few new ideas.

1. **Turning body** (done), with pushes.
2. **Wheel, wing, floating box** (done), with the comparisons.
3. **Dents** (done).
4. **Lab and documents**: the scenario `float-calm` with `--engine mini`, a guide in `physics.md`, decision 0027.

## M9. Extensions to choose from

- **Vehicles:** a flying boat with one central hull; for the helicopter, loads on a rope and dust under the rotor.
- **Bodywork:** parts that come off, which needs meshes that can split; a cabin that dents; floats and skids that bend.
- **World:** lakes and rivers (rivers are hard in a world without edges), gusts, earthquakes.
- **Water in flat worlds:** shallows and islands, spray and sound of what floats, chains that are seen; an outboard that tilts up ashore.
- **Roads in flat worlds:** raised bends, kerbs that shake, bridges, rows of tyres that follow a bend, a radius that is dragged in the editor.
- **Roads in the generated worlds:** only as a network that joins places. Stretches that end in a meadow were tried in M15 and left out.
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
