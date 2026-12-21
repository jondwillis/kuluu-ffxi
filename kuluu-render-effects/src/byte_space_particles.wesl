// Seed and restore passes around a run of byte-space particle draws (byte_space_particles.rs).
//
// Seed reads the HDR scene and writes it through the scratch texture's sRGB view, so the
// hardware stores sRGB-encoded bytes. Alpha is written as zero: the particle pipelines
// accumulate their coverage there, and zero marks a pixel that no particle touched.
//
// Restore reads the scratch through the same sRGB view, which decodes the stored bytes, and
// writes the touched pixels back into the HDR scene. Untouched pixels are discarded, so the
// scene keeps its HDR values and its 16-bit precision outside the particles.

@group(0) @binding(0) var source: texture_2d<f32>;

const TRIANGLE: array<vec2f, 3> = array<vec2f, 3>(
    vec2f(-1.0, -1.0),
    vec2f(3.0, -1.0),
    vec2f(-1.0, 3.0),
);

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4f {
    return vec4f(TRIANGLE[vi], 0.0, 1.0);
}

@fragment
fn fs_seed(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let scene = textureLoad(source, vec2<i32>(pos.xy), 0i);
    return vec4f(scene.rgb, 0.0);
}

@fragment
fn fs_restore(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let blended = textureLoad(source, vec2<i32>(pos.xy), 0i);
    if (blended.a <= 0.0) {
        discard;
    }
    return vec4f(blended.rgb, 1.0);
}
