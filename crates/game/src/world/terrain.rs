//! The generated ground as drawn: tiles chosen around the camera, built in the background and
//! swapped in when everything that replaces a tile is ready.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};
use triphibian_sim::{
    Airstrip, COARSE_CELLS, DVec3, EndlessWorld, Environment, LEVELS, SEA_LEVEL, SurfaceKind, Tile,
    TileKey, grid_triangles, morph_band, select_tiles,
};

use super::terrain_material::{
    Foam, MORPH_COLOUR, MORPH_HEIGHT, MORPH_NORMAL, TerrainMaterial, TerrainMaterialPlugin,
    TerrainMorph,
};
use super::textures::{mipmapped, noise, speck};
use super::water::at_origin;
use crate::camera::CameraPlaced;
use crate::files::world_look::{SeaLook, WorldLook};
use crate::physics::Physics;
use crate::scene::{Origin, OriginMoved, Scene};
use crate::session::NewSession;

/// Ground is drawn at least this far from the camera, in metres.
pub const REACH: f64 = 3500.0;
/// Height above the sea, in metres, from which ground is drawn further away, how much further for
/// each metre, and the most.
const CLEAR_FROM: f64 = 700.0;
const CLEARER: f64 = 1.5;
const FARTHEST: f64 = 8000.0;
/// Tiles built at the same time.
const BUILDING: usize = 8;
/// Finished meshes handed to the renderer in one frame: many at once would make it stumble.
const PER_FRAME: usize = 2;
/// Meshes kept for tiles that may be wanted again.
const KEPT: usize = 400;
/// Foam on the shore is not drawn farther than this from the eye, in metres (`FAR` in the shader).
const FOAM_REACH: f64 = 400.0;
/// The side of a cell of the noise of the foam, in metres (`CLOT` in the shader).
const CLOT: f64 = 0.6;
/// A tile that lies wholly this far under the sea, in metres, takes no shadows.
const SUNK: f32 = 3.0;
/// The height of the camera above the ground is followed to this many metres.
const HEIGHT_STEP: f64 = 1.0;
/// The detail texture covers this many metres, then repeats. It divides the side of every tile.
const GRAIN: f64 = 8.0;

/// How far away ground is drawn for an eye at a height above the sea. The higher it is, the more of
/// the ground is below it instead of behind the haze of the horizon.
pub fn reach(height: f64) -> f64 {
    (REACH + CLEARER * (height - CLEAR_FROM).max(0.0)).min(FARTHEST)
}

pub struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(TerrainMaterialPlugin)
            .add_systems(NewSession, build)
            // Where the camera is, after the origin may have moved.
            .add_systems(Update, (stream, shift, froth).after(CameraPlaced));
    }
}

#[derive(Resource)]
pub(super) struct Ground {
    world: Arc<EndlessWorld>,
    look: WorldLook,
    /// One for each level of tile: each has its own distances for sliding to the parent tile.
    materials: Vec<Handle<TerrainMaterial>>,
    /// Height of the camera above the ground that tiles were last chosen and slid by.
    above: f64,
    shown: HashMap<TileKey, Entity>,
    /// Meshes already built, with the frame they were last wanted in.
    built: HashMap<TileKey, (Handle<Mesh>, u64)>,
    building: HashMap<TileKey, Task<Mesh>>,
    frame: u64,
}

#[derive(Component)]
struct TileAt(TileKey);

fn build(
    mut commands: Commands,
    scene: Res<Scene>,
    look: Res<WorldLook>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
) {
    let Scene::Endless(world) = &*scene else {
        return;
    };
    // A grey grain that multiplies the colours, to give a sense of speed.
    const SIDE: u32 = 256;
    let texels = (0..SIDE * SIDE)
        .map(|k| {
            let (i, j) = (i64::from(k % SIDE), i64::from(k / SIDE));
            let lumps = noise(i as f64 / 8.0, j as f64 / 8.0, Some(32));
            let shade = (205.0 + 30.0 * lumps + 30.0 * (speck(i, j) - 0.5) + 20.0) as u8;
            [shade, shade, shade, 255]
        })
        .collect();
    let base = StandardMaterial {
        base_color_texture: Some(images.add(mipmapped(SIDE, texels, true))),
        perceptual_roughness: 0.95,
        reflectance: 0.15,
        ..default()
    };
    let materials = (0..LEVELS)
        .map(|level| {
            materials.add(TerrainMaterial {
                base: base.clone(),
                extension: TerrainMorph::new(level),
            })
        })
        .collect();
    commands.insert_resource(Ground {
        world: world.clone(),
        look: look.clone(),
        materials,
        above: f64::NAN,
        shown: HashMap::new(),
        built: HashMap::new(),
        building: HashMap::new(),
        frame: 0,
    });
}

