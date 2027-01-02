// The `research/` and XIM citations in this file record history, not authority.
// `docs/reference-citation-actors-camera-contracts.json` maps the audited ones to evidence or an open question.
import kuluu_render_gfx::actor_reveal::{reveal_threshold, reveal_edge};
import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
    mesh_view_bindings as view_bindings,
    mesh_view_types,
};
import kuluu_render_gfx::directional_shadow::directional_shadow_factor;
import kuluu_render_gfx::point_shadow::point_shadow_factor;
@if(DISTANCE_FOG)
import bevy_pbr::render::fog as fog_fns;
import kuluu_render_gfx::stored_fog::{fog_view_depth, fog_with_range, linear_rgba, stored_fog_params, stored_rgba};

// FFXI faithful skinned-character shader — a WGSL port of FFXI's
// skinned-character shader (cross-referenced against research/xim's
// poc/gl/XimSkinnedShader.kt).
//
// Unlike Bevy's built-in `SkinnedMesh` (single position, inverse-bind
// linear-blend skinning) this reproduces FFXI's actual scheme:
//
//   * Each vertex carries TWO bone-local positions/normals (`position0`
//     / `position1`) and a single blend weight `joint_weight = w`.
//   * `joints[]` are WORLD-SPACE POSE matrices (no inverse bind) — the
//     CPU side (`skeleton_instance.rs`) composes them each frame.
//   * Position: `M0 * vec4(p0, w) + M1 * vec4(p1, 1-w)`. The weight rides
//     in the `w` slot so it scales only each bone's translation column;
//     both rotated positions add at full strength. This matches lotus's
//     `animation_skin.slang` (`R0*p0 + R1*p1 + t0*w + t1*(1-w)`) and is
//     what the known-good CPU bake already does. Rigid (1-bone) verts
//     set `position1 = 0`, `w = 1`, so the second term vanishes.
//   * Normal: weighted blend `w*(M0*n0) + (1-w)*(M1*n1)` (note: the
//     normal IS weighted, the position is not — FFXI's asymmetry).
//   * Shading: `out = 2 * frag_color * texel`, alpha-test discard at
//     composed alpha > 69/255 (see ALPHA_TEST_RAW_CUTOFF), no backface cull. `frag_color` = FFXI light model
//     (ambient + 2 directional + 4 point); see `faithful_lit` for the
//     material terms.

// Distance fog — see zone_ffxi.wesl for the rationale. Applied so a distant
// actor fades into the same horizon backdrop as the terrain behind it; near
// the camera (the usual case) the distance term is ~0, a no-op.

// D3DTOP_MODULATE2X's gain, the actor draw's single texture stage.
const D3D_MODULATE_2X: f32 = 2.0;

// Alpha-test mirror of skinned_ffxi_material.rs SKINNED_ALPHA_DISCARD (guard test
// `shader_alpha_cutoff_matches_the_mask_cutoff`): stage 0 gain 2*(0x80/255), stage 1 gain
// 4*(0x80/255); a texel keeps when composed alpha * 255 > 69.
const ALPHA_STAGE0_GAIN: f32 = 2.0 * (128.0 / 255.0);
const ALPHA_STAGE1_GAIN: f32 = 4.0 * (128.0 / 255.0);
const ALPHA_TEST_RAW_CUTOFF: f32 = (69.0 / 255.0) / (ALPHA_STAGE0_GAIN * ALPHA_STAGE1_GAIN);

// Fraction of the sun term a fully shadowed fragment keeps. Real FFXI PCs are flat-lit
// and receive no world shadow, so any floor above 0 is a deliberate departure; this
// model's ambient is intentionally low (the 2x compositing compensates), so cutting the
// sun term to zero collapses the character to a near-black silhouette. Kept identical to
// zone_ffxi.wesl's FFXI_SHADOW_FLOOR (guard test `shadow_floor_matches_the_actor_shader`)
// so a character and the terrain under it shade by the same amount.
const FFXI_SHADOW_FLOOR: f32 = 0.45;

