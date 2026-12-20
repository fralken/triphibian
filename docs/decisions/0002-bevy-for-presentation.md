# 0002. Bevy for presentation only

Status: accepted

## Context
The game needs a window, rendering, input and sound. The simulation must also run without them,
for tests and headless scenarios.

## Decision
Only `triphibian-game` depends on Bevy. Physics and world generation are plain libraries.
`bevy_rapier` is not used.

## Consequences
We write the code that copies physics state into the scene. In exchange, the simulation can be
tested and replayed without graphics, and engine upgrades stay in one crate.
