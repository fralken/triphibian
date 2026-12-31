# Water: waves and floating

The sea moves, hulls float on it, and the game draws the same waves the hulls feel. A vehicle that
reaches the water stays there; `T` takes a car, a helicopter or a plane with wheels to the nearest dry land (see
[world.md](world.md#places-to-go)), and a boat, or what stands on floats, back to open water.

## Waves

The surface is a sum of six sine waves (`crates/environment/src/waves.rs`), a pure function of
place and time, so physics and drawing can ask for the same sea, and a replay finds it again. Each
wave runs as a wave on deep water does: `w = sqrt(g k)`.

One number sets the sea, the significant wave height `Hs`, about the height of the larger waves:

| Quantity | Rule |
|---|---|
| main wave length | `25 Hs`, between 4 and 120 m |
| lengths | 1.6, 1.2, 1, 0.7, 0.45 and 0.28 times the main one |
| amplitudes | in proportion to the lengths, so all waves are equally steep; the surface has a standard deviation of `Hs / 4` |
| direction | that of the wind of the seed, each wave turned by up to 35 degrees |

A flat world can be [covered with water](#flat-worlds-of-water), with waves of its own. `EndlessWorld::with_waves(Hs)` puts them on the generated world, off by default, and leaves the land
as it is. The game asks for 0.3 m; `--waves` takes from 0 (calm) to 2, and hulls are tested up to 1. `SeaWorld` is open sea with a flat bed, for tests and the `lab`.

There is water over (x, z) exactly where the ground is below the surface at that moment, so the edge
of the water moves up and down a beach. Under the surface the water has the velocity of the wave
motion, which fades with depth; there are no currents. `Environment::highest_water` is a height no
water passes, so that whatever is above it never asks about the water.

## The hull in the water

The hull box is cut into cells (`crates/sim/src/forces/floating.rs`), and the water acts on them in two
ways.

**Buoyancy.** Each cell pushes up with the weight of the water it displaces, at the middle of its
wet part. This is exact for an upright box and smooth when it turns. A box rights itself or capsizes
according to its shape and centre of mass, without any rule for that. On a wave the push tilts with
the slope of the surface, sampled once per hull, so a hull slides down the face of a wave.

**Faces.** Each face of a cell on the outside of the box, where it moves into the water, is pushed
back along its normal with `1/2 rho A |v| v_n`, `A` its wet area and `v_n` the speed into the water.
Every wet face also has skin friction `1/2 rho A Cf |v_t| v_t` along itself. Drag, planing, slamming,
leeway and leaning into a turn all come from these two terms. A face moving away from the water
feels only the friction: there is no suction.

Forces that grow with the speed are unstable under explicit integration when they are stiff. The face
forces of a hull are therefore scaled down, all together, whenever they could reverse a motion within
one step. This matters for a very light hull arriving fast, hardly ever otherwise (see
[decision 0013](decisions/0013-forces-on-hull-faces.md)).

What follows from the two terms, with no rule of its own:

- **Planing.** At speed the bottom meets the water at a small angle and the push on it lifts the
  hull, which then wets less and resists less.
- **Turning.** A hull moving a little sideways is resisted by its sides, which bends its path; with
  a V bottom the same push leans it into the turn.
- **Stopping.** A car driven into the sea, or a plane that ditches, loses its speed to its front
  and bottom faces.

The boat built on this is in [boat.md](boat.md), the seaplane in [airplane.md](airplane.md#on-floats) and
the amphibious car in [car.md](car.md#a-car-that-swims).

A vehicle file has a table for it:

```toml
[buoyancy]
share = 0.35        # share of the box that keeps water out
cells = [3, 2, 5]   # across, up, along
damping = 0.3       # of the bobbing
deadrise = 0.0      # degrees: bottom faces left and right of the middle tilt outwards (default 0)
skin = 0.004        # friction coefficient of the wet faces (default 0.004)
bow = { length = 2.0, width = 0.1 }  # the front 2 m narrow to 0.1 of the width (default: a box)
```

- **Share.** A car is not a sealed box: as one, it would displace 4.6 t against its 1.2 t and float
  like a cork. The share does not change with time: nothing floods, and what floats stays afloat.
- **Damping.** Each cell resists its own rise and fall relative to the water. The ratio depends on
  neither the number of cells nor the share: a hull sunk to half its height is damped at about half
  the figure in the file, as a ratio of critical.
- **Deadrise** turns only the normals of the bottom faces. Areas and volumes stay.
- **Bow.** The cells themselves narrow towards the front, so the sides of the bow face partly ahead
  and part the water, and the bow displaces less. Its bottom stays level on purpose: faces at the bow
  that look down, as those of a raked stem do, threw the boat off every wave at more than 20 g, and
  it rolled over in turns. The hull that collides narrows in the same way, so that it pushes a buoy aside and not along.
- A vehicle without the table sinks.

On a calm sea the car floats about 0.52 m deep out of 0.70 m, and the fuselage of the plane about
0.55 m out of 1.10 m.

## Floats and their step

A helicopter can do with floats whose bottom is flat ([on floats](helicopter.md#on-floats)). A seaplane has to change from floating to planing before it can fly, and a float with a straight bottom does
not let it. At speed the whole length stays wet: the friction grows until it equals the thrust, and the push on
the part behind the centre of mass lifts the tail and keeps the nose down. In trials it stuck at 5 to
18 m/s, whatever the power.

Real floats have a **step**, and so have these (`crates/sim/src/vehicles/floats.rs`):

```text
 front                                        back
 +---------------------------------------------+
  \                                         ___|
   \                         |______-------'
    '------------------------+
                             step, a little behind the centre of mass
```

At rest the float is wet all along, and steady. At speed the plane slides on the part in front of the step alone:
the part behind starts 10 cm higher and rises towards the back, so it is dry, and the nose is free to come up.

Each float is two hulls of the kind above, front and back, each with its tilt. Fuselage and floats are one
`Floating` model (`Floating::joined`), because the limit on stiff forces has to be shared by all the faces.

**One thing is stated and not computed:** the water leaves the bottom at the step. The upright face behind it
therefore feels no push, at any speed.

| Change | Effect in the trials |
|---|---|
| no step | never lifts off |
| the bottom behind the step does not rise | half as long again to lift off, and twice the distance |
| rudders in the water 0.2 m lower | never leaves a calm sea: they stay wet and hold it back |
| no rudders in the water | turns with a radius of 600 m instead of 17 |

## Flat worlds of water

A flat world whose file has a [`[water]` table](assets.md#flat-worlds) is covered with water, and its ground becomes the bed. `regatta` is one: gates of buoys, barrels
and crates that drift, a jetty and a ramp. There is no land in it, so `T` puts a car upright where it is.

**What floats** is decided by mass and volume, as for hulls: what is lighter than the water it pushes aside. A crate of 1500 kg in a cubic metre goes to the bed.
Each thing (`crates/sim/src/afloat.rs`) is a small hull of 2 × 2 × 2 cells of the kind above. The water is looked at once for each, as a sloping plane, which
takes a seventh of the time. On waves a thing never sleeps, or it would stay in the air when the water sinks.

**Buoys** have `moored`: a chain that much longer than the water is deep.

```text
   ~~~~~~( )~~~~~~~~~~~~     slack: the buoy drifts a little
          |  '-.
          |     '-.          taut: it is pulled back, and down
          |        '-.
   =======#=================  anchor, on the bed under its place
```

- The chain pulls towards the anchor, not sideways. A hull can so pass over a buoy instead of pushing it along.
- It pulls in proportion to the water the thing can push aside, so it holds a ball and a drum alike.
- What is moored has its centre of mass a quarter of its height lower, and stands upright.

Three kinds of buoy were run into on calm water at full speed, up to 0.4 m off the middle of the bow. All came back, upright (`crates/sim/tests/afloat.rs`):

| Hull | Its speed | The buoy goes at most | Back within 3 m, from 25 m before it |
|---|---|---|---|
| motorboat | 17 m/s | 7.2 m | 4 s |
| trawler | 4.8 m/s | 7.4 m | 8 s |
| amphibious car | 8.2 m/s | 6.3 m | 7 s |

In waves of 1 m a slim buoy, 0.7 m wide and 1.6 m high, leans by up to 60 degrees; a cone and a ball stay within 12.

**What is fixed** stands on the bed: a box is written as high as it has to be, and a ramp whose foot is more than about a metre over the ground gets posts by itself
(`Obstacle::posts`). The ramp of `regatta` is slippery, with a friction of 0.05, and rises by 10 degrees: at full speed the motorboat and the amphibious car fly off it for half a second and land upright. The
trawler is too slow for it.

## What the game draws and plays

None of this acts on the physics. How the sea is drawn and what it costs is in
[graphics-notes.md](graphics-notes.md#the-sea).

| What | How | Where |
|---|---|---|
| sea | the six waves of the physics lift a disc round the camera; short ripples only tilt the light; the sky is mirrored at low angles | `world/water.rs`, `world/water.wesl` |
| clear shallows | the sea floor is tinted towards deep blue with depth; the sea has one opacity | `world/terrain.rs` |
| foam on the shore | a ragged white band where the water meets the land, moving with the waves | `world/terrain.wesl` |
| wake | a strip laid behind each hull, or each float, faster than 1.5 m/s: a churned middle and two arms opening in a V, gone in 8 s | `effects/wake.rs` |
| spray | streaks of water thrown from the bow of a hull under way, or from where the bottom of a float meets the water, and a burst where the water slams it; none from a hull at rest | `effects/spray.rs` |
| sound | a rush that grows with the speed of a wet hull, and a low thump when the water hits hard | `audio.rs` |

Wheels under water raise no dust or smoke, leave no marks and make no sound.

**Splashes.** Spray and the thump need the hardest moment of a slam, which may last one step in
four of a frame. For each cell the simulation adds up the push of the faces over all steps and
keeps its strongest value (`Splash`), until `Simulation::take_splashes` empties the list. Reading
it does not change the motion.

## Not modelled

- No suction, no added mass, no current.
- Vehicles do not disturb the water: the wake and the foam are pictures.
- Things that float make no wake, spray or sound, and the chain of a buoy is not drawn.
- Flat worlds have one depth everywhere: no shallows, no islands.
- Only the hull box floats and meets the water through faces, as high all along whatever its [outline](bodywork.md#the-outline-of-the-top): wheels and tail displace nothing and
  meet no drag there. Lifting strips do work in water (the leg and skeg of the boat, and a wing that
  dips in).
