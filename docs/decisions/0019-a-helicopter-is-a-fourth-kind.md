# 0019. A helicopter is a fourth kind, with a disc for a rotor and an aid that holds the spot

Status: accepted

## Context
A helicopter has wings of a sort, flies and has a tail, but its controls mean something else: no lever that stays where it is left, no
speed below which it falls, a start and a landing anywhere. Decision 0017 keeps few kinds and gives them parts of each other.
Its rotor turns some 10 degrees in a step, and without help it falls over within seconds. In the trials a simulated
pilot with keys needed 465 presses a minute to hold it over a spot, and crashed when a little slower.

## Decision
- **A fourth kind**, `VehicleConfig::Helicopter`. A file with a `[rotor]` is one. It reuses the hull, tail surfaces, floating and
  bodywork of the others.
- **The rotor is a disc.** Its push follows from the pitch of the blades and from the air drawn through it, and that air from the momentum it gets.
  The speed of the rotor is part of the state, so power is a limit.
- **The aid holds the spot.** The stick asks for a tilt, the lever for a climb, the pedals for a rate. Let go, it stops, stays
  and keeps height and heading. It is a table of the file, `[hold]`, and a force model that comes first, as in decision 0018.
- **Gains come from the mass and inertia in the file**, so that another helicopter needs no tuning.
- **No new keys.** W and S climb and sink, and spring back to the middle; `Controls::throttle` at 0.5 holds the height.
- **It stands on skids or on floats**, one of the two; the floats are the table of the seaplane, as in decision 0017.
- **Skids are solid boxes without springs**, and the rotor is solid too: what is drawn must be what touches.

## Alternatives
- **A plane with a `[rotor]`.** Controls, instruments, camera and start would each need a case for it, which is what a kind is for.
- **Blades worked out one by one.** They would need much shorter steps, for effects that are hardly felt from outside.
- **A force upwards and no rotor speed.** No ground effect, no limit of power, no descent without an engine.
- **An aid that only holds the tilt.** Closer to a real light helicopter, but it drifts 180 m in half a minute, and
  needs five times as many key presses.
- **A lever that stays**, as in the plane. Holding a height would be a search for the right place, all the time.

## Consequences
- The files, the behaviour and the references that existed did not change.
- Code that asks for the kind must name the fourth one: the compiler shows every place.
- `flies()` says whether a vehicle is at home in the air; `is_plane()` stays for what only wings have.
- Left out: engine failure, blades that break, a rotor in its own wash, coupling of the axes, dust under the rotor, loads on a rope.
