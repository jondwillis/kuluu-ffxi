import bevy_ui_render::ui_vertex_output::UiVertexOutput;

// Menu shape quads that subtract from the frame or replace it. The reference
// works on gamma-encoded values, so the result is formed in gamma space
// against the menu window body and written back in linear.

@group(1) @binding(0)
var<uniform> color: vec4<f32>;
@group(1) @binding(1)
var sprite_texture: texture_2d<f32>;
@group(1) @binding(2)
var sprite_sampler: sampler;
@group(1) @binding(3)
var<uniform> body: vec4<f32>;
@group(1) @binding(4)
var<uniform> replace: vec4<u32>;

fn encode(l: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055, l * 12.92, l <= vec3<f32>(0.0031308));
}

fn decode(g: vec3<f32>) -> vec3<f32> {
    return select(pow((g + 0.055) / 1.055, vec3<f32>(2.4)), g / 12.92, g <= vec3<f32>(0.04045));
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(sprite_texture, sprite_sampler, in.uv);
    let alpha = texel.a * color.a;
    if alpha <= 0.0 {
        discard;
    }
    let source = encode(texel.rgb) * encode(color.rgb) * alpha;
    if replace.x != 0u {
        return vec4<f32>(decode(source), 0.0);
    }
    let lit = decode(max(body.rgb - source, vec3<f32>(0.0)));
    return vec4<f32>(decode(body.rgb) - lit, 0.0);
}