// Mirror of `FfxiLightingUniform` in skinned_ffxi_material.rs — keep the
// field order/types identical so AsBindGroup's std140 layout matches.
struct FfxiLighting {
    ambient: vec4<f32>,
    dir0_dir: vec4<f32>,
    dir0_color: vec4<f32>,
    dir1_dir: vec4<f32>,
    dir1_color: vec4<f32>,
    point_pos: array<vec4<f32>, 16>,
    point_color: array<vec4<f32>, 16>,
    // Per-point attenuation coefficients `(const, linear, quad)` in xyz (w
    // unused). XIM's `1/(c + l·d + q·d²)` falloff; actors get `const = 0.5`
    // (the FFXI "point-lights affect actors less" dampen, GLDrawer.kt:285-290).
    point_atten: array<vec4<f32>, 16>,
    // x = elapsed seconds, y = wind strength, z/w reserved.
    time_params: vec4<f32>,
    // x = fog start, y = fog end for this draw's class and area; y <= 0 keeps the view fog.
    fog_range: vec4<f32>,
    // xyz = stored fog colour of this draw's area; w <= 0 keeps the view fog colour.
    fog_color: vec4<f32>,
};

// Extra brightness per channel at the top of an area-cursor pulse, fitted to the reference
// pulse (docs/area-cursor-paired-observations-20261222.json).
const AREA_PULSE_GAIN: vec3<f32> = vec3<f32>(0.85, 0.85, 0.85);

// Mirror of `FfxiSkin` in skinned_ffxi_material.rs. 128 = MAX_JOINTS. One
// record per live actor in the shared storage buffer, selected via the
// per-submesh instance record's skin_slot.
struct FfxiSkin {
    joints: array<mat4x4<f32>, 128>,
    lighting: FfxiLighting,
    // World direction toward the light of the actor's ground shadow, or zero without one.
    shadow_light: vec4<f32>,
};

// Mirror of `FfxiInstance`. `flags.x` = has_texture (1.0 / 0.0),
// `flags.y` = realistic lighting, `flags.z` = receive_shadows, `flags.w` =
// target-highlight glow added on top of the lit color (0 = no highlight).
// `tint` = per-mesh t_factor modulation (XIM GLDrawer.kt:329-331 uEffectColor),
// neutral at 1.0. `ambient_from_material` selects the ambient material source
// (see `faithful_lit`). One record per submesh, indexed by MeshTag (get_tag).
struct FfxiInstance {
    flags: vec4<f32>,
    tint: vec4<f32>,
    skin_slot: u32,
    reveal: f32,
    opacity: f32,
    texture_alpha_test: f32,
    ambient_from_material: f32,
    composite_gain: f32,
    light_multiplier: f32,
    // Scene alpha of the opaque body draw while an outline pass needs it, else zero.
    outline_tag: f32,
    overlay_colour: vec4<f32>,
    overlay_offset: vec2<f32>,
    linear_opacity: f32,
    linear_composite_gain: f32,
    // Sub-target pulse, added to the lit colour, 0 at rest.
    select_lift: f32,
    // Lookup of the reflection colour (REFLECTION_*), and what scales the base alpha into its weight.
    reflection_mode: f32,
    reflection_strength: f32,
    // Multiplier of the ambient lighting term from a routine colour stage: RGB over 128.
    ambient_tint: vec3<f32>,
    // Phase of the area-cursor pulse, 0 at rest.
    area_pulse: f32,
    // Shift in yalms and strength of the scene picture on a fading body, 0 at rest.
    scene_shift: vec2<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<storage, read> skins: array<FfxiSkin>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var base_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var base_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<storage, read> instances: array<FfxiInstance>;
// The overlay texture of the overlay draw, or the scene copy of a fading draw that samples it
// (`FfxiSkinnedMaterial::scene_copy`). A fallback image in every other draw.
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var overlay_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var overlay_samp: sampler;
// The reflection texture of a reflecting part, in stored bytes; a fallback image in every other draw.
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var reflection_tex: texture_2d<f32>;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position0: vec3<f32>,
    @location(1) position1: vec3<f32>,
    @location(2) normal0: vec3<f32>,
    @location(3) normal1: vec3<f32>,
    @location(4) uv: vec2<f32>,
    @location(5) joint_weight: f32,
    @location(6) joint0: u32,
    @location(7) joint1: u32,
    @location(8) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_position: vec3<f32>,
    @location(3) color: vec4<f32>,
    @location(4) @interpolate(flat) inst_idx: u32,
    @location(5) lit_color: vec3<f32>,
    // Reflection lookup coordinate (`reflection_coord`).
    @location(6) reflection: vec3<f32>,
};

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    @if(FFXI_SILHOUETTE_CASTER)
    return silhouette_vertex(v);
    @if(!FFXI_SILHOUETTE_CASTER)
    return body_vertex(v);
}

