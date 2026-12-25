# 0015. Vehicles and worlds are pairs of text files, and shapes are text too

Status: accepted

## Context
The physics of a vehicle was already a file, but its shape, colours, camera and sound were code, one version for
each kind; so were the numbers of the generator, the colours of the world and the proving ground. A
new car drove differently and looked the same, and a new world needed a new build.

## Decision
- **Two files each.** `X.toml` is what the simulation reads and `X.look.toml` what the game reads. The
  libraries of the physics and of the world still know nothing of drawing.
- **Shapes are written as text**: a list of parts made of seven basic shapes with sizes in metres.
- **What the physics knows is not repeated** in the look: wheels, wings, engine and bow are taken from the
  physics file. The parts on the hull are stretched if the hull is not the one they were drawn for.
- **A world file lists only what differs.** The defaults are the usual world, to the bit, so
  `GENERATOR_VERSION` did not change; a world is now a seed, a file and that version.
- **Strict reading.** Unknown keys and values out of range are refused with the place of the mistake. The
  limits of a world bound its slopes, and a property test drives random accepted worlds.
- **Disk first, then a copy in the program**, so that editing a shipped file works and the program also runs alone.

## Alternatives
- **3D models (glTF).** Any shape at all, but the vehicles would have to be made again in another program,
  nothing would keep them in step with the physics, and the text files show how a vehicle is made.
- **One file for physics and looks.** Fewer files, but the simulation would have to skip keys it does not
  know, and could no longer refuse a misspelt one.
- **Vehicles composed freely** of wheels, wings and hulls. Controls, instruments and camera go by the
  kind of vehicle today, and would all have to be thought out again.
- **Reading the files again while playing.** Not needed: the game starts in a few seconds.

## Consequences
- A van, three generated worlds and a course were made without touching the code.
- A shape that the seven cannot give needs code.
- The sea stays at height 0 and runways keep their size, because physics and drawing rely on both.
- A change to a default changes every world file that leaves the key out.
