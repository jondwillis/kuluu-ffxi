import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings as view_bindings,
    mesh_view_types,
    view_transformations::position_world_to_clip,
};
import kuluu_render_gfx::directional_shadow::directional_shadow_factor;
import kuluu_render_gfx::point_shadow::point_shadow_factor;
import kuluu_render_gfx::sky_backdrop::{SkyBackdrop, sky_layer_add, sky_layer_blend, sky_layer_subtract};
@if(DISTANCE_FOG)
import bevy_pbr::render::fog as fog_fns;
import kuluu_render_gfx::stored_fog::{fog_view_depth, fog_with_color, fog_with_range, linear_rgba, stored_fog_params, stored_rgba};

// FFXI faithful zone/scenery shader — an UNSKINNED port of the character
// shader (skinned_ffxi.wesl), reproducing FFXI's zone-mesh texture-stage chain.
// The baked per-vertex colour is the PRIMARY illumination; it is what makes
// lamps/braziers glow at night with no dynamic light.
//
// research/XIClient Rendering/Direct3D8Manager.cpp:373,390,393,395 — zone draws run
// fixed-function T&L with COLORVERTEX on and both DIFFUSE and AMBIENT sourced from
// D3DMCS_COLOR1, so the lit vertex term is emitted as a D3DCOLOR and is saturated
// before it reaches any texture stage. D3D then saturates each stage result in turn.
// Two stage setups consume that term, selected by FFXI_GENERATOR_STAGE_CHAIN:
//
//   terrain   (ZoneRenderer.cpp:2453-2455 ApplyPreRenderState)
//     out = saturate(2 * texel * saturate(vertexColor * light))
//   generator (CMoD3m.cpp:53-70 NonZeroTwoTSS, via CMoD3mElem.cpp:57-63 DoMMBDraw)
//     out = saturate(2 * tint * saturate(2 * vertexColor * light * texel))
//
// `tint` is the generator's D3DRS_TEXTUREFACTOR; on the terrain chain it is white.
//
// The weather cloud canopies (FFXI_SKY_CANOPY_CHAIN) take neither. The reference
// draws them unlit through DoD3mDraw's MMB textured table, logged as tss0
// MODULATE(TEXTURE, TFACTOR) rgb / MODULATE2X alpha and tss1 MODULATE4X(CURRENT,
// DIFFUSE) on both:
//     rgb = saturate(4 * vertexColor * saturate(texel * tint))
//     a   = saturate(4 * vertexAlpha * saturate(2 * texelAlpha * tint.a))
// with every input as its stored byte / 255.
//
// D3D runs these stages on gamma-encoded texels into a non-sRGB target, with the
// light, vertex colour and tint as stored. So the chain takes the encoded texel
// and its result is decoded for Bevy's linear target. A canopy texture is uploaded
// unorm (zone_texture::decoded_canopy_texture_to_image), so its sample already is
// the encoded texel, filtered as D3D filters it.

// D3DTOP_MODULATE2X's gain. Both retail stage chains are built out of it.
const D3D_MODULATE_2X: f32 = 2.0;
// D3DTOP_MODULATE4X's gain, stage 1 of the canopy table.
const D3D_MODULATE_4X: f32 = 4.0;
// The mesh carries vertex alpha as byte / 127.5 (ffxi_dat::mmb::VERTEX_ALPHA_DIVISOR);
// the canopy table wants byte / 255.
const VERTEX_ALPHA_TO_BYTE_SCALE: f32 = 0.5;

// Fraction of the sun term a fully shadowed fragment keeps. A tuning, not a retail
// value: retail casts no shadow map over zone geometry at all, so any floor above 0
// is already a deliberate departure. Kept identical to skinned_ffxi.wesl's
// FFXI_SHADOW_FLOOR (guard test `shadow_floor_matches_the_actor_shader`) so terrain
// and the characters standing on it shade by the same amount.
const FFXI_SHADOW_FLOOR: f32 = 0.45;

// Distance fog. FFXI fades distant terrain/water into the horizon backdrop
// (the weather-DAT `fog_landscape` colour, also painted as ClearColor). Bevy
// sets the `DistanceFog` on the camera (weather.rs), but this custom material
// bypasses the StandardMaterial fragment that would apply it — without this the
// far terrain falls straight to the void behind the sky dome. The `fog` binding
// (mesh_view_bindings group 0 @binding 13) and this def exist only when the
// view carries a DistanceFog (mesh.rs pushes the DISTANCE_FOG shaderdef).

