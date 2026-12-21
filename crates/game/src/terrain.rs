//! The generated ground as drawn: tiles chosen around the camera, built in the background and
//! swapped in when everything that replaces a tile is ready.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};
use triphibian_sim::{
    Airstrip, EndlessWorld, SurfaceKind, Tile, TileKey, grid_triangles, select_tiles,
};

use crate::camera::CameraPlaced;
use crate::scene::{Origin, OriginMoved, Scene};
use crate::textures::{mipmapped, noise, speck};

/// Ground is drawn at least this far from the camera, in metres.
pub const REACH: f64 = 3500.0;
/// Tiles built at the same time.
const BUILDING: usize = 8;
/// Finished meshes handed to the renderer in one frame: many at once would make it stumble.
const PER_FRAME: usize = 2;
/// Meshes kept for tiles that may be wanted again.
const KEPT: usize = 400;
/// The detail texture covers this many metres, then repeats. It divides the side of every tile.
const GRAIN: f64 = 8.0;

pub struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, build)
            // Where the camera is, after the origin may have moved.
            .add_systems(Update, (stream, shift).after(CameraPlaced));
    }
}

#[derive(Resource)]
struct Ground {
    world: Arc<EndlessWorld>,
    material: Handle<StandardMaterial>,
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
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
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
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(mipmapped(SIDE, texels, true))),
        perceptual_roughness: 0.95,
        reflectance: 0.15,
        ..default()
    });
    commands.insert_resource(Ground {
        world: world.clone(),
        material,
        shown: HashMap::new(),
        built: HashMap::new(),
        building: HashMap::new(),
        frame: 0,
    });
}

fn place(origin: &Origin, key: TileKey) -> Transform {
    let (west, north) = key.corner();
    Transform::from_translation(origin.drawn(triphibian_sim::DVec3::new(west, 0.0, north)))
}

/// Keeps the drawn tiles up to date with where the camera is.
fn stream(
    mut commands: Commands,
    ground: Option<ResMut<Ground>>,
    mut meshes: ResMut<Assets<Mesh>>,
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
    let wanted = select_tiles(eye.x, eye.z, REACH);

    let built = &mut ground.built;
    let mut taken = 0;
    ground.building.retain(|key, task| {
        let ready = (taken < PER_FRAME)
            .then(|| block_on(poll_once(task)))
            .flatten();
        match ready {
            Some(mesh) => {
                built.insert(*key, (meshes.add(mesh), frame));
                taken += 1;
                false
            }
            None => true,
        }
    });

    let mut missing: Vec<TileKey> = wanted
        .iter()
        .copied()
        .filter(|key| !ground.built.contains_key(key) && !ground.building.contains_key(key))
        .collect();
    let far = |key: &TileKey| {
        let (west, north) = key.corner();
        let half = key.side() / 2.0;
        (west + half - eye.x).hypot(north + half - eye.z)
    };
    missing.sort_by(|a, b| far(a).total_cmp(&far(b)));
    let free = BUILDING.saturating_sub(ground.building.len());
    for key in missing.into_iter().take(free) {
        let world = ground.world.clone();
        let task = AsyncComputeTaskPool::get().spawn(async move { tile_mesh(&world, key) });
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
                MeshMaterial3d(ground.material.clone()),
                place(&origin, key),
            ))
            .id();
        // Only the nearest ground throws shadows: further off they cost more than they show.
        if key.level > 0 {
            commands.entity(entity).insert(NotShadowCaster);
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

/// The colour of the ground of a kind at a height, varied from place to place.
fn colour(kind: SurfaceKind, height: f64, x: f64, z: f64) -> [f32; 4] {
    let (one, other) = match kind {
        SurfaceKind::Grass => ([0.33, 0.50, 0.19], [0.50, 0.57, 0.25]),
        SurfaceKind::Sand if height < -0.3 => ([0.52, 0.49, 0.36], [0.42, 0.42, 0.33]),
        SurfaceKind::Sand => ([0.86, 0.75, 0.52], [0.78, 0.66, 0.44]),
        SurfaceKind::Gravel => ([0.58, 0.53, 0.45], [0.50, 0.45, 0.38]),
        SurfaceKind::Rock => ([0.50, 0.47, 0.44], [0.39, 0.38, 0.37]),
        SurfaceKind::Snow => ([0.97, 0.98, 1.0], [0.89, 0.92, 0.97]),
        _ => ([0.33, 0.34, 0.36], [0.30, 0.31, 0.33]),
    };
    let broad = noise(x / 90.0, z / 90.0, None);
    let fine = 0.9 + 0.2 * noise(x / 7.0, z / 7.0, None);
    let channel = |c: usize| {
        let mixed: f32 = one[c] + (other[c] - one[c]) * broad;
        (mixed * fine).min(1.0)
    };
    Color::srgb(channel(0), channel(1), channel(2))
        .to_linear()
        .to_f32_array()
}

/// The parts of a mesh being put together.
#[derive(Default)]
struct Parts {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Parts {
    fn vertex(&mut self, position: [f32; 3], normal: [f32; 3], colour: [f32; 4]) -> u32 {
        let grain = GRAIN as f32;
        self.uvs.push([position[0] / grain, position[2] / grain]);
        self.positions.push(position);
        self.normals.push(normal);
        self.colours.push(colour);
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
                self.vertex([x, y - depth, z], self.normals[k], self.colours[k])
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
                    self.vertex(local, [0.0, 1.0, 0.0], white)
                });
                let [a, b, c, d] = corners;
                self.indices.extend([a, b, c, c, b, d]);
            }
        }
    }
}

/// The mesh of a tile, in coordinates from its corner.
fn tile_mesh(world: &EndlessWorld, key: TileKey) -> Mesh {
    let tile = Tile::sample(world, key);
    let (cells, spacing) = (key.cells(), key.spacing());
    let (west, north) = key.corner();
    let mut parts = Parts::default();
    let n = cells + 1;
    for (k, (&height, &kind)) in tile.heights.iter().zip(&tile.kinds).enumerate() {
        let (x, z) = ((k % n) as f64 * spacing, (k / n) as f64 * spacing);
        parts.vertex(
            [x as f32, height as f32, z as f32],
            tile.normals[k],
            colour(kind, height, west + x, north + z),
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
    .with_inserted_indices(Indices::U32(parts.indices))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mesh = tile_mesh(&world, key);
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
}
