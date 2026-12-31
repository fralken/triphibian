# Graphics notes

How the harder parts of the picture work, the traps they hide, and what was tried and dropped. What
the world looks like, and how it is made, is in [world.md](world.md).

All costs were measured on an AMD Radeon (Polaris) with a window of 2133 by 1200.

## Terrain tiles

The ground is a quadtree of tiles, finer near the camera
([decision 0009](decisions/0009-quadtree-and-floating-origin.md)). A tile changes level without a
visible jump, because its vertices slide to the shape of the coarser level before the change
([decision 0011](decisions/0011-geomorphed-tiles.md)). `tile.rs` in `environment` has the rules,
`world/terrain_material.rs` and `world/terrain.wesl` in `game` the drawing.

**Selection.** A tile of level L, of side `S_L` (128 m to 2048 m), splits while the camera is closer
than `k_L` times its side: `k` is 1 for level 1 and 2 for levels 2 to 4. The distance is in space,
`sqrt(horizontal² + height above the ground²)`, so an airplane high up does not build tiles of 1 m.

**Bounds.** What keeps neighbours in step:

- Two neighbours differ by at most one level if `k_(L+2) >= (k_(L+1) + sqrt 2) / 2`.
- A vertex must not have moved where a finer tile can border it, so it starts at
  `(k_L + sqrt 2) * S_L` or later. It must have moved wholly where a coarser one can, so it ends by
  `2 * k_(L+1) * S_L`.

Edge vertices then coincide exactly, and a tile that splits has children that already look like it.
Skirts only cover tiles still being built.

| Level | Slides between |
|---|---|
| 0 | 179 and 243 m |
| 1 | 627 and 973 m |
| 2 | 1766 and 1946 m |
| 3 | 3533 and 3891 m |
| 4 | never |

Level 0 starts at 1.15 times the distance of the shadows (150 m), because the shadow pass draws the
tiles unmoved; a test holds it.

**Targets.** The surface of the parent tile at the vertex, worked out on the CPU when the tile is
built, with the same diagonal as `grid_triangles`: it matches the parent bit for bit. Height, normal
and colour slide; x and z stay.

**Traps.**

- Writing to a material makes Bevy prepare again every tile that uses it: once a frame cost 1.3 to
  1.6 ms on the main thread. The height above the ground is written only when it changes by more
  than 1 m, and the selection uses the same stored value, or the bounds would not hold.
- The prepass and shadow pipelines read the mesh through other attribute slots. The vertex layout is
  not overridden when `PREPASS_PIPELINE` is set; doing it fails with "Location[7] not provided", and only low
  down, when the finest tiles cast shadows. No unit test can see it: take a screenshot at 120 m after
  touching the material.

**Dropped.** Cross-fading two tiles (draws the ground twice, and they fight for depth); coarse values
read from a texture (one texture a tile, no batching); more haze to hide the change.

## Flat ground

The ground of a flat world is level, but it is cut into squares of 50 m. As two triangles 6 km long
its texture jumped by up to a pixel and a half from frame to frame at 130 km/h, in a different direction each
time, and the ground seemed to tremble: the card works out where a pixel lies in a triangle with
limited precision, and the error grows with the size of the triangle. With squares of 250 m the
largest jump was 0.12 of a pixel, and with 64 m 0.03. **Do not draw anything that the camera moves
close to with triangles much larger than what is seen.**

The surfaces are painted on one texture of 50 cm a texel, enough for grass and gravel. The lines on the
asphalt were part of it, and close by they were a blur a metre wide. `flat.wesl` works them out for each pixel
instead: the share of the pixel that they cover. They are sharp close by, and far away they fade into the
asphalt without flickering. The alpha of the texture tells the shader where there is asphalt.

The texture ends 256 m from its middle. Its edge used to be stretched to the horizon, and from a plane the grass
was all stripes. A second texture, with the ground that has no patches, now repeats all round it.

**Roads** are not on that texture: its texels are too large for their edges, and they go farther. Each is a ribbon over the ground (`road.rs`), at most 4 m from
one pair of corners to the next, for the reason above.

- **Heights.** Ribbons at one height would flicker where they cross. The first road lies 9 mm over the ground and the others lower, down to 3 mm. Each also sinks a little from its beginning
  to its end, so one that crosses itself does not flicker either. The marks of tyres are at 12 mm, above all of them.
- **Lines and kerbs** are worked out for each pixel by `road.wesl`, from the metres across and along the road that each corner carries. As with the lines of `flat.wesl` what counts is the
  share of the pixel that they cover: far away red and white mix into pink instead of flickering.
- **Kerbs** begin 8 m before a bend and end 8 m after it, on both sides.

## Clouds

One flat sheet, 20 km wide, 700 m above the sea, that follows the camera while its pattern stays over
the ground and drifts at 6 m/s (`world/clouds.rs`, `world/clouds.wesl`). The pattern repeats every 4 km. The haze
does not touch it. It thins out between 6 and 9.8 km from the camera, or its edge would show from above.

**Shadows on the ground** come from the light of the sun, which is given the pattern as a texture
(`DirectionalLightTexture`, cargo feature `pbr_light_textures`; the light needs `Visibility::Visible`).
Bevy projects it along the rays, with the axes of the light, and reads only the red channel. It dims
the direct light of the sun and nothing else, on everything. As those axes turn with the sun, the
sheet that is drawn turns its pattern the same way: `cloud_light` returns both transforms, and a
test checks that a point of the ground is lit through the very place of the pattern that is drawn
where its ray meets the clouds.