// Mirror of `FfxiLightingUniform` in skinned_ffxi_material.rs — field
// order/types must stay identical so AsBindGroup's std140 layout matches.
struct FfxiLighting {
    ambient: vec4<f32>,
    dir0_dir: vec4<f32>,
    dir0_color: vec4<f32>,
    dir1_dir: vec4<f32>,
    dir1_color: vec4<f32>,
    point_pos: array<vec4<f32>, 16>,
    point_color: array<vec4<f32>, 16>,
    point_atten: array<vec4<f32>, 16>,
    // x = elapsed seconds, y = wind strength, z/w reserved.
    time_params: vec4<f32>,
    // x = fog start, y = fog end for this draw's class and area; y <= 0 keeps the view fog.
    fog_range: vec4<f32>,
    // xyz = stored fog colour of this draw's area; w <= 0 keeps the view fog colour.
    fog_color: vec4<f32>,
};

// Mirror of `FfxiMaterialFlags`. `flags.x` = has_texture (1.0 / 0.0);
// `flags.y` = blend mode (1.0 = translucent water/glass sub, emit real alpha);
// `flags.z` = skip distance fog (ffxi_zone_material.rs ZONE_FLAG_UNFOGGED);
// `flags.w` = alpha discard threshold (0.0 = no discard, e.g. opaque subs).
struct FfxiMaterialFlags {
    flags: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> lighting: FfxiLighting;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var base_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var base_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> material_flags: FfxiMaterialFlags;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> uv_offset: vec4<f32>;
// Per-mesh ToD tint: rgb is the cloud/sun-mesh color setter, w an alpha multiplier.
// White (1,1,1,1) for every non-cloud zone mesh, so this is a no-op there.
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> tint: vec4<f32>;

struct ZonePointLighting {
    positions: array<vec4<f32>, 4>,
    colors: array<vec4<f32>, 4>,
    attenuation: array<vec4<f32>, 4>,
};
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var<uniform> points: ZonePointLighting;

@group(constants::MATERIAL_BIND_GROUP) @binding(7) var<uniform> sky: SkyBackdrop;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @if(FFXI_VERTEX_BLEND)
    @location(4) blend_delta: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_position: vec3<f32>,
    @location(3) color: vec4<f32>,
    @location(4) point_light: vec3<f32>,
    @location(5) lit_color: vec3<f32>,
};

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    // Standard (unskinned) mesh placement: the MMB instance's world transform.
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    var local_position = v.position;
    @if(FFXI_VERTEX_BLEND)
    local_position = v.position + v.blend_delta * uv_offset.z;
    let world_position = world_from_local * vec4<f32>(local_position, 1.0);
    out.world_position = world_position.xyz;
    out.clip_position = position_world_to_clip(world_position.xyz);
    out.world_normal = normalize(mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index));
    out.uv = v.uv;
    out.color = v.color;
    out.point_light = authored_point_irradiance(out.world_normal, out.world_position);
    // The reference lights zone meshes per vertex (LIGHTING 1, SHADEMODE GOURAUD), so the
    // saturated lit colour is what interpolates. A per-fragment product of interpolated
    // normal and vertex colour peaks between vertices where both turn.
    let irradiance = scene_irradiance(out.world_normal, vec2<f32>(1.0)) + out.point_light;
    out.lit_color = saturate(irradiance * v.color.rgb);
    return out;
}

fn authored_point_irradiance(n: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    var rgb = vec3<f32>(0.0);
    for (var i = 0u; i < 4u; i += 1u) {
        let range = points.colors[i].w;
        if (range <= 0.0) { continue; }
        let to_light = points.positions[i].xyz - p;
        let dist = length(to_light);
        if (dist > range) { continue; }
        let a = points.attenuation[i].xyz;
        let denom = a.x + a.y * dist + a.z * dist * dist;
        let nl = max(dot(n, to_light / max(dist, 1e-5)), 0.0);
        rgb += nl * points.colors[i].rgb / max(denom, 1e-5);
    }
    return rgb;
}

// The share of the authored point light at `p` that reaches it past the lights'
// cube shadows, 1 where no light reaches. Lamp Shadows scales the
// per-vertex term by this, so only the shadows change. Evaluating the light itself
// per pixel instead cut it off on a visible circle at its range, and Bevy's smooth
// range falloff left lamp-lit walls near black (kuluu-next-gomb).
fn point_shadow_share(n: vec3<f32>, p: vec3<f32>, frag: vec2<f32>) -> f32 {
    var reached = 0.0;
    var total = 0.0;
    for (var i = 0u; i < 4u; i += 1u) {
        let range = points.colors[i].w;
        if (range <= 0.0) { continue; }
        let to_light = points.positions[i].xyz - p;
        let dist = length(to_light);
        if (dist > range) { continue; }
        let a = points.attenuation[i].xyz;
        let denom = a.x + a.y * dist + a.z * dist * dist;
        let nl = max(dot(n, to_light / max(dist, 1e-5)), 0.0);
        let c = points.colors[i].rgb;
        let weight = nl * max(c.r, max(c.g, c.b)) / max(denom, 1e-5);
        if (weight <= 0.0) { continue; }
        total += weight;
        reached += weight * point_shadow_factor(p, n, points.positions[i].xyz, frag);
    }
    return select(1.0, reached / total, total > 0.0);
}

