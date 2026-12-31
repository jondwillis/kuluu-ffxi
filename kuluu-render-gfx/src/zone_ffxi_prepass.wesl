import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
};
@if(MOTION_VECTOR_PREPASS)
import bevy_pbr::prepass::bindings::previous_view_uniforms;
@if(MOTION_VECTOR_PREPASS)
import bevy_pbr::render::{
    mesh_view_bindings::view,
};

// FFXI zone prepass — unskinned twin of zone_ffxi.wesl, modelled on Bevy's
// prepass.wgsl (bevy_pbr 0.18). Serves TWO render passes:
//
//   1. The directional-light SHADOW pass (enable_shadows()=true). No prepass
//      defines are set, so only the depth path runs (+ frag_depth under the
//      Metal/macOS UNCLIPPED_DEPTH_ORTHO_EMULATION emulation).
//   2. The CAMERA depth/normal/motion prepass (enable_prepass()=true), used by
//      SSAO (depth+normal), depth-of-field (depth) and TAA (depth+motion).
//      Bevy sets NORMAL_PREPASS / MOTION_VECTOR_PREPASS / PREPASS_FRAGMENT on
//      the *camera* pass only — never on the shadow pass — so the shadow path
//      below is byte-for-byte unchanged from before the prepass unlock.
//
// The FFXI zone vertex buffer layout (built in dat_mmb.rs / ffxi_zone_material's
// specialize) is FIXED: position/normal/uv/color are always present, so the
// Vertex inputs are declared unconditionally (unlike Bevy's generic prepass_io,
// which gates them). Only the outputs and per-pass computations are #ifdef'd.

// The half of the stage's MODULATE4X alpha gain that the vertex alpha does not carry.
// Mirrors D3D_MODULATE_2X in the lit fragment.
const D3D_MODULATE_2X: f32 = 2.0;

struct FfxiMaterialFlags {
    flags: vec4<f32>,
};

// Only the bindings this pass needs (lighting@0 is in the layout but unused
// here, so simply not declared).
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var base_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var base_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> material_flags: FfxiMaterialFlags;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> uv_offset: vec4<f32>;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @if(FFXI_VERTEX_BLEND)
    @location(4) blend_delta: vec3<f32>,
};

struct PrepassVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(3) vertex_alpha: f32,
    @if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    @location(2) world_normal: vec3<f32>,
    @if(MOTION_VECTOR_PREPASS)
    @location(4) world_position: vec4<f32>,
    @if(MOTION_VECTOR_PREPASS)
    @location(5) previous_world_position: vec4<f32>,
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    @location(6) unclipped_depth: f32,
};

@vertex
fn vertex(v: Vertex) -> PrepassVertexOutput {
    var out: PrepassVertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    var local_position = v.position;
    @if(FFXI_VERTEX_BLEND)
    local_position = v.position + v.blend_delta * uv_offset.z;
    let world_position = world_from_local * vec4<f32>(local_position, 1.0);
    out.clip_position = position_world_to_clip(world_position.xyz);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.unclipped_depth = out.clip_position.z;
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.clip_position.z = min(out.clip_position.z, 1.0); // clamp to avoid clipping
    out.uv = v.uv;
    out.vertex_alpha = v.color.a;
    @if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
    @if(MOTION_VECTOR_PREPASS)
    out.world_position = world_position;
    // Static zone geometry has previous == current model matrix, so the motion
    // vector is correctly zero (Bevy tracks previous transforms for all meshes).
    @if(MOTION_VECTOR_PREPASS)
    let prev_world_from_local = mesh_functions::get_previous_world_from_local(v.instance_index);
    @if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = prev_world_from_local * vec4<f32>(local_position, 1.0);
    return out;
}

// Cut-out alpha test so masked texels don't write solid depth/normals (and don't
// cast solid-block shadows). Threshold in flags.w (0.0 for opaque subs → never
// discards). Mirrors the lit fragment.
fn prepass_alpha_discard(uv: vec2<f32>, vertex_alpha: f32) {
    let has_texture = material_flags.flags.x > 0.5;
    if (has_texture) {
        let texel = textureSample(base_tex, base_samp, uv);
        if (saturate(D3D_MODULATE_2X * vertex_alpha * texel.a) < material_flags.flags.w) {
            discard;
        }
    }
}

// Mirror of bevy_pbr::pbr_prepass_functions::calculate_motion_vector.
@if(MOTION_VECTOR_PREPASS)
fn calculate_motion_vector(world_position: vec4<f32>, previous_world_position: vec4<f32>) -> vec2<f32> {
    let clip_position_t = view.unjittered_clip_from_world * world_position;
    let clip_position = clip_position_t.xy / clip_position_t.w;
    let previous_clip_position_t = previous_view_uniforms.clip_from_world * previous_world_position;
    let previous_clip_position = previous_clip_position_t.xy / previous_clip_position_t.w;
    return (clip_position - previous_clip_position) * vec2(0.5, -0.5);
}

// Camera prepass: emit the G-buffer outputs the camera requested. PREPASS_FRAGMENT
// is set when any of NORMAL / MOTION_VECTOR / DEFERRED prepass is active.
@if(PREPASS_FRAGMENT)
struct FragmentOutput {
    @if(PREPASS_FRAGMENT && NORMAL_PREPASS)
    @location(0) normal: vec4<f32>,
    @if(PREPASS_FRAGMENT && MOTION_VECTOR_PREPASS)
    @location(1) motion_vector: vec2<f32>,
    @if(PREPASS_FRAGMENT && UNCLIPPED_DEPTH_ORTHO_EMULATION)
    @builtin(frag_depth) frag_depth: f32,
}

@if(PREPASS_FRAGMENT)
@fragment
fn fragment(in: PrepassVertexOutput) -> FragmentOutput {
    prepass_alpha_discard(in.uv, in.vertex_alpha);
    var out: FragmentOutput;
    @if(PREPASS_FRAGMENT && NORMAL_PREPASS)
    out.normal = vec4(normalize(in.world_normal) * 0.5 + vec3(0.5), 1.0);
    @if(PREPASS_FRAGMENT && UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;
    @if(PREPASS_FRAGMENT && MOTION_VECTOR_PREPASS)
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
    return out;
}
// Depth-only / shadow pass. Under ortho-depth emulation we must write frag_depth;
// otherwise the fragment only performs the alpha-test discard (an empty output
// struct is invalid WGSL).
@if(!PREPASS_FRAGMENT && UNCLIPPED_DEPTH_ORTHO_EMULATION)
struct PrepassFragmentOutput {
    @builtin(frag_depth) frag_depth: f32,
};

@if(!PREPASS_FRAGMENT && UNCLIPPED_DEPTH_ORTHO_EMULATION)
@fragment
fn fragment(in: PrepassVertexOutput) -> PrepassFragmentOutput {
    prepass_alpha_discard(in.uv, in.vertex_alpha);
    var out: PrepassFragmentOutput;
    out.frag_depth = in.unclipped_depth;
    return out;
}
@if(!PREPASS_FRAGMENT && !UNCLIPPED_DEPTH_ORTHO_EMULATION)
@fragment
fn fragment(in: PrepassVertexOutput) {
    prepass_alpha_discard(in.uv, in.vertex_alpha);
}
