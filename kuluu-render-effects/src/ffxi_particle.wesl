import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings as view_bindings;
import bevy_pbr::render::mesh_view_types;
import kuluu_render_gfx::sky_backdrop::{SkyBackdrop, sky_layer_add};
@if(DISTANCE_FOG)
import bevy_pbr::render::fog as fog_fns;
import kuluu_render_gfx::stored_fog::{fog_view_depth, fog_with_color, fog_with_range, linear_rgba, stored_fog_params, stored_rgba};

// Particle element shader — reproduces retail's fixed-function texture-stage tables exactly,
// per stage, with D3D8 saturation after every op. The vertex colour attribute carries the
// template's authored diffuse (D), the factor attribute carries the particle's current
// TEXTUREFACTOR (F); the sampler supplies T. Nothing is pre-scaled on the CPU: each table's
// MODULATE2X/MODULATE4X gains live here and only here.
//
// Tables, decoded from the D3DTSS state blocks with d3d8types.h op/arg values
// (D3DTOP_MODULATE=4, MODULATE2X=5, MODULATE4X=6; D3DTA_DIFFUSE=0, CURRENT=1, TEXTURE=2,
// TFACTOR=3):
//
// research/XIClient/src/XIClient/source/Resource/Derived/CMoD3m.cpp NonZeroTwoTSS — the
// textured default: stage 0 MODULATE2X(CURRENT=D, TEXTURE=T) on both channels, stage 1
// MODULATE2X(CURRENT, TFACTOR) rgb / MODULATE4X(CURRENT, TFACTOR) alpha. D is the doubled
// upload colour (CMoD3m.cpp PrepDX: `2 * byte`, clamped at 0xFF). D3m input uses
// byte/128 (ffxi_dat::d3m::VERTEX_COLOR_DIVISOR), except meshes the client loads outside a
// zone load, which it never doubles (D3m::keep_raw_vertex_colors, byte/255). Ordinary
// SpriteSheet input uses byte/255.
// Unverified: the SpriteSheet vertex colour scale; read the upload colour of one sheet in the reference.
// NonZeroOneTSS — same with stage 0 alpha SELECTARG1(DIFFUSE): the texture alpha drops out.
// A listed texture that did not resolve stays on these tables, and its texel is white
// (docs/missing-texture-stage-tables-implement-084c-w801-20261227.json).
// ZeroOneTSS — no material listed (CMoD3m.cpp Draw: `data[0x04] == 0` -> SetTexture(0, nullptr)):
// single stage MODULATE2X(CURRENT=D, TFACTOR) rgb / MODULATE4X(DIFFUSE, TFACTOR) alpha.
//
// research/XIClient/src/XIClient/source/Rendering/ZoneRenderer.cpp DoD3mDraw — the MMB table
// (CMoD3mElem.cpp DoMMBDraw routes there), a4 = renderStateFlags bit 12: textured stage 0
// MODULATE(TEXTURE, CURRENT) with a4 set, MODULATE(TEXTURE, TFACTOR) with it clear; stage 1
// MODULATE4X(CURRENT, TFACTOR) / MODULATE4X(CURRENT, DIFFUSE) to match. Alpha per a4: set ->
// MODULATE4X(DIFFUSE, TFACTOR), clear -> MODULATE2X(TEXTURE, TFACTOR) then MODULATE4X(CURRENT,
// DIFFUSE). Untextured: MODULATE2X(CURRENT, TFACTOR) rgb / MODULATE4X(CURRENT, TFACTOR) alpha.
// MMB colours are the raw byte/255 (mmb::VERTEX_COLOR_DIVISOR), no upload doubling — so the
// same two-stage form below with D un-doubled yields DoD3mDraw's totals exactly:
// textured rgb 4*D*T*F, alpha a4 ? 4*Da*Fa : min(1,2TaFa)*4Da; untextured rgb 2*D*F,
// alpha 4*Da*Fa.

