# Bodywork that dents

A vehicle that hits something is dented where it was hit, and stays dented. The harder the blow, the
further it is crushed and the longer it takes to stop, as with the crumple zones of a real car. Car,
van, plane and boat all have it.

## A core inside a shell

The hull is made of two things:

- The **core**, a rigid body. Wheels, wings, engine and floating cells are mounted on it, and every
  force acts on it, exactly as on a hull that cannot be dented.
- The **shell** around it, a Rapier soft body: 42 nodes on a lattice over the hull box, joined by springs.
  It is what touches walls and ground.

```text
      nose       held by the core       tail
    o-----o-----o-----o-----o-----o-----o     nodes and springs
    |     |     | [  core  ]|     |     |
    o-----o-----o-----o-----o-----o-----o
```

The three rows of nodes around the middle are attached to the core. The others are free, and hang on
the springs. A spring that is squeezed or stretched by more than 3 % of its length does not come back
all the way: it takes a **permanent set**, up to half its length. That is the dent.

When the nose is used up, the wall meets the core, a box of 0.82 by 0.71 by 0.42 times the hull hidden
inside. Core and shell overlap by design, so they never touch each other.

Why a core at all, and not a hull that is soft throughout, is in
[decision 0016](decisions/0016-rigid-core-in-a-shell.md).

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
| car | 69 m | 1.8 cm |
| plane | 38 m | 0.02 cm |
| boat | 42 m | 0.8 cm |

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

The standard car, head-on. The peak is the acceleration of the core, where the people would be; the last
column is a trial of the same crash with a hull that does not give.

| Against | Speed | Nose crushed by | Peak | Rigid hull |
|---|---|---|---|---|
| wall | 3 m/s (11 km/h) | 0.3 cm | 12 g | |
| wall | 5 m/s (18 km/h) | 4 cm | 18 g | 98 g |
| wall | 10 m/s (36 km/h) | 17 cm | 29 g | 222 g |
| wall | 15 m/s (54 km/h) | 39 cm | 38 g | 351 g |
| wall | 20 m/s (72 km/h) | 65 cm | 49 g | |
| wall | 25 m/s (90 km/h) | 1.24 m | 55 g | 601 g |
| wall | 30 m/s (108 km/h) | 1.25 m, all there is | 334 g | |
| pole | 20 m/s (72 km/h) | 96 cm in the middle | 31 g | 484 g |
| half the front | 15 m/s (54 km/h) | 56 cm | 29 g | 355 g |

Slow knocks spring back: at 3 m/s nothing is bent for good, and the car leaves the wall at half the speed
it came at. From 10 m/s up it leaves at less than a third.

`R` goes back to the start and repairs. `T` puts the vehicle back on its wheels, still dented. `--rigid`
starts the game with bodywork that does not dent.

## How the game shows it

**Dents.** `Simulation::dents` gives how far each node is from its place, and a counter that goes up when one of
them has moved by a millimetre. Only then does the game bend the parts drawn on the hull
(`view/dents.rs`): each corner moves as the nodes around it do, and normals follow. The shapes have corners
only at their ends, so they are cut beforehand until no side is longer than 0.3 m. It takes 0.8 ms for the car, in
the frames in which something gave.

**Impacts.** `Simulation::take_impacts` lists the things the hull has touched since it was last asked: where,
in which direction, how hard in all and at the most, and how fast it was sliding. Core, shell and wings against one thing
are one entry. Wheels are not part of the hull.

| Effect | Driven by |
|---|---|
| sparks | metal sliding faster than 3 m/s on asphalt, rock or metal; more with the load and the speed |
| dust, coloured by the ground | the same on anything else, and for the boat, whose hull is not of metal |
| crunch | the strongest push, from 4 to 40 times the weight of the vehicle |
| scrape, or stones on loose ground | load and speed of the slide |

A head-on crash is heard more than seen: the hull hardly slides along the wall, so sparks are few. They come
from slides on the roof and glancing blows.

## Cost

A step of the car takes 0.21 ms with a shell and 0.05 without. On its roof the flat shell has some 500
contacts with the ground, and a step takes 1.24 ms: a known exception to the
[budget](testing.md#benchmarks-and-budgets) of 1 ms.

## Limits

- **Damage is only seen.** A crushed car drives as before. Water too pushes on the hull as it was.
- **Wheels, wings, tail and propeller do not bend**, and stay where they were even if the nose behind them has
  gone. Moving them only in the drawing was refused: what is drawn must be where the physics has it.
- The roof and the middle do not dent, as the core holds them.
- Nothing comes off.
- The core of one vehicle and the shell of another do not collide, which matters only when both are
  crushed to the core.
- Seven rows of nodes give broad dents, not small ones.