fn place(origin: &Origin, key: TileKey) -> Transform {
    let (west, north) = key.corner();
    Transform::from_translation(origin.drawn(DVec3::new(west, 0.0, north)))
}

/// Tiles in order of the distance of their middle from the eye, seen from above.
fn nearest_first(keys: impl Iterator<Item = TileKey>, eye: DVec3) -> Vec<TileKey> {
    let far = |key: &TileKey| {
        let (west, north) = key.corner();
        let half = key.side() / 2.0;
        (west + half - eye.x).hypot(north + half - eye.z)
    };
    let mut keys: Vec<TileKey> = keys.collect();
    keys.sort_by(|a, b| far(a).total_cmp(&far(b)));
    keys
}

/// Keeps the drawn tiles up to date with where the camera is.
fn stream(
    mut commands: Commands,
    ground: Option<ResMut<Ground>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    camera: Single<&Transform, With<Camera3d>>,
    origin: Res<Origin>,
) {
    let Some(mut ground) = ground else {
        return;
    };
    let ground = &mut *ground;
    ground.frame += 1;
    let frame = ground.frame;
    let eye = origin.0 + camera.translation.as_dvec3();
    // Tiles are chosen, and their vertices slid to the coarser ground, by the straight distance
    // from the eye, with the ground taken to be level beneath it (the sea counts as ground).
    let above = (eye.y - ground.world.height(eye.x, eye.z).max(0.0)).max(0.0);
    // The height is kept as it was until it moves by a metre: changing the materials is not free.
    if (above - ground.above).abs() > HEIGHT_STEP || ground.above.is_nan() {
        ground.above = above;
        for handle in &ground.materials {
            if let Some(mut material) = materials.get_mut(handle) {
                material.extension = material.extension.at_height(above as f32);
            }
        }
    }
    let wanted = select_tiles(eye.x, eye.z, ground.above, reach(eye.y));

    // More may be ready than a frame takes: without an order a near one could be passed over again
    // and again by others further off.
    let mut taken = 0;
    for key in nearest_first(ground.building.keys().copied(), eye) {
        if taken == PER_FRAME {
            break;
        }
        let task = ground.building.get_mut(&key);
        if let Some(mesh) = task.and_then(|task| block_on(poll_once(task))) {
            ground.building.remove(&key);
            ground.built.insert(key, (meshes.add(mesh), frame));
            taken += 1;
        }
    }

    let missing = wanted
        .iter()
        .copied()
        .filter(|key| !ground.built.contains_key(key) && !ground.building.contains_key(key));
    let missing = nearest_first(missing, eye);
    let free = BUILDING.saturating_sub(ground.building.len());
    for key in missing.into_iter().take(free) {
        let (world, look) = (ground.world.clone(), ground.look.clone());
        let task = AsyncComputeTaskPool::get().spawn(async move { tile_mesh(&world, &look, key) });
        ground.building.insert(key, task);
    }

    // A tile no longer wanted stays until all that takes its place can be shown at once.
    let keep: HashSet<TileKey> = wanted.iter().copied().collect();
    let built = &ground.built;
    ground.shown.retain(|key, entity| {
        let replaced = !keep.contains(key)
            && wanted
                .iter()
                .all(|w| !w.overlaps(*key) || built.contains_key(w));
        if replaced {
            commands.entity(*entity).despawn();
        }
        !replaced
    });
    for &key in &wanted {
        let Some((mesh, used)) = ground.built.get_mut(&key) else {
            continue;
        };
        *used = frame;
        if ground.shown.keys().any(|shown| shown.overlaps(key)) {
            continue;
        }
        let entity = commands
            .spawn((
                TileAt(key),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(ground.materials[usize::from(key.level)].clone()),
                place(&origin, key),
            ))
            .id();
        // Only the nearest ground throws shadows: further off they cost more than they show.
        if key.level > 0 {
            commands.entity(entity).insert(NotShadowCaster);
        }
        // The colour of deep water is light scattered inside it, which the shadow of a hull hardly
        // changes. Bevy chooses this for a whole mesh, so a tile that reaches the shore keeps them.
        if meshes.get(&*mesh).is_some_and(sunk) {
            commands.entity(entity).insert(NotShadowReceiver);
        }
        ground.shown.insert(key, entity);
    }

    if ground.built.len() > KEPT {
        let mut spare: Vec<(u64, TileKey)> = ground
            .built
            .iter()
            .filter(|(key, _)| !ground.shown.contains_key(key) && !keep.contains(key))
            .map(|(key, (_, used))| (*used, *key))
            .collect();
        spare.sort_unstable();
        for (_, key) in spare.into_iter().take(ground.built.len() - KEPT) {
            ground.built.remove(&key);
        }
    }
}

