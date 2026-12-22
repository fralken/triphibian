# 0009. Fine colliders around vehicles, a quadtree and a floating origin for drawing

Status: accepted

## Context
The ground must be seen kilometres away and touched with a metre of detail. Fixed rings of equal
chunks need very many of them at that distance. Far from zero, `f32` cannot place a car precisely.

## Decision
Physics and drawing sample the world separately, sharing only the triangulation. Colliders are
small chunks of the finest grid around each vehicle. Drawing uses a quadtree of square tiles, from
128 m to 2048 m, with skirts over the seams, built in the background. The drawing moves its origin
with the car in multiples of 512 m; the simulation stays in world coordinates.

## Consequences
A few hundred meshes reach beyond 3.5 km. Everything drawn that stays in place must react to the
origin moving.

A tile changing level was first seen to change shape in the distance, as there was no blending
between levels. [Decision 0011](0011-geomorphed-tiles.md) hides it.
