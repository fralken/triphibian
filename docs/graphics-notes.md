# Graphics notes: open questions

Working notes, not a design. They collect what was observed after the airplane (M5), what the
design pass decided, and what was built in milestone M5.1 and what is still open.

**Status.** Terrain level changes (section 1) and cloud shadows (first item of section 2) are done,
see [decision 0011](decisions/0011-geomorphed-tiles.md) and [the world page](world.md). The owner
judged the clouds seen from above convincing once the sea was drawn under them, and decided to
leave the sheet as it is: a lit sheet without the 4 km repeat, and the effect of crossing the
layer, stay as ideas for later. The sea with its waves (section 4) is done.

## 1. Terrain tiles visibly change level in the distance

Seen from the airplane at altitude (and, less, from the car). Known limitation, see
[decision 0009](decisions/0009-quadtree-and-floating-origin.md): a tile changing level is swapped
at once, with no blending.

### What the code does today

- `select_tiles` (`crates/environment/src/tile.rs`) builds a quadtree of five levels, 128 m to
  2048 m per side. A tile is split while the eye is closer than `SPLIT = 0.9` times its side.
  Grid spacing is 1 m for the smallest tiles, then 4, 8, 16 and 32 m.
- The distance used is **horizontal only**. At 1000 m altitude the 1 m tiles under the airplane are
  still built, although a metre is far below one pixel from there.
- At a level boundary one grid cell is `1 / (64 * 0.9)` of the distance, about 1 degree of view.
  The camera has Bevy's default 45 degree vertical field of view, so on a 1200 pixel tall window
  that is roughly 25 pixels. A level change therefore moves visible geometry.
- Three things change at once at a boundary, all computed per tile on its own grid:
  height (silhouette), normals (finite differences at the tile's spacing, so coarse tiles shade
  smoother) and vertex colours (the 7 m colour noise is lost on grids of 4 m or more, and the
  surface kind is classified per vertex).
- From above, many boundaries are in view at once, as rings around the camera.

### Cost of a smaller error (measured, reach 3500 m)

| `SPLIT` | tiles | vertices |
|---|---|---|
| 0.9 (today) | 97 | 0.86 M |
| 1.5 | 190 | 1.45 M |
| 2.0 | 256 | 2.2 M |
| 3.0 | 433 | 3.9 M |

### Options considered

- **Altitude-aware selection** (3D distance, from the height above the ground) plus a higher
  `SPLIT`: cheap, reduces the work done at altitude, makes the pop smaller but does not remove it.
- **Geomorphing** in the vertex shader: each vertex also carries the height, normal and colour of
  the next coarser level and mixes towards it with the distance from the camera, so a tile reaches
  its boundary identical to the coarser neighbour. Removes the pop for height, shading and colour.
  Needs a custom material, three more attributes per vertex and care at borders between levels
  and with the skirts.
- **Cross-fade** between old and new tile: rejected (draws the ground twice, z-fighting).
- **More haze with distance**: rejected for now. The owner finds it a cheap trick of simple
  engines that hides the problem instead of solving it. The existing linear fog of the airplane
  view (1500 m to the reach) stays as it is.

### Questions for the design pass

1. Geomorphing details: how to keep the selection rule (distance to the tile square) and the
   per-vertex morph consistent, so that neighbouring tiles of different levels agree at the edge
   without relying on the skirts.
2. Whether the morph attributes are better computed on the CPU at build time or the coarse values
   fetched in the shader from a texture.
3. Whether Bevy 0.20 offers something usable out of the box (extended materials, its atmosphere
   module with aerial perspective) that gives physically motivated depth cues instead of fog as a
   mask.
4. Cost on the target machine (AMD Polaris, about 2133x1200, MSAA 2): mesh build time per tile
   and frame time.

### Recommendation (design pass with the larger model)

Geomorphing in the style of CDLOD, with the morph targets computed on the CPU when a tile is built
and the mixing done in a vertex shader. Only height, normal and colour morph; x and z stay put.

