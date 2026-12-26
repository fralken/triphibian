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
| M9a | Seaplane and amphibious car | done | [airplane.md](airplane.md#on-floats), [car.md](car.md#a-car-that-swims) |
| M9b | Jet | next | [below](#m9b-a-jet) |
| M9 | More extensions | helicopter next; not planned yet | [below](#m9-extensions-to-choose-from) |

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

## M9b. A jet

### Context

The jet is a plane with another engine. The trials asked two things: does the ground load fast enough, and can such an aircraft be
flown. **Outcome:** `--vehicle jet`, a light two-seat trainer of 3.5 t that takes off from the runways there are, reaches 750 km/h and can be flown
from the keyboard. The other vehicles do not change, to the bit.

### What the trials found

**Ground** (the game carried along at a set speed, fine detail near the ground):

| | 200 m/s | 250 m/s |
|---|---|---|
| nearest hole in the ground | 3.5 km | 3.5 km |
| tiles late at once, of some 215 | 8 to 24 | 8 to 24; coarser ground shows meanwhile |
| frames a second | 58 to 61 | 60 |

So neither the tiles nor their order need work. Colliders do: they are built under an aircraft at any height, up to 13 ms in one step. Without
those far below, the mean step in the alps goes from 0.51 to 0.28 ms and the worst frame of a second from about 35 to 22 ms.
The camera needs nothing. (The first measurements were spoilt by a processor that throttled from heat: watch its frequency.)

**Flight**, 3500 kg, 17 kN, 19 m² of wing:

| | Stick on the surfaces, as in the plane | With the stabiliser |
|---|---|---|
| hands off at 200 m/s | climbs into a loop, 4.1 g | holds its path, 1 g once trimmed |
| full stick at 200 m/s | 16 g | 5.8 g |
| full stick at 250 m/s | 25 g | 6.0 g |
| full roll at 200 m/s | 228 degrees/s | 130 degrees/s, the same from 110 m/s up |

- Take-off in 410 m (15 s) at 57 m/s; the start leaves 570 m of runway. Top speed 209 m/s (751 km/h, Mach 0.61).
- Without a brake it glides 1 in 15: impossible to bring down. With 1.2 m² of air brake, 1 in 5.4. It stops in about 360 m from 62 m/s.
- The gains of the stabiliser matter little: halved or doubled, the loads stay within 1 g of these.
- Holding the nose up through a stall, the stabiliser kept the aircraft in it (34 degrees). A limit on the angle of attack cures it: it recovers from all three stalls tried.
- Crashes at 100 to 250 m/s, rigid and with a shell, never go through the ground. A step costs 0.14 ms.

### Decisions

| Topic | Decision | Why |
|---|---|---|
| Kind | a plane; exactly one of `[engine]` and `[jet]` in the file | the way of M9a: optional parts, no new kind |
| Thrust | `T = T₀ · power · (1 − v / v_exhaust) · ρ/ρ₀`, nothing in water | momentum: the engine pushes by how much faster it throws the air out. Beside the propeller, whose thrust falls as 1/v, it teaches something |
| Lag | `power` goes from idle (0.03) to 1 in about 3 s, slower from idle | what sets a jet apart in the hand |
| Stabiliser | `[stabiliser]`, optional, for any plane; only the jet has it | the stick asks for a rate of turning. A driver aid, like the traction control. The helicopter will want one |
| How it acts | a `ForceModel` that comes first and changes `step.controls`; the simulation hands them on to the next models | no force has to know of it |
| Air brake | two plates on the tail cone, `[air_brake]`; **Space** opens them, with the wheel brakes | no new key |
| Near the speed of sound | every strip in air gets `20 · (M − 0.75)⁴` more drag above Mach 0.75, with 340 m/s for the speed of sound | in a dive the jet passes 300 m/s. Slower vehicles are not touched |
| Colliders | not built for a chunk that lies more than 50 m below every vehicle, by its height at nine points | see above; it also closes a line of "Small things left open" |
| Wheels | fixed at first, then folding by themselves (step 6) | no new key; folding has not been tried |
| Left out | supersonic flight, lift that grows near Mach 1, flaps, afterburner, fuel, two engines | |

### The physics file

`assets/vehicles/jet.toml`: that of a plane, with these in place of `[engine]`:

```toml
[jet]
static_thrust = 17000.0
exhaust_speed = 600.0        # m/s
idle_thrust = 0.03           # share: more, and it creeps on its wheels
spool = 3.0                  # s
idle_rpm = 9000.0
max_rpm = 17000.0
position = [0.0, 0.0, 4.6]

[stabiliser]
load = [-3.0, 7.0]           # g, the least and the most the stick asks for
pitch_rate = 35.0            # degrees/s at most
roll_full_to = 110.0         # m/s: faster, the ailerons move less, as 1/v
strength = 1.0

[air_brake]                  # one plate each side, hinged at its front edge
position = [0.55, 0.1, 2.6]
size = [0.6, 1.1]            # height and length, m
angle = 55.0
```

The law, with `v` the speed through the air, `q` the rate of pitch (nose up) and `α` the angle of attack of the hull:

```text
most  = min(pitch_rate, (load_max − 1) g / v) pulling,  min(pitch_rate, (1 − load_min) g / v) pushing
ask   = min(stick · most, 6 · (stall − 2° − α))         stall: the lowest of the strips of the wing
e     = ask − q
k     = strength · min((100 / v)², 4)                   v never below 30 m/s
pitch = clamp(k · (1.5 e + I)),   I += 3 e dt, unless the output is at its end and e pushes further
roll  = stick · min(1, roll_full_to / v)
```

### Steps

`scripts/check.sh` passes at the end of each. **No reference of the lab may change.** Keep a release build from before step 1, and compare pictures of car, plane and
boat with it. Commits after 2, 4, 6 and 7.

1. **Engine and air.** `forces/jet.rs` (`JetConfig` with its `check`, `Jet`); in `plane.rs` `engine` and `jet` optional, exactly one, `propulsion()` and `engine_position()` choose.
   Drag near Mach 1 in `Foil::apply`. `forces/air_brake.rs` (`AirBrakeConfig`, `AirBrake`): drag `1.2 · 2 · height · length · sin²(angle) · handbrake`, at the plates, in air only.
   `Terrain::update` skips chunks far below. `PlaneConfig::stall_speed()`, moved from the helper in `tests/plane.rs`.
   *Tests:* thrust at rest, at speed, in water; 3 s to full, longer from idle; a file with both engines or none is refused; the drag is bit for bit as before under Mach 0.75; a plane at 300 m has no
   chunks, one that dives at 250 m/s has them before it hits; the nine points against the true height of 200 chunks in the alps.

2. **Stabiliser and the aircraft.** `forces/stabiliser.rs`; `Step::controls` handed on in `Simulation::step`; `Simulation::moved(vehicle)` gives the controls as the models left them. `assets/vehicles/jet.toml`.
   *Tests* (`crates/sim/tests/jet.rs`, as in the trials): stands level and does not creep; off the ground within 500 m; 200 to 215 m/s; hands off at 70, 100, 150 and 200 m/s, 40 s without a stall or
   more than 3 g; full stick from 60 to 250 m/s under 7 g and under the stall angle plus 3; recovers from a stall; glides 1 in 5 to 7 with the brake; stops within 450 m; crashes stay above the ground, with a shell;
   a step under 0.3 ms. Add it to the lists in `tests/files.rs` and `shell.rs`, and a scenario `jet-takeoff` to the lab.
   If the brake or the angle limit miss these numbers, change the file, not the test.

3. **In the game.** `move_flaps` reads `moved`. A start in the air is at `max(45, 1.4 · stall_speed)` (45 for the plane, as today; about 70 for the jet). Help: "Space  air brake and wheel brakes" for a plane that has one;
   legend: "thrust of the engine" with a jet. Sound: dial `jet`, and in `Synth` a whine (two notes, 1.5 to 3.5 kHz with the revs, quiet) and a roar (noise under 200 to 700 Hz, growing with the thrust)
   instead of `engine()`. *Tests:* starting speeds; the jet is silent as a piston engine; no clipping (as the other samples of sound).

4. **As drawn.** The plates of the air brake from the physics (`view/surfaces.rs`), with `[air_brake] paint` in the look. `blades` and `mount = "propeller"` are refused without a propeller.
   `jet.look.toml`: a slim fuselage (loft) with a pointed nose, closed canopy for two, an intake each side, a nozzle with a dim glow inside, low wing, tail. `[camera] behind = 14`, `above = 3.5`. It fills its hull box, like the others.
   **Stop and show it:** pictures (runway, climb, turn, brake open, landing), a sample of the sound, and the command to fly it. To be judged: how it answers, the sound, the brake.

5. **Ground at speed.** Repeat the trial with the real jet: 40 s at full speed 100 m above the alps and the coast. Wanted: no hole nearer than 3 km, 58 frames a second or more, no step above 6 ms.

6. **Folding wheels.** `folds = true` in `[steering]`: in when nothing touches and the speed is above 1.6 times the stall, out below 1.4, in 3 s. The rest length of each leg goes to zero, so wheel and
   leg are drawn where the physics has them; folded, a leg feels no ground. Not tried: if it needs more than this, stop and go back to planning.

7. **Documents.** `airplane.md` ("A jet": thrust beside the propeller, the stabiliser and its law, the brake, measured figures, limits), `assets.md` (the three tables, the variant), `world.md` and `architecture.md` (colliders, controls handed on),
   `testing.md`, README, decision `0018` (a stabiliser that changes the controls; the thrust law; what is left out), `docs/plan.md` to a few lines.

**Stop and go back to planning** if a reference of the lab moves, if the stabiliser needs different gains at different speeds to stay steady, or if two attempts at one problem fail.

## M9. Extensions to choose from

- **Vehicles:** a helicopter, with a plan of its own: a fourth kind, with a rotor, its own controls and help to keep it steady.
  A flying boat with one central hull.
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
- No plane with both wheels and floats has been tuned.
- The instruments and sound of the amphibious car change at once: wheels that touch and leave the bottom in the
  shallows could make them flicker.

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
