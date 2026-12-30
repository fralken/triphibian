//! The few shapes the vehicles are drawn with: bodies lofted through cross sections, pieces that
//! follow the plan of a hull, wing profiles, and boxes whose sides lean in. All are flat shaded, with corners kept
//! visible, in the same plain style.

use std::f32::consts::TAU;

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use triphibian_sim::BowConfig;

/// A cross section of a body, across its length.
pub struct Section {
    pub z: f32,
    pub half_width: f32,
    pub half_height: f32,
    /// Height of the middle of the section.
    pub y: f32,
}

impl Section {
    pub fn new(z: f32, half_width: f32, half_height: f32, y: f32) -> Self {
        Self {
            z,
            half_width,
            half_height,
            y,
        }
    }
}

/// Gives the mesh its triangles, unshared so that every face is flat.
fn mesh_of(corners: &[Vec3]) -> Mesh {
    let positions: Vec<[f32; 3]> = corners.iter().map(|c| c.to_array()).collect();
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.compute_flat_normals();
    mesh
}

/// A mesh of these triangles, three corners each.
pub fn mesh_with_normals(corners: &[Vec3], normals: &[Vec3]) -> Mesh {
    let values = |v: &[Vec3]| v.iter().map(|c| c.to_array()).collect::<Vec<_>>();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, values(corners))
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, values(normals))
}

/// The triangles of a mesh, each corner with its normal. Bevy's own way of reading them wants shared
/// corners, which the shapes made here do not have.
pub fn triangles(mesh: &Mesh) -> Vec<[(Vec3, Vec3); 3]> {
    let read = |attribute| {
        mesh.attribute(attribute)
            .and_then(|a| a.as_float3())
            .unwrap_or_default()
    };
    let positions = read(Mesh::ATTRIBUTE_POSITION);
    let normals = read(Mesh::ATTRIBUTE_NORMAL);
    let vertex = |i: usize| (Vec3::from(positions[i]), Vec3::from(normals[i]));
    match mesh.indices() {
        Some(indices) => {
            let order: Vec<usize> = indices.iter().collect();
            order
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| t.map(vertex))
                .collect()
        }
        None => (0..positions.len() / 3)
            .map(|t| [vertex(3 * t), vertex(3 * t + 1), vertex(3 * t + 2)])
            .collect(),
    }
}

/// The triangles of a mesh, corners and normals, cut until no side is longer than `limit`. A side
/// is cut in the middle, if at all, so two triangles that share one still do.
pub fn cut(mesh: &Mesh, limit: f32) -> (Vec<Vec3>, Vec<Vec3>) {
    let mut waiting = triangles(mesh);
    let mut done = (Vec::new(), Vec::new());
    while let Some(triangle) = waiting.pop() {
        let side = |k: usize| triangle[k].0.distance_squared(triangle[(k + 1) % 3].0);
        let longest = (0..3).fold(0, |a, b| if side(b) > side(a) { b } else { a });
        if side(longest) <= limit * limit {
            for (corner, normal) in triangle {
                done.0.push(corner);
                done.1.push(normal);
            }
            continue;
        }
        let [a, b, c] = [0, 1, 2].map(|k| triangle[(longest + k) % 3]);
        let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1).normalize_or(a.1));
        waiting.extend([[a, middle, c], [middle, b, c]]);
    }
    done
}

/// A triangle turned to face the way `outward` points, whatever the order its corners came in.
/// Triangles with no area are left out.
fn facing(corners: &mut Vec<Vec3>, [a, b, c]: [Vec3; 3], outward: Vec3) {
    let normal = (b - a).cross(c - a);
    if normal.length_squared() < 1e-12 {
        return;
    }
    if normal.dot(outward) >= 0.0 {
        corners.extend([a, b, c]);
    } else {
        corners.extend([a, c, b]);
    }
}