fn encode_srgb(l: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055, l * 12.92, l <= vec3<f32>(0.0031308));
}

fn decode_srgb(g: vec3<f32>) -> vec3<f32> {
    return select(pow((g + 0.055) / 1.055, vec3<f32>(2.4)), g / 12.92, g <= vec3<f32>(0.04045));
}

fn scene_irradiance(n: vec3<f32>, shadow_scale: vec2<f32>) -> vec3<f32> {
    var rgb = lighting.ambient.rgb;
    let nl0 = max(dot(n, -lighting.dir0_dir.xyz), 0.0);
    rgb += shadow_scale.x * nl0 * lighting.dir0_color.rgb * lighting.dir0_color.w;
    let nl1 = max(dot(n, -lighting.dir1_dir.xyz), 0.0);
    rgb += shadow_scale.y * nl1 * lighting.dir1_color.rgb * lighting.dir1_color.w;
    return rgb;
}

// Shadow factor of one scene light. `scene_irradiance` multiplies it by N.L and the light
// colour, so the filtered lookup runs only where that product is not zero.
fn light_shadow(n: vec3<f32>, to_light: vec3<f32>, color: vec4<f32>, p: vec3<f32>, frag: vec2<f32>) -> f32 {
    if (dot(n, to_light) <= 0.0 || color.w <= 0.0 || !any(color.rgb > vec3<f32>(0.0))) {
        return 1.0;
    }
    return directional_shadow_factor(p, n, to_light, frag);
}

// The reference fogs every SRCALPHA/ONE element to black
// (docs/additive-sky-sheet-fog-implement-2d89-w218-20261229.json), so a sheet past the fog end
// adds nothing. The zone fog colour would add the horizon tint over the whole sheet.
@if(DISTANCE_FOG && FFXI_SKY_CANOPY_ADD)
fn blend_fog(zone: mesh_view_types::Fog) -> mesh_view_types::Fog {
    var fog = zone;
    fog.base_color = vec4<f32>(0.0, 0.0, 0.0, zone.base_color.a);
    return fog;
}
@if(DISTANCE_FOG && !FFXI_SKY_CANOPY_ADD)
fn blend_fog(zone: mesh_view_types::Fog) -> mesh_view_types::Fog {
    return zone;
}