/// The solid capture draw of a ground-shadow silhouette: the body's skinning, unlit and
/// untextured, so coverage is 1 inside every triangle whatever the body's opacity or texture
/// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json, `silhouette_quality`).
fn silhouette_vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let inst = mesh_functions::get_tag(v.instance_index);
    let si = instances[inst].skin_slot;
    let w = v.joint_weight;
    let model_pos = skins[si].joints[v.joint0] * vec4<f32>(v.position0, w)
                  + skins[si].joints[v.joint1] * vec4<f32>(v.position1, 1.0 - w);
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    let world_position = world_from_local * vec4<f32>(model_pos.xyz, 1.0);
    out.clip_position = position_world_to_clip(world_position.xyz);
    out.uv = v.uv;
    out.world_normal = vec3<f32>(0.0, 1.0, 0.0);
    out.world_position = world_position.xyz;
    out.color = v.color;
    out.inst_idx = inst;
    out.lit_color = vec3<f32>(0.0);
    out.reflection = vec3<f32>(0.0);
    return out;
}

fn body_vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;

    let inst = mesh_functions::get_tag(v.instance_index);
    let si = instances[inst].skin_slot;

    let w = v.joint_weight;
    let m0 = skins[si].joints[v.joint0];
    let m1 = skins[si].joints[v.joint1];

    // FFXI faithful dual-position skinning (see header).
    let model_pos = m0 * vec4<f32>(v.position0, w)
                  + m1 * vec4<f32>(v.position1, 1.0 - w);
    let model_norm = w * (m0 * vec4<f32>(v.normal0, 0.0)).xyz
                   + (1.0 - w) * (m1 * vec4<f32>(v.normal1, 0.0)).xyz;

    // `world_from_local` (the actor's pivot/placement transform) carries
    // the FFXI-engine -> Bevy axis change + heading + feet-on-ground.
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    let world_position = world_from_local * vec4<f32>(model_pos.xyz, 1.0);

    out.world_position = world_position.xyz;
    out.clip_position = position_world_to_clip(world_position.xyz);
    out.world_normal = normalize(mesh_functions::mesh_normal_local_to_world(model_norm, v.instance_index));
    out.uv = v.uv;
    out.color = v.color;
    out.inst_idx = inst;
    out.reflection = vec3<f32>(0.0);
    // Cloth meshes carry no normals.
    if (instances[inst].reflection_mode >= REFLECTION_CUBE && dot(model_norm, model_norm) > 0.0) {
        out.reflection = reflection_coord(
            instances[inst].reflection_mode,
            out.world_normal,
            skins[si].shadow_light.xyz,
        );
    }
    out.lit_color = vec3<f32>(0.0);
    if (instances[inst].flags.y <= 0.5 && instances[inst].flags.z <= 0.5) {
        out.lit_color = faithful_lit(
            skins[si].lighting.ambient.rgb,
            vertex_light(si, out.world_normal, out.world_position),
            v.color.rgb,
            instances[inst].ambient_from_material,
            instances[inst].light_multiplier,
            instances[inst].ambient_tint,
        );
    }
    return out;
}

// Mirror of actor_reflection.rs `ReflectionMode::shader_value`.
const REFLECTION_CUBE: f32 = 1.0;
const REFLECTION_SPHERE_MAP: f32 = 2.0;

