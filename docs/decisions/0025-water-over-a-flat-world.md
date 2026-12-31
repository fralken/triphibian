# 0025. Water over a flat world

Status: accepted

## Context
Boats had only the generated sea, with nothing in it to steer round. [Things that move](0023-a-mass-makes-an-obstacle-move.md) were left out of generated worlds,
where they would seldom be met. A flat world with water over it is small, is described in a file, and has the editor already.

A trial in a copy of the project answered how buoys stay in place, what floating things cost, and how such a world looks from above.

## Decision
- **An optional table `[water]`** in a flat world, with one depth for all of it. The ground is then the bed. Without the table nothing changes.
- **Mass and size decide what floats**, with the model of hulls. No key says it.
- **A buoy is anything with `moored`**: a chain to an anchor on the bed, which pulls in proportion to the water that the thing pushes aside.
- **The hull that collides narrows at the bow** as the one that floats and the one that is drawn, dents included.
- **Ramps high over the ground get posts by themselves**, in the simulation and in the drawing. Boxes are written down to the bed.
- **Every vehicle is allowed there.** Those without floats lie on the water as they do at sea; `T` has no land to take them to.
- **At least 4 m deep**, which is what a boat needs to be put down.

## Alternatives
- **A chain that pulls only sideways.** Tried first: buoys stuck on the bow and were pushed along for tens of metres.
- **A chain as strong as the mass of the thing.** A light ball stayed on the nose of the amphibious car. What has to be pulled under is its volume.
- **The water looked at for each cell of a thing.** Right, and seven times as slow: 200 things would not fit in a step.
- **A bow as wide as the hull**, as before. It pushes ahead what it meets.
- **Posts written in the file.** They stayed behind when the ramp was moved in the editor.
- **A ramp of bare wood at 12 degrees.** The motorboat stopped on top of it, in balance.
- **Shallows and islands.** They need ground that is not level, which is what generated worlds are for.

## Consequences
- What floats on waves never sleeps. With 200 things a step takes 0.65 to 0.95 ms, close to the budget of 1 ms; `regatta` has 36.
- Slim buoys lean far over in waves of 1 m.
- No reference result changed.
- Chains are not seen, and what floats makes neither spray nor sound.
- When the depth of a world is changed, its boxes have to be made higher or lower by hand.
