// The two passes of outline_pass.rs. Colours mix as stored sRGB bytes, as the reference's 8-bit
// target does.

struct Outline {
    // Top-left corner and size, in texels, of the main pass in the scene texture.
    region: vec4<f32>,
    // Scene alpha of the actor's visible pixels.
    tag: f32,
    copies: u32,
    // Width in scene texels of the square that one texel of the reduced image averages.
    filter_width: f32,
    // Alpha of the actor's colour, one while it is not fading.
    body_alpha: f32,
    // Per copy: shift in texels in xy.
    shift: array<vec4<f32>, 7>,
    // Per copy: tint in rgb, opacity in a.
    colour: array<vec4<f32>, 7>,
};

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var<uniform> outline: Outline;
@group(0) @binding(2) var body: texture_2d<f32>;
@group(0) @binding(3) var body_sampler: sampler;

// Half of the distance between two tags, less a margin for the scene format.
const TAG_TOLERANCE: f32 = 0.25;
// Scene taps per axis inside the averaged square.
const TAPS: i32 = 4;
// Mirror of REDUCED_TEXELS in outline_pass.rs.
const REDUCED_TEXELS: f32 = 256.0;
// D3DTOP_MODULATE2X on colour and D3DTOP_MODULATE4X on alpha, the stage of each copy.
const COLOUR_GAIN: f32 = 2.0;
const ALPHA_GAIN: f32 = 4.0;
// The reference draws the untinted copy without blending, where its alpha is above 0x60.
const SOLID_COPY_CUTOFF: f32 = 96.0 / 255.0;

const TRIANGLE: array<vec2f, 3> = array<vec2f, 3>(
    vec2f(-1.0, -1.0),
    vec2f(3.0, -1.0),
    vec2f(-1.0, 3.0),
);

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4f {
    return vec4f(TRIANGLE[vi], 0.0, 1.0);
}

fn is_body(alpha: f32) -> bool {
    return abs(alpha - outline.tag) < TAG_TOLERANCE;
}

// Averages the actor's visible pixels around the centre of one texel of the reduced image. Every
// other pixel counts as transparent black, so the image fades out at the silhouette. The square
// is smaller than the texel, as in the reference: a wider average would thin out narrow parts,
// and their copies would lose the tint.
@fragment
fn fs_reduce(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let centre = outline.region.xy + pos.xy / REDUCED_TEXELS * outline.region.zw;
    var sum = vec4f(0.0);
    for (var y = 0; y < TAPS; y += 1) {
        for (var x = 0; x < TAPS; x += 1) {
            let tap = ((vec2f(vec2i(x, y)) + 0.5) / f32(TAPS) - 0.5) * outline.filter_width;
            let texel = textureLoad(scene, vec2i(centre + tap), 0i);
            if (is_body(texel.a)) {
                sum += vec4f(encode_srgb(saturate(texel.rgb)), 1.0);
            }
        }
    }
    return sum / f32(TAPS * TAPS);
}

// Lays the copies over the scene, then puts the actor's own pixels on top. The actor's tag ends
// here: its pixels leave with alpha one.
@fragment
fn fs_ring(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let texel = textureLoad(scene, vec2i(pos.xy), 0i);
    if (is_body(texel.a)) {
        return vec4f(body_over_solid_copy(texel.rgb, pos.xy), 1.0);
    }
    var rgb = encode_srgb(max(texel.rgb, vec3f(0.0)));
    var covered = false;
    for (var i = 0u; i < outline.copies; i += 1u) {
        let uv = (pos.xy - outline.region.xy - outline.shift[i].xy) / outline.region.zw;
        if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0))) { continue; }
        let image = textureSampleLevel(body, body_sampler, uv, 0.0);
        let alpha = saturate(ALPHA_GAIN * image.a * outline.colour[i].a);
        if (alpha <= 0.0) { continue; }
        rgb = mix(rgb, saturate(COLOUR_GAIN * image.rgb * outline.colour[i].rgb), alpha);
        covered = true;
    }
    if (!covered) {
        return texel;
    }
    return vec4f(decode_srgb(rgb), texel.a);
}

// A fading actor blends its sharp image over the untinted reduced copy, which does not fade. The
// body blurs and stays solid. Where that copy is cut off, the scene behind the body is not known
// here, so the sharp body stays.
fn body_over_solid_copy(rgb: vec3f, pos: vec2f) -> vec3f {
    if (outline.body_alpha >= 1.0) {
        return rgb;
    }
    let uv = (pos - outline.region.xy) / outline.region.zw;
    let copy = textureSampleLevel(body, body_sampler, uv, 0.0);
    if (copy.a <= SOLID_COPY_CUTOFF) {
        return rgb;
    }
    return decode_srgb(mix(copy.rgb, encode_srgb(saturate(rgb)), outline.body_alpha));
}

fn encode_srgb(l: vec3f) -> vec3f {
    return select(1.055 * pow(l, vec3f(1.0 / 2.4)) - 0.055, l * 12.92, l <= vec3f(0.0031308));
}

fn decode_srgb(g: vec3f) -> vec3f {
    return select(pow((g + 0.055) / 1.055, vec3f(2.4)), g / 12.92, g <= vec3f(0.04045));
}
