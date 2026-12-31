# 0016. Bodywork is a deformable shell around a rigid core

Status: accepted

## Context
Vehicles should be dented by what they hit, and stop over a distance as real ones do. Every force model
is mounted on a rigid body, is tuned on it, and is held to reference results. Rapier has soft bodies whose
springs can take a permanent set ([evaluation](../rapier-spike.md)).

## Decision
- **The rigid body stays, as a core**, with everything mounted on it. A soft body of 42 nodes around it meets
  the world. The nodes around the middle are attached to the core.
- **Core and shell together have the mass, centre and inertia of the file**, so that nothing has to be
  tuned again.
- **Springs only, no elastic cells.** The dent is the permanent set of the springs.
- **Asked for, not given.** `VehicleSpec::shell` is `None` unless somebody sets it, as the game does. The tests and
  references that existed before keep running with a rigid hull.
- **The drawing follows the nodes** and never adds a deformation the physics does not have.

## Alternatives
- **A hull that is soft throughout**, with wheels and wings on moving nodes. It was tried: 97 g on the cabin at 15 m/s
  against 22 to 37 with a core. It also needs a second `Body` that finds its orientation from the nodes, a cabin
  made stiff by tuning, and all the handling tuned again.
- **Elastic cells inside the lattice.** They keep their volume and push back: the nose was thrown off at 4 to
  17 m/s, at twice the cost.
- **Dents that are only drawn**, from the strength of the impact. Cheap, but the car would still stop dead, with
  hundreds of g, and the drawing would show something that did not happen.
- **Softer springs.** The nose is used up sooner and the car can be thrown on its back.

## Consequences
- Handling is the same within centimetres, and no reference moved.
- A step of the car costs four times as much, and 1.24 ms on its roof (0.5 ms since
  [decision 0024](0024-a-hull-as-high-as-it-is-drawn.md) gave the hull an outline).
- The middle of a vehicle cannot be crushed, and wheels and wings do not bend. Damage that changes the driving
  needs models of its own, which came with [decision 0021](0021-parts-that-yield-at-their-attachment.md).
- A crushed nose lets a wheel into the wall. A strut that starts inside a solid must find nothing to stand on, or
  the car climbs the wall from inside and is thrown over.