**Selection.** `split(level)` replaces the single `SPLIT`: 1.0 to split a level 1 tile, 2.0 for
levels 2 to 4. Distance becomes `D = sqrt(d_h^2 + h^2)`, with `d_h` the horizontal distance to the
tile square and `h = max(0, eye.y - ground height under the eye)`. Any `h` that is constant over
a frame keeps the proofs below valid, because they use only the triangle inequality.

**Bounds.** With `S_L` the side of a level L tile:

- Neighbouring tiles never differ by more than one level if `k_(L+2) >= (k_(L+1) + sqrt 2) / 2`.
  The old 0.9 broke this.
- A vertex of a level L tile must be unmorphed where the next finer tile can border it, so it
  starts morphing at `(k_L + sqrt 2) * S_L` or later; and fully morphed where a coarser tile can
  border it, so it ends by `2 * k_(L+1) * S_L`. Level 0 has no finer level: only the end bound.
  Margins used: start `(k_L + 1.45) * S_L`, end `1.95 * k_(L+1) * S_L`; level 0 morphs from 0.6 to
  0.95 times `k_1 * 256` m, about 154 to 243 m (as built, 179 to 243 m: see below).

With these, the edge vertices between two levels coincide exactly, a tile that splits has children
that start fully morphed (so the split is invisible), and a finer tile kept on screen after it is
no longer wanted already looks like its parent. The skirts remain as a backup for tiles still
being built.

**Targets.** The parent tile's surface at the vertex, using barycentric weights in the parent's
triangle with the same diagonal as `grid_triangles`. Parent lattice points are fine lattice points
and all coordinates are exact in `f64`, so the targets match the parent tile bit for bit. Level 0
to 1 is a 4 to 1 step, handled by the same code. The top level morphs towards itself.

**Bevy.** `ExtendedMaterial<StandardMaterial, TerrainMorph>`: lighting, shadows, fog and the grain
texture stay the standard ones; only the vertex stage is replaced (it is a copy of Bevy's `vertex`
function plus the mixing) and three vertex attributes at locations 8, 9, 10 are added. One
material per level, each with the morph band and the eye in a uniform at binding 100, updated
every frame from the eye used for selection. No prepass or shadow vertex shader is replaced: only
level 0 casts shadows, its morph starts at 179 m as built (154 m as first proposed) and the shadow
distance is 150 m (a test pins this).

Rejected: coarse values fetched from a texture in the shader (one texture per tile, breaks
batching); Bevy's atmosphere module for depth cues (needs HDR, compute shaders and physical light
units, replaces the dome and the fog, and its aerial perspective at 3.5 km is too faint to matter
here: a milestone of its own).

### Steps (milestone "M5.1 graphics", crates `environment` and `game` only)

1. `tile.rs`: `split(level)`, `select_tiles(x, z, h, reach)`, `morph_band(level)`,
   `morph(level, d_h, h)`, `coarse_weights`. Tests: no two adjacent tiles more than one level
   apart (many positions, `h` in 0, 300, 1500); edge vertices of a fine tile next to a coarser one
   are fully morphed and the coarse ones are not.
2. `Tile`: a shared lattice sampler and the `coarse` samples; a test that they equal
   `Tile::sample(parent)` at the shared points.
3. `terrain.rs`: the three attributes (`MORPH_HEIGHT`, `MORPH_NORMAL`, `MORPH_COLOUR`); skirts take
   the coarse edge height; runway lines and the top level morph towards themselves.
4. `terrain_material.rs` and `terrain.wesl`: the extension, the per-level materials and the
   per-frame update.
5. Documentation: re-measure tiles, vertices and frame time (vsync off); update decision 0009.
6. Cloud shadows in `sky.rs` (see below).

Risks: frame cost on the ground (then lower `split` for levels 3 and 4 to 1.8, or pack the morph
colour as 8 bit); re-specialisation when updating materials every frame (then only update when the
eye moved more than 0.5 m); missing binding arrays on the driver would make the cloud shadows vanish
silently (check with a screenshot).

### As built (M5.1)

Differences from the recommendation above, and what was learnt:

- **Bands.** `morph_band(level)` as built, in metres of distance in space: level 0 from 179 to 243,
  level 1 from 627 to 973, level 2 from 1766 to 1946, level 3 from 3533 to 3891, level 4 never.
  Level 0 starts later than proposed so that the tiles that cast shadows (150 m) never move: a test
  pins it at 1.15 times the shadow distance. The end is `0.95 * split(L+1) * 2 * S_L`.
