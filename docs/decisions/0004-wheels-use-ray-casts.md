# 0004. Wheels find the ground with ray casts

Status: accepted

## Context
The first design let wheels ask the world for the terrain height at (x, z). A height function has
one value per point: it cannot describe ramps, bridges, obstacles or other vehicles, and wheels
would pass through them.

## Decision
Wheels ask a `Ground` interface for the first solid thing along a ray. Rapier answers, using the
same colliders that hold the hull. `Environment` still gives heights, to build the terrain meshes,
and surface properties.

## Consequences
Anything with a collider can be driven on. Wheels need colliders to be loaded under every vehicle.
A ray is thinner than a wheel, so sharp steps may need several rays. Rays also hit soft bodies,
but stop at the node centres, one radius inside the surface used by contacts.