/// The levels of tile that can be seen from nearer than the foam reaches.
fn frothy_levels() -> impl Iterator<Item = u8> {
    (0..LEVELS).filter(|&level| level == 0 || morph_band(level - 1).1 < FOAM_REACH)
}

/// Brings the foam on the shore up to date with the waves. Only the materials of the near levels
/// are written: the others keep drawing none.
fn froth(
    ground: Option<Res<Ground>>,
    physics: Res<Physics>,
    origin: Res<Origin>,
    fixed: Res<Time<Fixed>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
) {
    let Some(ground) = ground else {
        return;
    };
    let time = physics.drawn_time(fixed.overstep_fraction());
    let cell = |v: f64| (v / CLOT).rem_euclid(256.0) as f32;
    let foam = Foam {
        waves: ground
            .world
            .waves()
            .components()
            .map(|wave| at_origin(wave, origin.0, time)),
        shore: Vec4::new(
            origin.drawn(DVec3::new(0.0, SEA_LEVEL, 0.0)).y,
            cell(origin.0.x),
            cell(origin.0.z),
            1.0,
        ),
    };
    for level in frothy_levels() {
        if let Some(mut material) = materials.get_mut(&ground.materials[usize::from(level)]) {
            material.extension.foam = foam;
        }
    }
}

fn shift(
    mut moved: MessageReader<OriginMoved>,
    origin: Res<Origin>,
    mut tiles: Query<(&TileAt, &mut Transform)>,
) {
    if moved.read().count() > 0 {
        for (tile, mut transform) in &mut tiles {
            *transform = place(&origin, tile.0);
        }
    }
}

/// The colour of the ground of a kind at a height, varied from place to place, in linear light. Under
/// the level of the sea it is as seen through the water.
pub fn colour(look: &WorldLook, kind: SurfaceKind, height: f64, x: f64, z: f64) -> [f32; 4] {
    let [one, other] = look.pair(kind, height);
    let broad = noise(x / 90.0, z / 90.0, None);
    let fine = 0.9 + 0.2 * noise(x / 7.0, z / 7.0, None);
    let channel = |c: usize| {
        let mixed: f32 = one[c] + (other[c] - one[c]) * broad;
        (mixed * fine).min(1.0)
    };
    let dry = Color::srgb(channel(0), channel(1), channel(2))
        .to_linear()
        .to_f32_array();
    under_water(&look.sea, dry, height - SEA_LEVEL)
}

/// The colour of the ground seen through the water above it, `height` metres from the level of the
/// sea. The sea itself has one opacity everywhere: the floor is tinted instead, so that the shallows
/// stay clear and the deep water turns blue without the sea having to know how deep it is.
pub(super) fn under_water(sea: &SeaLook, colour: [f32; 4], height: f64) -> [f32; 4] {
    if height >= 0.0 {
        return colour;
    }
    std::array::from_fn(|c| match sea.deep.get(c) {
        Some(&deep) => {
            let left = (height * sea.fade[c] / sea.clear).exp() as f32;
            deep + (colour[c] - deep) * left
        }
        None => colour[c],
    })
}