// Reflection lookup coordinate, made per vertex as fixed-function texture generation does.
// The sphere map takes the camera-space normal. The cube takes the reflection of a constant view
// direction, turned into the axes of the actor's shadow light; its camera-space X is mirrored.
// The turn and the mirrored X are unverified: no record shows how the reference makes this lookup.
// The light is never exactly vertical (`ShadowLight::advance`), so its axes are always defined.
fn reflection_coord(mode: f32, world_normal: vec3<f32>, toward_light: vec3<f32>) -> vec3<f32> {
    let n = normalize((view_bindings::view.view_from_world * vec4<f32>(world_normal, 0.0)).xyz);
    if (mode >= REFLECTION_SPHERE_MAP) {
        return vec3<f32>(n.xy, 0.0);
    }
    if (dot(toward_light, toward_light) == 0.0) {
        return vec3<f32>(0.0);
    }
    let r = 2.0 * n.z * n - vec3<f32>(0.0, 0.0, 1.0);
    let world = (view_bindings::view.world_from_view * vec4<f32>(-r.x, r.y, r.z, 0.0)).xyz;
    let z = -toward_light;
    let x = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), z));
    let y = cross(z, x);
    return vec3<f32>(dot(world, x), dot(world, y), dot(world, z));
}

// Reflection colour in stored bytes. The cube is taken as one image on its -Z face and five black
// faces (unverified), so a 2D texture and a face test replace it. The coordinate clamps to the edge
// texel centres, so the lookup does not depend on the address mode of the borrowed sampler.
fn reflection_texel(mode: f32, coord: vec3<f32>) -> vec3<f32> {
    var uv = coord.xy;
    if (mode < REFLECTION_SPHERE_MAP) {
        let depth = -coord.z;
        if (depth <= 0.0 || max(abs(coord.x), abs(coord.y)) > depth) {
            return vec3<f32>(0.0);
        }
        uv = vec2<f32>(0.5) - 0.5 * coord.xy / depth;
    }
    let edge = vec2<f32>(0.5) / vec2<f32>(textureDimensions(reflection_tex, 0));
    let inside = clamp(uv, edge, vec2<f32>(1.0) - edge);
    return textureSampleLevel(reflection_tex, base_samp, inside, 0.0).rgb;
}

// Fixed-function lit vertex colour, saturated as a D3DCOLOR before the texture stage.
// `color` is the material diffuse: the vertex colour, or the 0x80 stand-in when the op
// has none. Observed reference actor draws without a vertex DIFFUSE element take material
// diffuse 0.5 and ambient 1.0, so `ambient_from_material` lights their ambient at 1.0.
// Ops with a vertex colour keep it as the ambient material too. The D3DMCS_COLOR1 sources
// and D3DCOLOR saturation were first taken from research/XIClient
// Rendering/Direct3D8Manager.cpp InitializeRenderStateBlocks (unverified legacy citation).
// `ambient_tint` is the routine colour stage multiplier (RGB over 128); it scales the
// material ambient only, never the diffuse term.
fn faithful_lit(ambient: vec3<f32>, light: vec3<f32>, color: vec3<f32>, ambient_from_material: f32, light_multiplier: f32, ambient_tint: vec3<f32>) -> vec3<f32> {
    let ambient_material = select(color, vec3<f32>(1.0), ambient_from_material > 0.5) * ambient_tint;
    return saturate(saturate(ambient * light_multiplier) * ambient_material + light * light_multiplier * color);
}

// Directional and point light arriving at the vertex, without the ambient term.
// research/XIClient/src/XIClient/source/Rendering/Direct3D8Manager.cpp InitializeRenderStateBlocks.
fn vertex_light(si: u32, n: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    var rgb = vec3<f32>(0.0);
    rgb += max(dot(n, -skins[si].lighting.dir0_dir.xyz), 0.0) * skins[si].lighting.dir0_color.rgb * skins[si].lighting.dir0_color.w;
    rgb += max(dot(n, -skins[si].lighting.dir1_dir.xyz), 0.0) * skins[si].lighting.dir1_color.rgb * skins[si].lighting.dir1_color.w;
    for (var i = 0u; i < 16u; i += 1u) {
        let range = skins[si].lighting.point_color[i].w;
        if (range < 0.0) {
            rgb += max(dot(n, skins[si].lighting.point_pos[i].xyz), 0.0) * skins[si].lighting.point_color[i].rgb;
            continue;
        }
        if (range <= 0.0) { continue; }
        let to_light = skins[si].lighting.point_pos[i].xyz - p;
        let dist = length(to_light);
        if (dist > range) { continue; }
        let a = skins[si].lighting.point_atten[i].xyz;
        let denom = a.x + a.y * dist + a.z * dist * dist;
        if (denom <= 0.0) { continue; }
        let nl = max(dot(n, to_light / max(dist, 1e-5)), 0.0);
        rgb += nl * skins[si].lighting.point_color[i].rgb / denom;
    }
    return rgb;
}

