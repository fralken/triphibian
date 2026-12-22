// Vertex stage of the ground. It is Bevy's mesh vertex function, with one addition: a vertex slides
// from its own height, normal and colour to those of the coarser tile that will replace the tile,
// as the eye nears the distance where that happens. The fragment stage is the standard one.
//
// See docs/graphics-notes.md for why the distances are what they are.

import bevy_pbr::render::{
    mesh_functions,
    forward_io::VertexOutput,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};

// Distances from the eye, in metres, where the slide starts (x) and ends (y), and the height of the
// eye above the ground (z). The eye itself is `view.world_position`.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> morph: vec4<f32>;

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
