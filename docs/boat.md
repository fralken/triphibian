# The boat

A small open motorboat with an outboard engine, 5 m long and 900 kg. It is driven with
`--vehicle boat`; its values are in [`assets/vehicles/boat.toml`](../assets/vehicles/boat.toml). `--vehicle trawler` is a heavy,
slow one, made of [files alone](assets.md#the-shipped-variants).

## What it is made of

| Part | Model | What it does |
|---|---|---|
| hull | `Floating` | floats, resists the water, planes, takes the waves ([water.md](water.md)) |
| engine | `Outboard` | pushes and steers |
| leg and skeg | `Foil` | the leg turns with the helm and steers with the engine off; the skeg keeps the course |
| above water | `Drag` | air resistance |

Nothing in the physics says "boat": the hull is the same code that floats a car, and the leg is the
same code as a wing, in a denser fluid. What makes it a boat is its shape, its weight and its
engine. A vehicle file with an `outboard` table and no axles is read as a boat; a car may have
one too, and [swims](car.md#a-car-that-swims).

## The engine

`crates/sim/src/forces/outboard.rs`. The thrust is that of a propeller: the static thrust at rest, falling
with speed as the shaft power allows.

- **Helm.** The whole engine turns, 35 degrees to each side, and the thrust with it. With the helm
  to the right the propeller pushes the stern to the left, and the boat turns right.
- **Out of the water.** The thrust is multiplied by the wet share of the propeller disc (radius
  0.18 m), so a boat that jumps off a wave loses its push.
- **Astern.** Half the thrust.
- **Revs.** They follow the throttle at 6000 rpm per second.

## The hull's shape

The box used for collisions is 1.9 by 0.9 by 5 m. For the water, the front 2 m narrow to 0.1 of
the width, the bottom has a 15 degree V, and half of the volume keeps water out. The centre of mass
is low and aft of the middle. At rest the boat draws about 0.19 m.

The shape matters more than it looks. A first design tilted the faces of the bow downwards, as a
raked stem does: the boat was thrown off every wave at more than 20 g and rolled over in turns. The
sides of the bow now part the water and its bottom is level. To judge a change to the hull, try it
on many seeds, with waves from ahead, abeam and astern: one sea proves nothing.

## How it behaves

On calm water, with the standard file:

| | |
|---|---|
| top speed | about 17 m/s (62 km/h), planing: the hull rides higher than at rest |
| full helm from top speed | turns in about 21 m of radius, leaning into the turn |
| astern | backs up slowly |

In waves of 0.5 and 1 m it takes full helm from any direction without capsizing, with jolts of a
few g. The tests in `crates/sim/tests/boat.rs` hold these limits: 14 to 19 m/s, a radius of 8 to
25 m, never more than 60 degrees over, never more than 12 g. The game has waves of 0.3 m unless
`--waves` says otherwise; the `lab` has `boat-run`, `boat-turn` and `boat-waves`.

## In the game

- It starts in the open water nearest to the usual start, or to `--at`. On some seeds that is
  nearly 2 km from the airstrip. Flat worlds have no water, and a generated one may have none nearby, such as
  `desert`: the boat cannot be taken there, and the game says so.
- **Controls** are the pedals of a car: `W` for throttle, `S` to take it off and, pressed again
  when nearly stopped, to go astern. `A` and `D` move the helm.
- `T` puts it upright. If it is not in open water, aground or in the shallows, it is taken to the
  nearest.
- **Camera.** It chases from further back than the car's and does not follow the slope of the
  hull, or the view would nod with every wave. A hard blow shakes the view, as in
  [every vehicle](airplane.md#camera); ordinary waves do not.
- **Wake, spray and sound** of the water follow the hull ([water.md](water.md#what-the-game-draws-and-plays)).
- **Instruments:** speed, engine speed, throttle, gear (`F` or `R`) and the height of the waves when there are any.
  All seas are equally steep, larger waves being longer too, so the eye alone cannot tell their height.
- **Drawn** ([`boat.look.toml`](../assets/vehicles/boat.look.toml)): the hull follows the plan shape the physics floats
  and stays inside the collision box; a low cabin, from the end of the foredeck to the open cockpit aft, is shut off from the cockpit by a
  bulkhead and has its roof at the top of the box, so it adds nothing to what collides or floats; the floor of the cockpit is above the water line, since the
  sea would be seen through anything open below it. The engine hangs outside the box, turns with
  the helm, and its propeller spins with the revs, much more slowly than a real one so that the
  eye can follow it.

## Limits

- What collides is as wide at the bow as in the middle, so the bow touches the shore a little before it is seen to.
- Things in the open cockpit lie at the height of its rim.
- The engine does not tilt up. Ashore the motorboat stands on its bow and on the tip of the leg, with the stern some 40 cm over the sand; the trawler, whose propeller
  is no lower than its bottom, lies flat.
- Water pushes on the hull as it was before it was [dented](bodywork.md).
- The wake and spray are pictures: they do not move the water.
- No trim of the engine, no wind on the hull beyond air drag, no current.
