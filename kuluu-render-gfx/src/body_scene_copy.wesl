// Copies the scene drawn so far into the target that a fading body samples (body_scene_copy.rs).
// The target can differ in size from the scene, so the lookup goes by texture coordinate.

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var scene_sampler: sampler;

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
    let ndc = TRIANGLE[vi];
    out.pos = vec4f(ndc, 0.0, 1.0);
    out.uv = vec2f(0.5) + vec2f(0.5, -0.5) * ndc;
    return out;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4f {
    return textureSampleLevel(scene, scene_sampler, in.uv, 0.0);
}