/// What the parent of a tile has at a vertex: where the vertex slides to as it nears the distance
/// at which the tile is swapped for its parent.
#[derive(Clone, Copy)]
struct Parent {
    height: f32,
    /// An average of unit normals: the shader makes it a unit again.
    normal: [f32; 3],
    colour: [f32; 4],
}

/// The parts of a mesh being put together.
#[derive(Default)]
struct Parts {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colours: Vec<[f32; 4]>,
    parent_heights: Vec<f32>,
    parent_normals: Vec<[f32; 3]>,
    parent_colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Parts {
    /// A vertex; without a `parent` it stays as it is, as the top level and the lines do.
    fn vertex(
        &mut self,
        position: [f32; 3],
        normal: [f32; 3],
        colour: [f32; 4],
        parent: Option<Parent>,
    ) -> u32 {
        let parent = parent.unwrap_or(Parent {
            height: position[1],
            normal,
            colour,
        });
        let grain = GRAIN as f32;
        self.uvs.push([position[0] / grain, position[2] / grain]);
        self.positions.push(position);
        self.normals.push(normal);
        self.colours.push(colour);
        self.parent_heights.push(parent.height);
        self.parent_normals.push(parent.normal);
        self.parent_colours.push(parent.colour);
        self.positions.len() as u32 - 1
    }

    /// A strip hanging below the edge of the grid, to hide the gaps between tiles of different
    /// sizes.
    fn skirt(&mut self, cells: usize, depth: f32) {
        let n = cells + 1;
        let id = |i: usize, j: usize| i * n + j;
        // Round the edge so that the strip faces outwards: north, east, south, west.
        let edge: Vec<usize> = (0..cells)
            .map(|j| id(0, j))
            .chain((0..cells).map(|i| id(i, cells)))
            .chain((0..cells).map(|j| id(cells, cells - j)))
            .chain((0..cells).map(|i| id(cells - i, 0)))
            .collect();
        let hanging: Vec<u32> = edge
            .iter()
            .map(|&k| {
                let [x, y, z] = self.positions[k];
                let parent = Parent {
                    height: self.parent_heights[k] - depth,
                    normal: self.parent_normals[k],
                    colour: self.parent_colours[k],
                };
                self.vertex(
                    [x, y - depth, z],
                    self.normals[k],
                    self.colours[k],
                    Some(parent),
                )
            })
            .collect();
        for k in 0..edge.len() {
            let next = (k + 1) % edge.len();
            let (a, b) = (edge[k] as u32, edge[next] as u32);
            self.indices
                .extend([a, b, hanging[next], a, hanging[next], hanging[k]]);
        }
    }

    /// The painted lines of the runway that fall in this tile.
    fn markings(&mut self, strip: &Airstrip, key: TileKey) {
        const PIECE: f64 = 10.0;
        let (west, north) = key.corner();
        let (ax, az) = strip.along();
        // Lifted a little more where the ground is drawn more coarsely.
        let height = (strip.level + 0.03 + 0.05 * f64::from(key.level)) as f32;
        let white = Color::srgb(0.9, 0.9, 0.86).to_linear().to_f32_array();
        let pieces = (2.0 * Airstrip::HALF_LENGTH / PIECE) as u32;
        let edge = Airstrip::HALF_WIDTH - 0.8;
        for k in 0..pieces {
            let from = -Airstrip::HALF_LENGTH + f64::from(k) * PIECE;
            // The middle line is dashed.
            let middle = (k % 2 == 1).then_some((0.0, 0.6));
            for (across, width) in [Some((edge, 0.4)), Some((-edge, 0.4)), middle]
                .into_iter()
                .flatten()
            {
                let at = |along: f64, across: f64| {
                    (
                        strip.x + ax * along - az * across,
                        strip.z + az * along + ax * across,
                    )
                };
                let (mx, mz) = at(from + PIECE / 2.0, across);
                let inside = |v: f64, from: f64| v >= from && v < from + key.side();
                if !inside(mx, west) || !inside(mz, north) {
                    continue;
                }
                let corners = [
                    (from, across - width / 2.0),
                    (from, across + width / 2.0),
                    (from + PIECE, across - width / 2.0),
                    (from + PIECE, across + width / 2.0),
                ]
                .map(|(along, across)| {
                    let (x, z) = at(along, across);
                    let local = [(x - west) as f32, height, (z - north) as f32];
                    self.vertex(local, [0.0, 1.0, 0.0], white, None)
                });
                let [a, b, c, d] = corners;
                self.indices.extend([a, b, c, c, b, d]);
            }
        }
    }
}

/// The mesh of a tile, in coordinates from its corner.
fn tile_mesh(world: &EndlessWorld, look: &WorldLook, key: TileKey) -> Mesh {
    let tile = Tile::sample(world, key);
    let (cells, spacing) = (key.cells(), key.spacing());
    let (west, north) = key.corner();
    let mut parts = Parts::default();
    let n = cells + 1;
    // The ground of the parent over this tile, and the colours the parent gives it.
    let parent = Tile::sample_coarse(world, key).map(|coarse| {
        let wide = COARSE_CELLS + 1;
        let step = key.parent().map_or(spacing, TileKey::spacing);
        let colours: Vec<[f32; 4]> = (0..wide * wide)
            .map(|k| {
                let (x, z) = (
                    west + (k % wide) as f64 * step,
                    north + (k / wide) as f64 * step,
                );
                colour(look, coarse.kinds[k], coarse.heights[k], x, z)
            })
            .collect();
        (coarse, colours)
    });
    for (k, (&height, &kind)) in tile.heights.iter().zip(&tile.kinds).enumerate() {
        let (x, z) = ((k % n) as f64 * spacing, (k / n) as f64 * spacing);
        // The surface of the parent at the vertex: weighed from the corners of its triangle.
        let slides_to = parent.as_ref().map(|(coarse, colours)| {
            let (mut height, mut normal, mut colour) = (0.0_f64, [0.0_f32; 3], [0.0_f32; 4]);
            for (id, weight) in key.coarse_corners(k / n, k % n) {
                height += weight * coarse.heights[id];
                let weight = weight as f32;
                normal = std::array::from_fn(|a| normal[a] + weight * coarse.normals[id][a]);
                colour = std::array::from_fn(|a| colour[a] + weight * colours[id][a]);
            }
            Parent {
                height: height as f32,
                normal,
                colour,
            }
        });
        parts.vertex(
            [x as f32, height as f32, z as f32],
            tile.normals[k],
            colour(look, kind, height, west + x, north + z),
            slides_to,
        );
    }
    parts.indices = grid_triangles(cells).flatten().collect();
    parts.skirt(cells, 1.5 + 2.0 * spacing as f32);
    // Far away the lines are too thin to be seen.
    if key.level <= 2 {
        let (east, south) = (west + key.side(), north + key.side());
        for strip in world.airstrips_within(west, north, east, south) {
            parts.markings(&strip, key);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, parts.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, parts.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, parts.uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, parts.colours)
    .with_inserted_attribute(MORPH_HEIGHT, parts.parent_heights)
    .with_inserted_attribute(MORPH_NORMAL, parts.parent_normals)
    .with_inserted_attribute(MORPH_COLOUR, parts.parent_colours)
    .with_inserted_indices(Indices::U32(parts.indices))
}

/// Whether the whole of a tile lies deep under the sea. Heights in a tile are heights in the world.
fn sunk(mesh: &Mesh) -> bool {
    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(|positions| positions.as_float3())
        .is_some_and(|positions| positions.iter().all(|p| p[1] < -SUNK))
}

pub(super) fn forget(world: &mut World) {
    world.remove_resource::<Ground>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foam_is_drawn_on_the_near_levels_only() {
        let levels: Vec<u8> = frothy_levels().collect();
        assert_eq!(levels.first(), Some(&0));
        assert!(levels.len() < usize::from(LEVELS), "{levels:?}");
        // A level left out is never seen from as near as the foam reaches.
        for level in 1..LEVELS {
            assert!(levels.contains(&level) || morph_band(level - 1).1 >= FOAM_REACH);
        }
    }

    #[test]
    fn the_ground_fills_in_from_near_to_far() {
        let eye = DVec3::new(300.0, 40.0, -900.0);
        let wanted = select_tiles(eye.x, eye.z, eye.y, REACH);
        let sorted = nearest_first(wanted.iter().rev().copied(), eye);
        assert_eq!(sorted.len(), wanted.len());
        let far: Vec<f64> = sorted
            .iter()
            .map(|key| {
                let (west, north) = key.corner();
                let middle = DVec3::new(west, 0.0, north) + DVec3::new(0.5, 0.0, 0.5) * key.side();
                (middle - eye).with_y(0.0).length()
            })
            .collect();
        assert!(far.is_sorted(), "{far:?}");
        // The one under the eye is among the first few.
        assert!(far[0] < sorted[0].side() && far[far.len() - 1] > REACH / 2.0);
    }

    #[test]
    fn only_a_tile_wholly_under_deep_water_is_sunk() {
        let tile = |heights: [f32; 3]| {
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                heights.map(|y| [0.0, y, 0.0]).to_vec(),
            )
        };
        assert!(sunk(&tile([-4.0, -20.0, -9.0])));
        // One corner in the shallows, or on land, and the tile keeps its shadows.
        assert!(!sunk(&tile([-20.0, -20.0, -2.0])));
        assert!(!sunk(&tile([-20.0, -20.0, 5.0])));
    }

    #[test]
    fn the_sea_floor_turns_to_deep_water_with_depth() {
        use SurfaceKind::*;
        for kind in [Asphalt, Grass, Gravel, Sand, Rock, Ice, Snow] {
            let look = WorldLook::default();
            let at = |height| colour(&look, kind, height, 12.0, -34.0);
            // Dry ground keeps its own colour, and there is no jump at the water's edge.
            let dry = under_water(&look.sea, [0.5, 0.4, 0.3, 1.0], 0.0);
            assert_eq!(dry, [0.5, 0.4, 0.3, 1.0]);
            for c in 0..3 {
                assert!((at(-1.0e-6)[c] - at(0.0)[c]).abs() < 1.0e-5, "{kind:?}");
            }
            // Deeper is always closer to the colour of deep water, whether that means darker
            // or, for a colour darker than it, bluer.
            let mut above = at(0.0);
            for step in 1..=200 {
                let below = at(-0.25 * f64::from(step));
                for c in 0..3 {
                    let (now, before) = (below[c] - look.sea.deep[c], above[c] - look.sea.deep[c]);
                    // The sand under water is of another, darker, colour than the beach, so
                    // only the distance counts, not the side it comes from.
                    assert!(now.abs() <= before.abs() + 1.0e-6, "{kind:?} {step} {c}");
                }
                assert_eq!(below[3], 1.0);
                above = below;
            }
        }
    }

    /// The normal of the face of a triangle, by the order of its corners.
    fn facing(positions: &[[f32; 3]], triangle: &[u32]) -> Vec3 {
        let [a, b, c] = [0, 1, 2].map(|i| Vec3::from_array(positions[triangle[i] as usize]));
        (b - a).cross(c - a).normalize_or_zero()
    }

    #[test]
    fn a_tile_faces_up_its_skirt_faces_out_and_the_runway_is_painted() {
        let world = EndlessWorld::new(42);
        let home = world.home();
        let key = TileKey {
            level: 0,
            x: (home.x / 128.0).floor() as i32,
            z: (home.z / 128.0).floor() as i32,
        };
        let mesh = tile_mesh(&world, &WorldLook::default(), key);
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
            .expect("positions");
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("indices");
        };
        let grid = 2 * 128 * 128;
        let skirt = 2 * 4 * 128;
        let triangles: Vec<&[u32]> = indices.chunks(3).collect();
        for triangle in &triangles[..grid] {
            assert!(facing(positions, triangle).y > 0.0);
        }
        for triangle in &triangles[grid..grid + skirt] {
            let out = facing(positions, triangle);
            let at = Vec3::from_array(positions[triangle[0] as usize]) - Vec3::new(64.0, 0.0, 64.0);
            assert!(out.dot(at.with_y(0.0)) > 0.0, "{out} at {at}");
        }
        let lines = &triangles[grid + skirt..];
        assert!(!lines.is_empty(), "no lines on the runway");
        for triangle in lines {
            assert!(facing(positions, triangle).y > 0.99);
        }
    }

