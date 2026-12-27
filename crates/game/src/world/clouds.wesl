// The sheet of clouds, lit from where the sun is. The sheet is flat; what gives it body is that
// the side of a patch facing the sun is brighter than the side away from it, that thick cloud is
// dark seen from below, and that thin cloud shines when looked at towards the sun. How much each
// place is covered, and so how much of the sky it hides, is left as it is: the shadows on the
// ground are cast through the same pattern.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::main_pass_post_lighting_processing,
};

struct Sky {
    // From the numbering of the mesh, in repeats of the pattern, to the place in the pattern:
    // the two columns of the turn, then the shift in xy.
    turn: vec4<f32>,
    shift: vec4<f32>,
    // Towards the sun; w is how strong its effects are, from 0 to 1.
    sun: vec4<f32>,
    // Colour of cloud in the sun and out of it, linear.
    lit: vec4<f32>,
    shade: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> sky: Sky;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var cover_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var cover_sampler: sampler;

// The alpha of the thickest cloud of the pattern.
const THICKEST: f32 = 0.84;
// How far towards the sun the pattern is looked at, in repeats of it (4 km): 100 m.
const REACH: f32 = 0.025;
// The distances from the camera, in metres along the sheet, between which it thins out to nothing:
// its edge is 10 km away, and would show from above.
const FADE: vec2<f32> = vec2<f32>(6000.0, 9800.0);
// The level of the mipmap the colour is read from: a texel of 60 m.
const BLUR: f32 = 3.0;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);

    let turn = mat2x2<f32>(sky.turn.xy, sky.turn.zw);
    let uv = turn * in.uv + sky.shift.xy;
    let here = textureSample(cover_texture, cover_sampler, uv).a;
    let flat_sun = sky.sun.xz / max(length(sky.sun.xz), 0.001);
    // The colour is read from a blurred level of the pattern, only the transparency from the fine
    // one: light and shadow that follow its grain make the cloud look gritty.
    let body = textureSampleLevel(cover_texture, cover_sampler, uv, BLUR).a;
    let there = textureSampleLevel(cover_texture, cover_sampler, uv + turn * flat_sun * REACH, BLUR).a;

    let cover = clamp(body / THICKEST, 0.0, 1.0);
    // Above 0 where the cloud thins out towards the sun, below 0 where more of it is in the way.
    let facing = clamp((body - there) * 2.5, -1.0, 1.0);
    let ray = normalize(in.world_position.xyz - view.world_position);
    let below = ray.y > 0.0;

    // Seen from below thick cloud lets little light through; from above the top is in the sun.
    var light = select(0.95, 1.0 - 0.6 * cover, below);
    light = clamp(light + 0.7 * facing * sky.sun.w, 0.0, 1.0);
    var colour = mix(sky.shade.rgb, sky.lit.rgb, light);
    // Looking towards the sun, thin cloud scatters its light on: a bright rim.
    let near = max(dot(ray, sky.sun.xyz), 0.0);
    let thin = 1.0 - 0.75 * cover;
    colour += sky.lit.rgb * (1.2 * pow(near, 32.0) + 0.3 * pow(near, 4.0)) * thin * sky.sun.w;

    var out: FragmentOutput;
    let away = distance(in.world_position.xz, view.world_position.xz);
    let kept = 1.0 - smoothstep(FADE.x, FADE.y, away);
    out.color = main_pass_post_lighting_processing(pbr, vec4<f32>(colour, here * kept));
    return out;
}