A sun lower than 4.6 degrees is taken to be at 4.6, for the light **and** the sheet. Limiting only one
of the two squeezed the drawn pattern into streaks pointing at the sun at dawn and dusk; a test holds
that the sheet is never stretched.

**Light on the sheet**, from where the sun is:

- The pattern is read again 100 m towards the sun: cloud that thins out that way is in the sun.
- From below, thick cloud is darker; towards the sun, thin cloud gets a bright rim.
- Cloud in the sun takes the colour of the low sun; cloud out of it, a dimmed tint mixed with the blue
  overhead.
- Colour is read from a blurred level of the pattern, only the transparency from the fine one: light
  that followed the grain looked gritty.

Its cost was lost in the noise of the measure.

**Not done:** a second sample to break the 4 km repeat, and an effect when crossing the layer.
**Dropped:** volumetric clouds, estimated at 4 to 8 ms.

## Sky

A dome with a gradient between two colours, chosen by the hour in `look()` (`world/sky.rs`). The haze, the mirror of the
sea and the clouds take their colours from the same function, so they agree with it at almost no cost.

The dome goes on below the horizon, down to straight below, in the colour of the haze. From high up one looks past the end
of the ground and the sea, and what is there must be drawn: the clear colour of the camera is **not** the same colour,
because it skips the tone mapping, and it showed as a pale ring round the world.

**Dropped:** Bevy's `Atmosphere`, which works the colours out from how air scatters light. It was tried twice, and its dusks
are better, but by day and at night there is little to see for what it asks:

- Worked out every frame it cost 3 to 4 ms, and a coast fell below 60 frames a second.
- Its air is clear, so the edges of ground and sea show. The haze must then take the colour of the sky behind each
  point, in every shader of ours, and the flat worlds, which use standard materials, lose theirs.
- Taken once for each hour as a picture it cost about 1 ms, but needs a second way to draw the sky and to colour the sun.

It has no clouds: the sheet above would stay in any case.

## Smoke, dust and mist

- **Particles are not lit.** `bevy_hanabi` draws the colour it is given, so smoke with the colour of the day glowed at
  night. Every effect multiplies its colour by `daylight(hour)` (`world/sky.rs`), the light of the hour as a share of
  that at noon. Whatever new is drawn without light must do the same, or be a lit material, as are skid marks and
  wing-tip trails.
- **Headlights do not light smoke.** In front of a beam it is a dark patch. The share is kept from going below 0.08, so
  that it does not look like soot.
- **A puff is a flat patch that faces the camera.** Where it goes into the ground it is cut along a hard line, which
  jumps from frame to frame and looks like two surfaces fighting for the same depth. Puffs born on the ground rise
  while they swell (`Look::rise` in `effects/particles.rs`), so that what is cut is only their faded edge. Fading them
  by the depth behind would be exact, but needs that depth drawn first, in a pass of its own.

## Order of blended surfaces

Bevy draws blended surfaces farthest first, by the distance of the *middle* of each. The sea and the
clouds are both sheets centred under the camera, so which is "farther" changes with the pitch of the
camera, and in a level view the sea was drawn over the clouds.

A `depth_bias` on the sea puts it first. In Bevy that number is also the hardware's bias on the depth of
every pixel, and there it hid the sea behind its own floor wherever the water was shallow. The
material of the sea (`SeaSurface` in `world/water.rs`) therefore clears the hardware bias in `specialize` and
keeps the number for the sorting.

- **Rule:** never give a large `depth_bias` to a big or ground-level surface without taking it out of the
  pipeline, and check a change to depth or order for what it hides, not only for what it fixes.
- **After an upgrade of Bevy,** look at a coast from the air. The fix depends on how Bevy packs the bias
  into the key of the material, and the test in `world/water.rs` cannot see that change.
- **Skid marks** are ordered by the origin of the drawing, not by where they are, and were drawn over the smoke above
  them. They have the same bias, taken out of the pipeline in the same way (`OnTheGround` in `effects/skid.rs`), and
  come right after the sea.
- **The sea writes no depth.** Anything blended that lies below it is drawn over it, untinted.

**Dropped.** An opaque sea needs none of this but does not look like water. Bevy's transmissive
phase has the right order, but it tints the floor with the colour of the water and lost the pale
band along the coasts.

## The sea

`world/water.rs` and `world/water.wesl` draw the waves of the physics
([decision 0014](decisions/0014-drawing-the-sea.md)).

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
  level (`under_water` in `world/terrain.rs`, red fading fastest), and the sea has one opacity, 0.5.
  At 0.7 the shore hardly changed, so 0.5 stayed.
- **Shadows on the deep floor.** A hull cast a dark shape on the floor far below it. Tiles lying
  wholly more than 3 m under the sea do not receive shadows (`SUNK` in `world/terrain.rs`). Tiles that
  also reach shallow water still do.
- **Foam on the shore.** The sea does not know how deep it is, the ground does: the fragment stage
  of the terrain whitens the ground near the line of the water, with the same wave formula, torn
  into clots by noise. It fades between 200 and 400 m, and only the materials of the near levels
  are written each frame.

**Cost.** The blended pass takes about 5 ms in the view from the boat (1.9 ms with a flat sea), about
1.3 ms from an airplane at 300 m; the wake and spray add about 0.1 ms. The foam adds about 0.5 ms to
the opaque pass on a beach.

**Limits.**

- Wake and spray behind a crest are drawn over it.
- The tint is that of the depth straight down under the mean level, whatever the angle of view and
  the height of the wave.
- Beyond about 100 m the shortest waves are only shading.
- No foam on the crests, no refraction, no view from under the water.
