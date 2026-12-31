# Bodywork that dents and parts that bend

A vehicle that hits something is dented where it was hit, and stays dented. The harder the blow, the
further it is crushed and the longer it takes to stop, as with the crumple zones of a real car. Wheels,
wings and tail [bend where they are fixed](#parts-that-bend), and what is bent changes how the vehicle drives. All
the shipped vehicles have it.

## A core inside a shell

The hull is made of two things:

- The **core**, a rigid body. Wheels, wings, engine and floating cells are mounted on it, and every
  force acts on it, exactly as on a hull that cannot be dented.
- The **shell** around it, a Rapier soft body: 42 nodes on a lattice, joined by springs, whose top follows the
  [outline](#the-outline-of-the-top) of the hull. It is what touches walls and ground.

```text
      nose            held by the core      tail
                        o-----------o
                      /               \
    o-------o-------o                   o-------o     nodes and springs
    |       |    [      core       ]    |       |
    o-------o-------o---o-----------o---o-------o
```

The three rows of nodes around the middle are attached to the core. The others are free, and hang on
the springs. A spring that is squeezed or stretched by more than 3 % of its length does not come back
all the way: it takes a **permanent set**, up to half its length. That is the dent.

When the nose is used up, the wall meets the core, a box of 0.82 by 0.71 by 0.42 times the hull hidden
inside, and lower where the top above it is lower. Core and shell overlap by design, so they never touch each other.

Why a core at all, and not a hull that is soft throughout, is in
[decision 0016](decisions/0016-rigid-core-in-a-shell.md).

### The outline of the top

Things rest on what is drawn. `top` in `[body]` says how high the hull is from nose to tail, as points joined by straight lines. This is
that of the car:

```text
              3________4
              /        \
 1___________2          5______6
 nose                       tail
```

| Point | `top` | On the car | From the middle | Above the middle |
|---|---|---|---|---|
| 1 | `[-1.0, 0.4]` | tip of the nose | 190 cm ahead | 14 cm |
| 2 | `[-0.26, 0.4]` | foot of the windscreen | 49 cm ahead | 14 cm |
| 3 | `[-0.06, 1.0]` | front of the roof | 11 cm ahead | 35 cm |
| 4 | `[0.48, 1.0]` | back of the roof | 91 cm behind | 35 cm |
| 5 | `[0.63, 0.4]` | foot of the rear window | 120 cm behind | 14 cm |
| 6 | `[1.0, 0.4]` | tail | 190 cm behind | 14 cm |

The first number is a share of the half length, the second of the half height, so the outline is stretched with the hull as the
parts drawn on it are. Without `top` the hull is a box.

- **The rows of nodes move to where the outline bends**, and the others share the room between them. With evenly spaced rows the skin was 9 cm too
  low at the back edge of the roof of the car, and a crate sank into the rear window.
- **The nodes sit 3 cm inside the skin**, at the top and at the bottom, as that is how far out they touch things. At the sides and the ends they are on it, and the
  bodywork touches things 3 cm before it is seen to.
- **A hull that cannot dent** has one solid under each straight piece.
- **Mass, inertia, water and air** do not know the outline.

One test compares the skin with the outline along every vehicle, another the outline with what is drawn. Why it is done this way is in
[decision 0024](decisions/0024-a-hull-as-high-as-it-is-drawn.md).

### The same car to drive

Core and shell **together** have the mass, the centre of mass and the inertia of the vehicle file. With `M`,
`c` and `I` those of the file, and `N` nodes of mass `m` at `r_i` that take a share `s` of `M`:

```text
mass of the core      M_k = (1 - s) M
its centre            c_k = c M / M_k
its inertia           I_k = I - Σ J(r_i - c, m) - J(c_k - c, M_k)
where                 J(r, m) = m (|r|² 1 - r rᵀ)
```

So the handling does not change. The same five seconds of driving, with a shell and without:

| Vehicle | Path | Apart at the end |
|---|---|---|
| car | 69 m | 0.6 cm |
| plane | 38 m | 0.02 cm |
| boat | 42 m | 2.5 cm |

It differs when the hull itself touches something: a car that scrapes its nose as it lands from a
jump ended 20 to 40 cm away in a trial.

### The values

They are in the `[shell]` table of the [vehicle file](assets.md#the-physics):

| Key | Value | Meaning |
|---|---|---|
| `nodes` | `[3, 2, 7]` | across, up and along |
| `mass_share` | 0.15 | share of the mass that is in the shell |
| `stiffness` | 110 | natural frequency of the springs, in Hz; they are damped critically |
| `yield_strain` | 0.03 | how much a spring gives before it stays deformed |
| `crush` | 0.5 | how far it can be deformed for good |

**Softer is not better.** At 40 to 60 Hz the nose was used up at 10 to 15 m/s; the core then met the wall, with
over 100 g, and the car could be thrown on its back.

## What a crash does

`cargo test --release -p triphibian-sim --test crash -- --nocapture`

The standard car, head-on. The nose is crushed by as much as the node that moved most. The peak is the
acceleration of the core, where the people would be; the last column is a trial of the same crash with a box that does not give.

| Against | Speed | Nose crushed by | Peak | Rigid hull |
|---|---|---|---|---|
| wall | 3 m/s (11 km/h) | 0.2 cm | 12 g | |
| wall | 5 m/s (18 km/h) | 3 cm | 19 g | 98 g |
| wall | 10 m/s (36 km/h) | 15 cm | 31 g | 222 g |
| wall | 15 m/s (54 km/h) | 37 cm | 42 g | 351 g |
| wall | 20 m/s (72 km/h) | 69 cm | 53 g | |
| wall | 25 m/s (90 km/h) | 1.05 m, all there is before the core | 140 g | 601 g |
| wall | 30 m/s (108 km/h) | 1.66 m, folded past the core | 343 g | |
| pole | 18 m/s (65 km/h) | 1.15 m in the middle | 31 g | |
| pole | 20 m/s (72 km/h) | 1.19 m, all there is | 114 g | 484 g |
| half the front | 15 m/s (54 km/h) | 57 cm | 32 g | 355 g |

Slow knocks spring back: at 3 m/s nothing is bent for good, and the car leaves the wall at half the speed
it came at. From 10 m/s up it leaves at less than a third.
At the pole the crumpled nose folds under the car, which stays there with its front some 10 cm higher.

`R` goes back to the start and repairs. `T` puts the vehicle back on its wheels, still dented and bent.
*Damage* in the menu, or `--rigid` at the start, gives a vehicle that neither dents nor bends.

## Parts that bend

All that is drawn on a vehicle hits what it meets, except for the legs of floats and skids.

| Part | When it is hit |
|---|---|
| wheels of a car | bend about the top of their strut, up to 40° |
| legs of a landing gear | the same, up to 80° |
| each half of the wing, each half of the tailplane, the fin | bend about their root, up to 90° |
| propeller, outboard engine, tail rotor | give way past three times the weight of the vehicle, and are whole again |
| floats, skids, boom, main rotor | rigid |

A part has no body of its own: it hangs on an **attachment**, a point with a strength, the greatest moment it stands (`attachment.rs`). At each step
its contacts are looked at before Rapier solves them:

```text
force that would stop the part in this step    F_stop = v / (w dt)
force the attachment stands                    F_max = strength / arm

F_stop <= F_max    left to Rapier: the part is rigid
F_stop >  F_max    the part turns about the attachment until it is out of the way,
                   and the hull is pushed with F_max
```

`v` is how fast the part closes on what it hits, `w` how much the hull gives there for each newton second, `arm` the distance of the push from
the attachment. While the part yields the force on the vehicle is nearly constant: that is why the plane is not stopped dead. The same
blow bends a wing less at the tip, where the push has a longer arm and is weaker: at 15 m/s 24° in the middle and 13° at the tip.
What can move is easier to push, by its mass: a cone bends no wheel, a crate of 600 kg does.
Why it is done this way is in [decision 0021](decisions/0021-parts-that-yield-at-their-attachment.md).

**Wheels** are carried over the ground by their springs, and do not collide with it. Of other things they hit only those that reach the
hub, or that are too [light to stand on](physics.md#things-that-move): a kerb of 25 cm is climbed as before. A bent wheel stands on the ground by its lowest point.

**The strengths** are in the `[attachments]` table of the [vehicle file](assets.md#the-physics), in N m, and in the parameters panel as "strength of
the parts":

| | car | plane | jet |
|---|---|---|---|
| `wheels` | 12 000 | 9 000 | 35 000 |
| `wing` | | 45 000 | 175 000 |
| `tail` | | 25 000 | 100 000 |

### What a blow does

`cargo test --release -p triphibian-sim --test attachments -- --nocapture`

| Trial | Bends | Peak | Rigid parts |
|---|---|---|---|
| plane, pole in the middle of a wing, 5 m/s | 3° | 2 g | |
| the same, 15 m/s | 24° | 9 g | |
| the same, 30 m/s | 49° | 5 g | 162 g |
| plane, post at a main wheel, 15 m/s | 80°, all there is | 7 g | 162 g |
| car, post of 35 cm at a front wheel, 10 m/s | 40°, all there is | 4 g | 233 g |
| car, tall post at the same place, 10 m/s | 24°, as the nose meets it first | 16 g | |
| landing at up to 7 m/s, plane, biplane and jet | nothing | 8 to 15 g | |
| wing tip that touches the runway | 1 to 2° | 5 to 8 g | |

### What is bent is felt

Force models work from where their part is, so nothing more is needed for this:

| Bent | What happens |
|---|---|
| wing of the plane, 12° | rolls by 6° a second at 50 m/s with the stick let go |
| the same, 24° | 15° a second |
| the same, 49° | 39° a second: half of the stick just holds it level |
| front wheel of the car, 19° from a tall post, which dented the nose too | after 41 m it is 8.5 m aside, and turned by 23° |
| front wheel of the car, 40° from a low post, which bent the rear wheel too | hardly pulls: turned by 4° after 41 m |

## How the game shows it

**Dents.** `Simulation::dents` gives how far each node is from its place, and a counter that goes up when one of
them has moved by a millimetre. Only then does the game bend the parts drawn on the hull
(`view/dents.rs`): each corner moves as the nodes around it do, and normals follow. The shapes have corners
only at their ends, so they are cut beforehand until no side is longer than 0.3 m. It takes 0.8 ms for the car, in
the frames in which something gave.

**Bends.** `Simulation::bends` gives how far each attachment is turned. Wing and tail are drawn on one entity for each attachment, which turns
about the same pivot (`view/bent.rs`), with whatever has `mount = "wing"`. The piece of the wing over the cabin stays on the hull. Wheels and legs are drawn
where the telemetry has them, and trails and mist start from the tips where they are now.

**Impacts.** `Simulation::take_impacts` lists the things the hull has touched since it was last asked: where,
in which direction, how hard in all and at the most, and how fast it was sliding. All that a vehicle has against one thing
is one entry, parts that yield included. Wheels on the ground are not in it.

| Effect | Driven by |
|---|---|
| sparks | metal sliding faster than 3 m/s on asphalt, rock or metal; more with the load and the speed |
| dust, coloured by the ground | the same on anything else, and for the boat, whose hull is not of metal; nothing from wood and rubber |
| crunch | the strongest push, from 4 to 40 times the weight of the vehicle; or the work that bends a part, each second and for each newton of weight, from 2 to 60 m/s |
| knock | the strongest push of something of wood or rubber, from 0.4 to 8 times the weight of the vehicle |
| scrape, or stones on loose ground | load and speed of the slide; nothing on wood and rubber |

A head-on crash is heard more than seen: the hull hardly slides along the wall, so sparks are few. They come
from slides on the roof and glancing blows.

A part that yields pushes with less than 4 times the weight, so by the push alone it would bend in silence. The work that bends it is strong at first
and fades by itself: one blow is one crunch, and a bent part that is dragged along makes none.

## Cost

A step of the car takes 0.21 ms with a shell and 0.05 without. On its roof more of the shell touches the
ground, and a step takes 0.5 ms. The solids of a hull that cannot dent add 5 µs to a step. Parts that bend add some 0.01 ms.

## Limits

- **Dents are only seen.** A car with a crushed nose drives as before, unless a wheel is bent too. Water too pushes on the hull as it was.
- Wheels, wings and propeller stay where they were even if the nose behind them has
  gone. Moving them only in the drawing was refused: what is drawn must be where the physics has it.
- The roof and the middle do not dent, as the core holds them.
- Only the top has an outline. The sides are upright, so the cabin that collides is somewhat wider than the one drawn, and things in an open
  cockpit lie at the height of its rim.
- A lower nose is a softer one. At 10 m/s that of the van gives 25 cm, where that of a box gave 15.
- On its roof the car rocks for some 5 s and then rests with its nose a little down.
- Nothing comes off. A thin post goes through a wheel that is bent all the way.
- A thin post at the very corner of the car uses up the nose at 20 m/s, and the car stops with some 80 g, bent wheel or not.
- Of two parts that hit each other, only one bends.
- Propellers and rotors turn on unharmed.
- The core of one vehicle and the shell of another do not collide, which matters only when both are
  crushed to the core.
- Seven rows of nodes give broad dents, not small ones.
