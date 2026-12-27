import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;

// Retail character ground shadow (character_shadow.rs). The fixed-function draw multiplies
// the gamma-encoded frame by (1 - texel * vertex gray) with SRCBLEND ZERO / DESTBLEND
// INVSRCCOLOR. The frame here is linear and shown through the sRGB curve, whose straight toe
// makes the matching linear factor depend on the ground's own brightness. A blend cannot read
// that, so it draws `ground * scale + lift`, fitted to within 5/255 of the encoded product for
// ground from 6/255 to 220/255 (character_shadow.rs tests).

struct ShadowParams {
    // x = 1 reads coverage from alpha (the silhouette target), 0 reads the blob's red.
    // y = gain on the darkening.
    // z = gain on the silhouette alpha before it is read as coverage; 0 reads as 1.
    // w = 1 takes no coverage outside the texture, 0 carries its edge texels on.
    params: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var shadow_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var shadow_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> shadow: ShadowParams;

// The reference draws ground shadows with its near plane at 0.1003 and everything else at 0.1.
// That brings a shadow 0.3% of its view depth closer, so a thin rug over the floor covers it
// only when the eye is low.
const NEAR_PLANE_GAIN: f32 = 1.003;

const SCALE_POWER: f32 = 2.1;
const LIFT: f32 = 0.0115;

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
    out.clip_position.z *= NEAR_PLANE_GAIN;
    out.uv = v.uv;
    out.gray = v.color.r;
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(shadow_tex, shadow_samp, in.uv);
    let alpha_gain = select(shadow.params.z, 1.0, shadow.params.z <= 0.0);
    let inside = all(in.uv >= vec2<f32>(0.0)) && all(in.uv <= vec2<f32>(1.0));
    let framed = select(0.0, 1.0, inside || shadow.params.w < 0.5);
    let coverage = framed * mix(texel.r, saturate(texel.a * alpha_gain), shadow.params.x);
    let keep = 1.0 - saturate(coverage * in.gray * shadow.params.y);
    let scale = pow(keep, SCALE_POWER);
    let lift = LIFT * keep * (1.0 - keep) * (1.0 - keep);
    // Premultiplied blend: `rgb + ground * (1 - a)`.
    return vec4<f32>(vec3<f32>(lift), 1.0 - scale);
}
