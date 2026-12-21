//! Ribbons: strips of quads laid behind moving points, such as skid marks now and wing-tip trails
//! later.
//!
//! All the strips of a ribbon share one mesh of fixed size, so that its cost does not grow: when
//! it is full, the oldest quad makes room for the newest.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// The two ends of the ribbon across its length, and the colour there.
#[derive(Clone, Copy, Debug)]
struct Edge {
    ends: [Vec3; 2],
    colour: [f32; 4],
}

pub struct Ribbon {
    /// Fixed number of quads, each as its older edge and its newer one.
    quads: Vec<[Edge; 2]>,
    next: usize,
    /// The last edge of each track that is being laid.
    open: Vec<Option<Edge>>,
    changed: bool,
}

impl Ribbon {
    /// A ribbon with `tracks` independent strips sharing `capacity` quads.
    pub fn new(tracks: usize, capacity: usize) -> Self {
        let hidden = Edge {
            ends: [Vec3::ZERO; 2],
            colour: [0.0; 4],
        };
        Self {
            quads: vec![[hidden; 2]; capacity],
            next: 0,
            open: vec![None; tracks],
            changed: false,
        }
    }

    /// Continues a track to a new edge. The first edge after a cut only marks where it starts.
    pub fn extend(&mut self, track: usize, ends: [Vec3; 2], colour: LinearRgba) {
        let edge = Edge {
            ends,
            colour: colour.to_f32_array(),
        };
        if let Some(previous) = self.open[track].replace(edge) {
            self.quads[self.next] = [previous, edge];
            self.next = (self.next + 1) % self.quads.len();
            self.changed = true;
        }
    }

    /// The edge the track was last extended to, if it is still open.
    pub fn open_edge(&self, track: usize) -> Option<[Vec3; 2]> {
        self.open[track].map(|edge| edge.ends)
    }

    /// Ends the strip of a track: what comes next is not joined to it.
    pub fn cut(&mut self, track: usize) {
        self.open[track] = None;
    }

    /// Makes everything laid so far more transparent: `keep` of its opacity is left. What has
    /// faded away completely is no longer drawn.
    pub fn fade(&mut self, keep: f32) {
        let mut visible = false;
        for edge in self.quads.iter_mut().flatten() {
            if edge.colour[3] > 0.0 {
                edge.colour[3] *= keep;
                if edge.colour[3] < 0.004 {
                    edge.colour[3] = 0.0;
                }
                visible = true;
            }
        }
        self.changed |= visible;
    }

    /// Moves everything laid so far, when the origin of the drawing moves.
    pub fn shift(&mut self, by: Vec3) {
        let edges = self.quads.iter_mut().flatten();
        for edge in edges.chain(self.open.iter_mut().flatten()) {
            edge.ends = edge.ends.map(|end| end + by);
        }
        self.changed = true;
    }

    /// The mesh that [`Ribbon::write`] fills.
    pub fn mesh(&self) -> Mesh {
        let count = self.quads.len();
        let indices = (0..count as u32)
            .flat_map(|q| [0, 1, 2, 2, 1, 3].map(|corner| q * 4 + corner))
            .collect();
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count * 4])
        .with_inserted_indices(Indices::U32(indices));
        self.fill(&mut mesh);
        mesh
    }

    /// Whether the mesh is out of date.
    pub fn changed(&self) -> bool {
        self.changed
    }

    /// Brings the mesh up to date.
    pub fn write(&mut self, mesh: &mut Mesh) {
        self.fill(mesh);
        self.changed = false;
    }

    fn fill(&self, mesh: &mut Mesh) {
        let corners = || {
            self.quads.iter().flat_map(|[old, new]| {
                [
                    (old.ends[0], old.colour),
                    (old.ends[1], old.colour),
                    (new.ends[0], new.colour),
                    (new.ends[1], new.colour),
                ]
            })
        };
        let positions: Vec<[f32; 3]> = corners().map(|(p, _)| p.to_array()).collect();
        let colours: Vec<[f32; 4]> = corners().map(|(_, c)| c).collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge(x: f32) -> [Vec3; 2] {
        [Vec3::new(x, 0.0, -1.0), Vec3::new(x, 0.0, 1.0)]
    }

    fn used(ribbon: &Ribbon) -> usize {
        ribbon
            .quads
            .iter()
            .filter(|[old, new]| old.ends != new.ends)
            .count()
    }

    #[test]
    fn a_strip_needs_two_edges_and_a_cut_separates_strips() {
        let mut ribbon = Ribbon::new(2, 10);
        ribbon.extend(0, edge(0.0), LinearRgba::BLACK);
        assert_eq!(used(&ribbon), 0);
        ribbon.extend(1, edge(5.0), LinearRgba::BLACK);
        ribbon.extend(0, edge(1.0), LinearRgba::BLACK);
        assert_eq!(used(&ribbon), 1);
        ribbon.cut(0);
        assert!(ribbon.open_edge(0).is_none() && ribbon.open_edge(1).is_some());
        ribbon.extend(0, edge(2.0), LinearRgba::BLACK);
        assert_eq!(used(&ribbon), 1);
    }

    #[test]
    fn a_full_ribbon_forgets_its_oldest_quads() {
        let mut ribbon = Ribbon::new(1, 4);
        for i in 0..100 {
            ribbon.extend(0, edge(i as f32), LinearRgba::BLACK);
        }
        assert_eq!(used(&ribbon), 4);
        assert!(ribbon.quads.iter().all(|[old, _]| old.ends[0].x >= 95.0));
        let mesh = ribbon.mesh();
        assert_eq!(mesh.count_vertices(), 16);
    }

    #[test]
    fn fading_thins_the_marks_until_they_are_gone_and_then_costs_nothing() {
        let mut ribbon = Ribbon::new(1, 4);
        ribbon.extend(0, edge(0.0), LinearRgba::new(1.0, 1.0, 1.0, 0.8));
        ribbon.extend(0, edge(1.0), LinearRgba::new(1.0, 1.0, 1.0, 0.8));
        ribbon.fade(0.5);
        assert!(ribbon.changed());
        assert!((ribbon.quads[0][0].colour[3] - 0.4).abs() < 1e-6);
        for _ in 0..20 {
            ribbon.fade(0.5);
        }
        let mut mesh = ribbon.mesh();
        ribbon.write(&mut mesh);
        ribbon.fade(0.5);
        assert!(!ribbon.changed(), "nothing is left to draw");
    }

    #[test]
    fn moving_the_origin_moves_the_marks_and_keeps_the_strip_open() {
        let mut ribbon = Ribbon::new(1, 4);
        let edge = |x: f32| [Vec3::new(x, 0.0, -0.1), Vec3::new(x, 0.0, 0.1)];
        ribbon.extend(0, edge(1000.0), LinearRgba::WHITE);
        ribbon.extend(0, edge(1001.0), LinearRgba::WHITE);
        ribbon.shift(Vec3::X * -1024.0);
        assert_eq!(ribbon.open_edge(0), Some(edge(-23.0)));
        ribbon.extend(0, edge(-22.0), LinearRgba::WHITE);
        let mesh = ribbon.mesh();
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
            .expect("positions");
        assert_eq!(positions[0], [-24.0, 0.0, -0.1]);
        assert_eq!(positions[4], [-23.0, 0.0, -0.1]);
    }
}