/// A closed shape through the sections, from the first to the last along z. `roundness` is the
/// squareness of the sections: 1 is an ellipse, smaller values have corners. `sides` is the
/// number of corners of each.
pub fn loft(sections: &[Section], roundness: f32, sides: usize) -> Mesh {
    let rings: Vec<Vec<Vec3>> = sections
        .iter()
        .map(|s| {
            (0..sides)
                .map(|corner| {
                    let (sin, cos) = (TAU * corner as f32 / sides as f32).sin_cos();
                    let round = |v: f32| v.signum() * v.abs().powf(roundness);
                    Vec3::new(
                        round(cos) * s.half_width,
                        s.y + round(sin) * s.half_height,
                        s.z,
                    )
                })
                .collect()
        })
        .collect();
    skin(&rings)
}

/// A closed shape through rings of corners, one after the other along z. Every ring has as many
/// corners, going round anticlockwise as seen from +z, and is convex.
pub fn skin(rings: &[Vec<Vec3>]) -> Mesh {
    let sides = rings[0].len();
    let mut corners = Vec::new();
    for pair in rings.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        for j in 0..sides {
            let k = (j + 1) % sides;
            corners.extend([a[j], a[k], b[j], b[j], a[k], b[k]]);
        }
    }
    let middle = |ring: &[Vec3]| ring.iter().sum::<Vec3>() / sides as f32;
    let (first, last) = (&rings[0], &rings[rings.len() - 1]);
    for j in 0..sides {
        let k = (j + 1) % sides;
        corners.extend([middle(first), first[k], first[j]]);
        corners.extend([middle(last), last[j], last[k]]);
    }
    mesh_of(&corners)
}

/// A hull box seen from above, with the bow it floats with.
#[derive(Clone, Copy)]
pub struct Plan {
    pub half: Vec3,
    pub bow: Option<BowConfig>,
}

impl Plan {
    /// Half the width of the hull at `z`.
    fn half_width(&self, z: f32) -> f32 {
        let share = self.bow.map_or(1.0, |bow| {
            bow.breadth(f64::from(self.half.z), f64::from(z)) as f32
        });
        self.half.x * share
    }
}

/// Places along a hull from `from` to `to`, close together enough for the curve of the bow.
fn stations(from: f32, to: f32) -> Vec<f32> {
    let count = ((to - from) / 0.25).ceil().max(1.0) as usize;
    (0..=count)
        .map(|k| from + (to - from) * k as f32 / count as f32)
        .collect()
}

/// A piece of a hull from `from` to `to`, between `low` and `high`, spanning at each station what
/// `across` gives, as (left, right), from the half width of the hull there.
pub fn slab(
    plan: Plan,
    (from, to): (f32, f32),
    (low, high): (f32, f32),
    across: impl Fn(f32) -> (f32, f32),
) -> Mesh {
    let rings: Vec<Vec<Vec3>> = stations(from, to)
        .into_iter()
        .map(|z| {
            let (left, right) = across(plan.half_width(z));
            vec![
                Vec3::new(right, low, z),
                Vec3::new(right, high, z),
                Vec3::new(left, high, z),
                Vec3::new(left, low, z),
            ]
        })
        .collect();
    skin(&rings)
}

/// The bottom of a boat, closed at `floor`: a V whose sides rise `rise` above the keel, which is at
/// the bottom of the hull box.
pub fn keel(plan: Plan, floor: f32, rise: f32) -> Mesh {
    let bottom = -plan.half.y;
    let rings: Vec<Vec<Vec3>> = stations(-plan.half.z, plan.half.z)
        .into_iter()
        .map(|z| {
            let w = plan.half_width(z);
            vec![
                Vec3::new(w, bottom + rise, z),
                Vec3::new(w, floor, z),
                Vec3::new(-w, floor, z),
                Vec3::new(-w, bottom + rise, z),
                Vec3::new(0.0, bottom, z),
            ]
        })
        .collect();
    skin(&rings)
}

/// Where along the chord, as a share of it, the corners of a wing profile are.
const STATIONS: [f32; 15] = [
    0.0, 0.0125, 0.03, 0.06, 0.1, 0.16, 0.24, 0.32, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0,
];

/// Where along the chord the camber is greatest, as a share of it.
const CAMBER_AT: f32 = 0.4;

/// The section of a wing: a profile of the classic four digit family, with a thickness and a
/// camber, both as shares of the chord.
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub thickness: f32,
    pub camber: f32,
}

