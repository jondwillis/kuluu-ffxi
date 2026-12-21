import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;

// Retail character ground shadow (character_shadow.rs). The fixed-function draw multiplies
// the gamma-encoded frame by (1 - texel * vertex gray) with SRCBLEND ZERO / DESTBLEND
// INVSRCCOLOR; the frame here is linear, so the factor is decoded before Bevy's multiply
// blend applies it.

struct ShadowParams {
    // x = 1 reads coverage from alpha (the silhouette target), 0 reads the blob's red.
    // y = gain on the darkening.
    // z = gain on the silhouette alpha before it is read as coverage; 0 reads as 1.
    params: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var shadow_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var shadow_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> shadow: ShadowParams;

const GAMMA: f32 = 2.2;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(5) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) gray: f32,
};

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let world = mesh_functions::mesh_position_local_to_world(
        mesh_functions::get_world_from_local(v.instance_index),
        vec4<f32>(v.position, 1.0),
    );
    out.clip_position = position_world_to_clip(world.xyz);
    out.uv = v.uv;
    out.gray = v.color.r;
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(shadow_tex, shadow_samp, in.uv);
    let alpha_gain = select(shadow.params.z, 1.0, shadow.params.z <= 0.0);
    let coverage = mix(texel.r, saturate(texel.a * alpha_gain), shadow.params.x);
    let keep = 1.0 - saturate(coverage * in.gray * shadow.params.y);
    return vec4<f32>(vec3<f32>(pow(keep, GAMMA)), 1.0);
}