- **Eye and height.** The eye position is read from `view.world_position` in the shader. Only the
  height above the ground is stored in the materials, and only when it changes by more than 1 m:
  the selection uses the same stored value, so the proofs hold. Writing the materials every frame,
  as first planned, cost 1.3 to 1.6 ms a frame on the main thread, because Bevy prepares again every
  tile that uses a changed material; the frames over budget went from a handful to over a hundred
  in 20 s of driving.
- **Shadow pipeline.** The prepass and shadow pipelines read the mesh through other attribute
  slots (position 0, uv 1, normal 3, colour 7). Overriding the vertex layout there fails with
  "Location[7] not provided", and only when the finest tiles cast shadows, i.e. low down. The
  override is skipped when the `PREPASS_PIPELINE` shader def is set. It cannot be unit tested without
  a GPU: take a screenshot at 120 m after touching the material.
- **Measured** (see decision 0011 for the table): tiles and vertices fall with height as expected;
  frame times of the old and new rule are the same within the noise of the machine, which varies by
  almost a factor two between runs of the same binary. `--no-vsync` exists to measure. Memory per
  vertex 80 bytes against 48.
- **Debugging colours** (levels, morph factor) were the quickest way to check the bands; the large
  "fully morphed" region near the airplane at 120 m looks wrong but is right: the finest tiles
  extend 400 m and beyond 243 m they already look like level 1.

## 2. Clouds seen from above

`crates/game/src/sky.rs`: one flat sheet, 20 km wide, 700 m above the sea, following the camera
horizontally with the pattern slid back so that it stays over the ground, drifting at 6 m/s. A
512 by 512 texture that repeats every 4 km, alpha blended (up to about 84 % opaque), unlit, tinted
by the time of day, not affected by fog. It was designed for ground level views.

At 1000 m the airplane is 300 m above it and sees a cloud deck below. It looks pleasant, but:

- no thickness or volume;
- no cloud shadows on the ground;
- not lit by the sun, only tinted;
- not faded with distance, so clouds at the horizon stay sharp;
- the 4 km repeat can show from altitude;
- crossing the layer does nothing (no white-out, no change of light).

The owner does not want the cheap fix (fog with distance) and prefers physically motivated
improvements. Candidates to evaluate:

- cloud shadows on the ground (the same texture, multiplied in the terrain shading);
- some lighting on the sheet (sun direction, thickness-like darkening of the thin parts);
- the effect of passing through the layer (in-cloud white-out and light change);
- a second layer or a layer whose height varies;
- real volumetric or raymarched clouds, if the cost is acceptable on the target machine.

### Recommendation (design pass with the larger model)

In this order:

1. **Cloud shadows** with Bevy's `DirectionalLightTexture` (a light cookie; cargo features
   `pbr_light_textures` and `pbr_clustered_decals`). It dims only the direct sun, on everything
   (terrain and vehicles), projected along the sun, so it is physically right. About 0.3 ms.
2. **A lit sheet** (extension fragment shader): alpha read as optical depth `tau`; from above,
   brightness from the sun with a forward-scattering phase function plus the sky ambient; from
   below, transmission `exp(-tau / mu)` for dark bases and a silver lining; a relief normal from the
   texture gradient; two samples of the texture at incommensurate scales to break the 4 km repeat.
   About 0.5 ms. Not part of M5.1.
3. **Crossing the layer**: give the layer a thickness (700 to 850 m) and, inside it with high
   cover, model the cloud medium (visibility around 50 m, light dimmed). It is the cloud itself,
   not a mask, but it overrides the fog for a moment: ask first. Not part of M5.1.
4. **Skip**: a second layer (little value) and raymarched or volumetric clouds (4 to 8 ms even at
   quarter resolution on the target GPU).

### As built: cloud shadows (M5.1)

