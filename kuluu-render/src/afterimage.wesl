// The afterimage pass: the previous displayed frame, tinted and zoomed, mixed over the scene,
// and the copy that keeps the result for the next frame.

struct Afterimage {
    // rgb: the history's colour scale in gamma space, red first; a: its alpha over the scene.
    tint: vec4f,
    // x: the history UV at the left and top screen edges; y: the UV span across the screen.
    window: vec4f,
};

@group(0) @binding(0) var scene_tex: texture_2d<f32>;
@group(0) @binding(1) var history_tex: texture_2d<f32>;
@group(0) @binding(2) var history_sampler: sampler;
@group(0) @binding(3) var<uniform> afterimage: Afterimage;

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

fn encode(l: vec3f) -> vec3f {
    return select(1.055 * pow(l, vec3f(1.0 / 2.4)) - 0.055, l * 12.92, l <= vec3f(0.0031308));
}

fn decode(g: vec3f) -> vec3f {
    return select(pow((g + 0.055) / 1.055, vec3f(2.4)), g / 12.92, g <= vec3f(0.04045));
}

@fragment
fn fs_copy(in: VsOut) -> @location(0) vec4f {
    return textureLoad(scene_tex, vec2<i32>(in.pos.xy), 0i);
}

// The reference draws the history as a quad with MODULATE2X colour and SRCALPHA blending into
// its 8-bit target, so the tint saturates at 1 and the mix is formed on stored values.
@fragment
fn fs_blend(in: VsOut) -> @location(0) vec4f {
    let scene = textureLoad(scene_tex, vec2<i32>(in.pos.xy), 0i);
    let size = vec2f(textureDimensions(scene_tex));
    let uv = afterimage.window.x + in.pos.xy / size * afterimage.window.y;
    let history = textureSampleLevel(history_tex, history_sampler, uv, 0.0);
    let ghost = clamp(encode(max(history.rgb, vec3f(0.0))) * afterimage.tint.rgb, vec3f(0.0), vec3f(1.0));
    let mixed = mix(encode(max(scene.rgb, vec3f(0.0))), ghost, afterimage.tint.a);
    return vec4f(decode(mixed), scene.a);
}