struct ParticleUniform {
    // x = the premultiply the fixed-function blend state expects, mirroring
    // bevy_pbr::pbr_functions::premultiply_alpha. A custom fragment shader bypasses that
    // function, so an Add-mode particle that does not premultiply here erases the
    // background by (1 - a) instead of adding to it.
    // y = the element's fog selector (FOG_*), from ffxi_particle_material.rs ParticleFog.
    // z = 1.0 when the table drops the texture alpha: NonZeroOneTSS for D3m, DoD3mDraw a4
    //     set for MMB (ffxi_particle_material.rs).
    // w = the stage table selector (PATH_*), from ffxi_particle_material.rs.
    params: vec4<f32>,
    // x = the near-plane shift of the element: minus its op 0x30 or 0x72 offset, or 0.
    // y = 1.0 when a textured D3m table has no texture; the binding then holds a white texel.
    depth: vec4<f32>,
    // x = fog start, y = fog end of the generator's area; y <= 0 keeps the view fog.
    fog_range: vec4<f32>,
    // xyz = stored fog colour of the generator's area; w <= 0 keeps the view fog colour.
    fog_color: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> data: ParticleUniform;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var particle_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var particle_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> sky: SkyBackdrop;

// The specular-element layer (particle_sim/specular.rs). params.x = 0 turns it off.
struct ParticleSpecular {
    // The texture-matrix rotation, in the reference's camera space (z forward). A tracked
    // element's vertices carry their own rotation and colour instead.
    rotation: mat3x3<f32>,
    // The 0x55 colour, byte / 255.
    tint: vec4<f32>,
    // x = layer on, y = view rotation follows, z = tint scaled by the element colour.
    params: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(4) var specular_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var specular_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var<uniform> specular: ParticleSpecular;

// Bevy view space has z backward; the reference's camera space has z forward.
const VIEW_TO_CAMERA: vec3<f32> = vec3<f32>(1.0, 1.0, -1.0);
// The DAT frame flips y and z against Bevy world space (scene.rs mzb_to_bevy).
const DAT_TO_BEVY: vec3<f32> = vec3<f32>(1.0, -1.0, -1.0);
// With 0x55 flags bit 0 clear, a tint byte is scaled by the element colour byte over 128.
const ELEMENT_COLOUR_SCALE: f32 = 255.0 / 128.0;

const PREMULTIPLY_NONE: f32 = 0.0;
const PREMULTIPLY_ADD: f32 = 1.0;
const PREMULTIPLY_MULTIPLY: f32 = 2.0;
// Blend byte 0x42: the blend state is ONE / ONE with BLENDOP REVSUBTRACT, so the fragment
// premultiplies like an additive element and the destination loses rgb * a.
const PREMULTIPLY_REVERSE_SUBTRACT: f32 = 3.0;

const FOG_OFF: f32 = 0.0;
const FOG_ZONE: f32 = 1.0;
const FOG_BLACK: f32 = 2.0;

// data.params.w selectors (ffxi_particle_material.rs). Both untextured tables — ZeroOneTSS
// and DoD3mDraw's — are the same MODULATE2X/MODULATE4X against TFACTOR, so they share one.
const PATH_D3M_TEXTURED: f32 = 0.0;
const PATH_D3M_UNTEXTURED: f32 = 1.0;
const PATH_MMB_TEXTURED: f32 = 2.0;
// DoD3mDraw's untextured table is the shared one above. For alpha-blended sheets its
// gamma-space output is linearised before fog and blending (kuluu-next-39d: the
// N San d'Oria canal sheets wt00..wt12 and the fountain surface funs).
const PATH_MMB_UNTEXTURED: f32 = 3.0;
// The same table for additive sheets: the alpha-weighted sum is linearised as one value just
// before blending (the San d'Oria Mog House hearth glow dn00).
const PATH_MMB_UNTEXTURED_ADD: f32 = 4.0;
// The textureless D3m table at blend byte 0x44: stage 0 alpha is MODULATE2X, not MODULATE4X.
// Like PATH_MMB_UNTEXTURED, both textureless D3m tables run on stored bytes and linearise
// their result before fog: the Shisai Kaboku stick skm1 draws raw vertex colours up to 0x43.
const PATH_D3M_UNTEXTURED_ALPHA_2X: f32 = 5.0;
// The textured D3m table at blend byte 0x49: colour is the white TFACTOR, alpha is
// MODULATE4X(MODULATE2X(DIFFUSE, TEXTURE), TFACTOR), and the blend is DESTCOLOR / SRCALPHA,
// so the stored destination brightens by (1 + alpha). ffxi_particle_material.rs sets the
// matching DST / ZERO blend state; the fragment returns the linear multiplier.
const PATH_D3M_TEXTURED_DEST_COLOR: f32 = 6.0;
// The exponent that turns a stored-byte multiplier into a linear one.
const STORED_TO_LINEAR_GAMMA: f32 = 2.2;

// d3d8types.h D3DTOP_MODULATE2X / MODULATE4X — the per-stage gains of every table above.
const STAGE_MODULATE_2X: f32 = 2.0;
const STAGE_MODULATE_4X: f32 = 4.0;

// Bevy's material pipeline exposes standard attributes at fixed shader locations
// (bevy_pbr render/mesh.rs MeshPipeline::specialize): position 0, normal 1, uv 2,
// uv_b 3, tangent 4, color 5. The per-particle factor rides the TANGENT slot —
// stage 1's TFACTOR argument.
struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    // Only a specular element's mesh carries normals.
    @if(VERTEX_NORMALS) @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // Only a zone-projected element's mesh carries its place in the ground square.
    @if(VERTEX_UVS_B) @location(3) square: vec2<f32>,
    @location(4) factor: vec4<f32>,
    @location(5) color: vec4<f32>,
    // Only an element whose highlight follows a life track: its rotation and 0x55 colour.
    @if(SPECULAR_TRACKS) @location(8) specular_turn: vec4<f32>,
    @if(SPECULAR_TRACKS) @location(9) specular_tint: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world_position: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) factor: vec4<f32>,
    @location(4) env_uv: vec2<f32>,
    @location(5) square: vec2<f32>,
    @location(6) specular_tint: vec3<f32>,
};

