# The car

How a car is built from the pieces of [physics basics](physics.md), and what was simplified.

## One step

A car is a `ForceModel` (`RunningGear`) on a box hull, plus a second one for air drag (`Drag`). Everything
it needs comes from a `CarConfig`, read from [`assets/vehicles/car.toml`](../assets/vehicles/car.toml).
In each step of 1/240 s it:

1. turns the road wheels towards the angle asked for;
2. chooses the gear, and asks the engine for torque at the speed of the driven wheels;
3. casts a ray down each strut to find the ground;
4. for each wheel, works out the load from spring, damper and anti-roll bar, then the tyre force
   and the new wheel speed, and pushes the hull at the contact point.

Nothing else holds the car up, steers it or stops it: the hull moves only because of the forces at
the four contact points, gravity and drag.

## Suspension

The ray starts at the top of the strut and runs along the hull's own downward axis. The spring
pushes with `k · compression + c · speed`, with a stiffer bump stop past the travel and a
different damping while extending. The ground can push but not pull. The anti-roll bar moves load
from the wheel that is less compressed to the one that is more.

The centre of mass is set below the middle of the hull (`centre_of_mass`), as in a real car, where
engine and floor are heavy and the roof is light.

## Tyres

A tyre pushes because its tread is deflected. The deflection `u` builds up as the tread slips over
the ground and is carried away as the wheel rolls:

```text
du/dt = slip speed - |rolling speed| · u / relaxation length
```

At speed this settles to the usual **slip ratio** (along the wheel) and **slip angle** (across
it). At rest nothing carries the deflection away, so the tyre behaves as a spring: a parked car
stays on a slope with no special rule, and there is no jitter at low speed
([decision 0007](decisions/0007-tyre-deflection.md)).

The force follows a reduced "magic formula": `grip = sin(C · atan(B · s))`, where `s` is the slip
as a multiple of the slip of best grip, and `B` follows from the shape `C`. It rises, peaks at
`s = 1` and then falls:

| Shape | Used for | Grip left when sliding fully |
|---|---|---|
| 1.5 | along the wheel | 71 % |
| 1.35 | across the wheel | 85 % |

Along and across share one limit, `friction · load`: a tyre that brakes hard has little left to
steer with. Friction is the surface's times the tyre's `grip`, and drops a little as the load
grows (`load_sensitivity`), so moving load from one wheel to another loses grip overall.

### Keeping it stable

Three details matter as much as the formula:

- The wheel is light and the tyre stiff, so the wheel speed is **integrated implicitly**, treating
  the force as a straight line in the slip speed for the step.
- Below 3 m/s a damping term stops the tyre spring from ringing.
- A tread that is not sliding keeps at most the deflection of best grip. Otherwise the tyres of a
  car that has just stopped could be left pushing hard against each other.

## Drivetrain

- **Engine**: a full-torque curve against speed, scaled by the throttle; engine braking with the
  throttle closed; a rev limiter.
- **Clutch**: not simulated as a part, only imitated. In first gear and reverse the engine starts
  at `launch_rpm` and climbs with the car until it meets the wheels at `clutch_rpm`, delivering
  torque all the while, as a slipping clutch would. Both speeds come down with less throttle.
- **Gearbox**: automatic, choosing by road speed so that wheel spin does not make it hunt. The
  drive is interrupted during a change. It changes direction only below 1 m/s.
- **Differential**: each axle has a `drive_share`; `limited_slip` drags the faster wheel and helps
  the slower. The inertia of the engine, seen through the gears, is added to the driven wheels.
- **Brakes**: torque per axle, plus a handbrake. Anti-lock braking is on in the standard car, so
  that it can still be steered while braking; with `anti_lock = false` the wheels lock, stop later
  and leave long marks.

## Driver aids

Keys and buttons ask for everything at once, so the standard car helps. Each aid can be turned off
in the vehicle file.

**Steering** (`aid_slip`). A tyre turned far past its best slip angle grips less, so at speed full
lock would only make the car plough on. The road wheels turn no further than

```text
atan(wheelbase · tyre grip · g / speed²) + aid_slip
```

the angle of the tightest turn the tyres can hold, plus the slip they need to hold it. When the
tail slides and the driver steers towards where it is going, the angle of the slide is added, so
that counter-steering is never short of lock. `aid_slip = 0` turns the aid off.

**Traction** (`[traction] limit`). The drive is cut back as the driven tyres go past `limit` times
the slip of best grip, along and across together, and is gone half a unit further. Without it, full
throttle in a turn spins this car. A limit above 1 leaves some wheelspin and marks. `limit = 0`
turns it off.

**Clutch on the handbrake.** While the handbrake is pulled the engine is disconnected from the
wheels, so it can be revved at a standstill and does not drag the car against the brake.