// How far the realistic model wraps sun and moon light past the terminator.
const REALISTIC_LIGHT_WRAP: f32 = 0.3;

// Shadow factor of one scene light. `scene_light` multiplies it by the wrapped N.L and the
// light colour, so the filtered lookup runs only where that product is not zero.
fn light_shadow(n: vec3<f32>, to_light: vec3<f32>, color: vec4<f32>, wrap: f32, p: vec3<f32>, frag: vec2<f32>) -> f32 {
    if (dot(n, to_light) <= -wrap || color.w <= 0.0 || !any(color.rgb > vec3<f32>(0.0))) {
        return 1.0;
    }
    return directional_shadow_factor(p, n, to_light, frag);
}

// Shadowed directional and point light at the fragment, without the ambient term.
fn scene_light(si: u32, n: vec3<f32>, p: vec3<f32>, wrap: f32, shadow_scale: vec2<f32>, point_shadows: bool, frag_coord: vec2<f32>) -> vec3<f32> {
    var rgb = vec3<f32>(0.0);
    let nl0 = max((dot(n, -skins[si].lighting.dir0_dir.xyz) + wrap) / (1.0 + wrap), 0.0);
    rgb += shadow_scale.x * nl0 * skins[si].lighting.dir0_color.rgb * skins[si].lighting.dir0_color.w;
    let nl1 = max((dot(n, -skins[si].lighting.dir1_dir.xyz) + wrap) / (1.0 + wrap), 0.0);
    rgb += shadow_scale.y * nl1 * skins[si].lighting.dir1_color.rgb * skins[si].lighting.dir1_color.w;
    // 16 = MAX_POINT_LIGHTS (skinned_ffxi_material.rs); empty slots have range 0.
    for (var i = 0u; i < 16u; i = i + 1u) {
        let range = skins[si].lighting.point_color[i].w;
        if (range < 0.0) {
            rgb += max(dot(n, skins[si].lighting.point_pos[i].xyz), 0.0) * skins[si].lighting.point_color[i].rgb;
            continue;
        }
        if (range > 0.0) {
            // XIM's `pointLightCalc` (ShaderConstants.kt:186-198): diffuse N·L,
            // `1/(c + l·d + q·d²)` falloff, hard-cut past `range`. Vertex color
            // and the FFXI 2x/texel compositing are applied by the caller, so —
            // unlike XIM, which folds vertexColor into every light term — this
            // returns pure light (matching how the dir0/dir1 terms above work).
            let to_light = skins[si].lighting.point_pos[i].xyz - p;
            let dist = length(to_light);
            if (dist <= range) {
                let a = skins[si].lighting.point_atten[i].xyz; // (const, linear, quad)
                let denom = a.x + a.y * dist + a.z * dist * dist;
                let dist_factor = select(1.0 / denom, 0.0, denom <= 0.0);
                let nl = max(dot(n, to_light / max(dist, 1e-5)), 0.0);
                // Lamp Shadows: the slot's light may carry a cube shadow map
                // (zone_point_lights.rs select_shadowed_zone_lights); no floor and no range
                // fade, matching zone_ffxi.wesl so the shadow reads the same on the
                // character and the deck.
                var shadow = 1.0;
                if (point_shadows) {
                    shadow = point_shadow_factor(p, n, skins[si].lighting.point_pos[i].xyz, frag_coord);
                }
                rgb += shadow * nl * dist_factor * skins[si].lighting.point_color[i].rgb;
            }
        }
    }
    return rgb;
}

