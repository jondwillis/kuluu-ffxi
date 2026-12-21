import bevy_ui_render::ui_vertex_output::UiVertexOutput;
import kuluu_render_ui::ui_additive::{encode, decode};

@group(1) @binding(0) var<uniform> color: vec4<f32>;
@group(1) @binding(1) var emission_texture: texture_2d<f32>;
@group(1) @binding(2) var emission_sampler: sampler;
@group(1) @binding(3) var<uniform> body: vec4<f32>;
@group(1) @binding(4) var backdrop_texture: texture_2d<f32>;
@group(1) @binding(5) var backdrop_sampler: sampler;
@group(1) @binding(6) var<uniform> backdrop_region: vec4<f32>;
@group(1) @binding(7) var<uniform> backdrop_color: vec4<f32>;
@group(1) @binding(8) var<uniform> emission_region: vec4<f32>;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let uv = backdrop_region.xy + in.uv * backdrop_region.zw;
    let back = textureSample(backdrop_texture, backdrop_sampler, uv);
    let inside = select(0.0, 1.0, all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0)));
    let backdrop = encode(back.rgb) * encode(backdrop_color.rgb) * back.a * backdrop_color.a * inside;
    let surface = min(body.rgb + backdrop, vec3<f32>(1.0));
    let emission = textureSample(emission_texture, emission_sampler, emission_region.xy + in.uv * emission_region.zw).rgb * encode(color.rgb) * color.a;
    return vec4<f32>(decode(min(surface + emission, vec3<f32>(1.0))) - decode(surface), 0.0);
}
