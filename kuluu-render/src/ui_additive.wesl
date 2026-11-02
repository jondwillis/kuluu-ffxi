import bevy_ui_render::ui_vertex_output::UiVertexOutput;

// Menu shape quads whose blend bytes select an additive destination: the
// texel modulated by the quad colour, added over the frame by its alpha.
// The reference adds gamma-encoded values (D3D into a non-sRGB target);
// Bevy blends linear values. So the sum is formed in gamma space against
// the menu window body behind the quad, and only the linear difference it
// makes is added (kuluu-next-swr).

@group(1) @binding(0)
var<uniform> color: vec4<f32>;
@group(1) @binding(1)
var sprite_texture: texture_2d<f32>;
@group(1) @binding(2)
var sprite_sampler: sampler;
// Gamma-encoded mean body behind the quad (UiAdditiveMaterial::body).
@group(1) @binding(3)
var<uniform> body: vec4<f32>;

fn encode(l: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055, l * 12.92, l <= vec3<f32>(0.0031308));
}

fn decode(g: vec3<f32>) -> vec3<f32> {
    return select(pow((g + 0.055) / 1.055, vec3<f32>(2.4)), g / 12.92, g <= vec3<f32>(0.04045));
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(sprite_texture, sprite_sampler, in.uv);
    let added = encode(texel.rgb) * encode(color.rgb) * texel.a * color.a;
    let lit = decode(min(body.rgb + added, vec3<f32>(1.0)));
    return vec4<f32>(lit - decode(body.rgb), 0.0);
}
