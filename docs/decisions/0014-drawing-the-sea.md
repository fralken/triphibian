# 0014. The drawn sea uses the wave formula of the physics, and the floor carries the depth

Status: accepted

## Context
The hulls float on waves given by a formula (decision 0012), and the game must show those waves:
a boat that rides one surface while another is drawn is wrong at once. The water must also look like
water, clear in the shallows, and the cost must fit a mid-range graphics card. The sea is blended
and writes no depth ([graphics notes](../graphics-notes.md)).

## Decision
- **One formula.** The shader adds up the same six sine waves. The CPU hands it, each frame, the
  phase of every wave at the drawing origin, worked out in `f64`.
- **The floor is tinted**, not the water: the ground under the sea fades to deep blue with its
  depth, and the sea has one opacity.
- **The shore foam is drawn by the ground**, which knows its own height.

## Alternatives
- **A depth prepass**, so that the sea knows how deep it is: the terrain would be drawn twice, and
  the prepass does not follow the slide of the tiles between levels of detail.
- **Bevy's transmissive phase**: the same colour tints the floor and fills the water, so the pale
  band along a coast was lost.
- **A texture of heights round the camera** for the sea to read: more flexible, more work, and it
  covers only a part of the world.

## Consequences
- The waves drawn and the waves felt agree within 1 cm; a test holds it.
- A change to the wave formula must be made in `waves.rs`, `water.wesl` and `terrain.wesl`.
- The tint does not depend on the angle of view or on the height of the wave.