// Fade a lit fragment toward the fog colour by view depth, on stored bytes (see
// zone_ffxi.wesl and stored_fog.wesl). No-op when the view carries no DistanceFog.
fn apply_distance_fog(color: vec4<f32>, world_pos: vec3<f32>, fog_range: vec4<f32>) -> vec4<f32> {
    @if(DISTANCE_FOG)
    let fog_params = fog_with_range(stored_fog_params(view_bindings::fog), fog_range);
    @if(DISTANCE_FOG)
    let stored = stored_rgba(color);
    @if(DISTANCE_FOG)
    let dist = fog_view_depth(view_bindings::view.view_from_world, world_pos);
    @if(DISTANCE_FOG)
    let scattering = vec3<f32>(0.0);
    @if(DISTANCE_FOG)
    if (fog_params.mode == mesh_view_types::FOG_MODE_LINEAR) {
        return linear_rgba(fog_fns::linear_fog(fog_params, stored, dist, scattering));
    } else if (fog_params.mode == mesh_view_types::FOG_MODE_EXPONENTIAL) {
        return linear_rgba(fog_fns::exponential_fog(fog_params, stored, dist, scattering));
    } else if (fog_params.mode == mesh_view_types::FOG_MODE_EXPONENTIAL_SQUARED) {
        return linear_rgba(fog_fns::exponential_squared_fog(fog_params, stored, dist, scattering));
    } else if (fog_params.mode == mesh_view_types::FOG_MODE_ATMOSPHERIC) {
        return linear_rgba(fog_fns::atmospheric_fog(fog_params, stored, dist, scattering));
    }
    return color;
}

// Output alpha for blended draws. The record holds each fade twice: the alpha of a stored-byte
// blend, and the alpha for a target that blends linear light. Outside a whole-actor composite
// this is the instance opacity.
// During a composite, every texel that survives the alpha test takes the uniform gain, so the
// composite matches the opaque image. Texel and TFACTOR alpha only gate coverage: face meshes
// carry TFACTOR alpha 0 and half-scale texel alpha, yet the opaque actor draws them solid.
// Whether the reference intermediate image keeps texel alpha below one is unverified.
fn presented_alpha(rec: FfxiInstance) -> f32 {
    var opacity = rec.opacity;
    var gain = rec.composite_gain;
    @if(FFXI_LINEAR_LIGHT_FADE)
    {
        opacity = rec.linear_opacity;
        gain = rec.linear_composite_gain;
    }
    if (gain <= 0.0) {
        return opacity;
    }
    return opacity * saturate(gain);
}

// Gamma-space colour that the overlay draw assumes under a fragment where the body draw
// keeps nothing, so the draw cannot know what is behind it.
const BODY_OVERLAY_BASE: f32 = 0.2;

// The body draw's colour at a fragment, and whether the body draw keeps the fragment.
struct BodyShade {
    colour: vec4<f32>,
    kept: bool,
};

// The body overlay draw of a routine overlay stage (`FfxiSkinnedMaterial::overlay_texture`),
// unlit. Texture coordinates come from the world-space normal with scale (0.5, -0.5) and
// bias 0.5, plus the stage offset; the sampler wraps. The texel and the overlay colour each
// pass a 2x gain. The reference adds the result, scaled by its alpha, in gamma space onto the
// shaded body. This draw adds linear colour, so it shades the body again and adds the linear
// step from that body to the gamma sum.
// Rule source: docs/level-up-presentation-reference-observations-20261207.md, Body glow and
// Draw states.
fn body_overlay(in: VertexOutput, rec: FfxiInstance) -> vec4<f32> {
    let n = normalize(in.world_normal);
    let uv = n.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5) + rec.overlay_offset;
    let texel = textureSample(overlay_tex, overlay_samp, uv);
    let rgb = saturate(saturate(2.0 * encode_srgb(texel.rgb)) * 2.0 * rec.overlay_colour.rgb);
    let a = saturate(saturate(2.0 * texel.a) * 2.0 * rec.overlay_colour.a);
    let body = shade_body(in, rec);
    let under = select(vec3<f32>(BODY_OVERLAY_BASE), encode_srgb(saturate(body.colour.rgb)), body.kept);
    return vec4<f32>(decode_srgb(saturate(under + rgb * a)) - decode_srgb(under), 0.0);
}

// Yalms in camera space, right and up, from a body point to the point whose pixel it samples,
// for a stage value of 1 (docs/charts/effects-stages-and-commands-ignored.md, "Bent picture").
const SCENE_SHIFT_AXES: vec2<f32> = vec2<f32>(2.0, -2.0);

