// The ground of the flat worlds: the standard material, whose texture holds the part with patches,
// with the same ground repeated all round it, and with lines painted on the asphalt. These are worked
// out for each pixel, as in a texture they would be as blurred as its texels are large.
//
// See docs/graphics-notes.md.

import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

// The ground without patches, half as large as the texture with them.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var around: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var around_sampler: sampler;

// Metres from one line to the next, and across a line.
const EVERY: f32 = 10.0;
const WIDTH: f32 = 0.3;
// The paint, and how much of it is left on the asphalt.
const PAINT: vec3<f32> = vec3<f32>(0.8, 0.8, 0.78);
const LEFT: f32 = 0.3;

// How much paint there is from 0 to `x`, in widths of a line, when `x` counts the lines.
fn paint_up_to(x: vec2<f32>) -> vec2<f32> {
    return floor(x) + min(fract(x) * EVERY / WIDTH, vec2<f32>(1.0));
}

// The share of a pixel that is covered by lines: the paint between its two sides. From far away it
// becomes the share of all the ground, so that nothing flickers.
fn lines(point: vec2<f32>, pixel: vec2<f32>) -> f32 {
    let x = (point + 0.5 * WIDTH) / EVERY;
    let size = max(pixel / EVERY, vec2<f32>(1e-5));
    let paint = paint_up_to(x + 0.5 * size) - paint_up_to(x - 0.5 * size);
    let share = clamp(paint * WIDTH / (EVERY * size), vec2<f32>(0.0), vec2<f32>(1.0));
    return 1.0 - (1.0 - share.x) * (1.0 - share.y);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let point = in.world_position.xz;
    let pixel = fwidth(point);
    var pbr = pbr_input_from_standard_material(in, is_front);
    let beyond = textureSample(around, around_sampler, 2.0 * in.uv);
    let inside = all(in.uv > vec2<f32>(0.0)) && all(in.uv < vec2<f32>(1.0));
    // The alpha says where there is asphalt.
    let ground = select(beyond, pbr.material.base_color, inside);
    let paint = LEFT * ground.a * lines(point, pixel);
    pbr.material.base_color = vec4<f32>(mix(ground.rgb, PAINT, paint), 1.0);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