    fn heights_and_targets(mesh: &Mesh) -> (Vec<[f32; 3]>, Vec<f32>) {
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
            .expect("positions")
            .to_vec();
        let Some(bevy::mesh::VertexAttributeValues::Float32(targets)) =
            mesh.attribute(MORPH_HEIGHT)
        else {
            panic!("no morph heights");
        };
        (positions, targets.clone())
    }

    #[test]
    fn a_vertex_slides_to_where_the_surface_of_the_parent_is() {
        let world = EndlessWorld::new(11);
        for child in [
            TileKey {
                level: 0,
                x: -3,
                z: 2,
            },
            TileKey {
                level: 1,
                x: 5,
                z: -4,
            },
            TileKey {
                level: 3,
                x: 0,
                z: -1,
            },
        ] {
            let parent = child.parent().expect("parent");
            let (mine, theirs) = (
                tile_mesh(&world, &WorldLook::default(), child),
                tile_mesh(&world, &WorldLook::default(), parent),
            );
            let (positions, targets) = heights_and_targets(&mine);
            let (above, _) = heights_and_targets(&theirs);
            let Some(Indices::U32(indices)) = theirs.indices() else {
                panic!("indices");
            };
            let ((cx, cz), (px, pz)) = (child.corner(), parent.corner());
            let (cells, step) = (parent.cells(), parent.spacing());
            let n = child.cells() + 1;
            for k in 0..n * n {
                // Where the vertex is, in the parent's coordinates.
                let x = f64::from(positions[k][0]) + cx - px;
                let z = f64::from(positions[k][2]) + cz - pz;
                let cell = |v: f64| ((v / step).floor() as usize).min(cells - 1);
                let first = 2 * (cell(z) * cells + cell(x));
                // The surface of the parent there: whichever of the two triangles holds the point.
                let found = (first..first + 2).find_map(|t| {
                    let corner = |c: usize| {
                        let p = above[indices[3 * t + c] as usize];
                        (f64::from(p[0]), f64::from(p[2]), f64::from(p[1]))
                    };
                    let ((ax, az, ay), (bx, bz, by), (qx, qz, qy)) =
                        (corner(0), corner(1), corner(2));
                    let det = (bz - qz) * (ax - qx) + (qx - bx) * (az - qz);
                    let a = ((bz - qz) * (x - qx) + (qx - bx) * (z - qz)) / det;
                    let b = ((qz - az) * (x - qx) + (ax - qx) * (z - qz)) / det;
                    let c = 1.0 - a - b;
                    (a > -1e-9 && b > -1e-9 && c > -1e-9).then_some(a * ay + b * by + c * qy)
                });
                let height = found.expect("inside a triangle");
                assert!(
                    (height - f64::from(targets[k])).abs() < 2e-3,
                    "{child:?} vertex {k}: {height} against {}",
                    targets[k]
                );
            }
        }
    }

    #[test]
    fn the_top_level_and_the_painted_lines_stay_as_they_are() {
        let world = EndlessWorld::new(11);
        let top = TileKey {
            level: LEVELS - 1,
            x: 0,
            z: 0,
        };
        let (positions, targets) =
            heights_and_targets(&tile_mesh(&world, &WorldLook::default(), top));
        assert!(positions.iter().zip(&targets).all(|(p, t)| p[1] == *t));
        let home = world.home();
        let key = TileKey {
            level: 0,
            x: (home.x / 128.0).floor() as i32,
            z: (home.z / 128.0).floor() as i32,
        };
        let mesh = tile_mesh(&world, &WorldLook::default(), key);
        let (positions, targets) = heights_and_targets(&mesh);
        let n = 129 * 129 + 4 * 128;
        assert!(positions.len() > n, "no lines");
        assert!(
            positions[n..]
                .iter()
                .zip(&targets[n..])
                .all(|(p, t)| p[1] == *t)
        );
    }
}
