import bevy_ui_render::ui_vertex_output::UiVertexOutput;

// Menu shape quads whose blend bytes select an additive destination: the
// texel modulated by the quad colour, added over the frame by its alpha
// (the pipeline's blend state, `UiAdditiveMaterial::specialize`).

@group(1) @binding(0)
var<uniform> color: vec4<f32>;
@group(1) @binding(1)
var sprite_texture: texture_2d<f32>;
@group(1) @binding(2)
var sprite_sampler: sampler;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    return textureSample(sprite_texture, sprite_sampler, in.uv) * color;
}
