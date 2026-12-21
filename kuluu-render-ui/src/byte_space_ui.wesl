@group(0) @binding(0) var sprite: texture_2d<f32>;
@group(0) @binding(1) var sprite_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@vertex
fn vs(@location(0) position: vec2<f32>, @location(1) uv: vec2<f32>, @location(2) color: vec4<f32>) -> VertexOut {
    var out: VertexOut;
    out.position = vec4<f32>(position, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    return out;
}

fn post_stage(in: VertexOut) -> vec4<f32> {
    return min(textureSample(sprite, sprite_sampler, in.uv) * in.color * 2.0, vec4<f32>(1.0));
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    return post_stage(in);
}

@fragment
fn fs_greater_zero_rounded_byte(in: VertexOut) -> @location(0) vec4<f32> {
    let source = post_stage(in);
    if round(255.0 * source.a) <= 0.0 {
        discard;
    }
    return source;
}

@fragment
fn fs_coverage_additive(in: VertexOut) -> @location(0) vec4<f32> {
    let coverage = textureSample(sprite, sprite_sampler, in.uv).a;
    return vec4<f32>(min(in.color.rgb * coverage, vec3<f32>(1.0)), 0.0);
}
