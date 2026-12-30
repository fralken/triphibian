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
| M12 | Editor of vehicles and worlds | done | [editor.md](editor.md) |
| M13 | Objects that move | in progress | [below](#m13-objects-that-move) |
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
- **M12.** A second program that changes the text of the files and keeps their comments; a map of a generated world, a course moved with the mouse, a vehicle
  whose every piece leads to its numbers; new vehicles of other sizes, with limits found by driving some 2000 of them.

## M13. Objects that move

**Aim.** Crates, barrels, cones and balls in flat worlds that are pushed, knocked over, roll and fall. An obstacle **that has a mass
moves**; without one it is fixed, as before. A trial in a copy of the project gave the numbers below.

**Decisions**

| Topic | Decision | Why |
|---|---|---|
| Format | `mass` in `[[obstacles]]`, 0 by default: fixed. New kinds `cylinder`, `cone` and `ball`, fixed or not. A ramp cannot have a mass | one list, one way to place, colour and make rows |
| Limits | a mass from 0.1 to 50 000 kg and lengths up to 20 m for what moves; at most 200 that move | a step with 200 takes 0.05 ms at rest and 0.4 ms with all awake; with 800 in motion it took over 3 ms |
| Materials | wood and rubber, for obstacles only: neither sparks nor dust | a rubber cone does not throw sparks |
| Ground | each thing, asleep or not, keeps the ground under it. Away from vehicles, level ground is made of larger triangles | ground that comes back under a thing wakes it: a car coming near woke a whole wall. Large triangles take a small part of the time |
| Wheels | the rays of a wheel do not see a thing lighter than a tenth of the hull; its disc pushes it aside | a wheel standing on a ball of 1 kg shot it off at 280 m/s |
| Parts that bend | what a wing or a wheel hits is as hard to push as its mass says | or a cone would bend a wing as a wall does |
| Standing | cylinders and cones have a hidden square foot | round on round does not stand: a tower of barrels fell by itself |
| Rolling | a resistance of 5% of the weight | nothing else stops a ball |
| `R` | makes all things anew where they were; `T` does not | moved back by hand they keep something of their old contacts, and piles then fell by themselves |

**Not included:** generated worlds and floating (tried: things float well, but a crate in a landscape without edges is seldom met,
and serves no plane); things that break or dent, or are tied together; the sound of things that hit each other.

**Steps.** `scripts/check.sh` passes at the end of each, and no reference result of the lab of a vehicle changes.

1. **The file** (done): the keys, their limits and explanations, the materials.
2. **The simulation** (done): obstacles of every shape, fixed or not, with tests and a budget. The simulation no longer asks
   Rapier for contacts between steps, only shows rays where things are: outside a step the engine loses track of bodies that
   come and go. Two reference results changed for it, of boxes that slide, by 2 mm in 4 s.
3. **The game** (done): drawing, `R`, sparks and sounds, a world `yard` full of them. Wood and rubber
   knock instead of grinding, and wheels leave no mark on what can move away.
4. **The editor** (done): buttons for a barrel, a cone and a ball; round things drawn round; what moves
   told apart by a light edge, and its mass beside its name under the mouse.
5. **Documents**, with decision 0023.

## M9. Extensions to choose from

- **Vehicles:** a flying boat with one central hull; for the helicopter, loads on a rope and dust under the rotor.
- **Bodywork:** parts that come off, which needs meshes that can split; a cabin that dents; floats and skids that bend.
- **World:** lakes and rivers (rivers are hard in a world without edges), gusts, earthquakes.
- **Flat worlds of water:** a course for boats and floats, with waves, and buoys and barrels that float. Things that float were
  tried with M13, with the model of hulls: about 20 µs a step for each, as they never come to rest on waves.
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
