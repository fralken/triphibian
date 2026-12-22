# 0011. Terrain tiles morph towards their parent, and are chosen by distance in space

Status: accepted

## Context
Seen from the airplane, the quadtree of [decision 0009](0009-quadtree-and-floating-origin.md) showed
its seams: at a boundary between two levels one grid cell is about 25 pixels on screen, and height,
shading and colour all change at once. The distance used was horizontal only, so 1 m tiles were
built under an airplane a kilometre up, where a metre is far less than a pixel. Fading between old
and new tile draws the ground twice and fights over depth; distance haze would hide the problem
instead of removing it, and was not wanted.

## Decision
- **Selection.** A tile splits while the camera is closer than `split(level)` times its side: 1 for
  the two finest levels, 2 for the others. The distance combines the horizontal distance to the tile
  with the height above the ground under the camera. The height is given to the selection once and
  changes only when it moves by more than a metre, so the rule is stable for a frame.
- **Morphing**, in the style of CDLOD. Each vertex carries the height, normal and colour of the
  surface of its parent tile at the same place: three more vertex attributes, computed on the CPU
  when the tile is built, exact because the coarse lattice points are fine lattice points. A vertex
  shader mixes towards them with the distance to the camera. Only height, normal and colour move,
  never the position on the ground. Each level has a band `morph_band(level)`, chosen so that a
  vertex is unmorphed where a finer tile may border it and fully morphed where a coarser one may.
  A test checks that neighbours differ by at most one level and agree along shared edges.
- **Bevy.** `ExtendedMaterial<StandardMaterial, TerrainMorph>`, one material per level, with a
  vertex stage of our own (WESL, `terrain.wesl`) and the standard fragment stage, so light, shadows,
  fog and the grain stay Bevy's. The eye is read from the view in the shader. The shadow and
  prepass pipelines read the mesh through different attribute slots, so the custom vertex layout
  is used only in the main pass.
- **Cloud shadows** come from the sun's light texture, see `docs/world.md`.

## Consequences
- Measured (reach 3.5 km, 45 degrees field of view, 2133 x 1200):

  | height above ground | old rule | new rule |
  |---|---|---|
  | 0 m | 97 tiles, 0.86 M vertices | 217 tiles, 1.36 M |
  | 300 m | 97, 0.86 M | 184, 0.78 M |
  | 1000 m | 97, 0.86 M | 124, 0.52 M |
  | 1500 m | 97, 0.86 M | 103, 0.44 M |

  Low down it draws more, since the pop is smaller; high up, less. Frame time on the target machine
  (AMD Polaris, MSAA 2) is the same within the noise of the measurement, at 400 m, 120 m, 1000 m and
  in the car. Tiles are rebuilt more often when driving (about 600 against 390 over a minute at
  45 m/s), and less often high up.
- A vertex is 80 bytes instead of 48.
- Changing a material asset costs about 1.5 ms a frame, because Bevy then prepares again every tile
  that uses it. The first version updated the eye every frame and lost a few frames of every ten;
  now only the height is stored, and only when it changes by a metre.
- The first morph band starts further out than the shadow distance, so tiles that cast shadows
  never move; a test pins it. A shader error from the shadow pipeline appears only low down, when
  the finest tiles cast shadows: a screenshot at 120 m is part of checking this.
- The extension replaces the whole vertex shader of Bevy, so a change to the standard one in a new
  Bevy version has to be copied in by hand.
