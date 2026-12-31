# 0023. A mass makes an obstacle move

Status: accepted

## Context
Flat worlds had boxes and ramps that stood firm whatever hit them. Since all of a vehicle hits what it meets and bends
([decision 0021](0021-parts-that-yield-at-their-attachment.md)), crates, barrels, cones and balls that are pushed and knocked over were worth having.

A trial in a copy of the project answered whether it looks right, what it costs and whether piles stand. Three things went wrong in it: round
things fell off each other, walls trembled when a car came near, and piles that were put back sometimes fell by themselves.

## Decision
- **An obstacle with a `mass` moves**; without one it is fixed, as before. One list in the file, whose shapes are now box, ramp, cylinder, cone and ball. A ramp is always fixed.
- **At most 200 that move** in a world. All awake they take half a millisecond a step, and next to nothing at rest.
- **Each thing keeps the ground under it**, asleep or not. Away from vehicles, level ground is made of triangles of 8 m instead of 1 m.
- **Cylinders and cones stand on a hidden square foot.** The round part is 4 mm shorter.
- **A wheel does not stand on something lighter than a tenth of the hull**: its ray does not see it, and its disc pushes it aside.
- **What a part hits is as hard to push as its mass says**, so a cone bends no wheel and a crate of 600 kg does.
- **`R` makes all things anew** where they were. `T` leaves them where they are.
- **Contacts are never looked for between two steps.** Rapier then loses track of which bodies touch. When something is put somewhere, only the boxes that rays look
  through are brought up to date (`Simulation::show_to_rays`).
- **Wood and rubber** are materials of obstacles: they knock, and throw neither sparks nor dust.

## Alternatives
- **A list of its own for what moves.** Two ways to place, colour and repeat the same crate, and no way to try it fixed.
- **Ground only under what is awake.** Tried first. Ground that comes back under a thing wakes it: a car coming near woke the whole wall.
- **Two triangles, or a block, as level ground.** Tried: piles fell, or reference results moved.
- **Moving things back by hand on `R`.** They keep something of their old contacts, and one pile in six fell afterwards.
- **Wheels that stand on everything.** A spring pressed on a ball of 1 kg shot it off at 280 m/s.
- **Things in generated worlds, and floating.** Tried: they float well. But in a landscape without edges a crate is seldom met, and to a plane it means nothing.
- **Things that break or dent.** Each would need a shell as costly as that of a vehicle.

## Consequences
- A world becomes a playground by writing one more number, in the file or in the editor.
- Two reference results, those of the boxes that slide on Rapier, moved by 2 mm in 4 s when contacts were no longer looked for between steps. Those of the vehicles did not.
- What flies far takes ground along. A thing that moves can be 20 m long at most.
- The two things that make piles stand, the ground that stays and the square foot, cannot be seen in the game. Tests watch over them: a car that passes by must wake nothing, and piles that were run over must stand again.