fn rotation_from_quat(q: vec4<f32>) -> mat3x3<f32> {
    let twice = 2.0 * q.xyz;
    let x = q.x * twice;
    let y = q.y * twice;
    let w = q.w * twice;
    let zz = q.z * twice.z;
    return mat3x3<f32>(
        vec3<f32>(1.0 - y.y - zz, x.y + w.z, x.z - w.y),
        vec3<f32>(x.y - w.z, 1.0 - x.x - zz, y.z + w.x),
        vec3<f32>(x.z + w.y, y.z - w.x, 1.0 - x.x - y.y),
    );
}

// The specular layer's texture coordinate. Like fixed-function texture generation, it is made
// per vertex: the camera-space normal times the texture matrix, then its first two components.
fn specular_env_uv(normal: vec3<f32>, instance_index: u32, turn: mat3x3<f32>) -> vec2<f32> {
    if (dot(normal, normal) == 0.0) {
        return vec2<f32>(0.0);
    }
    let world = mesh_functions::mesh_normal_local_to_world(normal, instance_index);
    let view_from_world = view_bindings::view.view_from_world;
    let camera = normalize((view_from_world * vec4<f32>(world, 0.0)).xyz * VIEW_TO_CAMERA);
    var t = turn * camera;
    if (specular.params.y > 0.5) {
        t = (view_from_world * vec4<f32>(t * DAT_TO_BEVY, 0.0)).xyz * VIEW_TO_CAMERA;
    }
    return t.xy;
}

const NEAR_PLANE_FADE_DEPTH: f32 = 32.0;
const NEAR_PLANE_SHIFT_GAIN: f32 = 0.3;
const BLENDED_NEAR_SCALE: f32 = 1.003;

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let world = mesh_functions::mesh_position_local_to_world(
        mesh_functions::get_world_from_local(v.instance_index),
        vec4<f32>(v.position, 1.0),
    );
    out.world_position = world.xyz;
    out.clip_position = position_world_to_clip(world.xyz);
    // The element's near plane moves by the factor below, which scales the reverse-Z depth and
    // leaves the screen position alone. element_sort.rs near_plane_scale and
    // ffxi_particle_material.rs halo_depth_shift state the rule. The reference takes the view depth
    // of the element origin; a vertex's own depth is the same for a camera-facing sprite and close
    // for a small mesh.
    let fade = max(0.0, 1.0 - out.clip_position.w / NEAR_PLANE_FADE_DEPTH);
    out.clip_position.z *=
        BLENDED_NEAR_SCALE + NEAR_PLANE_SHIFT_GAIN * data.depth.x * fade * fade * fade;
    out.uv = v.uv;
    out.color = v.color;
    out.factor = v.factor;
    out.square = vec2<f32>(0.0);
    @if(VERTEX_UVS_B)
    {
        out.square = v.square;
    }
    var specular_turn = specular.rotation;
    out.specular_tint = specular.tint.rgb;
    @if(SPECULAR_TRACKS)
    {
        specular_turn = rotation_from_quat(v.specular_turn);
        out.specular_tint = v.specular_tint;
    }
    out.env_uv = vec2<f32>(0.0);
    @if(VERTEX_NORMALS)
    {
        out.env_uv = specular_env_uv(v.normal, v.instance_index, specular_turn);
    }
    return out;
}

