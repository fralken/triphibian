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
| M9b | Jet | done | [airplane.md](airplane.md#a-jet) |
| M9c | Helicopter | next | [below](#m9c-a-helicopter) |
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

## M9c. A helicopter

### Context

A helicopter is not a plane with another engine: it stands still in the air, has no lever that stays, and left alone it falls over. The trials asked
whether it can be held still from the keyboard, with how much help, and with which controls. **Outcome:** `--vehicle helicopter`, a light machine of 1100 kg
on skids that lifts off from anywhere, stops over a spot when the keys are let go, and flies at 220 km/h. No new key. The other vehicles do not change, to the bit.

### What the trials found

Four levels of help, on the same machine. A simulated pilot sees everything a quarter of a second late, has only keys (with the ramp of the game), and must hold a spot for a minute.

| Help | Hands off for 30 s | Pilot deciding 10 times a second: presses a minute, calm / wind 8 m/s | Deciding 3 times a second |
|---|---|---|---|
| none | on its side after 17 s | 465 / 856 | **crashes** |
| the stick asks for a rate of turning | drifts 180 m | 117 / 286 | holds within 4 to 5 m |
| the stick asks for a tilt | drifts 180 m | 285 / 460 | holds within 5 m |
| **stops over the spot, holds the height** | **stays within 1.5 m, wind or not** | **58 / 88** | holds within 5.5 m, 5 presses |

The rest is with the last one:

- Hover takes 60 % of the engine (57 % near the ground) and a bank of 2.5 degrees to the left, against the push of the tail rotor: as in a real one, and nobody wrote it.
- Full forwards: 146 km/h after 10 s, 223 km/h at the end, height kept within 3 m. Let go, it stops in 26 s and 750 m; with the stick back, 19 s and 515 m.
- Climbs 8 m/s, sinks 6 m/s, turns on itself at 98 degrees/s and moves under 1 m meanwhile.
- `S` held from 60 m: touches the ground at 0.2 to 0.35 m/s. Lands on slopes of 0.1 and 0.2, in wind, and stays.
- 24 runs of random keys for 30 s: never beyond 43 degrees of pitch and 49 of bank.
- Gains halved or doubled, and a machine 2.5 times as heavy with its engine to match: the same results, so the gains can follow from the mass and need no tuning by hand.
- **A rotor that hangs free on its mast turns over in 7 of those 24 runs**: `stiffness` must not be near 0.
- Without an engine it comes down at 13 to 14 m/s straight, 9 with some speed, the air keeping the rotor turning. Nobody wrote that either.
- Standing on the ground, a sideways stick turned it over. With the disc held level until it is asked to climb, it does not move.
- A step costs 0.18 ms, 0.19 with bodywork and a solid rotor.

Not tried: the game itself (camera, sound, feel), water, the tail boom as a solid part.

What changed when steps 1 and 2 were built:

- **It drifted off its course**, 41 degrees in 40 s of flying forwards: nothing held it. With `A` and `D` let go the aid now keeps the heading, with the
  tail rotor when slow and with bank when fast: 2.5 degrees.
- **On water it lay on its side by 17 degrees and spun.** The cabin floats on more of its volume, `share = 0.8`, and the pedals keep acting: a bank of 3 degrees and a steady heading. It still drifts at 0.5 m/s, pushed by the tail rotor.
- **Without the aid** it does not roll over at once, as the trial did: it leans 30 degrees within 8 s, wheels down, and reaches the ground after 37 s.
- The rotor, the aid and the rest cost 0.02 ms a step, beside the 0.17 ms of any deformable bodywork.
- Upside down on the ground the rotor keeps turning unharmed: nothing breaks yet.

And with steps 3 and 4:

- Rotors, boom and skids are not parts with a `mount` of their own, but a `[helicopter]` table with their paints: place, size and width of the blades come
  from the physics, as for wings and floats. The legs of the skids are `[struts]`.
- The speed shown is that over the ground, not through the air: in wind it would read 29 km/h while standing over a spot.

### Decisions

| Topic | Decision | Why |
|---|---|---|
| Kind | a fourth one, `VehicleConfig::Helicopter`; a file with `[rotor]` is one | controls, camera, instruments and start differ from those of a plane. The `match`es spelt out by kind show every place to decide |
| Reused | `PlaneBodyConfig`, `SurfaceConfig` (tailplane and fin), `BuoyancyConfig`, `ShellConfig`, `Drag` | |
| Rotor | one disc, not turning blades: thrust from the pitch of the blades and the air through the disc, that air from the momentum it gets | blades would turn 10 degrees a step. The disc still gives ground effect, more lift with speed, tilt against the mast, and landing without an engine |
| Rotor speed | kept, moved by engine and drag; a governor holds it, and lowers the blades when the engine cannot | so that power is a limit one feels |
| Aid | `[hold]`, optional: a `ForceModel` that comes first and changes `step.controls`, as `Stabiliser` does | decision 0018 foresaw it. Without the table the stick moves the rotor itself, for those who want to try |
| Keys | **arrows** tilt it, **W / S** climb and sink, **A / D** turn it. Let go: it stops and holds its height | the same keys as the plane. Only W / S spring back, instead of leaving a lever |
| Lever | `Controls::throttle` 0.5 holds the height, 1 climbs, 0 sinks | no new control. On the ground 0 and 0.5 both rest |
| Height | loses tilt, not height, when the engine is at its limit | full forwards flew it into the ground |
| Skids | two solid boxes, no springs | the simplest; landings are soft |
| Solid rotor | two thin boxes crossed at 45 degrees, half side 0.7 radius; the boom a box from the hull to the tail rotor | what is drawn must be what touches |
| Left out | engine failure, blades that break, a rotor in its own wash, coupling of the axes, dust under the rotor, floats, loads on a rope | the last three can come later |

### The physics file

`assets/vehicles/helicopter.toml`; numbers of the trials:

```toml
[body]                       # as for a plane
mass = 1100.0
half_extents = [0.75, 0.75, 1.6]
centre_of_mass = [0.0, -0.1, 0.0]
inertia = [2600.0, 2400.0, 800.0]
drag_area = 0.9
friction = 0.5

[rotor]
position = [0.0, 1.45, 0.0]
radius = 5.0
solidity = 0.032             # share of the disc covered by blades
rpm = 400.0
inertia = 450.0
power = 220000.0
collective = [0.0, 16.0]     # degrees, blades with the lever down and up
cyclic = 12.0                # degrees, greatest tilt by the stick
stiffness = 30000.0          # N m for each radian the disc tilts against the mast

[tail_rotor]
position = [0.0, 0.5, 5.8]
thrust = 1800.0              # N, at the most

[boom]                       # a solid box from the back of the hull to the tail rotor
height = 0.3                 # of its middle
width = 0.24
depth = 0.24

[skids]
track = 1.0                  # half, m
bottom = -1.35
length = 3.0

[hold]
tilt = [25.0, 40.0]          # degrees, ahead and across
climb = 8.0                  # m/s
sink = 6.0
turn = 80.0                  # degrees/s
strength = 1.0
```

Two `[[surfaces]]` (tailplane, fin) from the trials, `[buoyancy]` and `[shell]` from `plane.toml`.

The law of the rotor: `v` the speed of the hub through the air, `tip = Ω R`, `μ` the part of `v` along the disc over `tip`, `w` the part through it, `u` the air drawn down, `θ` the pitch of the blades, `σ` the solidity:

```text
T  = ½ σ a (θ (⅓ + ½ μ²) − ½ (u + w) / tip) ρ A tip²      a = 5.7, kept between −0.06 σ and 0.16 σ of ρ A tip²
u → T / (2 ρ A √(v_along² + (w + u)²)) · (1 − (R / 4h)²)   in 0.1 s; h: height of the hub, for the ground effect, within 2.5 R
P  = T (1.15 u + w) + σ c / 8 · ρ A tip³ (1 + 4.65 μ²)     c = 0.011
tilt → stick · cyclic + 16 / (8 Ω) · rate − (8/3 θ − 2 (u + w) / tip) μ      in 16 / (8 Ω) s, about 0.05
hull: T along the tilted disc, at the hub;  stiffness · tilt;  P_engine / Ω against the blades
Ω' = (P_engine − P) / (Ω I)
```

The law of the aid, all gains from the mass and inertia of the file, times `strength`:

```text
tilt asked  = stick · tilt,  plus, with that axis let go,  0.11 · speed over the ground + what is built up (for wind)
              ahead: at any speed, up to 8° (15° when slow);  across: only under 8 to 16 m/s
              less when it sinks 0.7 m/s or more below what was asked
rate asked  = 3 · (tilt asked − tilt);   stick out = 6 · inertia / (m g h + stiffness) / cyclic · (rate asked − rate) + built up
nose        = turn · pedals, and when fast the rate that goes with the bank
climb asked = lever; in the middle, back to the height where it was let go;
              never faster than 0.6 + 0.45 · clearance under the skids
standing    = skids within 0.12 m of the ground and no climb asked: disc level, blades flat
```

### Steps

`scripts/check.sh` passes at the end of each. **No reference of the lab may change.** Keep a release build from before step 1, and compare pictures of car, plane, jet and boat with it.
Commits, when asked for: after 2, 4 and 5.

1. **Rotor.** `forces/rotor.rs`: `RotorConfig`, `TailRotorConfig` with their `check`, `Rotor`. `Telemetry::rotor: Option<RotorTelemetry>` (speed, tilt, thrust), and an entry in `engines`. In water the blades push nothing.
   *Tests:* hover power within 5 % of `P` above worked out by hand; more thrust near the ground and with speed; rotor speed held; no engine: it keeps turning on the way down; the hull is turned against the blades; nothing in water; bad values refused with a message.

2. **Aid and vehicle.** `forces/hold.rs` (`HoldConfig`, `Hold`); `vehicles/helicopter.rs` (`HelicopterConfig`, `vehicle()`, `ride_height()` from the skids); `VehicleConfig::Helicopter` in every `match` of `sim`.
   `has_wheels()` asks for wheels, instead of being "not afloat". The clearance under the skids counts water as ground: the trials did not.
   *Tests* (`crates/sim/tests/helicopter.rs`, from the trials): 30 s hands off within 3 m, wind 0 and 8; the simulated pilot, both rates; 200 to 235 km/h with the height within 5 m; stops within 35 s; `S` held touches under 0.6 m/s, on ground and on water; slopes 0.1 and 0.2;
   sticks on the ground do not move it; 24 runs of random keys without an upset; turned over near the ground it comes to rest; strength 0.5 and 2; a step under 0.3 ms. Add it to `tests/files.rs` and `shell.rs`, and `helicopter-hover` to the lab.

3. **In the game.** `input.rs`: `read_hover`, as `read_flight` but W / S and the triggers through a `Ramp`, giving `0.5 + 0.5 · ramp`. `physics.rs`: starts in the air standing still; `is_plane()` stays false, `flies()` is new for the haze.
   Camera: `follow`, with `follow_slope = false`. HUD: speed, height, climb, heading; engine power and rotor speed in %; own help and legend. Sound: the engine, quiet, and the beat of the blades (blades times turns a second, louder with the thrust); no stall warning, vapour or trails.
   *Tests:* keys let go give 0.5; the start in the air; the text of the help; no clipping.

4. **As drawn.** `mount = "rotor"` (tilts with the telemetry, spins about the mast) and `"tail_rotor"`; blades and a faint disc: at 6.7 turns a second both are seen. Skids and boom drawn from the physics.
   `helicopter.look.toml`: rounded closed cabin with much glass, mast, thin boom, fin. The tests that keep a look inside the hull box must allow the boom.
   **Stop and show the user:** pictures (ground, hover, fast, turn, dusk), a sample of the sound, the command to fly it. To be judged: how fast it answers, whether letting go should stop it sooner or later, the camera, the sound.

5. **Documents.** New `docs/helicopter.md` (rotor, aid, measured figures, limits); `assets.md`, `architecture.md`, `testing.md`, README, `CLAUDE.md`; decision `0019` (a fourth kind; a disc instead of blades; an aid that holds the spot); `docs/plan.md` to a few lines.

**Stop and go back to planning** if a reference of the lab moves, if the aid needs gains of its own for this machine, or if two attempts at one problem fail.

## M9. Extensions to choose from

- **Vehicles:** a flying boat with one central hull.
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
