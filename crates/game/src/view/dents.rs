//! Bends the parts drawn on the hull as the bodywork of the simulation is bent.
//!
//! Each vertex moves as the nodes of the lattice around it do. Wheels, wings, tail and propellers
//! are held by the core, which does not give: those that bend do so by themselves (`bent.rs`).

use bevy::{
    math::{Mat3A, Vec3A},
    mesh::VertexAttributeValues,
    prelude::*,
};
use triphibian_sim::VehicleConfig;

use super::shape;
use crate::physics::Physics;
use crate::session::Kept;

/// Longest side of a triangle that can bend, in metres. The nodes of a car are 0.6 m apart.
const FINE: f32 = 0.3;

/// A part as it is when nothing has bent it.
#[derive(Component)]
pub(super) struct Bends {
    /// Corners and normals as they are in the mesh.
    corners: Vec<Vec3>,
    normals: Vec<Vec3>,
    /// Where each corner is among the nodes.
    anchors: Vec<Anchor>,
    /// From the coordinates of the mesh to those of the hull. It moves and turns, no more.
    placed: Transform,
}

impl Bends {
    /// Cuts a part finely enough to bend, and remembers it.
    pub fn new(mesh: &Mesh, placed: Transform, grid: Grid) -> (Self, Mesh) {
        let (corners, normals) = shape::cut(mesh, FINE);
        let fine = shape::mesh_with_normals(&corners, &normals);
        let anchors = corners
            .iter()
            .map(|corner| grid.anchor(placed.transform_point(*corner)))
            .collect();
        let bends = Self {
            corners,
            normals,
            anchors,
            placed,
        };
        (bends, fine)
    }

    /// Corners and normals, in the coordinates of the mesh, when the nodes have moved like that.
    fn bent(&self, grid: Grid, moved: &[Vec3A]) -> impl Iterator<Item = (Vec3, Vec3)> {
        let turn = Mat3A::from_quat(self.placed.rotation);
        let back = turn.transpose();
        self.corners
            .iter()
            .zip(&self.normals)
            .zip(&self.anchors)
            .map(move |((corner, normal), anchor)| {
                let (moved, gradient) = grid.at(anchor, moved);
                let normal = if gradient == Mat3A::ZERO {
                    *normal
                } else {
                    let straight = turn * Vec3A::from(*normal);
                    let bent = cofactors(Mat3A::IDENTITY + gradient) * straight;
                    (back * bent.normalize_or(straight)).into()
                };
                (*corner + Vec3::from(back * moved), normal)
            })
    }
}

/// What turns the normals of a surface when its points are moved by `m`: its inverse transpose
/// times its determinant, which exists even where the surface is folded flat.
fn cofactors(m: Mat3A) -> Mat3A {
    Mat3A::from_cols(
        m.y_axis.cross(m.z_axis),
        m.z_axis.cross(m.x_axis),
        m.x_axis.cross(m.y_axis),
    )
}

/// The nodes of the bodywork at rest: how many across, up and along. They are evenly spaced from side to side,
/// and up to the top of the hull, which is neither as wide nor as high everywhere.
#[derive(Clone, Copy)]
pub(super) struct Grid {
    nodes: [usize; 3],
    half: Vec3,
    /// At each row of nodes from nose to tail: its place along the hull, how high the hull is there and half of
    /// how wide it is; no more than 9.
    rows: [[f32; 3]; 9],
}

/// The place of a point in the box of nodes around it.
struct Anchor {
    /// The node of that box with the lowest coordinates.
    node: usize,
    /// How far the point is towards the next node along each axis, from 0 to 1.
    share: Vec3,
    /// How much that grows in a metre along each axis: nothing outside the hull.
    slope: Vec3,
    /// How much the shares across and upwards grow in a metre along, where the hull narrows or its top slopes.
    lean: Vec2,
}

/// Where a place is among evenly spaced nodes, `cells` + 1 of them: the node before it, how far on it is
/// towards the next, and how much that grows in a metre, nothing outside.
fn between(place: f32, from: f32, to: f32, cells: usize) -> (usize, f32, f32) {
    let per_metre = cells as f32 / (to - from);
    let along = (place - from) * per_metre;
    let inside = along.clamp(0.0, cells as f32);
    let node = (inside as usize).min(cells - 1);
    let grows = if inside == along { per_metre } else { 0.0 };
    (node, inside - node as f32, grows)
}

