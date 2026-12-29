# 0021. Parts of a vehicle yield at their attachment, without bodies of their own

Status: accepted

## Context
Only the hull met the world as it should ([decision 0016](0016-rigid-core-in-a-shell.md)). Wings and tail were rigid boxes: a pole on the wing
at 30 m/s stopped the plane with 162 g. Wheels felt only the ground under them and went through anything beside them; propellers touched nothing.
Everything that is drawn should hit what it meets, and damage should be felt in the driving.

Making the parts solid and no more was tried first. It is worse than nothing: 233 g for a car whose wheel meets a post at 10 m/s.

## Decision
- **Each part hangs on an attachment**: a pivot, a moment it stands, and the most it bends. Wheels, legs, each half of wing and
  tailplane, and the fin have one each.
- **A gentle contact is left to Rapier. A harder one is taken from it** before it is solved (`PhysicsHooks`): the part turns about its pivot until
  it is out of the way, and the hull gets no more force than the attachment stands.
- **A part is not a body.** It has no mass of its own. Its force model works from where the part is now, so a bent wing lifts
  in another direction with no further rule.
- **Propellers, outboard engines and tail rotors give way** past three times the weight of the vehicle, and nothing of them stays bent.
- **Wheels do not collide with the ground**, and leave to the springs whatever is lower than the hub.
- **The strengths are in the file** of the vehicle, in an optional table; how far things bend is a constant of the code.
- **Asked for, not given**, like the shell: tests and references stay rigid.
- **The drawing turns the same parts about the same pivots.**

## Alternatives
- **A body for each part, held by a joint that breaks or turns.** It is how engines usually do it. But mass must be shared out, the joints
  give a little all the time, and the handling would have to be tuned and recorded again.
- **A wing that is soft along its whole length.** It costs more at every step and changes the flight even when nothing is hit.
- **Parts that only hit, and stay whole.** Hundreds of g, as above.
- **A rigid stop at the end of the bend.** Also hundreds of g. The part goes on pushing with the same force instead.
- **Continuous collision detection for the parts.** The engine then holds back the core and not the shell, and the two jerk with 20 to 30 g.

## Consequences
- A vehicle that touches nothing moves as before: to the bit for cars and planes, within 1e-9 m for all. No reference moved.
- Damage changes the driving: see the [measurements](../bodywork.md#what-is-bent-is-felt).
- A thin post goes through a part that is bent all the way, until parts can come off.
- Of two parts that meet, only one yields.
- The strengths are a matter of taste as much as of physics. They were chosen so that a hard landing bends nothing.
