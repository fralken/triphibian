// A road of a flat world: the standard material with the ground of the road, a white line along each edge, and
// kerbs in the bends. They are worked out for each pixel from the metres across and along the road.
//
// See docs/graphics-notes.md.

import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var ground: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var ground_sampler: sampler;
// Half its width, 1 if it is painted, and the metres of ground in the texture.
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> shape: vec4<f32>;

// From the edge: the kerb, and the line, which is on its inside where there is one.
const KERB: f32 = 0.9;
const LINE: f32 = 0.15;
const INSIDE: f32 = 0.2;
// Metres of a kerb that are red and white.
const PAIR: f32 = 3.0;
const WHITE: vec3<f32> = vec3<f32>(0.72, 0.72, 0.7);
const RED: vec3<f32> = vec3<f32>(0.5, 0.03, 0.02);

// The share of a pixel of this size about `x` that lies between two values.
fn between(x: f32, size: f32, low: f32, high: f32) -> f32 {
    let wide = max(size, 1e-4);
    return clamp((min(x + 0.5 * wide, high) - max(x - 0.5 * wide, low)) / wide, 0.0, 1.0);
}

// How much red there is from 0 to `x`, when `x` counts the pairs.
fn red_up_to(x: f32) -> f32 {
    return 0.5 * floor(x) + min(fract(x), 0.5);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let size = fwidth(in.uv);
    var pbr = pbr_input_from_standard_material(in, is_front);
    var colour = textureSample(ground, ground_sampler, in.world_position.xz / shape.z).rgb;

    let edge = shape.x - abs(in.uv.x);
    let kerb = step(0.5, in.uv_b.x);
    let near = mix(INSIDE, KERB, kerb);
    let line = between(edge, size.x, near, near + LINE);
    colour = mix(colour, WHITE, 0.85 * shape.y * line);

    let pairs = max(size.y / PAIR, 1e-4);
    let along = in.uv.y / PAIR;
    let red = clamp((red_up_to(along + 0.5 * pairs) - red_up_to(along - 0.5 * pairs)) / pairs, 0.0, 1.0);
    colour = mix(colour, mix(WHITE, RED, red), shape.y * kerb * between(edge, size.x, -1.0, KERB));

    pbr.material.base_color = vec4<f32>(colour, 1.0);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
