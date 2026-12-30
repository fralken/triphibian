# 0017. A kind of vehicle may take parts of another

Status: accepted

## Context
The laws of force do not know what they are mounted on, but a vehicle file is a car, a plane or a boat, and each
kind took only its own parts. A seaplane is a plane that floats like a boat, an amphibious car a car with
a boat's propeller. Controls, instruments and camera go by kind.

## Decision
- **The three kinds stay, with optional parts.** A plane may have `[floats]`, and then needs no wheels; a car that
  floats may have an `[outboard]`, and fins to steer by. The kind follows from the keys: `axles` make a car, else `outboard` a boat,
  else `surfaces` a plane.
- **The game asks what a vehicle can do**, not what it is called: whether it lives on the water (`afloat`), has
  wheels (`has_wheels`), has a propeller in the water (`outboard`), and which hulls meet the water (`hulls`).
- **There is no mode to change.** Wheels and propeller of a car always take the same pedals, and each pushes when it has
  something to push on. The engine shown and heard is the propeller's while the car is in the water with no
  wheel on the ground.
- **A float is two hulls with a step between them.** Water is taken to leave the bottom at the step: the upright
  face behind it feels nothing.
- **Fuselage and floats are one floating model.** The limit that keeps stiff forces stable is worked out over all their
  faces together; with a model each, every one would take the whole limit.

## Alternatives
- **Vehicles composed freely** from any parts. Controls, instruments and camera would have to change
  while driving, for few vehicles more.
- **Floats with a straight bottom.** Tried: at any power, tilt, width and V angle the plane stuck at 5 to 18 m/s, and it
  needs nearly 40 to fly.
- **A flying boat**, with one central hull. It would need a new fuselage; two floats go under the plane there is.
- **A lever between road and water.** One more thing to do, and on a beach both are wanted at once.

## Consequences
- The files, the behaviour and the references that existed did not change.
- One pair of equal floats is all that can be described. A helicopter takes the same table, in place of its skids.
- That the water leaves the step is stated, not computed: it does so at any speed.
- The engine of a plane is built in one place (`PlaneConfig::propulsion`), where another kind of engine can go.
