# 0013. The water pushes on the faces of a hull, with a limit for stiff forces

Status: accepted

## Context
A hull that only floats (decision 0012) slides for ever and never turns. A boat needs resistance,
planing, slamming on waves and leaning into turns; a car or a plane that reaches the water needs to
stop. Water is about 800 times denser than air, so these forces are stiff at 240 Hz.

## Decision
- **One law on the outside faces** of the buoyancy cells: a face moving into the water is pushed
  back by `1/2 rho A |v| v_n` along its normal, and every wet face feels skin friction. Drag,
  planing, slamming, leeway and banking follow from it, with no rule for any of them.
- **No suction** and **no added mass**.
- **Shape** is given by `deadrise`, which tilts the normals of the bottom, and `bow`, which narrows
  the cells towards the front.
- **Limit.** All face forces of a hull are scaled by `min(1, 1 / trace)`, `trace` being the sum over
  faces of their stiffness times the step times `Body::response`. The trace bounds the fastest
  damped motion, so no motion can be reversed within a step. In ordinary driving it does not act.

## Alternatives
- **The limit of the lifting strips**, a fixed share per part: with many faces it acted all the time
  while planing.
- **Substeps** for the whole simulation: several times the cost, and every reference result would
  move.
- **A raked stem**, faces at the bow that look down: it threw the boat off waves and capsized it.

## Consequences
- The same model makes a car stop in the water and a boat plane.
- The forces depend on the cells: a change of `cells` changes how a hull behaves.
- A step costs about 114 µs for a car afloat and 145 µs for the boat.
