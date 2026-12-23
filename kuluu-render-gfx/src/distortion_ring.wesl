// Distortion-model ring pass (distortion_ring.rs). Three entry pairs share this file:
// an exact frame copy, a 256x256 linear downsample of that copy, and the ring draw.

// fs_copy reads binding 0; fs_down reads bindings 0 and 2; fs_ring reads all three.
@group(0) @binding(0) var frame_tex: texture_2d<f32>;
@group(0) @binding(1) var small_tex: texture_2d<f32>;
@group(0) @binding(2) var copy_sampler: sampler;

struct FullOut {
    @builtin(position) pos: vec4f,
};

const TRIANGLE: array<vec2f, 3> = array<vec2f, 3>(
    vec2f(-1.0, -1.0),
    vec2f(3.0, -1.0),
    vec2f(-1.0, 3.0),
);

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FullOut {
    var out: FullOut;
    out.pos = vec4f(TRIANGLE[vi], 0.0, 1.0);
    return out;
}

@fragment
fn fs_copy(in: FullOut) -> @location(0) vec4f {
    return textureLoad(frame_tex, vec2<i32>(in.pos.xy), 0i);
}

// The edge of the downsample target (distortion_ring.rs RING_COPY_EDGE).
const COPY_EDGE: f32 = 256.0;

@fragment
fn fs_down(in: FullOut) -> @location(0) vec4f {
    let uv = in.pos.xy / COPY_EDGE;
    return textureSampleLevel(frame_tex, copy_sampler, uv, 0.0);
}

struct RingIn {
    @location(0) clip: vec4f,
    @location(1) diffuse: vec4f,
    @location(2) sample_clip: vec4f,
    @location(3) factor: vec4f,
};

struct RingOut {
    @builtin(position) pos: vec4f,
    @location(0) diffuse: vec4f,
    @location(1) sample_clip: vec4f,
    @location(2) factor: vec4f,
};

@vertex
fn vs_ring(in: RingIn) -> RingOut {
    var out: RingOut;
    out.pos = in.clip;
    out.diffuse = in.diffuse;
    out.sample_clip = in.sample_clip;
    out.factor = in.factor;
    return out;
}

// The copy's alpha is the 0x80 texture factor the reference copy pass selects.
const COPY_ALPHA: f32 = 128.0 / 255.0;
const COLOR_GAIN: f32 = 2.0;
const ALPHA_GAIN: f32 = 4.0;

fn encode_srgb(l: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055, l * 12.92, l <= vec3<f32>(0.0031308));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// The reference adds min(1, 2 * diffuse.rgb * copy) * min(1, 4 * diffuse.a * copy.a) to the
// stored bytes. The Kuluu target is linear, so the add runs on sRGB-encoded values. The shader
// returns the linear change, and the pipeline adds it to the frame.
@fragment
fn fs_ring(in: RingOut) -> @location(0) vec4f {
    let dst = textureLoad(frame_tex, vec2<i32>(in.pos.xy), 0i);
    let uv = in.pos.xy / vec2f(textureDimensions(frame_tex));
    let src = textureSampleLevel(small_tex, copy_sampler, uv, 0.0);
    let d = clamp(in.diffuse, vec4f(0.0), vec4f(1.0));
    let src_g = encode_srgb(clamp(src.rgb, vec3f(0.0), vec3f(1.0)));
    let base = clamp(dst.rgb, vec3f(0.0), vec3f(1.0));
    let color = min(COLOR_GAIN * d.rgb * src_g, vec3f(1.0));
    let alpha = min(ALPHA_GAIN * d.a * COPY_ALPHA, 1.0);
    let out_g = min(encode_srgb(base) + color * alpha, vec3f(1.0));
    return vec4f(max(srgb_to_linear(out_g) - base, vec3f(0.0)), 0.0);
}

// The distortion-model mesh runs the particle shader's textured stages with the scene copy as the
// texture: stage 0 MODULATE2X(diffuse, copy), stage 1 MODULATE2X rgb and MODULATE4X alpha with the
// texture factor. The stages act on stored (sRGB-encoded) values and saturate after each.
@fragment
fn fs_mesh(in: RingOut) -> @location(0) vec4f {
    let ndc = in.sample_clip.xy / max(in.sample_clip.w, 1e-6);
    let uv = vec2f(0.5 * ndc.x + 0.5, 0.5 - 0.5 * ndc.y);
    let src = textureSampleLevel(small_tex, copy_sampler, uv, 0.0);
    let src_g = encode_srgb(clamp(src.rgb, vec3f(0.0), vec3f(1.0)));
    let stage0 = min(2.0 * in.diffuse.rgb * src_g, vec3f(1.0));
    let color = min(2.0 * stage0 * in.factor.rgb, vec3f(1.0));
    let alpha0 = min(2.0 * in.diffuse.a * COPY_ALPHA, 1.0);
    let alpha = min(ALPHA_GAIN * alpha0 * in.factor.a, 1.0);
    return vec4f(srgb_to_linear(color), alpha);
}
