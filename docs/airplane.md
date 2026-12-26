# The airplane

How an aircraft is built from the pieces of [physics basics](physics.md) and the car's
[wheels](car.md), and what was simplified.

## One step

An aircraft is a hull plus a handful of force models, all described by a `PlaneConfig`, read from
[`assets/vehicles/plane.toml`](../assets/vehicles/plane.toml). In each step of 1/240 s:

1. every **strip** of wing, tailplane and fin finds the air it meets and pushes the hull;
2. the **propeller** pushes along the nose;
3. the **gear**, three wheels on struts, is the car's wheel model on its own legs (a [seaplane](#on-floats) has
   floats instead);
4. **drag** of the fuselage, which the strips do not account for, pushes against the motion.

Nothing flies the aircraft or keeps it level. It moves because of these forces and gravity, and the
pilot changes them through the controls.

## Lifting strips

A wing is not one force. Cut into strips along its span, each strip meets its own air: the speed
of the aircraft there **plus the speed the rotation of the hull gives that point**, minus the wind.
That is where stability comes from, without any special rule:

- When the aircraft pitches up, the tail moves down through the air, its strips see more angle of
  attack, and push the nose back down. That is **pitch damping**, and it comes from the tailplane
  being far from the centre of mass.
- When it rolls, the wing going down meets air from below and gains angle of attack, the one going
  up loses it. That is **roll damping**.
- A fin behind the centre of mass turns the aircraft into the wind like a weathervane.

Each strip takes the part of the air along its chord and across its normal, as an angle of attack
`α` and a dynamic pressure `q = ½ ρ v²`, with the density `ρ` of the fluid where the strip is (a
strip across the surface of the water gets a mix, see [architecture.md](architecture.md)). The
air along the span does not count. Lift is at right angles to the flow and drag along it:

```text
F = q · S · (CL · lift direction − CD · flow direction)
```

### The lift curve

For one strip `CL` and `CD` follow `α` like this (`Section::coefficients`):

| Range | Lift | Drag |
|---|---|---|
| attached flow | `a · (α − α₀ + flap)`, with the slope `a = 2π·AR/(AR+2)` of a finite wing | `CD₀ + CL²/(π · 0.8 · AR)` |
| past the stall | `sin 2α`, a flat plate | `CD₀ + 2 sin² α` |

The strip moves from one to the other over 10° of angle, from 2° before its stall angle, by a
smooth step: it loses lift gradually instead of at one angle, as real wings do. `α₀` is the angle
of zero lift, negative for the curved section of a wing. The lift never goes above 1.2 times what
the stall angle gives. The flat plate also gives the right answer when the aircraft flies backwards
or sideways, and a strip in water is the same code with a different density.

`Section::stalled(α)` tells the instruments and effects whether the flow has separated.

### Controls

An aileron, elevator or rudder is not drawn into the physics as a hinge: it **adds to the angle of
attack of the strips it is on**, in proportion to the input (`control`), with the sign that makes
it do what the pilot asks. Ailerons are on the outer wing strips and move opposite ways, so one
wing gains lift and the other loses it. The tailplane carries the elevator and the fin the rudder.

With the aircraft standing still `q = 0`, so the controls do nothing (tested). The stall angle of a
strip does not move with the control: a moving part adds lift, not a later stall.

## Propeller

```text
thrust = throttle · T₀ / (1 + v · T₀ / (η · P))
```

with `T₀` the static thrust, `P` the shaft power, `η` the efficiency and `v` the speed of the air
coming from ahead. At rest it gives `T₀`; fast it tends to `η·P / v`, the power divided by the
speed, so thrust falls as the aircraft speeds up, and the top speed is where thrust meets drag.
Thinner air than at sea level gives less. The engine speed follows the throttle with a delay, and
the air turning the propeller adds a little. It is only used for the sound and the disc drawn.

**With the throttle closed the propeller brakes.** The air turns it and the engine, and that takes
energy from the aircraft. It is modelled as the drag of a flat plate of `idle_drag_area` (0.2 m²
in the standard aircraft, against a disc of 2.8 m²):

```text
drag = ½ ρ · idle_drag_area · v² · (1 − throttle)²
```

