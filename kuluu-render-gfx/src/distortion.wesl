// One haze field from a 0x22 `Distortion` generator element, drawn the way retail draws it: a four
// triangle fan (center plus four ordered rim points) whose texture is the fan's own copy of the
// scene drawn so far. No authored image is involved anywhere — see
// `.agents/skills/retail-observe/references/2026-10-07-procedural-distortion.md`.
//
// Every vertex carries its own unshifted place in the copy, so the haze translation lives entirely
// in the drawn position and never moves a sample: what lands inside the fan is scene content from
// the original footprint, displaced. Vertex alpha (center = the element's current alpha, rim =
// transparent) rasterizes into the coverage gradient — there is no gradient texture.

struct FanVertex {
    // Projected fan corner with the haze translation applied along both draw axes, and its NDC depth.
    @location(0) pos_shifted: vec3f,
    // The unshifted corner's place in the 256x256 copy of the fan's screen box. A box of 256 px or
    // more fills 255 texels, so a big field samples coarse.
    @location(1) copy_uv: vec2f,
    @location(2) vertex_alpha: f32,
    @location(3) vertex_rgb: vec3f,
};

@group(0) @binding(0) var copy_tex: texture_2d<f32>;
@group(0) @binding(1) var copy_sampler: sampler;

const TEXTURE_FACTOR_ALPHA: f32 = 0.50196078431372549; // the copy pass's [128,128,128,128] factor / 255
const COVERAGE_MULTIPLIER: f32 = 4.0;                  // final fan's source-alpha multiplier

struct VsOut {
    @builtin(position) clip: vec4f,
    @location(1) copy_uv: vec2f,
    @location(2) vertex_alpha: f32,
    @location(3) vertex_rgb: vec3f,
};

@vertex
fn vs(in: FanVertex) -> VsOut {
    var out: VsOut;
    out.clip = vec4f(in.pos_shifted, 1.0);
    out.copy_uv = in.copy_uv;
    out.vertex_alpha = in.vertex_alpha;
    out.vertex_rgb = in.vertex_rgb;
    return out;
}

@fragment
fn fs(
    @location(1) copy_uv: vec2f,
    @location(2) vertex_alpha: f32,
    @location(3) vertex_rgb: vec3f,
) -> @location(0) vec4f {
    // Coverage is 4 x interpolated vertex alpha x the copy pass's texture factor, clamped by the
    // pipeline. A rim texel has no alpha and costs nothing.
    let coverage = clamp(COVERAGE_MULTIPLIER * vertex_alpha * TEXTURE_FACTOR_ALPHA, 0.0, 1.0);
    if (coverage <= 0.0) {
        discard;
    }
    let warped = textureSampleLevel(copy_tex, copy_sampler, copy_uv, 0.0);
    // The fan's colour op is a doubled modulate of texture and vertex colour, so a corner carrying
    // [128,128,128] returns the scene unmodified and only the coverage ramp decides how much of it
    // shows (`.agents/skills/retail-observe/references/2026-10-07-procedural-distortion.md`,
    // "Coverage, color and time"). No upper clamp: the copy can hold HDR values.
    return vec4f(max(2.0 * warped.rgb * vertex_rgb, vec3f(0.0)), coverage);
}
