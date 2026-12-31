# 0027. The simulator in small

Status: accepted

## Context
`miniphysics` was made to teach ([decision 0001](0001-physics-core.md)), and explained only what Rapier does for us: rigid boxes and contacts. What is our own, tyres, wings,
floating, could only be read in `sim`, among files, checks, telemetry and refinements that hide the idea.

A trial in a copy of the project wrote each model in small and measured it against theory and against the game.

## Decision
- **One small model for each main idea**: a wheel, a strip of wing, a floating box, a body that dents. One file each, about 100 lines.
- **A model answers with pushes**, a force at a point, and the caller lets them act. There are no traits.
- **The tests compare with the game** where the ideas are the same, with the numbers of the same vehicle files. What the small models do not know is switched off in the game.
- **Free bodies turn by the implicit midpoint rule.** It is shorter than the Newton step it replaces, and keeps the energy.
- **Dents are compared with theory only.**

## Alternatives
- **Use the small models in the game.** They would grow until they were those of `sim`.
- **Only explain `sim` in the documents.** A formula in a page cannot be run, and nobody notices when it is no longer true.
- **Copy more of `sim`**: engine, gears, rotor, waves. Much code for few new ideas.
- **Collisions between boxes.** A good exercise, but long, and Rapier's work.
- **Forces for the springs of the soft body.** Easier to explain, and they blow up at the stiffness of bodywork.

## Consequences
- The tests of `miniphysics` depend on `sim`, so a change to a model of the game can fail one here. That is a question to answer: is the idea still the same?
- The recorded tumble of the small core changed. After 6 s it is 0.1° from Rapier, and was 13°.
- The lab floats a box with either engine.