Steering keys are smoothed by the game, not by the simulation: the steering builds up while a key
is held, over `--steer-time` seconds to full lock, and goes back faster when it is let go. A gamepad
stick is used as it is.

## Character of the standard car

The car is tuned to be lively rather than true to any real one: tyres with `grip = 1.25` and a
strong engine. The **balance** between the anti-roll bars matters more than either: the stiffer
the front compared with the rear, the less eager the tail is to come round.

## Which wheels drive

The `drive_share` of each axle says how much of the engine it gets; together they add up to 1. So the
same car can be driven from the rear, the front or by all four wheels, with nothing but two numbers. The
standard car with other shares:

| | Rear (0, 1) | Front (1, 0) | All (0.4, 0.6) |
|---|---|---|---|
| 0-100 km/h on asphalt | 4.9 s | 6.3 s | 4.8 s |
| 0-50 km/h on snow | 7.9 s | 9.0 s | 4.2 s |
| steepest snow climbed from rest | 10 degrees | 9 degrees | 19 degrees |
| full throttle in a turn on asphalt, no traction control | spins | runs wide | runs a little wide |

None of this is written in the code: a tyre has one grip to share between pushing and steering, so the
axle that pushes is the one that lets go. A real front-driven car also has its engine, and so
its weight, over the front wheels: set `centre_of_mass` for that. `limited_slip` belongs on every driven axle.

[`offroader.toml`](../assets/vehicles/offroader.toml) is made for it: 0.4 and 0.6, wheels of 0.8 m, 0.3 m of travel,
0.39 m of clearance. It climbs 18 degrees of snow, reaches 165 km/h and leans up to 9 degrees when thrown from
side to side, without falling over. On snow with `limit = 0`, full throttle in a turn spins it.

The share is fixed. An axle does not get more when the other spins, and there is no lock between the two.

## A car that swims

Any car with a `[buoyancy]` table floats ([water.md](water.md)). [`amphibian.toml`](../assets/vehicles/amphibian.toml)
also moves there: it is the standard car with a hull that floats higher, a V bottom, a bow that narrows, and the
`[outboard]` of a [boat](boat.md) under the tail, with a fin and a steering leg.

**There is no switch between road and water.** Wheels and propeller take the same pedals and the same
steering all the time, and each pushes when it has something to push on. Near the shore both do, which helps
the car up the beach.

What the game shows does change, by one rule (`Physics::by_outboard`): the car **is in the water and no wheel
touches the ground**. Then the instruments, the sound and the reversing light follow the engine of the propeller,
since that of the wheels runs free, and the camera stays level instead of nodding with every wave.

The balance decides how it swims. With the centre of mass 0.1 m behind the middle it does 4 m/s; at 0.3 m the bow
rises and it planes at 8.2.

**Two `[[surfaces]]` hold it on its course**, as on the boat: a fin of 2 m under the hull, 0.2 m above the road, and the leg of the
propeller, which the helm turns like a rudder. The bottom alone hardly resists going sideways. Without them, at full
throttle on a calm sea, the car went straight on for 8 s with the helm hard over and then span round at 60 degrees per second; in waves it span at
once. With the fin alone it either hardly turned or span, by where the fin was: it takes both. A car may have such surfaces only if it floats. In the air they do next
to nothing, and the fin, like that of the boat, touches nothing solid.

| Check | Result |
|---|---|
| top speed, calm sea | 8.2 m/s (30 km/h) |
| the same, waves of 0.3 to 1 m | 4.7 to 7.7 m/s |
| full helm from top speed, calm sea | 68 degrees in the first 3 s, then 25 per second on a radius of 11 m, sliding by 17 |
| the same, waves of 0.3 and 1 m, 18 seas | 15 to 45 degrees per second, never on its side |
| in, half a turn and out again, beaches of 5, 10 and 30 % | always; dry 2.1 to 4.0 s after the shore |
| the same in waves of 0.3 and 1 m, on 12 % | 8 seas of 8 |
| 0–100 km/h on the road | 4.8 s |

`cargo test --release -p triphibian-sim --test amphibian -- --nocapture --test-threads=1`

## Measured behaviour of the standard car

`cargo test -p triphibian-sim --test car -- --nocapture --test-threads=1`

| Check | Result |
|---|---|
| at rest | wheel loads add up to the weight, 11 772 N |
| 15° slope, brakes on, or across the slope | no creep in 5 s |
| 0–100 km/h | 4.9 s |
| stop from 30 m/s with anti-lock | 36.7 m (ideal `v²/2μg`: 35.6 m) |
| stop from 30 m/s with locked wheels | 44.4 m |
| full lock at 20 m/s | radius 37 m (about 1.07 g) |
| full throttle and full lock | slides 5°, no spin |
| violent left-right at 25 m/s | slides 39° and recovers |
| ramp at 18 m/s | 0.8 s in the air, lands on its wheels |
| one step | about 0.04 ms |

