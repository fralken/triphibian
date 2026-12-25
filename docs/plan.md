# Work plan

What the project is for, how it is built, what is done and what comes next. The next milestone is
planned in enough detail to be carried out without redesigning it. How each part works is in its own
page, and why it was made so in [decisions/](decisions/); this page only points there.

## Purpose

An educational project of production quality: to understand in depth how a simulator of vehicles on
**land, in the air and on water** works, on a random world without edges. The name means "able to
operate on land, on water and in the air".

| Topic | Choice |
|---|---|
| Physics core | Rapier, plus a tiny core of our own as an exercise (`miniphysics`) |
| Force models | ours: tyres, suspension, drivetrain, lifting surfaces, propellers, water |
| Engine | Bevy, for presentation only; physics and world are libraries that do not know it |
| Vehicles | car, airplane, boat; each a pair of text files in `assets/vehicles` |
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
| **M6** | **Bodywork that deforms** | **next, planned below** | |
| M9 | Extensions | to be chosen | [below](#m9-extensions-to-choose-from) |

M6 was put off until after M8: water needed only the three interfaces, and the reference results of M7 are
what M6 is checked against. M10 came before M6 because M6 bends the parts that are drawn: now that those are
data, that is written once for every vehicle. The numbers were kept.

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
  basic shapes; a van, three generated worlds and a slalom made of files alone.

## M6. Bodywork that deforms

**Outcome.** A vehicle that hits something is dented where it was hit, and stays dented. Harder blows crush
it further, and take longer to stop it, as the crumple zones of a real car do. It drives, flies and
floats exactly as before. Metal scraping on stone throws sparks and is heard.

### The design

A **rigid core inside a deformable shell**. The core is the rigid body of today: wheels, wings,
engine and floating cells stay mounted on it, and no force model changes. The shell is a Rapier
soft body: a lattice of nodes over the hull box, joined by springs that take a permanent set. The nodes
around the middle of the hull are attached to the core, which is the cabin that does not give; those in
front of and behind it are free.

The first idea was a hull that is all soft, with every wheel and wing mounted on moving nodes. It was
dropped after a trial:

| | Core and shell | All soft |
|---|---|---|
| Force models, `Body`, mounts | unchanged | a second `Body`, with orientation by shape matching |
| Wall at 15 m/s (peak on the cabin) | 22 to 37 g | 97 g |
| Middle of the vehicle | cannot be crushed | must be made stiff by tuning |
| Handling | that of the references | would have to be tuned again |

### What the trial showed

The core and shell were built into the simulator for a trial and then taken out. With 42 nodes and the
values below:

**Handling does not change.** Lab scenarios without the shell and with it, at 60 and at 120 Hz; largest
distance between the two paths:

| Scenario | Path | Apart |
|---|---|---|
| car: accelerate, brake, turn, skid | 44 to 60 m | up to 0.02 m |
| car-jump, where the hull scrapes | 77 m | 0.2 to 0.4 m |
| plane: take-off, glide | 27 and 156 m | up to 0.002 m |
| boat: run, turn, waves | 27 to 32 m | 0.001 m |

**Crashes are progressive.** The car, nodes of the nose moved by, and peak on the core:

| Against | Speed | Nose | Peak | Peak when rigid |
|---|---|---|---|---|
| wall | 5 m/s | 0.02 m | 16 g | 98 g |
| wall | 10 m/s | 0.15 m | 28 g | 222 g |
| wall | 15 m/s | 0.36 m | 37 g | 351 g |
| wall | 25 m/s | 1.25 m | 56 g | 601 g |
| pole | 20 m/s | 0.91 m | 31 g | 484 g |
| half the front | 15 m/s | 0.53 m | 29 g | 355 g |

**Softer is worse.** At 40 to 60 Hz the nose is used up at 10 to 15 m/s, the core then meets the wall (over
100 g), and the car can be thrown on its back. At 90 Hz the same happens at 25 m/s. At 150 Hz and a yield of
2 % the car rolled over at 25 m/s.

**Cost.** A step of the car goes from about 0.03 to 0.2 ms. Lying on its roof it takes 1 to 1.5 ms, because
the flat shell makes some 500 contacts with the ground. The budget of a step is 1 ms, so this one case
passes it; making the core stand proud of the shell did not help.

**Contacts can be read.** `narrow_phase.contact_pairs()` includes those of the shell, and their impulses add up to
the weight of a car lying on its roof (49.05 N s a step).

### Decisions

| Topic | Decision | Why |
|---|---|---|
| Lattice | the nodes and edges of `SoftBodyBuilder::cuboid(half_extents, 3, 2, 7)`; edges and surface only, **no cells** | cells of an elastic solid keep their volume and push back: nose thrown off at 4 to 17 m/s, and twice the cost |
| Springs | `edge_softness` 110 Hz, damping ratio 1 | see above |
| Permanent set | `edge_plastic_yield` 0.03, `edge_plastic_creep` infinite, `edge_plastic_max` 0.5, both ways | under 3 % it springs back, so bumps leave no mark |
| Node | radius 0.03 m, `can_sleep(false)` | the preset's radius is far too thick |
| Share of mass | 0.15 of the vehicle, spread evenly on the nodes | the core takes the rest, below |
| Core | mass, centre and inertia such that core and shell **together** have those of the file | handling stays the same |
| Core's box | the hull box times (0.82, 0.71, 0.42) | hidden inside the shell; it is what stops the vehicle when the nose is used up |
| Attached nodes | those with `abs(z) < 0.47 * half length` | with 7 rows, the three in the middle |
| Core against shell | never touch: collision groups | they overlap by design |
| Wings, tail | rigid boxes on the core, as today | thin; bending wings would change the flying |
| On or off | `[shell]` table in the vehicle file; `--rigid` in the game ignores it | default on, since handling is the same |
| References and tests that exist | keep running rigid | `VehicleSpec::shell` is `None` unless asked for |
| `R` and `T` | `R` repairs; `T` puts the vehicle on its wheels, still dented | a dent should last until a new start |
| Drawing | the CPU moves the vertices of the parts by the displacement of the lattice around them | a few thousand vertices, only in the frames in which something moved |
| Tearing | none | parts coming off need meshes that can split; for M9 |
| Damage | none: a crushed car drives as before | a game rule, not physics; for M9 |

**Mass of the core.** With `M`, `c`, `I` the mass, centre and inertia (about `c`) of the file, and `N` nodes of mass
`m = share * M / N` at `r_i`: mass `M_k = (1 - share) * M`; centre `c_k = c * M / M_k` (the lattice is even, so its own
centre is the centre of the hull); inertia about `c_k`
`I_k = I - sum J(r_i - c, m) - J(c_k - c, M_k)`, where `J(r, m) = m * (|r|² * 1 - r rᵀ)`. Pass it whole with
`MassProperties::with_inertia_matrix`, since the products are not zero. Refuse a file for which `I_k` is not positive.

### Progress

Steps 1 to 5 are built. What they changed in this plan:

- **Wheels in the wall.** From 19 m/s the car was thrown on its back. The nose was crushed as far as the front
  wheels, whose struts then started inside the wall and stood on it. A strut that starts inside a solid now
  finds nothing to stand on (`wheel.rs`), and the car stays upright up to 40 m/s. Stiffness and set are as decided.
- **Slow knocks spring back.** The car leaves the wall at half its speed at 3 m/s and at 0.36 of it at 5 m/s, as nothing
  or little is bent for good. The limit of a third holds from 10 m/s up.
- **Spin.** In free fall it is kept within 1e-5 a second instead of 1e-6: the error of the boat is 7e-6 and halves
  with the step.
- **Impacts** are kept by what was hit, not by collider of the vehicle: core, shell and wings against one thing are one
  entry. `slip` is a vector, since the sparks need its direction.
- **Parts are cut before they bend.** The drawn shapes have large faces with corners only at their ends, so the parts on
  the hull are cut until no side is longer than 0.3 m. Each corner keeps its place among the nodes: bending the car takes 0.8 ms,
  in the frames in which a node has moved by a millimetre (8 of them in 8 s of driving).
- **The band on the nose of the plane** shared faces with the fuselage, which showed through; it is now 1.5 cm outside.
- **A head-on crash throws few sparks**, as the hull hardly slides along the wall: it is heard as a crunch. Sparks come from
  slides and glancing blows. The peaks are 12 weights for a wall at 3 m/s, 38 at 15 m/s and 57 for a pole at 20 m/s, so the
  crunch grows from 4 to 40. The hull of the boat is not of metal and raises dust instead.

### Steps

`scripts/check.sh` passes at the end of each. No reference that exists may move in any step. Commits,
when asked for: after 2, 4 and 6.

1. **The shell.**
   - New `crates/sim/src/shell.rs`: `ShellConfig { nodes, mass_share, stiffness, yield_strain, crush }` read from
     `[shell]`, all with the defaults above; checked (nodes 2 to 9 a side and at least 5 along; share 0.02 to
     0.4; stiffness 20 to 200; yield 0 to 0.2, 0 excluded; crush 0.1 to 0.8). `Shell`: the soft body handle, the rest
     positions in hull coordinates, and building, placing, repairing.
   - `simulation.rs`: `VehicleSpec::shell: Option<ShellConfig>`, `None` in `cuboid`; `Vehicle` gains
     `shell: Option<Shell>`. `spawn` gives the core its reduced mass and box, inserts the shell with the velocity
     of each node (`v + w x r`), attaches the middle nodes. `set_velocity` and `place` move the nodes with
     the core: `place` keeps their positions **in hull coordinates**, dents included. New `repair(id)`: remove the soft
     body and insert a new one where the vehicle is. Bodies and colliders that already exist keep their order.
   - `ground.rs`: a ray ignores the shell of the vehicle that asks (a predicate on the collider;
     `exclude_rigid_body` does not reach it), and a hit on the shell of another vehicle names that vehicle, so
     that the reaction reaches its core.
   - `[shell]` in the files of car, plane and boat; `VehicleConfig::shell()`. The configs do **not** put it in the
     `VehicleSpec` they build: whoever wants it sets `spec.shell`.

   Tests: core plus nodes have the mass, centre and inertia of the file within 1e-9; a vehicle in free fall
   without air keeps its momentum, linear and angular, within 1e-6 a second; at rest on its wheels it stands as high as
   the rigid one within 1 mm; car, plane and boat driven for 5 s with and without a shell stay within 5 cm; a wheel over
   another vehicle's shell finds it; two runs are identical to the bit; every wrong value of the table is refused.
2. **Crashes.** New `crates/sim/tests/crash.rs` and `lab` scenarios `crash-wall` (15 m/s), `crash-pole` (20 m/s),
   `roof-slide` (upside down at 20 m/s), with a shell and reference files (22 in all).

   Tests, on the car: at 3 m/s no node ends more than 1 cm from its place; the dent grows with the speed at 5, 10, 15 and
   25 m/s; at 15 m/s the peak is under 60 g and the nose moves 0.2 to 0.6 m; a pole leaves a deeper dent in the middle
   than at the sides; the vehicle never leaves a wall faster than a third of the speed it came at; the attached nodes stay
   within 1 cm; nothing passes through the ground when dropped at 50 m/s, nor through a wall at 40; no crash into a wall
   head-on up to 25 m/s turns it over; the same crash with the step halved gives a dent within 15 %.
   The plane at 15 m/s, and the boat running aground at 10, stay finite. Benchmark: car with a shell driving (limit
   0.4 ms) and on its roof (limit 2 ms, written down as a known exception to the budget).
   **If a car flips or the core meets the wall below 20 m/s, stop and report**: stiffness and set are a choice.
3. **What the shell tells.** `Simulation::dents(id) -> Option<Dents>`: nodes a side, the displacement of each node
   from its rest place in hull coordinates, and a counter that goes up when any of them has moved by more than 1 mm since
   it last did. `Impact { point, normal, impulse, peak, slip, surface }`, gathered after each step from the contact
   pairs of the shell, core and parts of a vehicle, one for each collider touched, until `take_impacts(id)`
   empties the list, as `Splash` does. It works without a shell too. `slip` is the speed of the core along the
   surface at the point.

   Tests: a car lying on its roof reports impacts below it whose impulses add up to its weight within 2 %; driving on
   wheels reports none; reading or not reading leaves the path the same to the bit; the list never grows beyond one entry
   a collider; `place` empties it.
4. **The dents as drawn.** New `view/dents.rs`: `Bends { rest positions and normals in hull coordinates, transform of the
   part }` on every part of the look with `mount = "hull"`, whatever the vehicle (so not wheels, wings, tail or propellers).
   When the counter changes, each vertex moves by the displacement of the lattice, interpolated in the box of nodes around it;
   a vertex outside the hull box takes the nearest point of the box. Normals follow the inverse transpose of the
   gradient of the same interpolation. `R` puts everything back. `--rigid` in `main.rs`; `R` calls `repair`.

   Tests: with no displacement nothing moves, to the bit; when all nodes move alike the vertices do the same; two parts that
   touch still touch after a bend; a vertex on a node moves as the node. Screenshots, from the side and three quarters: the
   car after a wall at 5, 15 and 25 m/s and after a pole, the plane and the boat after a wall, the car after `R`.
   **Stop here and show the user**: how far things crush is a matter of taste.
5. **Sparks and sound.** `effects/sparks.rs`, with the helpers of `particles.rs`: bright streaks thrown along the
   slip, that fall and die within a second, when metal slides faster than 3 m/s on asphalt, rock or metal; dust of the
   colour of the ground on anything else. The amount grows with impulse times slip; at most 1000 alive. In `audio.rs`
   two dials: a crunch from the largest `peak` of the frame over the weight, and a scrape from the slip under load.
   **First print** the impacts of the three crash scenarios, then set the thresholds.

   Tests: the function from impact to amount; the dials are silent while driving, flying and floating; a full crash
   does not clip.
6. **Documents.** New `docs/bodywork.md` (core and shell, values, what the trial showed, limits), decision `0016` (core and
   shell instead of a soft hull), `architecture.md` (division of work, telemetry), `rapier-spike.md` (point to the new
   page), `physics.md`, `car.md`, `testing.md`, README (`--rigid`, `R`, status), and this plan.

### Limits to write down

- Buoyancy and the forces of water act on the hull as it was before the dent, and so does the sea cut out of the
  cockpit of the boat.
- The roof and the middle of the vehicle do not dent, as they belong to the core.
- The core of one vehicle and the shell of another do not collide: it matters only when both are crushed.
- Wheels, propeller and wings stay where they were, even if the nose behind them has gone. Moving them only
  in the drawing was considered and refused: what is drawn must be where the physics has it. They may bend
  in M9, together with the damage that changes the driving and the flying.

### To judge by hand at the end

How far the nose crushes and at what speed, whether light knocks should leave a mark, sparks and sound.

## M9. Extensions to choose from

- **Vehicles:** seaplane and amphibious vehicle, helicopter, jet.
- **Bodywork:** parts that come off, damage that changes the handling, a cabin that dents.
- **World:** lakes and rivers (rivers are hard in a world without edges), gusts, downhill courses with a start and a
  finish, slalom and jumps.
- **Play:** races through checkpoints, deliveries with fragile cargo, fuel, events such as earthquakes,
  a scenario editor, several players.
- **Watching:** replay and ghost, replay cameras, slow motion, photo mode, night with headlights.
- **Sea:** foam on the crests, waves bent by the wake, refraction, a view from under water.
- **Clouds:** an effect when crossing the layer, breaking the 4 km repeat.
- **Learning:** soft bodies in `miniphysics` (a few points with XPBD constraints), compared with Rapier.

## Small things left open

None of them is in the way of M6.

- No scenario of the lab drives on the generated world, or in the wind.
- Colliders of the ground are built under an aircraft at any height; above some 50 m they could be skipped.
- A seaplane would need its own test of being in the air: today it is "has wheels and none touches".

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