// Texture coordinate in the scene copy for a body point and its shift in yalms.
fn scene_copy_uv(world_position: vec3<f32>, shift: f32) -> vec2<f32> {
    let at = view_bindings::view.view_from_world * vec4<f32>(world_position, 1.0);
    let sample_point = at + vec4<f32>(SCENE_SHIFT_AXES * shift, 0.0, 0.0);
    let clip = view_bindings::view.clip_from_view * sample_point;
    return vec2<f32>(0.5) + vec2<f32>(0.5, -0.5) * clip.xy / clip.w;
}

// The shifted scene picture that a fading body adds to its colour, in stored bytes. The body fog
// applies to it, because the reference draws it with the fog of the body.
fn bent_picture(in: VertexOutput, rec: FfxiInstance) -> vec3<f32> {
    let uv = scene_copy_uv(in.world_position, rec.scene_shift.x);
    let texel = textureSampleLevel(overlay_tex, overlay_samp, uv, 0.0);
    let fog_range = skins[rec.skin_slot].lighting.fog_range;
    let fogged = apply_distance_fog(vec4<f32>(texel.rgb, 1.0), in.world_position, fog_range);
    return rec.scene_shift.y * encode_srgb(saturate(fogged.rgb));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    @if(FFXI_SILHOUETTE_CASTER)
    return vec4<f32>(1.0, 1.0, 1.0, 1.0);
    @if(!FFXI_SILHOUETTE_CASTER)
    return body_fragment(in);
}

fn body_fragment(in: VertexOutput) -> vec4<f32> {
    let rec = instances[in.inst_idx];
    @if(FFXI_BODY_OVERLAY)
    if (true) {
        return body_overlay(in, rec);
    }
    let body = shade_body(in, rec);
    if (!body.kept) {
        discard;
    }
    @if(FFXI_OPAQUE_BODY)
    if (rec.outline_tag > 0.0) {
        return vec4<f32>(body.colour.rgb, rec.outline_tag);
    }
    var rgb = body.colour.rgb;
    @if(!FFXI_OPAQUE_BODY)
    if (rec.scene_shift.y > 0.0) {
        rgb = decode_srgb(saturate(encode_srgb(saturate(rgb)) + bent_picture(in, rec)));
    }
    // The byte-space target is an 8-bit UNORM copy of the scene, where the blend mixes stored
    // bytes as the reference does (byte_space_target.rs).
    @if(BYTE_SPACE_TARGET)
    return vec4<f32>(encode_srgb(saturate(rgb)), body.colour.a);
    @if(!BYTE_SPACE_TARGET)
    return vec4<f32>(rgb, body.colour.a);
}