`DirectionalLightTexture { tiled: true }` on the sun (cargo feature `pbr_light_textures`, which
needs the light to be `Visibility::Visible`). Facts from Bevy 0.20.1 (`bevy_pbr`, `pbr_lighting.wesl`
and `decal/clustered.rs`): the red channel only, `uv = local.xy * (-0.5, 0.5) + 0.5` with `local`
the point in the light's own space (its `GlobalTransform`, scale included), tiled with
`uv - floor(uv)` and mip level 0. It multiplies the direct light of that light and nothing else.

**A gap in the recommendation.** The projection takes its axes from the light, and the light turns
with the sun's azimuth, which changes during the day here. The sheet that is drawn is axis aligned,
so with the light simply placed over the camera the shadows would drift away from their clouds as
the hours go by. As built, the light is scaled by `(R/2, R/2 * s, 1)` (`R` the 4 km repeat, `s` the
sine of the sun's elevation, at least 0.08), placed on the lattice point of the pattern nearest
the camera, and the drawn sheet gets a texture transform with the same axes, so its pattern turns
as the sun moves. `cloud_light` in `sky.rs` does it; a test checks, for several hours and camera
positions, that a ground point is lit through the very place of the pattern that is drawn where
its ray meets the clouds, and that the pattern stays tied to the world while the camera moves.

**Found after use: streaks at sunrise and sunset.** The limit on the sine was applied to the light
and not to the whole of the sheet's transform, so below it the drawn pattern was squeezed across the
direction to the sun, down to pure streaks pointing at it with the sun on the horizon. For the
clouds and their shadows a lower sun is now taken to be at the limit (4.6 degrees), and a test
holds that the sheet is turned but never stretched, at any hour.

Checked on screen with the shadow strength at 0, 0.7 (the value used) and 1.0: a patch of ground
in the lower middle of the picture, under cloud, is 157, 115 and 70 in grey level. The proving
ground has no clouds and no light texture, and renders as before.

**Found after use: the sea was drawn over the clouds.** From above the layer the land turned white
but the sea kept its colour. Blended surfaces are drawn farthest first, by the distance of the
*middle* of each; the sea and the sheet of clouds are both centred under the camera, so which is
"farther" flips with the sign of the camera's pitch, and in a level view the sea came last. Seen
with the clouds forced to a uniform red. Fixed with a `depth_bias` that puts the sea first
(`water.rs`); the propeller disc, also blended, still draws over the clouds. Whatever is blended
and lies on a plane under the camera has the same problem, boats' wakes and foam included.

**Found after use, again: that `depth_bias` hid the sea over all shallow water.** In Bevy a
material's `depth_bias` is used twice: to order blended surfaces, and as the hardware's own bias on
the depth of every pixel the pipeline draws, in units of the finest step of the depth buffer for
the primitive. The sea is one sheet 16 km wide that reaches under the camera, where those steps are
coarsest, so a bias of -100 000 pushed it behind the sea floor wherever the floor was within a few
per cent of the distance below it: from the air, a wide band of water along every coast showed the
floor instead. The red-cloud check could not see it, because it only looks at the order. The sea now
has a material extension (`SeaOrder`) that clears the hardware bias in `specialize` and leaves the
number where the sorting reads it. Checked on screen against a render with no bias at all (the
two agree), and against one with no ordering (the sea comes back over the clouds in a level view,
as it did).

An opaque sea would need none of this, since opaque surfaces are drawn before anything blended, and
the clouds then land over it in any view. It was tried and judged not to look like water, so the sea
stays blended; the shallows showing the sea floor are part of the look.

The sea was also tried in Bevy's transmissive phase: an opaque `StandardMaterial` with
`specular_transmission`, `ior` 1.33 and no thickness, and `ScreenSpaceTransmission` on the camera.
That phase runs after everything opaque and before everything blended, so the order is right in any
view without a `depth_bias`, and the clouds again went over the sea in the red-cloud check. But the
look was worse. The sea floor is seen through the water tinted by the material's base colour times
the transmission, the same colour that gives the body of the water, so no setting (transmission
from 0.25 to 0.85, lighter or darker base colour) kept the pale band of shallow water along a coast:
the sea came out flat, duller, with a hard edge at the sand. Depth-dependent clarity needs the
depth of the water at each pixel. The water shader built later (section 4) keeps the sea blended
and puts the colour of the depth on the floor instead.

A limit of the blended sea: it writes no depth and is drawn first, so anything blended that lies
below sea level (underwater particles, a wake ribbon a few centimetres down, a transparent part of
a hull) would be drawn over the water, untinted. The same holds for any other blended thing placed
under the sheet. The fix also depends on Bevy packing `depth_bias` into the material key as the
pipeline's bias; `water.rs` has a test for its own function, but not for a change in Bevy, so a
Bevy upgrade needs a look at the coast from the air.

Rule for the rest of the project: never give a large `depth_bias` to a big or ground-level surface
without taking it out of the pipeline, and check a change to depth or ordering for what it hides,
not only for what it fixes.

### As built: a lit sheet

`clouds.wesl` colours the sheet from where the sun is, on the same flat plane (`CloudLight` in
`sky.rs`, an extension of the standard material).

- The pattern is read a second time 100 m towards the sun: where the cloud thins out that way it is
  in the sun, where more of it is in the way it is in shade.
- Seen from below, thick cloud is darker; looking towards the sun, thin cloud gets a bright rim.
- In the sun the cloud takes the colour of the low sun; out of it, a dimmed tint mixed with the
  blue overhead.
- All of the colour is read from a blurred level of the pattern (a texel of 60 m), only the
  transparency from the fine one: light and shade that followed the grain looked gritty.

The transparency is as before, so the shadows on the ground still match. No GPU cost could be told
from the noise of the measure. Not done: a relief from the sheet's thickness, the second sample that
would break the 4 km repeat, and crossing the layer.

## 3. Out of scope for now

Fixed-position flaps, airbrakes (judged not coherent with this airplane), the cosmetic changes to
the propeller (more visible disc, coloured tips, 2.1 m diameter).

## 4. The sea

`water.rs` and `water.wesl` draw the waves of the physics (decision
[0014](decisions/0014-drawing-the-sea.md)).

- **Shape.** A disc centred under the camera: 256 sectors, rings growing by 2.5 % from 0.5 m to
  11 km, so a cell is about 0.026 of its distance and there are no seams between levels of detail.
  A wave with too few cells to its length leaves the shape, and one finer than a pixel leaves the
  normals; what is lost there makes the surface rougher, so the glitter of the sun widens with
  distance.
- **Ripples.** Three layers of drifting gradient noise on turned lattices, normals only. Ten short
  sines came first and made a pattern that the eye picked up.
- **Far from the origin.** The CPU works out, in `f64`, the phase of each wave and the lattice
  point of each ripple at the drawing origin; the shader adds only the offset from it.
- **Time.** The sea is drawn at the instant the hulls are drawn at, between two physics steps.
- **Sky.** A Fresnel term mixes in the colours of the dome along the reflected ray.
- **Cockpit.** The fragment stage drops the sea inside the hull of a boat, following its bow and
  the V of its bottom.
- **Clear water.** No depth of the scene is read: the floor is tinted by its depth under the mean
  level (`under_water` in `terrain.rs`, red fading fastest), and the sea has one opacity, 0.5.
  At 0.7 the shore hardly changed, so 0.5 stayed.
- **Shadows on the deep floor.** A hull cast a dark shape on the floor far below it. Tiles lying
  wholly more than 3 m under the sea do not receive shadows (`SUNK` in `terrain.rs`). Tiles that
  also reach shallow water still do.
- **Foam on the shore.** The sea does not know how deep it is, the ground does: the fragment stage
  of the terrain whitens the ground near the line of the water, with the same wave formula, torn
  into clots by noise. It fades between 200 and 400 m, and only the materials of the near levels
  are written each frame.

**Cost**, measured on an AMD Radeon with a window of 2133 by 1200: the blended pass takes about
5 ms in the view from the boat (1.9 ms with the flat sea), about 1.3 ms from an aeroplane at 300 m;
the wake and spray add about 0.1 ms. The foam adds about 0.5 ms to the opaque pass on a beach.

**Limits.**

- The sea writes no depth, so wake and spray behind a crest are drawn over it.
- The tint is that of the depth straight down under the mean level, whatever the angle of view and
  the height of the wave.
- Beyond about 100 m the shortest waves are only shading.
- No foam on the crests, no refraction, no view from under the water.
