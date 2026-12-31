# 0026. Roads from points and radii

Status: accepted

## Context
Flat worlds had only rectangles of other ground, so a car had nowhere to take a bend on asphalt between grass and gravel. Stretches of road in the generated
worlds had been tried and left out: they drove well, and looked out of place where they began and ended in a meadow. In a flat world somebody draws the whole
place, and a road can lead back to its beginning.

A trial in a copy of the project answered how a bend is described, what it costs to ask what lies under a wheel, and how a circuit looks.

## Decision
- **A road is a list of points**, each with the radius of the bend there: `points = [[x, z, radius], ...]`. Straights and arcs of a circle join them.
- **What does not fit is refused**, with the number of the point and the metres that are missing.
- **Roads lie over patches, and the first road over the others.** Gravel outside a bend is a wider road that comes later in the file.
- **Physics and drawing share one shape**, `Road` in `environment`: what is seen as asphalt has the grip of asphalt.
- **Lines and kerbs come by themselves**, on asphalt, and kerbs only in bends of less than 90 m of radius. No key asks for them.
- **In the editor** the points are moved with the mouse. Where bends do not fit the road stays as it was last.
- **No laps and no times.** The project is a sandbox.

## Alternatives
- **A smooth curve through the points** (a spline). Its radius changes all the time and is written nowhere, the distance from it has to be searched for, and nothing says that a bend is too tight.
- **Points on the road instead of at the corners.** One more bend would move those beside it.
- **Lists of straights and arcs**, as on the plans of real roads. Each number moves all that comes after it, and a circuit closes only by calculation.
- **Painted on the texture of the ground**, as patches are. Its texels are half a metre wide, and it ends 256 m from the middle.
- **A mesh of its own for the physics.** The ground is level: a different friction is all that a road is to a wheel.

## Consequences
- To know what is under a wheel takes 11 to 63 ns, by where it is: nothing beside a step.
- Curvature jumps from a straight to a bend, so a driver turns the wheel at once, where real roads turn little by little.
- Roads are level, like all of a flat world: no raised bends, no bridges, and kerbs that are only painted.
- Where two roads cross, the lines of the first go on across the other.
- What stands outside a bend does not follow it when the bend is moved.
- No reference result changed.