impl Grid {
    /// That of a vehicle, if its bodywork can be dented.
    pub fn of(vehicle: &VehicleConfig) -> Option<Self> {
        let nodes = vehicle.shell()?.nodes;
        let rows = vehicle.shell_rows()?;
        let row = |k: usize| rows.get(k).map_or([0.0; 3], |row| row.map(|v| v as f32));
        Some(Self {
            nodes,
            half: Vec3::from_array(vehicle.half_extents().map(|v| v as f32)),
            rows: std::array::from_fn(row),
        })
    }

    /// Index of a node in the order in which the simulation lists them.
    fn index(&self, [across, up, along]: [usize; 3]) -> usize {
        (across * self.nodes[1] + up) * self.nodes[2] + along
    }

    /// Where a point of the hull is. One outside goes with the nearest point of the hull.
    fn anchor(&self, point: Vec3) -> Anchor {
        let [across, up, along] = self.nodes.map(|nodes| nodes - 1);
        let ahead = |row: &usize| self.rows[*row][0] <= point.z;
        let row = (1..along).take_while(ahead).last().unwrap_or(0);
        let ([from, low, narrow], [to, high, wide]) = (self.rows[row], self.rows[row + 1]);
        let (_, z, per_z) = between(point.z, from, to, 1);
        let top = low + (high - low) * z;
        let side = narrow + (wide - narrow) * z;

        let (right, x, per_x) = between(point.x, -side, side, across);
        let (above, y, per_y) = between(point.y, -self.half.y, top, up);
        // At a fixed place in metres the shares change along the hull, as the nodes come closer.
        let widens = (wide - narrow) * per_z / side;
        let rises = (high - low) * per_z / (top + self.half.y);
        Anchor {
            node: self.index([right, above, row]),
            share: Vec3::new(x, y, z),
            slope: Vec3::new(per_x, per_y, per_z),
            lean: Vec2::new(
                -point.x * per_x * widens,
                if per_y > 0.0 {
                    -(above as f32 + y) * rises
                } else {
                    0.0
                },
            ),
        }
    }

    /// How far a point moves when the nodes have moved like that, and how it changes along x, y
    /// and z (the columns).
    fn at(&self, anchor: &Anchor, moved: &[Vec3A]) -> (Vec3A, Mat3A) {
        let Anchor {
            node,
            share,
            slope,
            lean,
        } = *anchor;
        // Between two nodes along z: the value, and how it grows.
        let row = |across: usize, up: usize| {
            let first = node + self.index([across, up, 0]);
            let (a, b) = (moved[first], moved[first + 1]);
            (a + (b - a) * share.z, b - a)
        };
        // Between two such rows along y, with how it grows along y and z.
        let face = |across: usize| {
            let ((a, az), (b, bz)) = (row(across, 0), row(across, 1));
            (a + (b - a) * share.y, b - a, az + (bz - az) * share.y)
        };
        let ((a, ay, az), (b, by, bz)) = (face(0), face(1));
        let gradient = Mat3A::from_cols(
            (b - a) * slope.x,
            (ay + (by - ay) * share.x) * slope.y,
            (az + (bz - az) * share.x) * slope.z
                + (b - a) * lean.x
                + (ay + (by - ay) * share.x) * lean.y,
        );
        (a + (b - a) * share.x, gradient)
    }
}