// The specular class's last stage: MODULATEALPHA_ADDCOLOR(CURRENT, TEXTURE), so the layer adds
// alpha * env.rgb to the colour and keeps the alpha. Before the draw, the client scales the
// texture by twice the 0x55 colour into a copy; `tint` reproduces that copy.
fn specular_add(
    current: vec4<f32>,
    env_uv: vec2<f32>,
    colour: vec3<f32>,
    factor: vec4<f32>,
    stored: bool,
) -> vec4<f32> {
    var env = textureSample(specular_texture, specular_sampler, env_uv).rgb;
    if (stored) {
        env = encode_srgb(env);
    }
    var tint = colour;
    if (specular.params.z > 0.5) {
        tint = min(factor.rgb * tint * ELEMENT_COLOUR_SCALE, vec3<f32>(1.0));
    }
    let layer = min(STAGE_MODULATE_2X * env * tint, vec3<f32>(1.0));
    return vec4<f32>(min(current.rgb + current.a * layer, vec3<f32>(1.0)), current.a);
}

// research/XIClient/src/XIClient/source/World/Generator/Effects/CMoElem.cpp CMoElem::PrepDX —
// a fogged element takes the area's linear fog like terrain (zone_ffxi.wesl apply_distance_fog),
// with the colour forced to black for FOG_BLACK. Fixed-function fog lands on the fragment
// before the blend, so this runs before the premultiply below. Like terrain, it mixes the
// stored bytes (stored_fog.wesl).
fn apply_element_fog(color: vec4<f32>, world_pos: vec3<f32>, selector: f32) -> vec4<f32> {
    @if(DISTANCE_FOG)
    if selector == FOG_OFF {
        return color;
    }
    @if(DISTANCE_FOG)
    var fog_params = fog_with_color(
        fog_with_range(stored_fog_params(view_bindings::fog), data.fog_range),
        data.fog_color,
    );
    @if(DISTANCE_FOG)
    let stored = stored_rgba(color);
    @if(DISTANCE_FOG)
    if selector == FOG_BLACK {
        fog_params.base_color = vec4<f32>(0.0, 0.0, 0.0, fog_params.base_color.a);
    }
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

// Stage 0 of the selected table: D3D saturates after every op, so each min() is a stage
// boundary, not a final clamp. Returns (stage0 rgb, stage0 alpha) with the texture argument
// already in for the textured tables; `in_factor` is needed only by DoD3mDraw's a4-clear
// alpha lane, which modulates TEXTURE against TFACTOR.
fn stage0(d: vec4<f32>, texel: vec4<f32>, in_factor: vec4<f32>) -> vec4<f32> {
    if (data.params.w == PATH_D3M_TEXTURED) {
        // NonZeroTwoTSS / NonZeroOneTSS stage 0: MODULATE2X(CURRENT, TEXTURE); the One table
        // selects DIFFUSE for alpha (SELECTARG1 — no doubling).
        let rgb = min(STAGE_MODULATE_2X * d.rgb * texel.rgb, vec3<f32>(1.0));
        if (data.params.z > 0.5) {
            return vec4<f32>(rgb, d.a);
        }
        return vec4<f32>(rgb, min(STAGE_MODULATE_2X * d.a * texel.a, 1.0));
    }
    if (data.params.w == PATH_MMB_TEXTURED) {
        // DoD3mDraw textured stage 0: MODULATE(TEXTURE, CURRENT) with a4 set; with it clear
        // the texture modulates TFACTOR and stage 1 takes DIFFUSE. No doubling — MMB colours
        // are raw byte/255 so every product here is already <= 1.
        if (data.params.z > 0.5) {
            return vec4<f32>(d.rgb * texel.rgb, d.a);
        }
        return vec4<f32>(
            texel.rgb * in_factor.rgb,
            min(STAGE_MODULATE_2X * in_factor.a * texel.a, 1.0),
        );
    }
    // ZeroOneTSS / DoD3mDraw untextured: one stage against TFACTOR — in the shared form the
    // stage-0 output is D itself and stage 1 supplies both gains.
    return vec4<f32>(d.rgb, d.a);
}

// Stage 1 of every table: MODULATE2X(CURRENT, TFACTOR) rgb / MODULATE4X(CURRENT, TFACTOR)
// alpha — except DoD3mDraw's textured stage 1 is MODULATE4X on both channels (its stage 0
// carried no doubling), with the second argument TFACTOR when a4 is set and DIFFUSE when it
// is clear.
fn stage1(s0: vec4<f32>, d: vec4<f32>, f: vec4<f32>) -> vec4<f32> {
    if (data.params.w == PATH_MMB_TEXTURED) {
        var arg = f;
        if (data.params.z <= 0.5) {
            arg = d;
        }
        return vec4<f32>(
            min(STAGE_MODULATE_4X * s0.rgb * arg.rgb, vec3<f32>(1.0)),
            min(STAGE_MODULATE_4X * s0.a * arg.a, 1.0),
        );
    }
    var alpha_gain = STAGE_MODULATE_4X;
    if (data.params.w == PATH_D3M_UNTEXTURED_ALPHA_2X) {
        alpha_gain = STAGE_MODULATE_2X;
    }
    return vec4<f32>(
        min(STAGE_MODULATE_2X * s0.rgb * f.rgb, vec3<f32>(1.0)),
        min(alpha_gain * s0.a * f.a, 1.0),
    );
}

// The projected element class draws its mesh with the stage table into a target cleared to zero,
// then lays the target on the ground. One layer of a source-alpha or additive mesh blend leaves
// rgb * a and a * a in that target. The ground pass runs a grey 0x80 vertex colour with opaque
// alpha through the textured D3m table, with the element's TEXTUREFACTOR still set. Its result is
// the source of the ground blend, which ffxi_particle_material.rs for_def selects.
// particle_sim/projected.rs sizes the footprint. A mesh that overlaps itself needs a real target:
// its layers sum in the target before they multiply.
// docs/zone-projected-ground-blend-observations-implement-084c-w577-20261225.json.
fn projected_ground(mesh: vec4<f32>, factor: vec4<f32>) -> vec4<f32> {
    let stored_rgb = mesh.rgb * mesh.a;
    let stored_alpha = min(STAGE_MODULATE_2X * mesh.a * mesh.a, 1.0);
    return vec4<f32>(
        min(STAGE_MODULATE_2X * stored_rgb * factor.rgb, vec3<f32>(1.0)),
        min(STAGE_MODULATE_4X * stored_alpha * factor.a, 1.0),
    );
}

fn encode_srgb(l: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055, l * 12.92, l <= vec3<f32>(0.0031308));
}

