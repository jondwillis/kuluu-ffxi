import bevy_ui_render::ui_vertex_output::UiVertexOutput;
import kuluu_render_ui::ui_additive::{encode, decode};

@group(1) @binding(0) var<uniform> color: vec4<f32>;
@group(1) @binding(1) var sprite_texture: texture_2d<f32>;
@group(1) @binding(2) var sprite_sampler: sampler;
@group(1) @binding(3) var<uniform> body: vec4<f32>;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    if color.a <= 0.0 {
        discard;
    }
    let texel = textureSample(sprite_texture, sprite_sampler, in.uv);
    let alpha = clamp(texel.a * color.a, 0.0, 1.0);
    let source = encode(texel.rgb) * encode(color.rgb);
    let result = mix(body.rgb, source, alpha);
    return vec4<f32>(decode(result), 1.0);
}
