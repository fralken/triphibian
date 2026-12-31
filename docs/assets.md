# Making vehicles and worlds

Vehicles and worlds are text files, in [TOML](https://toml.io). A new one needs no change to the code and no new
build: write the file, start the game. The [editor](editor.md) writes the same files, and goes well with changes by hand. This page says which files there are, what can be written in
them, and goes through an example of each.

## Which file is what

Everything has two files, side by side:

| File | Read by | Content |
|---|---|---|
| `X.toml` | the simulation | what a vehicle weighs and how it pushes; what a world is made of |
| `X.look.toml` | the game | colours, shapes, camera and sound; it changes nothing in the physics |

They are in [`assets/vehicles`](../assets/vehicles) and [`assets/worlds`](../assets/worlds):

| Vehicles | Worlds |
|---|---|
| `car`, `van`, `offroader`, `amphibian`; `plane`, `biplane`, `seaplane`, `jet`; `helicopter`, `seacopter`; `boat`, `trawler` | generated: `endless`, `archipelago`, `desert`, `alps`; flat: `proving`, `slalom`, `yard` |

`--vehicle` and `--world` take a **name** or a **path**:

- A name, such as `van`, is `vehicles/van.toml` in the folder of the assets: `assets` in the current
  directory, or the one given with `--assets`. If there is no such file, `car`, `plane`, `helicopter`, `boat`, `endless` and
  `proving` are also part of the program, which therefore runs by itself too.
- Anything with a folder or `.toml` in it is the path of a file.

Without an `X.look.toml` the game uses the shipped look: that of the car, plane, seaplane, jet, helicopter, seacopter or boat for a vehicle,
and the default one for a world.

**Mistakes are refused**, with the file, the place and the key: a key that does not exist, a paint that is not
defined, a wheel of negative width. Nothing is guessed.

```text
Error: my.toml: invalid world: obstacle 1 (ramp): unknown field `widht`, expected one of `length`, `width`, `angle`
```

Units are metres, kilograms and seconds, angles in degrees. `x` points right, `y` up and `-z`
forwards. Colours are `[red, green, blue]` from 0 to 1, in sRGB unless said otherwise.

## Vehicles

### The physics

A file is a car, a boat, a helicopter or a plane, and its keys say which: with `[[axles]]` it is a car, else with an `[outboard]` a boat,
else with a `[rotor]` a helicopter, else with `[[surfaces]]` a plane. Except for the parts below, all keys are needed, so **start from a
copy** of the shipped file closest to what you want: [car.toml](../assets/vehicles/car.toml),
[plane.toml](../assets/vehicles/plane.toml), [helicopter.toml](../assets/vehicles/helicopter.toml) or
[boat.toml](../assets/vehicles/boat.toml). What each number means, with its unit, is in
[parameters.toml](../assets/docs/parameters.toml); how they work together is in [car.md](car.md), [airplane.md](airplane.md),
[helicopter.md](helicopter.md), [boat.md](boat.md) and, for
`[buoyancy]`, [water.md](water.md).

**The top of the hull.** `top` in `[body]`, for every kind, is the outline of the hull seen from the side, on which things rest: 2 to 8 points
`[place, height]` from nose to tail, joined by straight lines. The place goes from -1 at the nose to 1 at the tail, where the first and the last point must be. The
height is 0 in the middle of the hull and 1 at the top of its box. Without it the hull is a box. As both are shares of `half_extents`, another size needs no
other outline, but **a cabin that is drawn elsewhere or higher does**. [bodywork.md](bodywork.md#the-outline-of-the-top) goes through that of the car.

**Parts of another kind.** Two tables turn a vehicle into one that is also something else:

| Table | In | What it does |
|---|---|---|
| `[floats]` | a plane or a helicopter | two floats. A helicopter has them in place of its `[skids]`, and then lives on the water. In a plane the wheels (`[[gear]]`, `[steering]`, `[wheel]` and `[tyre]`, all four together) can be left out, and the plane then starts on the water |
| `[outboard]` | a car with `[buoyancy]` | the propeller of a boat, on the same pedals and steering as the wheels |
| `[[surfaces]]` | a car with `[buoyancy]` | fins in the water, with the keys of those of a boat. With an `[outboard]` the `"helm"` can turn them. Without a fin the car [spins round](car.md#a-car-that-swims) |

The keys of `[floats]`, all needed, in metres and degrees; the shape is explained in [water.md](water.md#floats-and-their-step):

| Key | Meaning |
|---|---|
| `track` | from the middle of the plane to the middle of each float |
| `bottom`, `step` | height of the bottom at the step, and where the step is along `z`: a little behind the centre of mass |
| `front`, `back` | the two ends, along `z` |
| `width`, `height` | of each float |
| `step_height` | how much higher the bottom starts behind the step. A plane needs one to take off; a helicopter does not, and with 0 here and in both angles the bottom is flat |
| `front_angle`, `back_angle` | how much it rises forwards and backwards from the step, 0 to 15 |
| `share`, `damping`, `deadrise`, `skin`, `bow` | as in `[buoyancy]` |
| `cells` | as in `[buoyancy]`, for each half of a float |

**A jet.** Three tables, for planes only, and one more key. What they do is in [airplane.md](airplane.md#a-jet), and
[jet.toml](../assets/vehicles/jet.toml) has them all:

| Table | Keys, all needed |
|---|---|
| `[jet]`, in place of `[engine]`: a plane has exactly one of the two | `static_thrust` (N, at rest), `exhaust_speed` (m/s: no thrust is left at this speed), `idle_thrust` (share left with the throttle closed), `spool` (about the seconds from idle to full), `idle_rpm`, `max_rpm`, `position` |
| `[stabiliser]`, optional | `load` (least and most the stick asks for, in g: under 1 and over 1), `pitch_rate` (degrees per second at most), `roll_full_to` (m/s: faster, the ailerons move less), `strength` (1 is usual) |
| `[air_brake]`, optional | `position` (middle of the front edge of the plate on the right), `size` (height, length), `angle` (how far it opens, up to 90) |

In a `[[gear]]` table the optional `folded = [x, y, z]` is where the middle of the wheel goes in fast flight. Choose a place where the whole wheel
is inside the fuselage. Without it the leg stays out.

**A helicopter.** These tables are its own, beside `[body]`, which is that of a plane. What they do is in [helicopter.md](helicopter.md):

| Table | Keys, all needed |
|---|---|
| `[rotor]` | `position` of the middle of the disc, over the centre of mass; `radius`; `solidity`, the share of the disc that blades cover; `rpm`; `inertia` about the mast; `power` of the engine (W); `collective`, the pitch of the blades with the lever down and up, to 30; `cyclic`, how far the stick leans the disc; `stiffness` (N m for each radian it leans: near 0 the helicopter turns over easily) |
| `[tail_rotor]` | `position`, behind the cabin; `thrust`, the most it pushes to either side (N) |
| `[boom]` | `height` of its middle, `width`, `depth`; it goes from the cabin to the tail rotor |
| `[skids]`, unless it has `[floats]` | `track`, from the middle to each; `bottom`, under the cabin; `length` |
| `[hold]`, optional | the aid: `tilt` with the stick at its end, ahead and across, up to 60; `climb` and `sink` (m/s); `turn` (degrees per second); `strength` (1 is usual). Without it the controls move the rotors directly, which is very hard to fly |

`[[surfaces]]`, for tailplane and fin, `[buoyancy]` and `[shell]` are optional. No surface of a helicopter can be moved by the stick.

An upright rudder cannot be `mirrored`, as its mirror image would steer the other way: write it twice, as
`seaplane.toml` does with those in the water.

**Bodywork.** `[shell]`, the [bodywork that dents](bodywork.md#the-values), is optional too. Without it the hull is
rigid. Each of its keys can be left out:

| Key | Default | Allowed |
|---|---|---|
| `nodes` (across, up, along) | `[3, 2, 7]` | 2 to 9, along 5 to 9; more are slower |
| `mass_share` | 0.15 | 0.02 to 0.4 |
| `stiffness`, in Hz | 110 | 20 to 200 |
| `yield_strain` | 0.03 | above 0, up to 0.2 |
| `crush` | 0.5 | 0.1 to 0.8 |

**Parts that bend.** `[attachments]`, the [strength of what holds them](bodywork.md#parts-that-bend) in N m, is optional too. Without it they are
rigid. If it is there it must have a key for all that the vehicle has, and no others: `wheels` for a car or a landing gear, `wing` and `tail` for the
halves of each. As a start, take those of the shipped vehicle closest in mass and speed, and see that a hard landing bends nothing.

Two more keys say how large a part is for what it hits: `width` in `[wheel]` (0.2 m if left out), and `radius` in `[engine]` and
`[tail_rotor]`, without which the blades touch nothing. Give them the sizes that the look file draws.

### Example: a long car

1. Copy `assets/vehicles/car.toml` to `assets/vehicles/limo.toml`, and change

   ```toml
   [body]
   mass = 1700.0
   half_extents = [0.85, 0.35, 2.6]
   ```

   and the `position` of the two axles, from -1.35 and 1.35 to `-1.95` and `1.95`.

2. Drive it: `cargo run --release -p triphibian-game -- --vehicle limo`. It has the look of the car,
   stretched to the new hull.

3. To give it a look of its own, copy `car.look.toml` to `limo.look.toml` and change the colour
   under `[paints.body]`:

   ```toml
   [paints.body]
   colour = [0.05, 0.05, 0.07]
   roughness = 0.15
   metallic = 0.5
   ```

### The shipped variants

Beside the first vehicle of each kind there are others that are nothing but files: the same code reads them all.

| Files | Beside | What the numbers change |
|---|---|---|
| [van](../assets/vehicles/van.toml), [look](../assets/vehicles/van.look.toml) | `car` | taller, half as heavy again, softer |
| [offroader](../assets/vehicles/offroader.toml), [look](../assets/vehicles/offroader.look.toml) | `car` | `drive_share` on both axles, larger wheels on longer springs: [which wheels drive](car.md#which-wheels-drive) |
| [biplane](../assets/vehicles/biplane.toml), [look](../assets/vehicles/biplane.look.toml) | `plane` | a second wing is two more `[[surfaces]]`; lighter and shorter, it takes off sooner and rolls more than twice as fast |
| [trawler](../assets/vehicles/trawler.toml), [look](../assets/vehicles/trawler.look.toml) | `boat` | more than five times as heavy, with a hull box up to the roof of the wheelhouse; it pushes through the water at 17 km/h where the motorboat planes at 60 |
| [amphibian](../assets/vehicles/amphibian.toml), [look](../assets/vehicles/amphibian.look.toml) | `car` | floats higher, with a V bottom and a bow, and has an `[outboard]` and fins: [a car that swims](car.md#a-car-that-swims) |
| [seacopter](../assets/vehicles/seacopter.toml), [look](../assets/vehicles/seacopter.look.toml) | `helicopter` | `[floats]` instead of skids; larger, with three blades and nearly half as much power again: [on floats](helicopter.md#on-floats) |
| [seaplane](../assets/vehicles/seaplane.toml), [look](../assets/vehicles/seaplane.look.toml) | `plane` | `[floats]` instead of wheels, a stronger engine, two rudders in the water: [on floats](airplane.md#on-floats) |
| [jet](../assets/vehicles/jet.toml), [look](../assets/vehicles/jet.look.toml) | `plane` | `[jet]` instead of the propeller, `[stabiliser]`, `[air_brake]` and wheels that fold; nearly four times as heavy and as fast: [a jet](airplane.md#a-jet) |

They are good files to start from. In a biplane each wing works in air that the other has already turned. The
simulation does not work that out, so the file says it, with a lower `aspect` for both.

**Try the numbers while driving.** The [parameters panel](interface.md#the-parameters-panel) of the game shows every number of the file, with its
unit and what it does, and changes it at once. It writes nothing: copy the numbers that you like into the file, or change
it in the [editor](editor.md).

### The look

| Table | Keys |
|---|---|
| `drawn_for` | half extents of the hull the parts were drawn for; needed |
| `[paints.NAME]` | `colour`; optional `roughness` (0.5), `metallic` (0), `glow` (linear light, may pass 1) and `lit`: `"always"`, `"braking"` (dim in the dark, as a tail light), `"reversing"`, `"dark"` or `"power"`, that of a jet engine |
| `[[parts]]` | the pieces, below |
| `[wheels]` | `width`, and the paints `tyre`, `cap`, `spokes`; needed with wheels |
| `[floats]` | `paint`; needed with floats |
| `[struts]` | legs of a landing gear, of floats and of skids: `paint`, `size` (width and depth), `inset`, `rise`; planes and helicopters only. The top of a leg must be inside the body drawn there |
| `[helicopter]` | `blades` (2 to 8), `tail_radius`, and the paints `blade`, `hub`, `boom` and, if it has them, `skids`; needed with a helicopter |
| `[surfaces]` | wings and tail: `paint`, `moving`, `hinged`, `wing_thickness`, `tail_thickness`, optional `tip_lights` (left, right); not for cars |
| `[air_brake]` | `paint`; needed with an air brake |
| `[camera]` | `behind` (7.5), `above` (2.8), `follow_slope` (true) |
| `[sound]` | `pitch` of the engine (1, that of the car) |
| `[wake]` | `width` as a share of the hull (0.7) |

**What the physics knows is not repeated.** Wheels, floats, skids, legs, wings, tail, engine, propeller, rotors and the plan of a
bow are drawn where the physics file has them. So the two files cannot disagree, and moving an axle
moves the wheels that are seen.

**Size.** Parts are written in metres, for a hull of `drawn_for`. If the physics file has another hull,
those on the hull are stretched by the ratio, axis by axis. When you draw parts for a new hull, set
`drawn_for` to its `half_extents`.

Every part has a `shape`, a `paint` and, if needed:

| Key | Meaning |
|---|---|
| `at` | where its middle is; for a frustum also the middle of its height. `[0, 0, 0]` if left out |
| `mirrored` | `true` draws it again on the other side |
| `beam` | makes it a headlight, which comes on by itself in the dark: `{ reach, spread, down }`. `reach` is the distance in metres where it is as bright as the moon, `spread` the width of the cone and `down` how far it points below straight ahead (0), both in degrees. Give the part a paint with `lit = "dark"` |
| `mount` | what it moves with: `"hull"`; `"engine"`, whose place is the origin of the part and which turns with the helm if it is an outboard; `"propeller"`, which spins; `"wing"`, on a plane only: the half of the wing it is nearest to, which may bend. A car has engine and propeller only with an `[outboard]`, a jet has no `"propeller"`, and a helicopter neither |

| `shape` | Keys | What it is |
|---|---|---|
| `box` | `size` | a block |
| `frustum` | `bottom`, `top` (width, length), `height`, optional `shift` of the top backwards | a block with leaning sides: a cabin, a roof |
| `loft` | `sections` (each `[z, half width, half height, y]`, front to back), `roundness` (1 is an ellipse, less has corners), `sides` | a body through cross sections: a fuselage |
| `cone` | `radius`, `length` | points forwards: a spinner |
| `blades` | `count`, `radius`, `hub`, `chord`, `pitch`, `thickness`, `camber` | a propeller; not for a jet |
| `slab` | `from`, `to` (along z), `low`, `high`, `across`: `"whole"`, `"sides"` or `"inside"`, and the thickness of the `wall` | a piece as wide as the hull is there: sides, deck, floor. For boats, and cars with an `[outboard]` |
| `keel` | `floor`, `rise` | the V bottom, for the same |

Keep the parts inside the hull box, and draw them as high as `top` says: that is what collides
([why](car.md#how-it-is-drawn)).

## Worlds

`kind` says how a world is made: `"generated"`, which is meant if it is left out, or `"flat"`.

### Generated worlds

**Every key is optional**, so a file lists only what is not as by default. The defaults are part of the program, so
no world depends on the file of another. [endless.toml](../assets/worlds/endless.toml) lists every key at its default, with what it does;
[world.md](world.md#shape-of-the-land) explains the layers they belong to. The land also depends on
`--seed`: a world is a seed and a file.

| Table | What it sets |
|---|---|
| `[land]` | size of the continents, how much sea, how high the plains, how deep the bed |
| `[mountains]`, `[hills]`, `[bumps]` | how high, how far apart, and where |
| `[airstrips]` | how common runways are |
| `[ground]` | where sand, rock, snow and gravel begin |
| `[friction]` | the grip of each material |
| `[conditions]` | wind and waves, unless `--wind` and `--waves` say otherwise |

The sea is always at height 0: for more of it, lower `share_bias`. Heights are limited by the size of what
rises to them, because the ratio is the slope: without a limit there would be walls.

Look at a world from above before driving in it:

```sh
cargo run --release -p triphibian-environment --example map -- 42 map.ppm 20 assets/worlds/alps.toml
```

### Example: islands

`assets/worlds/islands.toml`:

```toml
[land]
share_bias = -0.12     # more sea
size = 2500.0          # smaller lands

[mountains]
height = 220.0

[conditions]
waves = 0.5
```

`assets/worlds/islands.look.toml`:

```toml
hour = 17.0            # late in the afternoon

[ground]
sand = [[0.93, 0.88, 0.74], [0.86, 0.79, 0.62]]

[sea]
colour = [0.03, 0.30, 0.38]
clear = 9.0            # see the bed further down
```

```sh
cargo run --release -p triphibian-game -- --world islands --vehicle boat
```

A boat, or anything on floats, needs open water within 30 km of the start, or the game refuses to begin.

### The look of a world

Every key is optional here too, and [endless.look.toml](../assets/worlds/endless.look.toml) lists them all at their defaults, but for the last:

| Table | What it sets |
|---|---|
| `hour` | time at the start, unless `--time` says otherwise |
| `[ground]` | two colours for each material, and for the `sea_bed`: the ground goes from one to the other from place to place. Dust and ruts follow them |
| `[sea]` | `colour` and `opacity` of the surface; `deep`, `clear` and `fade`, how the bed is lost with depth |
| `[obstacles]` | a colour for the obstacles of each name, in a flat world |

The colours of the sky are the same in every world.

### Flat worlds

A flat world is level ground, dry or under water, with roads, patches of other surfaces and solid things on it.
[proving.toml](../assets/worlds/proving.toml) shows the keys, [yard.toml](../assets/worlds/yard.toml) things that move, [regatta.toml](../assets/worlds/regatta.toml) water,
and [circuit.toml](../assets/worlds/circuit.toml) roads with bends.

| Key | Meaning |
|---|---|
| `kind = "flat"` | the only one that is needed |
| `base` | the ground outside the patches: `asphalt`, `grass`, `gravel`, `sand`, `rock` or `snow` |
| `[start]` | `x`, `z` and `heading`, that of the compass: 0 is north, towards `-z`, and 90 east, towards `x` |
| `[[roads]]` | `surface`, `width`, `points = [[x, z, radius], ...]`, and `closed = true` if the last point is joined to the first; roads lie over patches |
| `[[patches]]` | `surface`, `x = [from, to]`, `z = [from, to]`; the first that holds a point wins |
| `[friction]` | as in a generated world |
| `[water]` | covers all of it: `depth` (8 if left out, 4 to 100 m), `waves` (0.3, up to 2 m and a quarter of the depth), `from`, the heading they come from (300) |
| `[[obstacles]]` | `name`, `kind`, `at` (the middle of the base, or of the foot of a ramp), `surface`; optional `mass`, `moored`, `heading`, `friction`, and `count` with `step` for a row |

| `kind` of obstacle | Keys |
|---|---|
| `box` | `size` |
| `ramp` | `length` along the slope, `width`, `angle`; it rises towards its `heading`: 0 is north |
| `cylinder`, `cone` | `radius` and `height`; they stand upright |
| `ball` | `radius` |

Patches lie within 255 m of the middle along `x`, and from -335 to 175 along `z`, the part of the ground
that is drawn in detail.

**A road** goes straight from point to point, and at each it takes a bend of the radius that is written there, in metres along its middle.

- The points are the corners that the bends cut, so the road does not pass through them. The two ends of a road that is not closed have no bend: write 0.
- A bend needs room on the straights before and after it: as much as its radius if it turns by 90 degrees, 0.4 of it at 45, 1.7 at 120. If two bends do not fit between their points, the game says which, and how much they take.
- No radius can be less than half the width, which is from 2 to 60 m. A road has at most 100 points, a world at most 20 roads.
- `surface` is one of those of the ground. Asphalt gets white lines, and kerbs in bends of less than 90 m of radius.
- Where two roads cross, the first in the file is seen. For gravel outside a bend write a wider road, after the paved one.
- Points lie within 2500 m of the middle, farther than patches can.

```toml
[[roads]]              # a small circuit
surface = "asphalt"
width = 10.0
closed = true
points = [
    [0.0, 100.0, 30.0],
    [0.0, -100.0, 40.0],
    [120.0, -100.0, 25.0],
    [120.0, 100.0, 30.0],
]
```

**An obstacle with a `mass` moves** when it is hit; without one, or with 0, it is fixed. A mass is from 0.1 to 50 000 kg, what moves is at most
20 m long, and at most 200 of a world move, all rows together. A ramp is always fixed. `surface` may also be `metal`, `wood` or `rubber`.

- To put one on another, give `at` the height of the one below as its second number.
- A pile stands if each thing has its middle well over what is below. In a wall of bricks end every other row with half a brick.

```toml
[[obstacles]]          # four empty barrels side by side
name = "barrel"
kind = "cylinder"
radius = 0.29
height = 0.88
mass = 20.0
at = [-0.95, 0.0, -75.0]
surface = "metal"
count = 4
step = [0.62, 0.0, 0.0]
```

**With `[water]`** heights are measured from its calm surface, and the ground is at `-depth`. What has a mass [floats or sinks](water.md#flat-worlds-of-water) by its weight and
its size. `moored` ties what floats to the bed, with a chain that many metres longer than the depth, from 0 (it drifts) to 20.

- What is fixed has to reach the bed: a box of `size = [2.0, 9.0, 2.0]` at a height of -8 stands on it and shows one metre.
- A ramp gets its posts by itself. Put its foot some 0.6 m under the surface, and give it a `friction` of 0.05: a hull has no wheels to climb it.
- Roads and patches lie on the bed.
- The colours of the water are `sea` and `sea_bed` in the look, as for a generated world.

```toml
[water]
depth = 8.0
waves = 0.3

[[obstacles]]          # a buoy
name = "buoy"
kind = "cone"
radius = 0.5
height = 1.4
mass = 80.0
moored = 0.4
at = [5.0, 0.0, -20.0]
surface = "rubber"
```

### Example: a jump

`assets/worlds/jump.toml`:

```toml
kind = "flat"
base = "sand"

[[patches]]
surface = "asphalt"
x = [-5.0, 5.0]
z = [-250.0, 20.0]

[[obstacles]]
name = "ramp"
kind = "ramp"
length = 12.0
width = 8.0
angle = 14.0
at = [0.0, 0.0, -90.0]
surface = "metal"

[[obstacles]]          # posts on both sides of the track
name = "post"
kind = "box"
size = [0.3, 1.5, 0.3]
at = [-5.5, 0.0, 0.0]
surface = "metal"
count = 12
step = [0.0, 0.0, -20.0]

[[obstacles]]
name = "post"
kind = "box"
size = [0.3, 1.5, 0.3]
at = [5.5, 0.0, 0.0]
surface = "metal"
count = 12
step = [0.0, 0.0, -20.0]
```

`assets/worlds/jump.look.toml`:

```toml
[obstacles]
ramp = [0.42, 0.47, 0.55]
post = [0.95, 0.42, 0.08]
```

## What stays in the code

- The laws of force, and the four kinds of vehicle with their controls and instruments.
- The basic shapes, and what moves and how.
- How a generated world is computed, the size of its runways, the colours of the sky.
- Files are read when a session starts: to see a change, choose New session in the menu.

Why it is done this way is in decisions [0015](decisions/0015-vehicles-and-worlds-from-files.md) and, for
parts of another kind, [0017](decisions/0017-parts-of-other-kinds.md).
