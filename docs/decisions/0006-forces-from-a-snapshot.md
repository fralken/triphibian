# 0006. Force models read a snapshot, forces are applied together

Status: accepted

## Context
Force models need the state of the hull and query the ground, while the physics engine holds both.
Applying each force as soon as it is computed would also make results depend on the order of the
models and of the vehicles.

## Decision
At the start of a step every hull takes a snapshot of its motion. Models read it and add forces to
a buffer. The buffers, including reactions on other vehicles, are loaded into Rapier before it
steps.

## Consequences
Order does not matter, and models do not touch Rapier. A force that reacts within a step, such as a
very stiff damper, cannot be computed this way: if tyres or buoyancy need it, they must use shorter
substeps or implicit formulas.