/// Redraws the bodywork when its dents have changed.
pub(super) fn bend(
    physics: Res<Physics>,
    mut meshes: ResMut<Assets<Mesh>>,
    parts: Query<(&Bends, &Mesh3d)>,
    mut shown: Kept<u64>,
) {
    let Some(dents) = physics.sim.dents(physics.id) else {
        return;
    };
    if dents.changes == *shown.get() {
        return;
    }
    *shown.get() = dents.changes;
    let Some(grid) = Grid::of(&physics.config) else {
        return;
    };
    let moved: Vec<Vec3A> = dents.moved.iter().map(|m| m.as_vec3a()).collect();
    for (bends, mesh) in &parts {
        let Some(mut mesh) = meshes.get_mut(mesh) else {
            continue;
        };
        let (corners, normals): (Vec<Vec3>, Vec<Vec3>) = bends.bent(grid, &moved).unzip();
        for (attribute, values) in [
            (Mesh::ATTRIBUTE_POSITION, corners),
            (Mesh::ATTRIBUTE_NORMAL, normals),
        ] {
            let values = values.iter().map(Vec3::to_array).collect();
            mesh.insert_attribute(attribute, VertexAttributeValues::Float32x3(values));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: Grid = Grid {
        nodes: [3, 2, 7],
        half: Vec3::new(0.85, 0.35, 1.9),
        rows: [
            [-1.9, 0.14, 0.85],
            [-1.2, 0.14, 0.85],
            [-0.5, 0.14, 0.85],
            [-0.11, 0.35, 0.85],
            [0.91, 0.35, 0.85],
            [1.2, 0.14, 0.85],
            [1.9, 0.14, 0.85],
            [0.0; 3],
            [0.0; 3],
        ],
    };

    fn rest(index: usize) -> Vec3 {
        place(GRID, index)
    }

    /// Where a node is at rest.
    fn place(grid: Grid, index: usize) -> Vec3 {
        let [_, up, along] = grid.nodes;
        let steps = [index / (up * along), index / along % up, index % along];
        let share = |axis: usize| steps[axis] as f32 / (grid.nodes[axis] - 1) as f32;
        let [along, high, side] = grid.rows[steps[2]];
        let up = share(1) * (high + grid.half.y) - grid.half.y;
        Vec3::new((share(0) * 2.0 - 1.0) * side, up, along)
    }

    /// How far every node has moved.
    fn lattice(moved: impl Fn(Vec3) -> Vec3) -> Vec<Vec3A> {
        let count = GRID.nodes.iter().product();
        (0..count).map(|k| moved(rest(k)).into()).collect()
    }

    /// A nose pushed in and up, more on the right.
    fn crash(node: Vec3) -> Vec3 {
        let depth = (-node.z - 0.6).max(0.0) * 0.4;
        Vec3::new(0.05 * depth, 0.2 * depth, depth * (1.0 + 0.3 * node.x))
    }

    fn part() -> Bends {
        let turned = Transform::from_xyz(0.2, -0.13, -1.0)
            .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2));
        Bends::new(&Cuboid::new(1.0, 1.3, 0.4).into(), turned, GRID).0
    }

    #[test]
    fn the_nodes_are_in_the_order_the_simulation_gives_them() {
        use triphibian_sim::{BoatConfig, CarConfig, PlaneWorld, Simulation, Surface, SurfaceKind};
        let car = VehicleConfig::Car(CarConfig::standard());
        let boat = VehicleConfig::Boat(BoatConfig::standard());
        let grid = Grid::of(&car).expect("a shell");
        assert_eq!((grid.nodes, grid.half), (GRID.nodes, GRID.half));
        for config in [car, boat] {
            let mut sim = Simulation::new(PlaneWorld::flat(Surface {
                friction: 1.0,
                kind: SurfaceKind::Asphalt,
            }));
            let id = sim.spawn(config.damageable(default(), default()));
            let dents = sim.dents(id).expect("a shell");
            let grid = Grid::of(&config).expect("a shell");
            for (k, node) in dents.rest.iter().enumerate() {
                // The nodes are inside the skin of the hull, by their radius at the top and the bottom.
                let off = node.as_vec3() - place(grid, k);
                assert!(off.xz().length() < 0.02, "{k}: {node}");
                assert!(off.y.abs() < 0.031, "{k}: {node}");
            }
        }
    }

    #[test]
    fn a_sound_vehicle_is_drawn_as_it_was() {
        let part = part();
        let still = lattice(|_| Vec3::ZERO);
        for (k, (corner, normal)) in part.bent(GRID, &still).enumerate() {
            assert_eq!((corner, normal), (part.corners[k], part.normals[k]));
        }
    }

    #[test]
    fn a_vertex_on_a_node_moves_as_the_node() {
        let bent = lattice(crash);
        let at = |point| GRID.at(&GRID.anchor(point), &bent).0;
        for (k, moved) in bent.iter().enumerate() {
            assert!(at(rest(k)).distance(*moved) < 1e-5, "node {k}");
        }
        // Past the end of the hull, as its end.
        let end = Vec3::new(0.0, 0.14, -1.9);
        let beyond = at(end + Vec3::new(0.0, 0.1, -0.3));
        assert!(beyond.distance(at(end)) < 1e-6);
    }

    #[test]
    fn when_all_nodes_move_alike_so_do_all_vertices() {
        let part = part();
        let shift = Vec3::new(0.1, -0.2, 0.3);
        let bent = lattice(|_| shift);
        for (k, (corner, normal)) in part.bent(GRID, &bent).enumerate() {
            let moved =
                part.placed.transform_point(corner) - part.placed.transform_point(part.corners[k]);
            assert!(moved.distance(shift) < 1e-5, "{moved}");
            assert!(normal.distance(part.normals[k]) < 1e-5);
        }
    }

    #[test]
    fn parts_that_touch_still_do_after_a_bend() {
        // One box on the other, drawn in different coordinates.
        let below = Bends::new(
            &Cuboid::new(1.0, 0.2, 1.0).into(),
            Transform::from_xyz(0.0, -0.1, -1.3),
            GRID,
        );
        let above = Bends::new(
            &Cuboid::new(1.0, 1.0, 0.2).into(),
            Transform::from_xyz(0.0, 0.1, -1.3)
                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            GRID,
        );
        let bent = lattice(crash);
        let seam = |part: &Bends| -> Vec<(Vec3, Vec3)> {
            part.bent(GRID, &bent)
                .zip(&part.corners)
                .map(|((now, _), then)| {
                    (
                        part.placed.transform_point(*then),
                        part.placed.transform_point(now),
                    )
                })
                .filter(|(then, _)| then.y.abs() < 1e-5)
                .collect()
        };
        let (below, above) = (seam(&below.0), seam(&above.0));
        let mut shared = 0;
        for (then, now) in &below {
            for (_, other) in above.iter().filter(|(t, _)| t.distance(*then) < 1e-5) {
                assert!(now.distance(*other) < 1e-5);
                shared += 1;
            }
        }
        assert!(shared > 20, "{shared}");
    }

    #[test]
    fn a_bow_bends_as_smoothly_as_the_gradient_says() {
        let boat = VehicleConfig::Boat(triphibian_sim::BoatConfig::standard());
        let grid = Grid::of(&boat).expect("a shell");
        let count = grid.nodes.iter().product();
        let moved: Vec<Vec3A> = (0..count).map(|k| crash(place(grid, k)).into()).collect();
        let at = |point| grid.at(&grid.anchor(point), &moved);
        let [front, second] = [grid.rows[0], grid.rows[1]];
        assert!(front[2] < 0.5 * second[2], "the bow is narrow");
        let point = Vec3::new(0.2 * second[2], 0.05, 0.4 * front[0] + 0.6 * second[0]);
        let gradient = at(point).1;
        for (axis, column) in [
            (Vec3::X, gradient.x_axis),
            (Vec3::Y, gradient.y_axis),
            (Vec3::Z, gradient.z_axis),
        ] {
            let step = 0.01;
            let grown = (at(point + axis * step).0 - at(point - axis * step).0) / (2.0 * step);
            assert!(grown.distance(column) < 0.02, "{axis}: {grown}, {column}");
        }
    }

    #[test]
    fn normals_stay_square_to_the_bent_surface() {
        let part = part();
        // The same slope everywhere, so that flat faces stay flat.
        let bent = lattice(|n| Vec3::new(0.1 * n.z, 0.2 * n.x, -0.3 * n.z + 0.1 * n.y));
        let now: Vec<(Vec3, Vec3)> = part.bent(GRID, &bent).collect();
        for [a, b, c] in now.as_chunks::<3>().0 {
            let face = (b.0 - a.0).cross(c.0 - a.0).normalize();
            assert!(face.dot(a.1) > 0.999, "{face} against {}", a.1);
        }
    }
}
