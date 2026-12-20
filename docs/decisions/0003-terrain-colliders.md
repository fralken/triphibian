# 0003. Terrain colliders

Status: accepted

## Context
Rapier's soft bodies do not collide with heightfields ([evaluation](../rapier-spike.md)). The
ground must hold both rigid and soft vehicles.

## Options
1. **Triangle mesh chunks**, built from the height samples with our own triangulation. Verified
   for rest, sliding, fast impacts, seams and height agreement.
2. **Our own contact forces** between nodes and `Environment::surface`. Exactly the surface the
   wheels see, and instructive, but friction and contact stiffness become our job.
3. **Heightfields for rigid bodies, meshes for soft ones.** Two paths to keep consistent.

## Decision
Option 1, for both rigid and soft bodies.

## Consequences
A mesh stores vertices and indices where a heightfield stores only heights, and needs more time to
build. Chunks must be built in the background; the build time is to be measured with the world
generator.
