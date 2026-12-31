# 0024. A hull is as high as it is drawn

Status: accepted

## Context
The hull that collides was a box as high as the roof, from nose to tail. As long as nothing could lie on a vehicle, it was hardly noticed. With
[things that move](0023-a-mass-makes-an-obstacle-move.md) a crate on the bonnet of the car hung 24 cm above it, and 90 cm above that of the van.

## Decision
- **`top` in `[body]`** is the outline of the hull seen from the side: 2 to 8 points from nose to tail, with straight lines between them. Without it the hull is a box, so
  older files go on working.
- **Shares, not metres.** What is drawn on a hull is stretched with it, so its outline must be too.
- **In the body, not in the bodywork.** A hull that cannot dent needs it as well: it is made of one solid under each straight piece.
- **As many nodes as before, elsewhere.** The rows nearest to the bends of the outline are moved there, and the others share the room between them.
- **The bottom too is where it is drawn.** Nodes touch things 3 cm further out, so they sit that much inside, above and below. Boats ashore floated over the sand before.
- **The core stays under** the lowest part of the top above it.
- **Mass, inertia, water and air** still come from the file and the box.
- **A test holds the outline to within 10 cm of what is drawn**, for every shipped vehicle.

## Alternatives
- **Evenly spaced rows.** Tried first: right at the rows and up to 49 cm wrong between them. A crate on the back edge of the roof sank into the rear window.
- **More rows.** Each costs time at every step, and short springs make a nose that gives too easily.
- **An outline worked out from the parts that are drawn.** The simulator does not know the look ([decision 0015](0015-vehicles-and-worlds-from-files.md)), and what is
  drawn is not all solid: a windscreen frame, a mast or a lamp would need rules of their own.
- **More bodies, one for the cabin.** They would have to be joined, dented and drawn together.
- **Heights in metres.** They were wrong as soon as another size was tried in the parameters panel.

## Consequences
- What falls on a vehicle rests on what is seen, dented or not.
- Handling did not change. Three reference results did: two crashes and the car that slides on its roof.
- Noses that are lower are softer: at 10 m/s that of the van gives 25 cm instead of 15, that of the jet 14 instead of 4. At 25 m/s the nose of the car is used up, with 140 g instead of 55, and against a pole that happens
  from 19 m/s.
- A car on its roof costs less than half as much, and rocks on its cabin before it rests. A hull that cannot dent costs 5 µs more a step.
- Who changes the shape of a cabin has to change two files. The test finds it for shipped vehicles only.
- The sides are still upright and touch things 3 cm early, as the nose and the tail do, and an open cockpit is closed at its rim.
