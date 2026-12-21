// Copies one fan's screen box of the scene drawn so far into the top-left texels of the 256x256
// copy target. Each vertex carries its target NDC and its source uv in the scene; the sampler
// filters linearly and mirrors at the frame edge, as the reference copy stage does
// (`docs/screen-distortion-research-20261202.md` F3).

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var scene_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
};

@vertex
fn vs(@location(0) target_ndc: vec2f, @location(1) uv: vec2f) -> VsOut {
    var out: VsOut;
    out.pos = vec4f(target_ndc, 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4f {
    return textureSampleLevel(scene, scene_sampler, in.uv, 0.0);
}
