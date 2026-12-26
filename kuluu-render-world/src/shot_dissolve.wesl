// The held frame of a shot dissolve: copied from the processed frame into a texture that
// may be smaller, then drawn back over a later frame at the dissolve's alpha.

struct Dissolve {
    // x: the held frame's alpha over the current frame.
    alpha: vec4f,
};

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var<uniform> dissolve: Dissolve;
@group(0) @binding(2) var src_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
};

const TRIANGLE: array<vec2f, 3> = array<vec2f, 3>(
    vec2f(-1.0, -1.0),
    vec2f(3.0, -1.0),
    vec2f(-1.0, 3.0),
);

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> VsOut {
    var out: VsOut;
    out.pos = vec4f(TRIANGLE[vi], 0.0, 1.0);
    out.uv = TRIANGLE[vi] * vec2f(0.5, -0.5) + vec2f(0.5, 0.5);
    return out;
}

@fragment
fn fs_copy(in: VsOut) -> @location(0) vec4f {
    return textureSampleLevel(src_tex, src_sampler, in.uv, 0.0);
}

@fragment
fn fs_blend(in: VsOut) -> @location(0) vec4f {
    let held = textureSampleLevel(src_tex, src_sampler, in.uv, 0.0);
    return vec4f(held.rgb, dissolve.alpha.x);
}
