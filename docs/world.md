# The world

How a world without edges is made from one number, how it becomes something to drive on and to
look at, and what was left out.

## A seed is a world

`EndlessWorld::new(seed)` stores almost nothing: the seed, a few seeds derived from it and the
position of the home airstrip. Every question (height, material, water) is answered by computing it
afresh, so it does not matter which places were visited first, or how far away they are.

The numbers below are the defaults, which `endless` has. Any of them can be changed in a
[file](assets.md#generated-worlds), as `archipelago`, `desert` and `alps` do; flat courses are
[another kind of file](assets.md#flat-worlds).

The same seed and file give the same world as long as `GENERATOR_VERSION` does not change. A test pins the
heights of a few places: when it fails, the generator has changed, and the version must be raised.

The guarantee holds on any machine, to the last bit. The noise uses only integer arithmetic,
additions, multiplications, divisions, `floor` and square roots, which are all defined exactly; there is no
sine or cosine anywhere in the generator
([decision 0008](decisions/0008-deterministic-noise.md)).

## Noise

The raw material is **gradient noise**: each point of an integer lattice gets one of eight
directions, chosen by a hash of the seed and the point, and the values in between are smoothed from
the four corners around. Two sums of it are used:

| Sum | What it does | Used for |
|---|---|---|
| `fbm` | adds octaves, each half as big and twice as fine | coasts, regions, hills |
| `ridged` | folds each octave at zero, turning smooth tops into sharp ones | mountains |

The lattice is found with `floor`, not with a cast: a cast rounds towards zero and would mirror the
terrain around the origin.

## Shape of the land

| Layer | Size of its features | Effect |
|---|---|---|
| continents | 5 km, with coordinates bent by up to 700 m | where land and sea are |
| plains and seabed | follows the continents | 2 to 62 m above the sea, down to -40 m below |
| mountain regions | 3 km | where peaks may rise, inland only |
| peaks | 1.1 km, ridged | up to 320 m |
| hills | 260 m, stronger in some regions than others | up to 18 m, inland only |
| bumps | 9 m and 2.3 m | up to 12 cm and 3 cm, to keep the suspension busy |

Bending the coordinates before asking for the continents (**domain warping**) turns round blobs
into ragged coasts.

## Materials

Decided by place, height and steepness, in this order:

| Material | Where | Friction |
|---|---|---|
| asphalt | on an airstrip | 1.0 |
| sand | lower than 1.2 m, including the seabed | 0.55 |
| rock | steeper than 0.65 (rise over run) | 0.85 |
| snow | above about 190 m, with a ragged edge | 0.35 |
| gravel | steeper than 0.45 | 0.65 |
| sand | dry regions | 0.55 |
| gravel | scattered patches | 0.65 |
| grass | everywhere else | 0.7 |

Flat worlds can be [covered with water](water.md#flat-worlds-of-water). Their obstacles can also be of metal (0.8), wood (0.5) and rubber (0.8).

## Roads in flat worlds

A generated world has no roads. A [flat one](assets.md#flat-worlds) can have them, as `circuit` does: 2.2 km of asphalt with nine bends, gravel outside two of them, and
a dirt road across. `road.rs` turns the points of the file into pieces:

```text
      point 2         Each bend is an arc of a circle that touches the straights
      :  __________   before and after it. It leaves the first of them at
      : /             t = radius * tan(turn / 2)
      |/              metres before the point, and joins the other as far after it.
      |
      |               Between two points there must be room for the t of both.
      |
   point 1
```

- **What is under a wheel.** The distance from a straight or from a circle is a short formula, so nothing is searched for and the edge is exact. A road is looked at only if the
  place is inside the rectangle round it. In `circuit` it takes from 11 ns on the first road to 63 ns inside the circuit but off it.
- **One shape for all.** The mesh of the game and the picture of the editor are made of places along the same pieces. A test checks that the ribbon ends where the grip does.
- **A road is grip and looks.** The ground stays level, and a kerb is paint.

A simulated driver who looks some way ahead and brakes before the bends goes round without leaving the asphalt (`crates/sim/tests/circuit.rs`):

| | Share of the weight as push to the side | Lap | Fastest |
|---|---|---|---|
| car | 0.7 | 100 s | 172 km/h |
| van | 0.55 | 118 s | 130 km/h |

Asked for 0.9, the car leaves the road, as it should with tyres that hold 1.0 at best and have to brake as well.

## Airstrips

A runway is level, paved, 600 m long and 30 m wide, and points in one of eight directions. The
ground within 120 m is shaped to meet it.

- The **home** airstrip is found by searching outwards from the origin for dry, level land. The car
  starts at one end of it.
- **Others** are placed by the seed: one square in three, of side 3 km, may hold one. It is kept
  only if it lands inland, away from mountains and away from home.

## Sea

The sea is at height 0 everywhere, and coasts and seabed are part of the world from the start, so that the same seed gave the same world before there were boats and after. `water_level` is the level over a place where the
ground is below it, and `fluid` is water at a point under that level over such a place and air
anywhere else (see [architecture.md](architecture.md#the-three-interfaces)). The generated world can carry
waves, off by default in the library and 0.3 m in the game, and hulls float (see
[water.md](water.md)). A vehicle that goes into the water stays there; `T` takes a car, a plane or a helicopter to the nearest dry
land, and a boat that is not in open water to the nearest. A car put back on its wheels (or, should it ever happen, one that has fallen through the ground) is tilted to
follow the ground under its four wheels.

## From function to ground

The world is a function; physics and drawing each sample it in their own way.

```text
                      ┌─> colliders: 32 m chunks, 1 m grid, around every vehicle
EndlessWorld::height ─┤
                      └─> drawing: quadtree of tiles around the camera, coarser further away
```

Both cut their grid cells into triangles with the same function, `grid_triangles`, so wheels stand
on what is seen.

### Colliders

Chunks within 24 m of a vehicle are loaded and dropped beyond 40 m, but for those under [things that move](physics.md#things-that-move): away from
vehicles these are made of larger triangles if they are level. They never depend on the
camera or on how the ground is drawn. A chunk that lies more than 50 m below every vehicle is not built until one
comes down: its height is taken at nine points, and the 50 m leave time to build it under a dive at 250 m/s.

Building a chunk takes some milliseconds: sampling the heights, then preparing Rapier's triangle
mesh. Those within 12 m of a vehicle are built at once; of the others one per step, so that the cost
is spread.

### Drawing

| Level | Side | Grid spacing |
|---|---|---|
| 0 | 128 m | 1 m |
| 1 | 256 m | 4 m |
| 2 | 512 m | 8 m |
| 3 | 1024 m | 16 m |
| 4 | 2048 m | 32 m |

A tile is split into four while the camera is closer to it than `split(level)` times its side:
1 for the two finest levels, 2 for the others. The distance is the one **in space**: horizontal
distance to the tile and height above the ground under the camera, combined. From 1000 m up there
is no use in 1 m tiles under the airplane, and they are not built. Ground is drawn at least 3.5 km
away, where haze hides the edge. **Higher than 700 m above the sea** it is drawn further, up to 8 km from 3700 m
(`reach` in `world/terrain.rs`), and the haze thins to match (`haze` in `camera.rs`): the ground below can
still be seen from 6000 m, and its end never can.

Tiles **morph** instead of popping, see [decision 0011](decisions/0011-geomorphed-tiles.md). Each
vertex also knows where the surface of the next coarser tile is, below it, and slides there as the
camera gets far: height, normal and colour, never the position on the ground. A tile reaches the
distance where it can border a coarser one already identical to it, so changing level is not seen.
The distances are in `morph_band(level)`, and the first one is further out than the shadows.

- Meshes are built by background tasks, nearest first, and at most two are handed to the renderer
  in one frame, again the nearest of those that are ready. At the start the ground therefore fills in from
  near to far, in two or three seconds.
- A tile that is no longer wanted stays until everything that replaces it is ready, so no holes
  open while driving.
- Where tiles of different sizes meet their edges do not quite match. A **skirt**, a strip hanging
  below each edge, hides the gap.
- Only the finest tiles cast shadows.

## Far from the origin

The simulation works in `f64`; the drawing in `f32`, whose precision far from zero is too poor for
a car: at 100 km it can only tell points 8 mm apart. So the drawing keeps its zero near the car
(**floating origin**): when the car is more than 1024 m from it, zero moves by a multiple of 512 m,
and everything already drawn (tiles, skid marks, wing trails, particles, camera) is moved by the same
amount.
The simulation is not touched.

## Wind

`--wind <m/s>` blows a wind over the world. Its direction is one of eight, chosen by the seed. It is
part of `Environment::fluid`, the velocity of the air at a point and time, so every wing and
propeller feels it without a special case:

- It is weaker low down, as the ground slows the air: half as strong at sea level, and full from
  120 m above the sea. The height is measured from the sea, not from the ground, so on the home
  airstrip of seed 42, 40 m up, it is about 63 % of its speed, and on a mountain it is full.
- **Gusts** of up to 35 % of the speed come from a noise pattern about 180 m across that drifts
  with the wind, and the air above 40 m also rises and sinks a little in them.

The HUD of an aircraft shows its speed and the direction it comes from. A car feels it as drag.

## Sky

A gradient dome, a sun or moon with shadows up to 150 m, a sheet of drifting clouds at 700 m,
haze that takes the colour of the horizon, and cloud shadows on the ground.

The shadows of the clouds are made by the sun itself: its light is given the pattern of the clouds
as a texture (Bevy's `DirectionalLightTexture`), projected along the rays, so every place is lit
through the cloud that is really between it and the sun, whatever the hour. It dims only the direct
light, on ground and vehicles alike. The projection takes its axes from the sun, which turn with its
azimuth, so the drawn sheet turns its pattern the same way (`cloud_light` in `world/clouds.rs`, with a test
that a shadow lies under its cloud). Not in the flat worlds, which have no clouds. `--time` sets the hour and `N` moves it on by two; time
does not pass by itself. At night, and while the sun is very low, vehicles turn on their headlights (`view/lights.rs`).
These throw no shadows, so their light goes through obstacles: a shadow would cost another drawing of the scene for each lamp.

## Looking at it

```sh
cargo run -p triphibian-game -- --seed 7                      # another world
cargo run -p triphibian-game -- --world desert                # of another kind
cargo run -p triphibian-game -- --at 80000,-60000             # start far away
cargo run -p triphibian-game -- --at 990,1100,90 --time 18    # heading east, at sunset
cargo run -p triphibian-environment --example map -- 42 map.ppm 20   # 20 km seen from above
cargo test -p triphibian-sim --test world -- --nocapture      # driving on it, without graphics
```

## Measured

| Check | Result |
|---|---|
| seed 42, over 24 × 24 km | about 30 % sea, highest point 328 m |
| wheels against the ground they stand on | within 5.5 mm |
| 10 km at 200 km/h, without graphics | physics step 0.1 ms on average, 6 ms at worst |
| 25 s of driving on a Radeon Pro (Polaris 11) at about 2133×1200, 2× anti-aliasing | 16.8 ms a frame on average, under 1 % of frames over 25 ms |

On slower graphics cards `--msaa 1` helps; shadows and anti-aliasing are what cost most.

## Places to go

`shore.rs` answers where a vehicle can be put down, from nothing but the world:

- `dry_land`: the nearest point more than 1.5 m above the highest water there and 5 m around it,
  on a slope under 10 degrees, heading away from the water.
- `open_water`: the nearest point where the bed is 4 m below the highest water there and 15 m
  around it, heading away from the land.

It tries the point itself, then rings around it from 8 m out to 30 km, with places 8 m apart close
by and farther apart far away (a twentieth of the radius). So the answer is the nearest to within
that spacing, and a strip of land or water narrower than it can be passed over. The same question always gets the same answer. The game uses them for
`T` and to start a boat.

## Simplifications

- No erosion, rivers or lakes: the land is a sum of noises.
- No vegetation or buildings, and no roads but in flat worlds: in a generated one they were tried, and looked out of place where they ended in a meadow.
- Under the surface the water moves only with the waves: there are no currents.
- The wind is a breeze with gusts, off by default; it has no thermals, turbulence behind hills or
  shear.
- A collider chunk has one friction value for contacts of the hull. Wheels ask for the material
  point by point.
