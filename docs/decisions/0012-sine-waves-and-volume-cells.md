# 0012. The sea is a sum of sine waves, and hulls float by volume cells

Status: accepted

## Context
Boats and floating vehicles need a moving surface that physics and drawing agree on, and a force on
a hull that works for any shape of motion, on a rigid body now and a deformable one later. A fluid
simulation is far more than the game needs, and could not be replayed cheaply.

## Decision
- **Waves** are a sum of six sines with seeded phases and directions. Height over (x, z) is then
  explicit; Gerstner waves look sharper but need an iteration to find the height over a point.
- **Sine, cosine and exponential** come from `libm`, so that the same seed gives the same sea on every platform
  (see [decision 0008](0008-deterministic-noise.md)).
- **Buoyancy** is computed on cells of the hull box, each a mount of the body, using only the water
  level at its centre. Intersecting the hull mesh with the surface would be exact and much dearer.
- **Watertightness** is one share of the volume, constant.

## Consequences
- The waves do not break, steepen or react to hulls.
- A step of the car afloat on the generated world takes about 104 µs, against 35 µs on land: each
  wet cell asks the world for the ground height twice, for the level and for the flow. Asking once
  per column of cells is the saving left.
- Cells follow a soft hull as any mounts do.