// D3D blends the fixed-function result as stored bytes; the view target is linear.
fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    @if(ZONE_PROJECTED)
    {
        if (max(abs(in.square.x), abs(in.square.y)) > 1.0) {
            discard;
        }
    }
    // CMoD3m.cpp PrepDX clamps the doubled upload byte at 0xFF; D3m templates use byte/128.
    // SpriteSheet and MMB colours are already <= 1.0 (byte/255).
    let d = min(in.color, vec4<f32>(1.0));
    if (data.params.w == PATH_D3M_TEXTURED_DEST_COLOR) {
        let texel = textureSample(particle_texture, particle_sampler, in.uv);
        let s0_alpha = min(STAGE_MODULATE_2X * d.a * texel.a, 1.0);
        let alpha = min(STAGE_MODULATE_4X * s0_alpha * in.factor.a, 1.0);
        let source = apply_element_fog(vec4<f32>(1.0, 1.0, 1.0, alpha), in.world_position.xyz, data.params.y);
        // The reference stores dst * (source + alpha) in gamma bytes. The DST / ZERO blend
        // multiplies the linear destination, so the stored multiplier becomes its power.
        let multiplier = encode_srgb(source.rgb) + vec3<f32>(alpha);
        return vec4<f32>(pow(multiplier, vec3<f32>(STORED_TO_LINEAR_GAMMA)), 0.0);
    }
    let textured = data.params.w == PATH_D3M_TEXTURED || data.params.w == PATH_MMB_TEXTURED;
    // The reference runs the stage math on stored bytes. Alpha-blended textured sheets
    // therefore take the stored texel and linearise the result before fog, as
    // PATH_MMB_UNTEXTURED does; a linear texel times the stored-byte factors reads too dark.
    // On the byte-space target, additive textured sheets do the same. Elsewhere, additive
    // and subtractive sheets keep the sampled linear texel.
    // A white texel is the same value in both spaces, so an unbound texture runs on stored bytes
    // in every blend mode, as the textureless tables below do.
    var stored_stage = textured && (data.params.x == PREMULTIPLY_NONE || data.depth.y > 0.5);
    @if(BYTE_SPACE_TARGET || ZONE_PROJECTED)
    {
        stored_stage = textured;
    }
    var texel = vec4<f32>(1.0);
    if (textured) {
        texel = textureSample(particle_texture, particle_sampler, in.uv);
        if (stored_stage) {
            texel = vec4<f32>(encode_srgb(texel.rgb), texel.a);
        }
        // The sky-layer sum needs the stage output as retail stores it, so the sampled sRGB
        // texel goes back to its stored value before the stage math. A byte-space sheet took
        // its stored texel above, and a second encode would brighten it.
        @if(SKY_LAYER_ADD)
        {
            if (!stored_stage) {
                texel = vec4<f32>(encode_srgb(texel.rgb), texel.a);
            }
        }
    }
    var staged = stage1(stage0(d, texel, in.factor), d, in.factor);
    if (specular.params.x > 0.5) {
        staged = specular_add(staged, in.env_uv, in.specular_tint, in.factor, stored_stage);
    }
    @if(ZONE_PROJECTED)
    {
        staged = projected_ground(staged, in.factor);
    }

    // The textureless tables run their stage math on stored bytes too: the Shisai Kaboku
    // stick skm1 (PATH_D3M_UNTEXTURED_ALPHA_2X) draws raw vertex colours up to 0x43 with
    // TFACTOR 0x808080, and the reference's black rod is that stored byte result. Treating
    // it as linear lifted it to medium grey.
    let untextured_d3m = data.params.w == PATH_D3M_UNTEXTURED
        || data.params.w == PATH_D3M_UNTEXTURED_ALPHA_2X;
    var core = clamp(staged, vec4<f32>(0.0), vec4<f32>(1.0));
    var linearise = data.params.w == PATH_MMB_UNTEXTURED || untextured_d3m || stored_stage;
    // On the byte-space target the additive untextured table is linearised here like the
    // others, so the encode below gives back its stored bytes.
    @if(BYTE_SPACE_TARGET)
    {
        linearise = linearise || data.params.w == PATH_MMB_UNTEXTURED_ADD;
    }
    if (linearise) {
        core = vec4<f32>(srgb_to_linear(core.rgb), core.a);
    }

    let color = apply_element_fog(core, in.world_position.xyz, data.params.y);

    // byte_space_particles.rs draws source-alpha and additive elements into an
    // 8-bit UNORM copy of the scene, where the fixed-function blend mixes stored bytes as the
    // reference does. The colour above is linear, so it is encoded once. Alpha carries
    // coverage. Additive and reverse-subtract elements premultiply for their ONE / ONE colour
    // blend.
    @if(BYTE_SPACE_TARGET)
    {
        let stored = encode_srgb(clamp(color.rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
        if data.params.x == PREMULTIPLY_ADD || data.params.x == PREMULTIPLY_REVERSE_SUBTRACT {
            return vec4<f32>(stored * color.a, color.a);
        }
        return vec4<f32>(stored, color.a);
    }

    if data.params.x == PREMULTIPLY_ADD {
        @if(SKY_LAYER_ADD)
        {
            let ray = normalize(in.world_position.xyz - view_bindings::view.world_position);
            // sky_layer_add takes the stored stage output. A linearised table, such as the
            // untextured sun glow sun1, is encoded back first; passed linear, it added about a
            // fifth of the reference's lift near the sun (kuluu-next-fk50.94).
            var layer_rgb = color.rgb;
            if (linearise) {
                layer_rgb = encode_srgb(clamp(color.rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
            }
            return sky_layer_add(sky, ray, layer_rgb, color.a);
        }
        // The reference adds this gamma-space sum to the stored bytes. Adding its linear
        // value is exact over black, and somewhat darker than the gamma sum over lit geometry.
        if (data.params.w == PATH_MMB_UNTEXTURED_ADD) {
            return vec4<f32>(srgb_to_linear(color.rgb * color.a), 0.0);
        }
        @if(ZONE_PROJECTED)
        {
            return vec4<f32>(srgb_to_linear(encode_srgb(color.rgb) * color.a), 0.0);
        }
        @if(SOFT_LAMP_GLOW)
        return vec4<f32>(color.rgb * color.a / (vec3<f32>(1.0) + color.rgb * color.a), 0.0);
        @if(!SOFT_LAMP_GLOW)
        return vec4<f32>(color.rgb * color.a, 0.0);
    }
    if data.params.x == PREMULTIPLY_MULTIPLY || data.params.x == PREMULTIPLY_REVERSE_SUBTRACT {
        return vec4<f32>(color.rgb * color.a, color.a);
    }
    return color;
}