// The body draw's colour at a fragment, after fog. A fragment that the arrival dissolve or
// the alpha test removes is not kept.
fn shade_body(in: VertexOutput, rec: FfxiInstance) -> BodyShade {
    let si = rec.skin_slot;
    var kept = true;
    var arrival_light = vec3<f32>(0.0);
    if (rec.reveal < 1.0) {
        let threshold = reveal_threshold(in.uv);
        if (rec.reveal < threshold) { kept = false; }
        arrival_light = reveal_edge(rec.reveal, threshold);
    }
    // Untextured FFXI meshes (C/CS ops) carry a null TextureLink: treat the
    // texel as white opaque and skip the alpha-test so the vertex color shows.
    let has_texture = rec.flags.x > 0.5;
    // flags.y selects the realistic (Bevy-scene-driven) lighting model.
    let realistic = rec.flags.y > 0.5;
    // flags.z gates shadow RECEIVE from the sun/moon and from Enhanced point lights; it is on
    // only while a shadow caster is selected. When off, both branches light the
    // model with no shadow attenuation (sun term at full strength).
    let receive_shadows = rec.flags.z > 0.5;
    // flags.w is the target-strobe glow: an additive highlight pulsed onto the
    // currently-selected actor (driven by target_strobe.rs). 0 for everything else.
    let highlight = vec3<f32>(max(rec.flags.w, 0.0));
    let pulse = vec3<f32>(1.0) + saturate(rec.area_pulse) * AREA_PULSE_GAIN;
    var texel = vec4<f32>(1.0);
    if (has_texture) {
        texel = textureSample(base_tex, base_samp, in.uv);
        // Default reflection adds its own coverage before the alpha test.
        // Its base alpha weights reflected colour rather than cutting holes.
        if (rec.texture_alpha_test > 0.5 && texel.a <= ALPHA_TEST_RAW_CUTOFF) {
            kept = false;
        }
    }

    // Added in stored bytes after the base stage. The stored base alpha weights it.
    var reflection = vec3<f32>(0.0);
    if (has_texture && rec.reflection_mode >= REFLECTION_CUBE) {
        reflection = saturate(texel.a * rec.reflection_strength) * reflection_texel(rec.reflection_mode, in.reflection);
    }

    let n = normalize(in.world_normal);
    var shadow_scale = vec2<f32>(1.0);
    if (receive_shadows) {
        let wrap = select(0.0, REALISTIC_LIGHT_WRAP, realistic);
        shadow_scale = vec2<f32>(
            light_shadow(n, -skins[si].lighting.dir0_dir.xyz, skins[si].lighting.dir0_color, wrap, in.world_position, in.clip_position.xy),
            light_shadow(n, -skins[si].lighting.dir1_dir.xyz, skins[si].lighting.dir1_color, wrap, in.world_position, in.clip_position.xy),
        );
    }
    if (realistic) {
        // Energy-conserving: albedo (texture * vertex color) lit ONCE by the
        // live scene sun/moon/ambient (+ point lights), with a soft wrap so
        // the unshadowed back side fades instead of clamping to hard black.
        // No FFXI 2x doubling, so characters sit naturally in the PBR-lit
        // world. Bevy's post-process tonemap compresses the HDR result.
        //
        // The driven irradiance lands in a 0..~1 band, which tonemaps DARKER
        // than the zone's PBR meshes (lit from the full-lux HDR sun). EXPOSURE
        // lifts entities to sit at the zone's brightness; the small additive
        // floor keeps the ambient-only (shadowed) side off pure black. Raise
        // EXPOSURE if models still read dark against the zone; lower it if they
        // blow out. (Exact parity needs true PBR + shadow receiving — a larger
        // change; this is the tunable approximation.)
        let EXPOSURE = 1.7;
        let AMBIENT_FLOOR = 0.10;
        let albedo = texel.rgb * in.color.rgb * rec.tint.rgb;
        let irr = skins[si].lighting.ambient.rgb
            + scene_light(si, n, in.world_position, REALISTIC_LIGHT_WRAP, shadow_scale, receive_shadows, in.clip_position.xy);
        let rgb = albedo * (irr * EXPOSURE + vec3<f32>(AMBIENT_FLOOR + rec.select_lift)) * pulse;
        let colour = vec4<f32>(rgb + decode_srgb(reflection) + highlight + arrival_light, presented_alpha(rec));
        return BodyShade(apply_distance_fog(colour, in.world_position, skins[si].lighting.fog_range), kept);
    }

    // FFXI-faithful: the fixed-function lit colour (`faithful_lit`) through the single
    // MODULATE2X texture stage.
    shadow_scale = mix(vec2<f32>(FFXI_SHADOW_FLOOR), vec2<f32>(1.0), shadow_scale);
    var lit = in.lit_color;
    if (receive_shadows) {
        lit = faithful_lit(
            skins[si].lighting.ambient.rgb,
            scene_light(si, n, in.world_position, 0.0, shadow_scale, true, in.clip_position.xy),
            in.color.rgb,
            rec.ambient_from_material,
            rec.light_multiplier,
            rec.ambient_tint,
        );
    }
    lit = saturate(lit + vec3<f32>(rec.select_lift));
    // The stage runs on the gamma-encoded texel, as zone_ffxi.wesl's chain does.
    let base = saturate(D3D_MODULATE_2X * lit * encode_srgb(texel.rgb) * rec.tint.rgb * pulse);
    let rgb = decode_srgb(saturate(base + reflection));
    let colour = vec4<f32>(rgb + highlight + arrival_light, presented_alpha(rec));
    return BodyShade(apply_distance_fog(colour, in.world_position, skins[si].lighting.fog_range), kept);
}

fn encode_srgb(l: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055, l * 12.92, l <= vec3<f32>(0.0031308));
}

fn decode_srgb(g: vec3<f32>) -> vec3<f32> {
    return select(pow((g + 0.055) / 1.055, vec3<f32>(2.4)), g / 12.92, g <= vec3<f32>(0.04045));
}