The factor fades the drag out as the throttle opens, so that it is gone at cruise power. The
thrust reported to the game is the net one, negative at idle, and the white arrow then points
backwards. A file without the value has no such drag.

## Landing gear

The same `Wheel` as the car's, on three legs: its suspension, tyre and brakes work as described in
[car.md](car.md). What differs:

- Brakes come from the brake pedal, applied to the main wheels only; the nose wheel has none.
- The **nose wheel steers** with the rudder pedals, up to 30°, less the faster the aircraft goes
  (half at 14 m/s), so that a fast run is not twitchy. In the air the rudder alone turns the
  aircraft.
- A wheel in the air is slowed a little by its bearings, so that it stops spinning after take-off.

## On floats

[`seaplane.toml`](../assets/vehicles/seaplane.toml) is the standard aircraft without wheels, on two floats, with a
stronger engine. An aircraft needs wheels or floats, and may have both, though no file with both has been
tuned. One without wheels lives on the water: it starts there, and `T` takes it back there.

- **Floats** are described by `[floats]`. They are hulls like that of the boat, cut at a **step** without which the
  aircraft would never leave the water: see [water.md](water.md#floats-and-their-step). They are fixed to the
  fuselage: the water gives way, so there is no spring. They are solid and hit things; the legs that hold them
  are only drawn.
- **Two small rudders in the water**, one behind each float, are lifting strips like the one on the fin and move with it.
  Without them it would hardly turn when slow. They leave the water once the floats plane.

**To take off** open the throttle, pull the stick back and **hold it there until the aircraft flies**. Among waves it hops
from one to the next for some ten seconds first. With the stick let go between two hops, the tips of the
floats dig in: it turned over in 36 trials of 36, and in none of the 36 with the stick held.

| Check | Result |
|---|---|
| at rest | level, nose 4° up |
| take-off, calm sea | off after 21 to 24 s and some 520 m, at 39 m/s |
| take-off, waves of 0.3 and 0.6 m | off for good after 20 to 23 s, in 4 seas of each |
| landing with a flare | up to 3 g on a calm sea, 10 to 13 g among waves of 0.3 to 1 m |
| rudder hard over, slow | turns with a radius of 18 m |
| engine off, waves of 2 m from the side | leans up to 9° |

`cargo test --release -p triphibian-sim --test seaplane -- --nocapture --test-threads=1`

**Limits.** In waves of 0.6 m and more, some of the versions tried turned over with the stick held still, or when landed without a
flare. It also takes off in waves of 1 m, flown by hand in the game; no test covers that.

## The hull

An aircraft is not a box, so two things are given in the vehicle file instead of worked out:

- **Inertia** (`inertia`): the resistance to turning about each axis. A box the size of the
  fuselage would give a sixth of the roll inertia in the file, because it has no wings: roll would
  be far too quick.
- **Collision boxes of the surfaces**: each strip also has a thin box in the hull, so that a wing
  tip or the tail can touch the ground. They add no mass: the mass and the centre of mass are the
  ones in the file ([decision 0010](decisions/0010-strip-foils-and-hull-parts.md)).

The fuselage can be [dented](bodywork.md). Wings, tail and propeller do not bend: a wing that hits a
pole stops or turns the plane, and stays whole.

## Wind

The air moves: `Environment::fluid` gives the density and the velocity of the air at a point and
time, and every strip and the propeller use that velocity, so wind needs no special case. In the
generated world ([world.md](world.md)) it is a steady breeze with gusts, off by default.

## No driver aids

The car gets help (steering limited at speed, traction control). The aircraft gets none: no
auto-levelling, no stall limiter. Pitch, roll and yaw are the surfaces' own, so a stall is a stall,
and an aircraft left alone in a turn goes on turning. What makes it flyable with keys is gentler:
a key moves the stick gradually (as steering keys do, over `--steer-time`), and the throttle is a
lever that stays where it is put.

## Measured behaviour of the standard aircraft

900 kg, 11 m span, 15 m² of wing in the six strips, 180 kW.
`cargo test -p triphibian-sim --test plane -- --nocapture --test-threads=1`

| Check | Result |
|---|---|
| at rest | wheel loads 1532 + 3649 + 3649 N, the weight; pitch 0.6° |
| take-off, full throttle | lifts off after 248 m at 32.1 m/s; 15 s later 62 m up and climbing 8.5 m/s |
| hands off at 45 m/s, throttle 0.6 | height within 4 m in a minute, speed 44.5 m/s |
| engine off | glides at 43 to 45 m/s, sinking 6.1 m/s: 1 in 7.2 (1 in 9 before the propeller braked) |
| throttle closed at 45 m/s | the propeller pulls back with 247 N, as the plate says |
| stall | at 24.6 m/s; the wing alone gives `√(2mg/(ρ S CLmax))` = 25.8 m/s |
| full aileron | rolls at 75°/s |
| full elevator | 26° of pitch after 0.8 s |
| controls at a standstill | no moment |
| a strip in water | forces 800 times those in air, as the density |
| one step | about 0.01 ms |
| from the home runway of seeds 1, 42 and 1000 | lifts off after 248 m; in 6 m/s of wind it needs the rudder and drifts 4.5 m |

The measured stall is 5 % under what the wing alone gives; the test accepts 12 %, since it slows
the aircraft gradually while an autopilot holds its height, with the engine idle.

## Trying it without graphics

```sh
cargo run -p triphibian-lab -- plane-takeoff --seconds 25 --out takeoff.csv
cargo run -p triphibian-lab -- plane-glide --vehicle my-plane.toml --out glide.csv
```

The CSV has the position, orientation and velocity of the hull, then the airspeed, angle of
attack, lift, thrust and the controls.

## In the game

```sh
cargo run --release -p triphibian-game -- --vehicle plane                    # from the runway
cargo run --release -p triphibian-game -- --vehicle plane --altitude 300     # already flying
cargo run --release -p triphibian-game -- --vehicle plane --wind 8           # with a breeze
cargo run --release -p triphibian-game -- --vehicle biplane                  # another plane, made of files alone
cargo run --release -p triphibian-game -- --vehicle seaplane                 # from the open sea
cargo run --release -p triphibian-game -- --vehicle plane --demo --altitude 400   # a hard turn and a stall
```

The vehicle is chosen when the game starts. Keys are listed on screen and in the
[README](../README.md#flying). The instruments show airspeed, height above the sea and above the
ground, climb rate, throttle, engine speed, angle of attack and the load on the wing in g, which counts wing and
tailplane but not the upright surfaces. Two
of them are easy to misread. The **airspeed** is against the air, so with `--wind` it is not the
speed over the ground, which is not shown. The **climb rate** is the vertical part of the velocity
over the ground. The angle of attack reads 0 below 10 m/s, where the direction of the flow means
nothing. A third line shows the **heading** of the nose, the wind when there is one, the waves for a seaplane, the seed and
`PAUSED`. The heading and the direction the wind comes **from** are bearings: 0 is north (-z), 90 east (+x). With the
two equal the wind is on the nose. The speed of the wind is the steady one that was asked for: gusts, which are what
tips a wing, come on top of it, and near the ground it is about half. `STALL` appears in red in
the bottom right corner, on the line of the instruments but at the other end and in their size, when
the angle of attack of the wing, smoothed over 0.3 s, is within 3° of its stall angle. In level flight that is about 7 % above the stall speed (26.5 against 24.8 m/s in the test).
The smoothing is there because a key pulls the stick right back in half a second: the angle swings
to the stall angle and back at every take-off, and the aircraft flies on. The warning ignores a
swing like that and sounds when the wing is held at the edge. Starting in the air gives 45 m/s and
part throttle. An aircraft that flies into the sea stays there, afloat on its fuselage ([water.md](water.md)); `T`
takes it to the nearest dry land, with the throttle at idle. `F` shows the forces,
with a legend: besides the wheels' arrows, **cyan** for the air on each strip, **magenta** for a
strip that has stalled, **white** for thrust.

### How it is drawn

The fuselage is lofted through a few cross sections, and wings, tail and fin are drawn from the
same strips the simulation uses (`view/surfaces.rs`, `view/shape.rs`). Sections, colours and thicknesses
are in [`plane.look.toml`](../assets/vehicles/plane.look.toml). Each strip has a profile of the
classic four digit family: the wing 12 % thick with the camber that gives its angle of zero lift
(-2 degrees, about 2 %), tail and fin 9 % thick and symmetric, as their angle of zero lift is 0. A
control surface is the back 30 % of the same profile and turns about the hinge on its mean line.
Strips of one wing that meet have no face between them, and the wing and the tailplane go on
across the fuselage with a piece of the same profile, which is drawn only. The two propeller blades are narrow
wings at 20 degrees to the disc; above 15 revolutions a second they blur into a disc.

### Camera

It follows the nose, farther behind and higher than for the car, slowly enough that a turn is seen
from the outside. The horizon is kept level unless the aircraft goes over the top of a loop, where
the camera goes with it.

The view **shakes** once the wing has stalled, more the further it is past its stall angle, up to 10° past. Near the
stall it does not: there the wing still holds and the aircraft answers, and `STALL` and the beep are the warning. With
the stick pulled right back at half throttle the warning comes after 1.2 s, and the stall, with the nose beginning to
fall, after 5 s (tested).

A **blow** shakes the view too, of any vehicle, for about a quarter of a second. It goes by the jolt of the hull: its
acceleration over 1/60 s without the mean over 0.2 s, so that a steady 3 g turn counts for nothing. Whatever stops the
hull counts, be it a wall, the ground or the sea:

| | Jolt |
|---|---|
| pulling out of a dive with full stick | 1.2 g |
| motorboat at full throttle, waves up to 2 m | up to 1.3 g |
| landing at a sink rate of 1 to 3 m/s | 1.7 g |
| **the view begins to shake** | **2 g** |
| landing at 5 m/s | 2.6 g |
| seaplane turning over | 3 to 4 g |
| car against a wall at 3 and at 10 m/s | 6 and 16 g |
| **the view shakes most** | **20 g** |

The viewer can look round the vehicle, for the car as well. Dragging with the right mouse button,
or with the left one, which suits a touchpad, or moving the right stick with the right bumper
held, turns the camera about the vehicle's own up direction, and tilts it up or down within a
limited range; the wheel, or two fingers scrolling on a touchpad, or the D-pad, change the
distance.
Because the turn is about the vehicle's up and not the world's, it works the same on a slope and in
a roll. While looking round, the camera also aims at the middle of the vehicle instead of a little
ahead of it. `C` or a click of the right stick drops the offsets and goes back to the chase view, by
the nearest way round. The shown offsets follow the wanted ones with a short delay, so a click does
not cut.

### Effects

| Effect | Driven by |
|---|---|
| trails behind the wing tips, fading in a few seconds | load on the wing above 1.25 g, and speed |
| mist over the wing, left behind in the air | load above 1.6 g, or a strip near its stall angle |
| propeller: blades turning, then a disc | engine speed |
| control surfaces moving | the pilot's inputs |
| engine, wind and stall warning sounds | engine speed, airspeed, the stall warning |
| shaking of the view | the wing past its stall; a blow to the hull |

Trails are two crossed ribbons for each tip, so that they can be seen from any side; they use the
same module as skid marks, with fading added. The mist is made of camera-facing puffs (`bevy_hanabi`)
over each strip of the wing: a flat sheet over the wing was tried first and could not be seen
edge-on in a steep turn.

The engine sound is the car's, with its firing rate raised so that small loudspeakers can play it.
The wind is a rush of noise growing with the square of the airspeed; the warning is a beep at
780 Hz five times a second.

## Simplifications

- Flow is worked out per strip with no interaction between them: no downwash from the wing on the
  tail, no propeller slipstream over the wing, no ground effect.
- No propeller torque or gyroscopic effect: the engine does not twist the aircraft. The drag of
  the propeller at idle is a single number: it does not depend on the engine speed or on a stopped
  or feathered propeller.
- No Reynolds or Mach effects; the lift curve is the same at every speed.
- Flaps and retractable gear are not modelled.
- No fuel or engine failure, and dents do not change the flying.
- One standard aircraft. Its shape is drawn from the same strips, so another file gives another
  aircraft, although the fuselage drawn is scaled from the hull's box.
