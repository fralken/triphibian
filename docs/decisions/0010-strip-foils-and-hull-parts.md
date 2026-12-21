# 0010. Wings are strips, and the hull takes its inertia and collision boxes from the file

Status: accepted

## Context
An aircraft flies stably, and damps its own motion, because of where its surfaces are: a tailplane
far behind the centre of mass, wings that go through the air at different speeds when the aircraft
rolls. A model with one lift force per wing and separate damping coefficients puts all of that in
by hand, and does not carry over to a keel or a rudder in water. Also an aircraft is not a box: its
inertia is not that of its fuselage, and a wing tip must be able to touch the ground.

## Decision
- Every lifting surface is cut into strips, each a force model (`Foil`) at its own point. A strip
  works out the flow at that point from the velocity and rotation of the hull and the velocity of
  the fluid, an angle of attack, and lift and drag from a curve that goes from a finite wing to a
  flat plate through the stall. The fluid's density comes from the environment, so the same strip
  is a wing in air and a keel in water.
- Controls change the angle of attack of the strips they are on.
- The vehicle file may give the inertia of the hull and the boxes of its surfaces. The boxes are
  colliders with no density, so the mass and the centre of mass remain those of the file.

## Consequences
- Damping and stability come from geometry, and need no coefficients of their own. Eleven strips
  cost about 0.01 ms per step.
- Each strip is two-dimensional and independent: downwash, slipstream and ground effect are not
  there, and would need strips to read the flow of other strips.
- Mass properties are stated twice, as numbers and as shapes; they can disagree. The file is
  checked for the values that make no sense, not for that.
