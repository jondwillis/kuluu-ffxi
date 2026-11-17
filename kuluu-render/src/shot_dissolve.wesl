// The held frame of an event camera's shot dissolve: copied texel for texel from the
// processed frame, then drawn back over a later frame at the dissolve's alpha.

struct Dissolve {
    // x: the held frame's alpha over the current frame.
    alpha: vec4f,
};

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var<uniform> dissolve: Dissolve;

struct VsOut {
    @builtin(position) pos: vec4f,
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
    return out;
}

@fragment
fn fs_copy(in: VsOut) -> @location(0) vec4f {
    return textureLoad(src_tex, vec2<i32>(in.pos.xy), 0i);
}

@fragment
fn fs_blend(in: VsOut) -> @location(0) vec4f {
    let held = textureLoad(src_tex, vec2<i32>(in.pos.xy), 0i);
    return vec4f(held.rgb, dissolve.alpha.x);
}
