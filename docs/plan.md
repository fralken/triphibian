# Work plan

What the project is for, how it is built, what is done and what could come next. A milestone that has
been chosen is planned here in enough detail to be carried out without redesigning it. How each part works is in its own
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
| M6 | Bodywork that deforms | done | [bodywork.md](bodywork.md) |
| **M9a** | **Seaplane and amphibious car** | **steps 1 to 6 done** | [below](#m9a-seaplane-then-amphibious-car) |
| M9 | More extensions | to be chosen | [below](#m9-extensions-to-choose-from) |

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
  basic shapes; a van, a biplane, a trawler, three generated worlds and a slalom made of files alone.
- **M6.** A rigid core in a shell of springs that takes dents, the same handling to the centimetre, crashes that
  grow with the speed; dents as drawn, a report of what the hull hits, sparks, dust, crunch and scrape.

## M9a. Seaplane, then amphibious car

### Context

The forces do not know what they are mounted on, but a file must be a car, a plane or a boat, and each kind accepts only
its own parts. **Outcome:** the three kinds stay, and a kind may also take parts of another: a plane with floats and no
wheels, a car with a propeller in the water. Both are made of files, `seaplane` and `amphibian`. The four shipped
cars and planes, the boats and every reference of the lab stay the same to the bit.

**Not included:** jet and helicopter (own plans; this one only leaves the engine in one place), flying boat with a central
hull, wheels that fold into floats, floats that dent, vehicles composed freely.

### What the trials measured

**Seaplane**: the standard plane, without wheels, on two floats.

- **A float needs a step.** With a straight bottom it never planes: stuck at 5 to 18 m/s for every deadrise, tilt,
  width and power tried. With the bottom cut at a step 0.1 m high, and no suction on the face behind it, it lifts off.
- **Shape chosen:** below. A bottom behind the step that does not rise (0 degrees) costs 50 % more time and twice the run.
- **Water rudders are needed:** with the fin alone it turns at 0.5 degrees/s (600 m radius); with them in 17 m.
  They must be 0.3 m above the bottom of the front part, so that they leave the water when planing: 0.2 m lower,
  their drag keeps the plane from ever lifting off a calm sea.
- **The sign:** a rudder mirrored by `mirrored = true` turns the wrong way, as its normal is mirrored too.

| 1000 kg, 260 kW, 5000 N | Calm | Waves 0.3 m | 0.6 m | 1 m |
|---|---|---|---|---|
| Lift-off (last touch of the water) | 21 to 24 s, 520 m, 39 m/s | 20 to 21 s | 21 to 23 s | not measured like this |
| First hop of a second or more | none | 8 of 8 seas, 14 s | 8 of 8, 12 s | 8 of 8, 13 s |
| Landing, flare of 4 and 6 degrees | 8 of 8, 3 g | 8 of 8, 10 g | 8 of 8, 13 g | 8 of 8, 13 g |

Among waves it hops from one to the next for some ten seconds before it stays in the air. With 220 kW: 32 s in calm water. Keys only, full back in calm water: 21 s. Across 0.6 m waves, engine off: 8 degrees of bank.
In waves from 0.6 m, a fixed stick or a landing without a flare turned some versions over: a limit to write down, not to hide.
The stick must be held back until the seaplane flies. Held at 0.3, 0.6 or all the way back it took off in 36 runs of 36, in waves of 0.2, 0.3 and 0.6 m; let go between one wave and the next it turned over in 36 of 36. The help on the screen says so.
Cost: 56 µs a step, floats and fuselage.

**Amphibious car**: `car.toml` with deadrise, bow and an outboard engine.

- It goes in, turns round and climbs back out on slopes from 0.05 to 0.3 and in waves up to 1 m, 3 to 6 s from shore to dry.
  The slopes were tried with the centre of mass 0.1 m aft, the values chosen below only on a slope of 0.12, in calm water and waves of 0.6 and 1 m.
- Wheels and propeller can share the throttle all the time: no lever to change mode.
- **The balance decides:** centre of mass 0.1 m aft gives 4 m/s; 0.3 m gives 8.8 m/s (planing) and still turns; 0.4 m no longer
  turns in calm water. On the road 0.3 m changes nothing that matters (0 to 100 km/h in 4.8 s, largest slide 7 degrees, was 6).

### Decisions

| Topic | Decision | Why |
|---|---|---|
| Kind of a file | `axles`: car; else `outboard`: boat; else `surfaces`: plane; else car | a car may now have an `[outboard]`; today's files keep their kind |
| Floats | table `[floats]` of a plane: one pair, right one given, left mirrored | all that a seaplane needs |
| Wheels of a plane | `[[gear]]`, `[steering]`, `[wheel]`, `[tyre]` optional together; a plane needs gear or floats | both at once are allowed, not tuned |
| One model for all that floats | `Floating::joined(pieces)`: fuselage and floats share one stability limit | separate models would each take the whole limit |
| `Floating::new` | untouched | same bits for car, plane, boat |
| Water rudders | two `[[surfaces]]` with `control = "rudder"`; a `mirrored` upright rudder is **refused** with a message | no new law of force |
| Where it starts, where `T` leads | `VehicleConfig::afloat()`: boat, or plane without gear: open water. The amphibious car: dry land, as any car | |
| Second engine | the outboard pushes its telemetry after the car's; `Physics::engine()` in the game picks the one to show and to hear: the outboard when in the water with no wheel touching | otherwise the free wheels are heard screaming at the limiter |
| Engine of a plane | built in one method, `PlaneConfig::propulsion()`, and its place read from `engine_position()` | a `[jet]` will go there; no unused enum now |
| Drawing of floats | from the physics file, never repeated in the look; the look gives the paint: `[floats] paint` | what is drawn matches the physics |
| Hulls in the game | `VehicleConfig::hulls()`: centre, half extents and bow of each hull that meets the water; spray and wake use it | two wakes, spray from the floats and not the fuselage |

### The files

`seaplane.toml` is `plane.toml` without gear, steering, wheel and tyre, and with:

```toml
[body]
mass = 1000.0
centre_of_mass = [0.0, -0.23, 0.0]
inertia = [1730.0, 2500.0, 1430.0]
drag_area = 0.75

[engine]                      # the rest as in plane.toml
power = 260000.0
static_thrust = 5000.0

[floats]
track = 1.1                   # from the middle to the middle of each float
bottom = -1.8                 # height of the bottom at the step
step = 0.15                   # where the step is, along the hull
front = -3.4
back = 2.4
width = 0.7
height = 0.6
step_height = 0.1
front_angle = 2.0             # the bottom rises forwards from the step
back_angle = 5.0              # and backwards behind it
share = 0.8
cells = [2, 2, 4]             # of each half of a float
damping = 0.3
deadrise = 30.0
skin = 0.003
bow = { length = 1.2, width = 0.2 }

[[surfaces]]                  # and once more at x = -1.1
position = [1.1, -1.5, 2.4]
span = 0.35
chord = 0.25
dihedral = 90.0
incidence = 0.0
zero_lift = 0.0
stall = 20.0
drag = 0.02
aspect = 1.5
control = "rudder"
effectiveness = 1.0
```

`amphibian.toml` is `car.toml` with:

```toml
[body]
half_extents = [0.85, 0.4, 1.9]
centre_of_mass = [0.0, -0.25, 0.3]

[buoyancy]
share = 0.7
cells = [3, 2, 5]
damping = 0.3
deadrise = 10.0
skin = 0.003
bow = { length = 0.9, width = 0.5 }

[outboard]
power = 90000.0
static_thrust = 4500.0
efficiency = 0.6
idle_rpm = 800.0
max_rpm = 5500.0
position = [0.0, -0.3, 1.95]
max_angle = 25.0
```

### Steps

`scripts/check.sh` passes at the end of each, and `git diff --stat -- crates/lab/reference` shows no change to an existing file.
Commits after 2, 4, 6 and 7.

1. **Floats in the simulation.** `forces/floating.rs`: `FloatPiece { centre, half_extents, tilt, config, behind_step }` and `Floating::joined`, from the
   prototype (for the piece behind the step, drop the faces with `normal.z < -0.5`).
   New `vehicles/floats.rs`: `FloatsConfig`, its checks (sizes positive; `front < step < back`; `step_height < height`; angles 0 to 15), `pieces()`, `parts()`
   (collision boxes, with the tilt) and `draught(mass)`, with the formula for `sunk` of the prototype.
   Tests: `joined` of one centred piece pushes like `new` within 1e-9; a pair of floats is symmetrical; each bad value is refused.

2. **The plane on floats.** `vehicles/plane.rs`: optional gear and floats, `propulsion()`, `engine_position()`, `ride_height()` from the floats when there
   is no gear, the refusal of the mirrored rudder. `vehicles/vehicle.rs`: kinds by key, `afloat()`, `hulls()`, `has_wheels()`. Write `seaplane.toml`; add it to the `FILES` of `shell.rs`.
   Tests in `crates/sim/tests/seaplane.rs`, from the prototype:
   - at rest: level to 1 degree across, nose 4 ± 2 degrees up;
   - lift-off in calm water within 30 s, still flying 15 s later; same with the stick held fully back;
   - lift-off and landing in 4 seas each of 0.3 and 0.6 m;
   - rudder right turns right, radius under 25 m; across 2 m waves it does not capsize.

   Lab: scenario `seaplane-takeoff` with its reference and its row in the README (a test asks for it).
   **Stop** if lift-off in calm water takes over 30 s or a landing in 0.3 m waves fails.

3. **The seaplane in the game.** `physics.rs`: start and `T` by `afloat()`; `in_the_air`: a vehicle without wheels flies when the engines have reported (the first step is done),
   no cell is in the water and its lowest point is over 0.3 m above the ground. `main.rs:156` refuses a world without water by `afloat()`.
   `hud.rs`: help says `T    back on the water`. `view/propeller.rs`, `hud.rs` read `engine_position()`.
   `effects/spray.rs`: `Hull::of` gives one per hull, a splash belongs to the nearest across. `effects/wake.rs`: one strip per hull.
   Tests: starts afloat, `T` from a beach leads to open water, in the air only after lift-off, spray starts beside a float, two wakes apart by the track.

4. **Its look.** `view/floats.rs` draws each float from `FloatsConfig`: a pointed front following the bow, V bottom, visible step, closed top.
   Optional `[floats] paint` in the look; a plane with floats must have it. `[wheels]` is asked for only when `has_wheels()`.
   Write `seaplane.look.toml`: the plane's, other colours. The legs from fuselage to floats are drawn by `[struts]`, as those of the wheels: they follow the floats of the physics file and, unlike `[[parts]]`, do not bend with the fuselage.
   Test: the drawn float stays within 2 cm of the collision boxes and its bottom is the bottom of the physics.
   **Stop and show the user**: at rest, planing, in flight, after landing; ask for a flight by hand.

5. **The car in the water** (done). `CarConfig`: `outboard: Option<OutboardConfig>`, its checks, the model added in `vehicle()`. Write `amphibian.toml`.
   Tests in `crates/sim/tests/amphibian.rs`, with the `Beach` of the prototype: in, half turn, out, on slopes of 0.05, 0.1 and 0.3 and in waves of 0.3 and 1 m;
   over 7 m/s in calm water; on the road 0 to 100 km/h within 5.5 s; the outboard does not push on dry land.

6. **The car in the game** (done). `Physics::engine()`, used by `hud.rs`, `audio.rs`, `view/lights.rs`, `view/propeller.rs`; afloat the instruments show `F` or `R` for the gear, as the boat's do.
   `files/vehicle_look.rs` and `view/parts.rs::plan`: a car with an outboard may mount parts on `"engine"` and `"propeller"`, and use `slab` and `keel` when it has a bow.
   `view/propeller.rs`: engine and propeller turn for any vehicle with an outboard. `world/water.rs::dry_hull` stays for boats: the car is closed.
   Write `amphibian.look.toml`: an open-water car with a pointed, high front, closed cabin, propeller under the tail.
   Tests: engine shown on land and afloat; the drawing fills the hull box; `T` in the sea leads to dry land.
   **Stop and show the user**: on the road, going in, afloat, coming out.

7. **Documents.** Decision `0017` (parts of other kinds, floats with a step, one floating model). `airplane.md`, `car.md`, `water.md`, `assets.md` (`[floats]`, `[outboard]` on a car, the two variants),
   `architecture.md`, `testing.md` (cost, tests), README, `docs/plan.md` (one line; jet next, then helicopter; remove the note on a seaplane in the air).

**Stop and go back to planning** if an existing reference moves, or if the seaplane needs a law of force that is not there.

### Verification

- `sh scripts/check.sh`; references unchanged; one step of the seaplane under 0.2 ms alone, under 0.5 ms with bodywork.
- Screenshots before and after of car, plane and boat: the same.
- By hand: `--vehicle seaplane`, with `--waves 0`, the default and `--waves 1`: taxi, take off, land, `T`, `R`; `--vehicle amphibian` from a beach, into the sea and back.

## M9. Extensions to choose from

- **Vehicles:** jet, then helicopter, each with a plan of its own.
- **Bodywork:** damage that changes the driving and the flying, with wheels and wings that bend in the physics and
  so in the drawing; parts that come off, which needs meshes that can split; a cabin that dents.
- **World:** lakes and rivers (rivers are hard in a world without edges), gusts, downhill courses with a start and a
  finish, slalom and jumps.
- **Play:** races through checkpoints, deliveries with fragile cargo, fuel, events such as earthquakes,
  a scenario editor, several players.
- **Watching:** replay and ghost, replay cameras, slow motion, photo mode, night with headlights.
- **Sea:** foam on the crests, waves bent by the wake, refraction, a view from under water.
- **Clouds:** an effect when crossing the layer, breaking the 4 km repeat.
- **Learning:** soft bodies in `miniphysics` (a few points with XPBD constraints), compared with Rapier.

## Small things left open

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
