// The sea: the standard material, with a surface moved by the same waves the physics floats on, and
// the colour of the sky mirrored in it.
//
// The vertex stage lifts a flat disc by the six swell waves. The fragment stage takes the slope of
// the surface from those waves and from three layers of drifting noise, short ripples that only tilt
// the normal. See docs/graphics-notes.md.

import bevy_pbr::render::{
    mesh_functions,
    forward_io::{VertexOutput, FragmentOutput, Vertex},
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

// Each wave is (amplitude, number * x, number * z, phase at the drawing origin now).
const SWELL: u32 = 6u;
const LAYERS: u32 = 3u;
// Steepness of each layer of ripples: the gradient of its noise is scaled by this.
const STRENGTH: f32 = 0.09;
// The side of a cell of the disc is about this share of its distance from the eye.
const CELL: f32 = 0.026;

struct Sea {
    waves: array<vec4<f32>, 6>,
    // For each layer of ripples: the noise's lattice point under the drawing origin, now (x, y), and
    // the cosine and sine of the turn of the lattice.
    ripples: array<vec4<f32>, 3>,
    // The size of a cell of each layer, in metres.
    cells: vec4<f32>,
    horizon: vec4<f32>,
    zenith: vec4<f32>,
    // From the drawing to the hull that the sea must not be seen inside.
    hull: mat4x4<f32>,
    // Half width, half length, length of the bow, width of the bow as a share; all 0 for none.
    plan: vec4<f32>,
    // Half height of that hull, and how far the sides of its V bottom rise above the keel.
    reach: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> sea: Sea;

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    var p = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(v.position, 1.0));
    let cell = CELL * length(v.position.xz);
    var height = 0.0;
    for (var i = 0u; i < SWELL; i++) {
        let w = sea.waves[i];
        // A wave with fewer than about four cells to its length leaves the shape.
        let kept = 1.0 - smoothstep(0.8, 1.6, length(w.yz) * cell);
        height += w.x * sin(dot(w.yz, p.xz) + w.w) * kept;
    }
    p.y += height;
    out.world_position = p;
    out.position = position_world_to_clip(p.xyz);
    out.world_normal = vec3<f32>(0.0, 1.0, 0.0);
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}

// The slope of a corner of the noise's lattice: the lattice repeats every 256 cells.
fn corner(i: vec2<i32>) -> vec2<f32> {
    let c = vec2<u32>(i & vec2<i32>(255));
    var h = (c.x * 0x9E3779B1u) ^ (c.y * 0x85EBCA77u);
    h = (h ^ (h >> 15u)) * 0x2C1B3C6Du;
    h ^= h >> 16u;
    return vec2<f32>(f32(h & 0xFFFFu), f32(h >> 16u)) / 32767.5 - 1.0;
}

// The gradient of gradient noise at a point of the lattice.
fn noise_slope(q: vec2<f32>) -> vec2<f32> {
    let i = vec2<i32>(floor(q));
    let f = fract(q);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    let ga = corner(i);
    let gb = corner(i + vec2<i32>(1, 0));
    let gc = corner(i + vec2<i32>(0, 1));
    let gd = corner(i + vec2<i32>(1, 1));
    let va = dot(ga, f);
    let vb = dot(gb, f - vec2<f32>(1.0, 0.0));
    let vc = dot(gc, f - vec2<f32>(0.0, 1.0));
    let vd = dot(gd, f - vec2<f32>(1.0, 1.0));
    let twist = va - vb - vc + vd;
    return ga + u.x * (gb - ga) + u.y * (gc - ga) + u.x * u.y * (ga - gb - gc + gd)
        + du * (u.yx * twist + vec2<f32>(vb - va, vc - va));
}

// Whether a point of the drawing is inside the hull, seen in plan and in height.
fn inside_hull(point: vec3<f32>) -> bool {
    if (sea.plan.x <= 0.0) {
        return false;
    }
    let h = (sea.hull * vec4<f32>(point, 1.0)).xyz;
    // As `BowConfig::breadth`: the hull narrows over the length of its bow.
    let along = clamp((sea.plan.z - sea.plan.y - h.z) / sea.plan.z, 0.0, 1.0);
    let breadth = 1.0 - (1.0 - sea.plan.w) * along * along;
    let width = sea.plan.x * breadth;
    // The bottom is a V: below it the sea is outside the hull and must be drawn.
    let bottom = -sea.reach.x + sea.reach.y * abs(h.x) / width;
    return abs(h.x) < width && abs(h.z) < sea.plan.y && h.y > bottom && h.y < sea.reach.x;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let hidden = inside_hull(in.world_position.xyz);
    var pbr = pbr_input_from_standard_material(in, true);

    let p = in.world_position.xz;
    // The size of a pixel on the water: waves finer than that are not drawn as slope.
    let foot = max(length(fwidth(p)), 0.001);
    var slope = vec2<f32>(0.0);
    var lost = 0.0;
    for (var i = 0u; i < SWELL; i++) {
        let w = sea.waves[i];
        let k = length(w.yz);
        let seen = 1.0 - smoothstep(0.7, 2.5, k * foot);
        slope += w.x * w.yz * cos(dot(w.yz, p) + w.w) * seen;
        let steep = w.x * k;
        lost += 0.5 * steep * steep * (1.0 - seen * seen);
    }
    for (var i = 0u; i < LAYERS; i++) {
        let layer = sea.ripples[i];
        let cell = sea.cells[i];
        // The lattice is turned, so that no layer runs along the axes or along another one.
        let turn = mat2x2<f32>(layer.z, layer.w, -layer.w, layer.z);
        let seen = 1.0 - smoothstep(0.35, 1.2, foot / cell);
        // Far away the fine layers are not seen at all, and their noise is not worked out.
        if (seen > 0.0) {
            let q = turn * p / cell + layer.xy;
            // Back from the lattice to the world: the transpose of the turn.
            slope += STRENGTH * (noise_slope(q) * turn) * seen;
        }
        // Mean square of the slope of a layer, measured: 0.52 times the strength squared.
        lost += 0.52 * STRENGTH * STRENGTH * (1.0 - seen * seen);
    }
    let normal = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
    pbr.N = normal;
    pbr.clearcoat_N = normal;
    // What the eye cannot resolve makes the surface rougher.
    let rough = pbr.material.perceptual_roughness;
    pbr.material.perceptual_roughness = clamp(sqrt(sqrt(rough * rough * rough * rough + 2.0 * lost)), 0.05, 1.0);

    // Schlick's Fresnel: seen at a low angle the sea mirrors the sky.
    let facing = max(dot(normal, pbr.V), 0.02);
    let mirrored = 0.02 + 0.98 * pow(1.0 - facing, 5.0) / (1.0 + 20.0 * sqrt(lost));
    let ray = reflect(-pbr.V, normal);
    let sky = mix(sea.horizon.rgb, sea.zenith.rgb, clamp(1.6 * max(ray.y, 0.0), 0.0, 1.0));

    var out: FragmentOutput;
    let lit = apply_pbr_lighting(pbr);
    let alpha = mix(pbr.material.base_color.a, 1.0, mirrored);
    out.color = main_pass_post_lighting_processing(pbr, vec4<f32>(mix(lit.rgb, sky, mirrored), alpha));
    // Discarded last, so that the derivatives above are taken over whole blocks of pixels.
    if (hidden) {
        discard;
    }
    return out;
}