// Fade a lit fragment toward the fog colour by view depth. Scattering is
// left at zero (the weather DAT drives a flat horizon colour, not sun-inscatter
// fog), so this is the plain distance blend Bevy's `apply_fog` does, run on stored
// bytes as the reference's table fog is (stored_fog.wesl). No-op when the view has
// no DistanceFog (the whole body compiles out).
fn apply_distance_fog(color: vec4<f32>, world_pos: vec3<f32>) -> vec4<f32> {
    @if(DISTANCE_FOG)
    let ranged = fog_with_range(stored_fog_params(view_bindings::fog), lighting.fog_range);
    @if(DISTANCE_FOG)
    let fog_params = blend_fog(fog_with_color(ranged, lighting.fog_color));
    @if(DISTANCE_FOG)
    let stored = stored_rgba(color);
    @if(DISTANCE_FOG && !FFXI_SKY_CANOPY_CHAIN)
    let dist = fog_view_depth(view_bindings::view.view_from_world, world_pos);
    // A sky sheet is pushed out to the dome about the camera; `uv_offset.w` gives its authored
    // depth back, which is the depth the reference fogs it at.
    @if(DISTANCE_FOG && FFXI_SKY_CANOPY_CHAIN)
    let dist = fog_view_depth(view_bindings::view.view_from_world, world_pos) * uv_offset.w;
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

// The canopy's two stages on gamma-encoded texel and vertex colour. A mesh with no texture,
// such as the star dome's plain points, takes one stage: the reference logs tss0
// MODULATE2X(DIFFUSE, TEXTUREFACTOR) on its colour, MODULATE4X on its alpha, and no tss1.
@if(!FFXI_SKY_SHEET_GENERATOR)
fn sky_canopy_stages(texel_g: vec3<f32>, texel_a: f32, vertex: vec4<f32>) -> vec4<f32> {
    if (material_flags.flags.x < 0.5) {
        let plain = vec4<f32>(vertex.rgb, vertex.a * VERTEX_ALPHA_TO_BYTE_SCALE) * tint;
        return saturate(vec4<f32>(D3D_MODULATE_2X * plain.rgb, D3D_MODULATE_4X * plain.a));
    }
    let stage0 = vec4<f32>(
        saturate(texel_g * tint.rgb),
        saturate(D3D_MODULATE_2X * texel_a * tint.a),
    );
    let diffuse = vec4<f32>(vertex.rgb, vertex.a * VERTEX_ALPHA_TO_BYTE_SCALE);
    return saturate(D3D_MODULATE_4X * stage0 * diffuse);
}

// Other weather sky sheets, such as Mount Zhayolm's ring and bkc1, take the generator
// table. The reference logs tss0 MODULATE2X(DIFFUSE, TEXTURE) on colour and alpha, then
// tss1 MODULATE2X on colour and MODULATE4X on alpha with the TEXTUREFACTOR, unlit, so the
// diffuse is the vertex colour. A sheet with no texture, such as the `lf*` glow mesh `sunl`,
// takes only the second step on its diffuse, as the reference's untextured star mesh does. At
// blend byte 0x44 that step's alpha is 2x; zone_clouds.rs halves the TEXTUREFACTOR alpha for it.
@if(FFXI_SKY_SHEET_GENERATOR)
fn sky_canopy_stages(texel_g: vec3<f32>, texel_a: f32, vertex: vec4<f32>) -> vec4<f32> {
    let diffuse = vec4<f32>(vertex.rgb, vertex.a * VERTEX_ALPHA_TO_BYTE_SCALE);
    var stage0 = saturate(D3D_MODULATE_2X * diffuse * vec4<f32>(texel_g, texel_a));
    if (material_flags.flags.x < 0.5) {
        stage0 = diffuse;
    }
    let stage1 = stage0 * tint;
    return saturate(vec4<f32>(D3D_MODULATE_2X * stage1.rgb, D3D_MODULATE_4X * stage1.a));
}

// An additive canopy is a sky-pass layer: it adds in gamma against the dome behind it
// (sky_backdrop.wesl).
@if(FFXI_SKY_CANOPY_ADD)
fn canopy_output(c: vec4<f32>, world_position: vec3<f32>) -> vec4<f32> {
    let ray = normalize(world_position - view_bindings::view.world_position);
    return sky_layer_add(sky, ray, encode_srgb(c.rgb), c.a);
}
// An alpha-blended sky sheet mixes in gamma with the sky behind it, premultiplied.
@if(FFXI_SKY_CANOPY_CHAIN && !FFXI_SKY_CANOPY_ADD && !FFXI_SKY_CANOPY_SUBTRACT)
fn canopy_output(c: vec4<f32>, world_position: vec3<f32>) -> vec4<f32> {
    let ray = normalize(world_position - view_bindings::view.world_position);
    return sky_layer_blend(sky, ray, encode_srgb(c.rgb), c.a);
}
// A reverse-subtract sky sheet darkens the sky and the stars behind it, in gamma.
@if(FFXI_SKY_CANOPY_SUBTRACT)
fn canopy_output(c: vec4<f32>, world_position: vec3<f32>) -> vec4<f32> {
    let ray = normalize(world_position - view_bindings::view.world_position);
    return sky_layer_subtract(sky, ray, encode_srgb(c.rgb), c.a);
}
@if(!FFXI_SKY_CANOPY_CHAIN)
fn canopy_output(c: vec4<f32>, world_position: vec3<f32>) -> vec4<f32> {
    return c;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let has_texture = material_flags.flags.x > 0.5;
    var texel = vec4<f32>(1.0);
    if (has_texture) {
        texel = textureSample(base_tex, base_samp, in.uv + uv_offset.xy);
    }
    // Vertex alpha is a second alpha-clip layer that river and water edges lean on, so it takes
    // part in the cutout discard, not just the blend output. Opaque subs carry flags.w = 0, so
    // the test never fires and ground/walls stay solid. A custom fragment bypasses Bevy's
    // built-in mask handling, so do the test manually. A shader that can discard delays its
    // depth write, so opaque pipelines omit both tests.
    //
    // The placed-zone stage is MODULATE4X(TEXTURE, DIFFUSE) on alpha and saturates only its
    // result (docs/charts/world-render-zone-alpha.md). The vertex alpha arrives doubled, so
    // this applies the other half of the gain to the stored texel alpha. Leaf sections author
    // vertex alpha 0xFF, twice the opaque 0x80, so their filtered edges pass the test at half
    // the texel alpha. Clamping either input first thins the leaves.
    @if(!FFXI_GENERATOR_STAGE_CHAIN && !FFXI_SKY_CANOPY_CHAIN)
    let combined_a = saturate(D3D_MODULATE_2X * in.color.a * texel.a);
    @if(FFXI_GENERATOR_STAGE_CHAIN || FFXI_SKY_CANOPY_CHAIN)
    let combined_a = saturate(in.color.a) * saturate(D3D_MODULATE_2X * texel.a);
    @if(!FFXI_NO_ALPHA_TEST)
    if (combined_a < material_flags.flags.w) {
        discard;
    }
    // A blended fragment of exactly zero alpha changes nothing, because blended tiles write
    // no depth. A higher cutoff would clip soft edges.
    @if(!FFXI_NO_ALPHA_TEST && !FFXI_SKY_CANOPY_CHAIN)
    if (material_flags.flags.y > 0.5 && combined_a * tint.w <= 0.0) {
        discard;
    }
    let n = normalize(in.world_normal);
    let shadow_scale = mix(
        vec2<f32>(FFXI_SHADOW_FLOOR),
        vec2<f32>(1.0),
        vec2<f32>(
            light_shadow(n, -lighting.dir0_dir.xyz, lighting.dir0_color, in.world_position, in.clip_position.xy),
            light_shadow(n, -lighting.dir1_dir.xyz, lighting.dir1_color, in.world_position, in.clip_position.xy),
        ),
    );
    var point_light = in.point_light;
    if (lighting.time_params.z > 0.0) {
        point_light *= point_shadow_share(n, in.world_position, in.clip_position.xy);
    }
    // Shadows only take their share of the light from the per-vertex lit colour.
    let unshadowed = scene_irradiance(n, vec2<f32>(1.0)) + in.point_light;
    let shadowed = scene_irradiance(n, shadow_scale) + point_light;
    let lit = in.lit_color * select(vec3<f32>(1.0), shadowed / unshadowed, unshadowed > vec3<f32>(0.0));
    // research/xim ParticleGeneratorParser.kt:431-434: ToD color.rgb is a setter folded
    // over the lit texel; color multiplier (.w) scales the emitted alpha.
    @if(!FFXI_SKY_CANOPY_CHAIN)
    let texel_g = encode_srgb(texel.rgb);
    @if(FFXI_SKY_CANOPY_CHAIN)
    let texel_g = texel.rgb;
    // The canopy table replaces the generator chain when a key carries both.
    @if(FFXI_GENERATOR_STAGE_CHAIN && !FFXI_SKY_CANOPY_CHAIN)
    let stage0 = saturate(D3D_MODULATE_2X * saturate(lit) * texel_g);
    @if(FFXI_GENERATOR_STAGE_CHAIN && !FFXI_SKY_CANOPY_CHAIN)
    let rgb = decode_srgb(saturate(D3D_MODULATE_2X * stage0 * tint.rgb));
    @if(FFXI_SKY_CANOPY_CHAIN)
    let canopy = sky_canopy_stages(texel_g, texel.a, in.color);
    @if(FFXI_SKY_CANOPY_CHAIN)
    let rgb = decode_srgb(canopy.rgb);
    @if(!FFXI_GENERATOR_STAGE_CHAIN && !FFXI_SKY_CANOPY_CHAIN)
    let rgb = decode_srgb(saturate(D3D_MODULATE_2X * saturate(lit) * texel_g * tint.rgb));
    // 0x8000 subs (water/glass) emit the blended alpha; everything else opaque.
    var out_alpha = 1.0;
    if (material_flags.flags.y > 0.5) {
        out_alpha = combined_a;
    }
    @if(FFXI_SKY_CANOPY_CHAIN)
    let emitted_alpha = canopy.a;
    @if(!FFXI_SKY_CANOPY_CHAIN)
    let emitted_alpha = out_alpha * tint.w;
    var out_color = vec4<f32>(rgb, emitted_alpha);
    // research/XIClient CMoElem.cpp:542-543: fog is a per-generator render state. The
    // weat/ sky layers that clear it sit past every 0x2F fog distance, so fogging them
    // would swap their colour for the horizon tint outright.
    if (material_flags.flags.z < 0.5) {
        out_color = apply_distance_fog(out_color, in.world_position);
    }
    return canopy_output(out_color, in.world_position);
}
