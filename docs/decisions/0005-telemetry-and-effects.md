# 0005. Effects are driven by physics telemetry

Status: accepted

## Context
Skid marks, dust, wing-tip trails and spray make the simulator attractive, and they also show what
the physics is doing. They need data such as slip, load and lift.

## Decision
The simulation publishes plain telemetry each step. The game alone turns it into visuals and sound.
Effects show real quantities: a skid mark appears when a tyre slips, a wing-tip trail when the wing
produces lift. One ribbon module serves skid marks, wing trails and boat wakes. Clean shapes with
good light are preferred to photorealism.

## Consequences
Effects cannot change a trajectory, and headless runs can record the same data. Each vehicle
milestone includes its effects. The particle library is chosen when the first one is needed.
