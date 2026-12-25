// Vertex stage of the ground. It is Bevy's mesh vertex function, with one addition: a vertex slides
// from its own height, normal and colour to those of the coarser tile that will replace the tile,
// as the eye nears the distance where that happens.
//
// The fragment stage is the standard material with foam where the sea meets the ground: the ground
// knows its own height, and works out the height of the waves above it as the sea does.
//
// See docs/graphics-notes.md for why the distances are what they are.

import bevy_pbr::render::{
    mesh_functions,
    forward_io::VertexOutput,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
    forward_io::FragmentOutput,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

// Distances from the eye, in metres, where the slide starts (x) and ends (y), and the height of the
// eye above the ground (z). The eye itself is `view.world_position`.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> morph: vec4<f32>;

struct Foam {
    // As the waves of `water.wesl`: (amplitude, number * x, number * z, phase at the origin now).
    waves: array<vec4<f32>, 6>,
    // The level of the calm sea (x), the noise's lattice point under the drawing origin (y, z), and
    // 1 to draw foam or 0 for none (w).
    shore: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> foam: Foam;

// Depths of water between which there is foam, in metres: below the line it is wet ground.
const UP_THE_BEACH: f32 = 0.06;
const INTO_THE_SEA: f32 = 0.22;
// Distances from the eye between which the foam fades, so that a thin line does not flicker.
const NEAR: f32 = 200.0;
const FAR: f32 = 400.0;
// The side of a cell of the noise, in metres.
const CLOT: f32 = 0.6;

struct TerrainVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(5) color: vec4<f32>,
    // What the parent tile has at this point.
    @location(8) coarse_height: f32,
    @location(9) coarse_normal: vec3<f32>,
    @location(10) coarse_color: vec4<f32>,
}

@vertex
fn vertex(v: TerrainVertex) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);

    // How far the vertex is from the eye is measured as when the tiles were chosen: across the
    // ground, and the height of the eye above it.
    let flat_world = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(v.position, 1.0));
    let across = flat_world.xz - view.world_position.xz;
    let away = length(vec3<f32>(across.x, morph.z, across.y));
    let moved = clamp((away - morph.x) / (morph.y - morph.x), 0.0, 1.0);

    let position = vec3<f32>(v.position.x, mix(v.position.y, v.coarse_height, moved), v.position.z);
    let normal = normalize(mix(v.normal, v.coarse_normal, moved));

    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(normal, v.instance_index);
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_COLORS)
    out.color = mix(v.color, v.coarse_color, moved);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        v.instance_index, world_from_local[3]);

    return out;
}

// A value from 0 to 1 at a point of a lattice that repeats every 256 cells.
fn chance(i: vec2<i32>) -> f32 {
    let c = vec2<u32>(i & vec2<i32>(255));
    var h = (c.x * 0x9E3779B1u) ^ (c.y * 0x85EBCA77u);
    h = (h ^ (h >> 15u)) * 0x2C1B3C6Du;
    h ^= h >> 16u;
    return f32(h & 0xFFFFu) / 65535.0;
}

fn clots(q: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(q));
    let f = fract(q);
    let u = f * f * (3.0 - 2.0 * f);
    let low = mix(chance(i), chance(i + vec2<i32>(1, 0)), u.x);
    let high = mix(chance(i + vec2<i32>(0, 1)), chance(i + vec2<i32>(1, 1)), u.x);
    return mix(low, high, u.y);
}

// How much of the ground at a point is covered by foam, from 0 to 1.
fn covered(point: vec3<f32>) -> f32 {
    var surface = foam.shore.x;
    for (var i = 0u; i < 6u; i++) {
        let w = foam.waves[i];
        surface += w.x * sin(dot(w.yz, point.xz) + w.w);
    }
    let depth = surface - point.y;
    if (depth < -UP_THE_BEACH || depth > INTO_THE_SEA) {
        return 0.0;
    }
    // Thickest at the line of the water, ragged towards both sides.
    let across = select(1.0 - depth / INTO_THE_SEA, 1.0 + depth / UP_THE_BEACH, depth < 0.0);
    let q = point.xz / CLOT + foam.shore.yz;
    let ragged = 0.45 * clots(q) + 0.3 * clots(2.0 * q) + 0.25 * clots(4.0 * q);
    let near = 1.0 - smoothstep(NEAR, FAR, distance(point, view.world_position));
    // Broken into clots: the noise tears holes in the line and leaves patches beside it.
    let white = smoothstep(0.62, 0.8, 0.3 * across + ragged) * smoothstep(0.0, 0.35, across);
    return 0.9 * white * near;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    if (foam.shore.w > 0.0) {
        let white = vec3<f32>(0.82, 0.85, 0.86);
        pbr.material.base_color = vec4<f32>(
            mix(pbr.material.base_color.rgb, white, covered(in.world_position.xyz)),
            pbr.material.base_color.a,
        );
    }
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