impl Profile {
    /// The profile whose camber gives this angle of zero lift (negative for a cambered
    /// profile), by thin airfoil theory: a camber of 2 % at 40 % of the chord gives about -2.1
    /// degrees.
    pub fn for_zero_lift(zero_lift: f32, thickness: f32) -> Self {
        Self {
            thickness,
            camber: (-zero_lift.to_degrees() * 0.02 / 2.1).clamp(0.0, 0.06),
        }
    }

    /// Half the thickness at `x`, a share of the chord from the leading edge. Round at the
    /// front, thickest at 30 %, and closing to a sharp edge at the back.
    pub fn half_thickness(&self, x: f32) -> f32 {
        5.0 * self.thickness
            * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
                - 0.1036 * x.powi(4))
    }

    /// Height of the line halfway between the two sides at `x`.
    pub fn mean_line(&self, x: f32) -> f32 {
        let (m, p) = (self.camber, CAMBER_AT);
        if x < p {
            m / (p * p) * (2.0 * p * x - x * x)
        } else {
            m / ((1.0 - p) * (1.0 - p)) * (1.0 - 2.0 * p + 2.0 * p * x - x * x)
        }
    }

    /// Height of the upper side (`up` = 1) or the lower one (`up` = -1) at `x`, in chords.
    pub fn side(&self, x: f32, up: f32) -> f32 {
        self.mean_line(x) + up * self.half_thickness(x)
    }
}

/// A wing from above: how long it is, and at each end of the span (-x, +x) its chord
/// and how far back the quarter chord line is, from the middle of the wing.
#[derive(Clone, Copy, Debug)]
pub struct Planform {
    pub span: f32,
    pub chord: [f32; 2],
    pub back: [f32; 2],
}

impl Planform {
    /// A rectangle.
    pub fn straight(span: f32, chord: f32) -> Self {
        Self {
            span,
            chord: [chord; 2],
            back: [0.0; 2],
        }
    }

    /// The point of the mean line at a share of the chord, at one end of the span. The origin is the
    /// quarter chord line at the middle of the wing.
    fn end(&self, end: usize, share: f32, profile: Profile) -> Vec3 {
        let chord = self.chord[end];
        Vec3::new(
            (end as f32 - 0.5) * self.span,
            profile.mean_line(share) * chord,
            self.back[end] + (share - 0.25) * chord,
        )
    }

    /// The line on which the part behind a share of the chord turns: its middle, and its direction
    /// towards +x.
    pub fn hinge(&self, share: f32, profile: Profile) -> (Vec3, Vec3) {
        let (a, b) = (self.end(0, share, profile), self.end(1, share, profile));
        ((a + b) / 2.0, (b - a).normalize())
    }
}

/// Part of a wing of this profile, from `from` to `to` (shares of the chord, 0 at the leading
/// edge), as it is cut for a hinged surface. The origin is the middle of the mean line at `from`,
/// where the hinge of a moving piece is, and the chord runs along z. `ends` says whether each end of the span (-x, +x)
/// is closed: not where it meets the next strip of the same wing.
pub fn wing(planform: Planform, profile: Profile, from: f32, to: f32, ends: [bool; 2]) -> Mesh {
    let mut shares = vec![from];
    shares.extend(STATIONS.iter().copied().filter(|s| *s > from && *s < to));
    shares.push(to);
    let side = planform.span / 2.0;
    let (origin, _) = planform.hinge(from, profile);
    let at = |share: f32, x: f32, up: f32| {
        let end = usize::from(x > 0.0);
        let mut point = planform.end(end, share, profile);
        point.y = profile.side(share, up) * planform.chord[end];
        point - origin
    };
    let mut corners = Vec::new();
    for pair in shares.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        for up in [1.0, -1.0] {
            let quad = [
                at(a, -side, up),
                at(a, side, up),
                at(b, -side, up),
                at(b, side, up),
            ];
            facing(&mut corners, [quad[0], quad[1], quad[2]], Vec3::Y * up);
            facing(&mut corners, [quad[1], quad[3], quad[2]], Vec3::Y * up);
        }
        // The ends of the span, filling the profile between the upper and lower sides.
        for (x, closed) in [(-side, ends[0]), (side, ends[1])] {
            if !closed {
                continue;
            }
            let (ua, la) = (at(a, x, 1.0), at(a, x, -1.0));
            let (ub, lb) = (at(b, x, 1.0), at(b, x, -1.0));
            facing(&mut corners, [ua, la, ub], Vec3::X * x);
            facing(&mut corners, [la, lb, ub], Vec3::X * x);
        }
    }
    // Where the piece is cut, a flat face. A sharp edge has none.
    for (share, outward) in [(from, Vec3::NEG_Z), (to, Vec3::Z)] {
        let (a, b) = (at(share, -side, 1.0), at(share, side, 1.0));
        let (c, d) = (at(share, -side, -1.0), at(share, side, -1.0));
        facing(&mut corners, [a, b, c], outward);
        facing(&mut corners, [b, d, c], outward);
    }
    mesh_of(&corners)
}