## Trying it without graphics

```sh
cargo run -p triphibian-lab -- car-brake --seconds 6 --out brake.csv
cargo run -p triphibian-lab -- car-skid --vehicle my-car.toml --out skid.csv
```

Besides `car-brake` there are `car-accelerate`, `car-turn`, `car-skid` and `car-jump`. The CSV
adds speed, gear, rpm, controls and, per wheel, load, slip ratio, slip angle and spin.

## In the game

The game starts in the [generated world](world.md); `--world proving` gives a flat proving ground
with a ramp, a slalom, speed bumps, a few solid blocks and patches of gravel and sand, and
`--world slalom` a course to weave through, and `--world circuit` a paved circuit with [bends](world.md#roads-in-flat-worlds). Keys are listed on screen. `--vehicle` takes another vehicle,
such as `van` or `offroader`, or a [file of your own](assets.md#vehicles), `--demo` drives a short
stunt, `F` or `--arrows` shows the forces on the wheels, with a legend: load in green, grip in red,
or yellow when the tyre is sliding, and the velocity of the car in blue.

The simulation knows only pedals and a gear selector. The convention that a second press of the
brake engages reverse is in the game's input code.

### Instruments

The dial at the bottom left shows the speed in km/h along the nose of the car, without a sign (in reverse the gear says
`R`), and on its arc the engine speed from idle to the limiter. Beside it are the gear and, but in a flat world, the height above
the sea in metres. The rest of the screen is in the [README](../README.md#screen). A car with a propeller shows throttle, `F` or `R` and the speed of that engine while it
[swims](#a-car-that-swims). In the water `T` takes the car to dry land, as the help says. The car floats, low,
and stops quickly; how, is in [water.md](water.md).

### Camera

The chase camera sits behind and above the car, along the heading of the car (smoothed, so that it
swings round a spinning car instead of cutting through it) and along the slope under it. The
slope is the pitch of the nose, limited to 40 degrees and smoothed over about a third of a second;
roll is ignored. Without it the camera stays level, so on a climb it ends up looking along the road
and the car is seen from behind and below, not from above. The height above the road along its
perpendicular is the same on the flat and on a slope, and a test checks it.

The viewer can look round the car with the mouse or the right stick and return with `C`; see
[the aeroplane's camera](airplane.md#camera) for how that works, which is the same for both. So is the
shaking of the view after a blow.

### How it is drawn

Blocks of the size of the hull, with a cabin whose glass leans in from the sides of the body to a
crowned roof (listed in [`car.look.toml`](../assets/vehicles/car.look.toml)), four wheels, and brake and reverse lights that switch with the
telemetry.

Nothing of the cabin is drawn above the hull box the physics collides with: the top of the roof is
the top of that box, and the glass fills the space between the body and the roof. So a car on its
roof rests on what is drawn as its roof, and, when the car floats, the water line will agree with
the windows. The price is a low cabin, about 0.17 m of glass and a 0.05 m roof over the body. Over the bonnet and
the boot the hull is lower than the box, by its [outline](bodywork.md#the-outline-of-the-top), so what lies there rests on
what is drawn. Tests keep the roof at the top of the box and the outline at the height of the parts.

What is drawn on the hull is [dented](bodywork.md) with it. A wheel that meets a post or a wall is solid, and a hard blow
[bends its strut](bodywork.md#parts-that-bend): it is drawn where it then stands, and the car pulls aside.

### Effects

All effects read the telemetry and none writes to the simulation.

| Effect | Driven by |
|---|---|
| skid marks | `skid_intensity`: past the grip limit, actually sliding, and loaded |
| tyre smoke | the same, on hard surfaces |
| dust | speed and sliding, on loose surfaces, coloured by the surface |
| brake and reverse lights | brake pedal, gear |
| engine, squeal and gravel sounds | rpm and throttle, skid, speed on loose ground |
| sparks, crunch and scrape | [impacts of the hull](bodywork.md#how-the-game-shows-it) |

Marks are laid by the ribbon module (`effects/ribbon.rs`), which holds a fixed number of quads and
also draws the [wing-tip trails](airplane.md#effects). Particles use `bevy_hanabi`.

Sounds are synthesised. Each firing of the engine sets a few exhaust resonances ringing, over a low
drone at the firing rate that distorts as the throttle opens; the resonances are what is heard at
idle on small loudspeakers, which cannot play the firing rate itself. The note drops briefly at
each change of gear. The engine speed shown and heard climbs no faster than a real engine's. The squeal is filtered noise ringing
at three wandering pitches over a rougher scrubbing sound, since a single pitch sounds like a
whistle.

## Simplifications

- One ray per wheel: a sharp step is met without the backward push a round wheel would get.
- No camber, toe or suspension geometry: wheels stay upright in the hull.
- No clutch, no aerodynamic downforce.
- Rolling resistance does not depend on the surface.
