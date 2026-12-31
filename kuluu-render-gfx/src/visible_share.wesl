// The visible share of each requested box (visible_share.rs). Each texel of the target is one
// box: its red byte holds how many of the 64 samples see the box. Texel 0 holds the batch number.

// Mirrors of the constants in visible_share.rs.
const TARGET_WIDTH: u32 = 64u;
const MAX_BOXES: u32 = 1023u;
const SAMPLES_PER_AXIS: u32 = 8u;

struct Boxes {
    // Low and high half of the batch number, then the size of the drawn scene in pixels.
    header: vec4<f32>,
    // Two for each box: corner and size in pixels, then depth, 1 for a box to test, 0, 0.
    rects: array<vec4<f32>, 2046>,
};

@group(0) @binding(0) var<uniform> data: Boxes;
@if(!MULTISAMPLED_DEPTH)
@group(0) @binding(1) var scene_depth: texture_depth_2d;
@if(MULTISAMPLED_DEPTH)
@group(0) @binding(1) var scene_depth: texture_depth_multisampled_2d;

const TRIANGLE: array<vec2f, 3> = array<vec2f, 3>(
    vec2f(-1.0, -1.0),
    vec2f(3.0, -1.0),
    vec2f(-1.0, 3.0),
);

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4f {
    return vec4f(TRIANGLE[vi], 0.0, 1.0);
}

fn batch_bytes() -> vec4f {
    let low = u32(data.header.x);
    let high = u32(data.header.y);
    return vec4f(
        f32(low & 255u), f32(low >> 8u), f32(high & 255u), f32(high >> 8u),
    ) / 255.0;
}

// A sample outside the scene sees nothing. Depth is reversed: nearer is larger.
fn sees(px: vec2f, depth: f32) -> bool {
    if (any(px < vec2f(0.0)) || any(px >= data.header.zw)) {
        return false;
    }
    return depth >= textureLoad(scene_depth, vec2i(px), 0);
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let slot = u32(pos.y) * TARGET_WIDTH + u32(pos.x);
    if (slot == 0u) {
        return batch_bytes();
    }
    if (slot > MAX_BOXES) {
        return vec4f(0.0);
    }
    let rect = data.rects[2u * (slot - 1u)];
    let test = data.rects[2u * (slot - 1u) + 1u];
    if (test.y == 0.0) {
        return vec4f(0.0);
    }
    var seen = 0u;
    for (var y = 0u; y < SAMPLES_PER_AXIS; y += 1u) {
        for (var x = 0u; x < SAMPLES_PER_AXIS; x += 1u) {
            let at = (vec2f(f32(x), f32(y)) + 0.5) / f32(SAMPLES_PER_AXIS);
            if (sees(floor(rect.xy + at * rect.zw), test.x)) {
                seen += 1u;
            }
        }
    }
    return vec4f(f32(seen) / 255.0, 0.0, 0.0, 1.0);
}