/// A solid with a flat rectangular bottom and top, as wide and long as asked, the top centred
/// over `shift` along z: a box whose ends and sides lean in. Centred on the origin, `height`
/// tall.
pub fn frustum(bottom: Vec2, top: Vec2, height: f32, shift: f32) -> Mesh {
    let corners = |size: Vec2, y: f32, z: f32| {
        let (x, l) = (size.x / 2.0, size.y / 2.0);
        [
            Vec3::new(-x, y, z - l),
            Vec3::new(x, y, z - l),
            Vec3::new(x, y, z + l),
            Vec3::new(-x, y, z + l),
        ]
    };
    let (low, high) = (
        corners(bottom, -height / 2.0, 0.0),
        corners(top, height / 2.0, shift),
    );
    let centre = (low.iter().sum::<Vec3>() + high.iter().sum::<Vec3>()) / 8.0;
    let mut faces = vec![low, high];
    for i in 0..4 {
        let j = (i + 1) % 4;
        faces.push([low[i], low[j], high[j], high[i]]);
    }
    let mut triangles = Vec::new();
    for [a, b, c, d] in faces {
        let outward = (a + b + c + d) / 4.0 - centre;
        facing(&mut triangles, [a, b, c], outward);
        facing(&mut triangles, [a, c, d], outward);
    }
    mesh_of(&triangles)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn positions(mesh: &Mesh) -> Vec<Vec3> {
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
            .expect("positions")
            .iter()
            .map(|p| Vec3::from_array(*p))
            .collect()
    }

    #[test]
    fn a_profile_is_round_in_front_thickest_near_a_third_and_sharp_behind() {
        let profile = Profile {
            thickness: 0.12,
            camber: 0.0,
        };
        assert_eq!(profile.half_thickness(0.0), 0.0);
        assert!(profile.half_thickness(1.0).abs() < 1e-4);
        // The full thickness is what was asked for, near 30 % of the chord.
        assert!((2.0 * profile.half_thickness(0.3) - 0.12).abs() < 0.002);
        // It thins from the thickest point to the back, with no step.
        let behind: Vec<f32> = STATIONS
            .iter()
            .filter(|s| **s >= 0.32)
            .map(|s| profile.half_thickness(*s))
            .collect();
        assert!(behind.windows(2).all(|w| w[1] < w[0]));
    }

    #[test]
    fn the_camber_follows_the_angle_of_zero_lift() {
        // The wing of the standard aircraft has -2 degrees: close to 2 % camber.
        let wing = Profile::for_zero_lift((-2.0f32).to_radians(), 0.12);
        assert!((wing.camber - 0.019).abs() < 0.001, "{}", wing.camber);
        assert!((wing.mean_line(CAMBER_AT) - wing.camber).abs() < 1e-6);
        assert_eq!(wing.mean_line(0.0), 0.0);
        assert!(wing.mean_line(1.0).abs() < 1e-6);
        // The upper side bulges more than the lower one.
        assert!(wing.side(0.3, 1.0) > -wing.side(0.3, -1.0));
        // A symmetric surface has none.
        assert_eq!(Profile::for_zero_lift(0.0, 0.09).camber, 0.0);
    }

    #[test]
    fn a_wing_piece_lies_between_its_cuts_and_faces_outward() {
        let (span, chord) = (3.0, 1.4);
        let profile = Profile {
            thickness: 0.1,
            camber: 0.0,
        };
        let mesh = wing(
            Planform::straight(span, chord),
            profile,
            0.0,
            0.7,
            [true, true],
        );
        let corners = positions(&mesh);
        assert!(!corners.is_empty() && corners.len().is_multiple_of(3));
        let z_max = corners.iter().map(|c| c.z).fold(f32::MIN, f32::max);
        assert!((z_max - 0.7 * chord).abs() < 1e-4);
        assert!(corners.iter().all(|c| c.x.abs() <= span / 2.0 + 1e-4));
        // The centre of the piece is inside it: every face looks away from the centre.
        let centre = Vec3::new(0.0, 0.0, 0.3 * chord);
        let normals = mesh
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .and_then(|a| a.as_float3())
            .expect("normals");
        for (triangle, n) in corners.chunks(3).zip(normals.chunks(3)) {
            let middle = (triangle[0] + triangle[1] + triangle[2]) / 3.0;
            let normal = Vec3::from_array(n[0]);
            assert!(normal.is_finite());
            assert!(normal.dot(middle - centre) > 0.0, "{middle} faces in");
        }
    }

    #[test]
    fn a_hinged_piece_starts_where_the_fixed_one_stops_and_ends_in_an_edge() {
        let chord = 1.4;
        let profile = Profile::for_zero_lift((-2.0f32).to_radians(), 0.12);
        let fixed = wing(
            Planform::straight(2.0, chord),
            profile,
            0.0,
            0.7,
            [true, true],
        );
        let moving = wing(
            Planform::straight(2.0, chord),
            profile,
            0.7,
            1.0,
            [true, true],
        );
        let hinge = profile.mean_line(0.7) * chord;
        let heights = |mesh: &Mesh, z: f32, offset: f32| {
            let ys: Vec<f32> = positions(mesh)
                .iter()
                .filter(|c| (c.z - z).abs() < 1e-4)
                .map(|c| c.y + offset)
                .collect();
            let low = ys.iter().copied().fold(f32::MAX, f32::min);
            let high = ys.iter().copied().fold(f32::MIN, f32::max);
            (low, high)
        };
        // Put back where the hinge is, the moving piece meets the fixed one exactly.
        let (end, start) = (
            heights(&fixed, 0.7 * chord, 0.0),
            heights(&moving, 0.0, hinge),
        );
        assert!((end.0 - start.0).abs() < 1e-5 && (end.1 - start.1).abs() < 1e-5);
        assert!(end.1 - end.0 > 0.02);
        // And the trailing edge has no thickness.
        let edge = heights(&moving, 0.3 * chord, 0.0);
        assert!(edge.1 - edge.0 < 1e-4);
    }

    #[test]
    fn an_open_end_has_no_face() {
        let profile = Profile {
            thickness: 0.1,
            camber: 0.0,
        };
        let closed = positions(&wing(
            Planform::straight(1.0, 1.0),
            profile,
            0.0,
            1.0,
            [true, true],
        ))
        .len();
        let open = positions(&wing(
            Planform::straight(1.0, 1.0),
            profile,
            0.0,
            1.0,
            [false, true],
        ))
        .len();
        assert!(open < closed);
    }

    #[test]
    fn a_frustum_has_the_bottom_and_top_asked_for_and_faces_outward() {
        let mesh = frustum(Vec2::new(1.4, 1.7), Vec2::new(1.3, 1.1), 0.34, 0.1);
        let corners = positions(&mesh);
        assert_eq!(corners.len(), 36);
        let top: Vec<&Vec3> = corners.iter().filter(|c| c.y > 0.0).collect();
        let front = top.iter().map(|c| c.z).fold(f32::MAX, f32::min);
        assert!((front - (0.1 - 0.55)).abs() < 1e-5);
        let normals = mesh
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .and_then(|a| a.as_float3())
            .expect("normals");
        for (triangle, n) in corners.chunks(3).zip(normals.chunks(3)) {
            let middle = (triangle[0] + triangle[1] + triangle[2]) / 3.0;
            assert!(Vec3::from_array(n[0]).dot(middle - Vec3::Z * 0.05) > 0.0);
        }
    }
}
