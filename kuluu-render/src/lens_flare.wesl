// Screen-space lens flare at the sun, drawn over the processed frame.
//
// A full-screen pass over the processed frame (lens_flare.rs draw_lens_flare). The sun's screen
// position comes from the render-world view, so the flare cannot lag the camera. Occlusion is a
// CPU raycast against the zone collision BVH, fed in as sun.w (lens_flare.rs SunOcclusion), so
// the flare fades behind terrain without needing a depth prepass. The pass adds screen-edge
// clipping of the same sun box.
//
// The chain is data-driven off the active weather's lf0x lens-flare sprite sheet: each
// authored quad is additive and textured, anchored along the sun→screen-centre axis at
// sun*(1-offset)+opposite*offset, with its mesh units scaled by viewport/16 as the
// reference draws it. Retail draws no flare where a zone ships no sheet, so lens_flare.rs
// skips the pass instead of substituting anything.

const MAX_FLARE_ELEMENTS: u32 = 32u;

struct LensFlareUniform {
    // xy = sun position in screen UV (y down), z = viewport aspect, w = sun visibility [0,1].
    sun: vec4<f32>,
    // Stage-1 TEXTUREFACTOR F: the 0x39 generator's authored colour.
    texture_factor: vec4<f32>,
    // x = element count, yzw unused.
    flare_params: vec4<f32>,
    // x = per-element offset fraction along sun->opposite; yz = half-size in screen-UV.
    offsets: array<vec4<f32>, 32>,
    // xy = quad centre relative to its anchor, in screen-UV (y down).
    centre: array<vec4<f32>, 32>,
    // (u0,v0,u1,v1) sub-rect of each element in the lf0x texture.
    frame_uv: array<vec4<f32>, 32>,
    // Stage-0 D: each element's authored vertex colour, already /128.
    element_color: array<vec4<f32>, 32>,
};

// The reference's flare draw (Selbina suny, pinned executable, captured device state): stage 0 is
// MODULATE2X(T,D) for colour and alpha — the 2x already folded into D by the /128 vertex-colour
// normalise — and stage 1 is SELECTARG1(CURRENT) for colour and MODULATE2X(CURRENT,F) for alpha.
// The quads blend SRC_ALPHA + ONE with depth test and fog off.
const STAGE1_ALPHA_GAIN: f32 = 2.0;

// Half-size of the sun visibility box in pixels at a 720-pixel-tall viewport
// (lens_flare.rs SUN_BOX_HALF_PX).
const SUN_BOX_HALF_PX: vec2<f32> = vec2<f32>(40.0, 22.5);
const SUN_BOX_REFERENCE_HEIGHT_PX: f32 = 720.0;

@group(0) @binding(0) var<uniform> data: LensFlareUniform;
// Unconverted texel bytes, as the reference's stages read them.
@group(0) @binding(1) var flare_tex: texture_2d<f32>;
@group(0) @binding(2) var flare_samp: sampler;
// The processed frame, linear.
@group(0) @binding(3) var scene: texture_2d<f32>;

fn encode(l: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055, l * 12.92, l <= vec3<f32>(0.0031308));
}

fn decode(g: vec3<f32>) -> vec3<f32> {
    return select(pow((g + 0.055) / 1.055, vec3<f32>(2.4)), g / 12.92, g <= vec3<f32>(0.04045));
}

struct VsOut {
    @builtin(position) pos: vec4<f32>,
};

const TRIANGLE: array<vec2<f32>, 3> = array<vec2<f32>, 3>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(3.0, -1.0),
    vec2<f32>(-1.0, 3.0),
);

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> VsOut {
    var out: VsOut;
    out.pos = vec4<f32>(TRIANGLE[vi], 0.0, 1.0);
    return out;
}

// The chain's summed stage output at screen position `uv`, as the reference stores it.
fn flare_gamma(uv: vec2<f32>) -> vec3<f32> {
    let sun = data.sun.xy;
    let aspect = data.sun.z;
    let centre = vec2<f32>(0.5, 0.5);
    let factor = data.texture_factor;

    var col = vec3<f32>(0.0);

    // Each authored quad is anchored at sun*(1-offset) + opposite*offset along the
    // sun->screen-centre axis (opposite = sun + 2*to_centre) and keeps its own centre and
    // extent from the mesh. Intensity rides the raycast occlusion `visibility`.
    let count = u32(data.flare_params.x);
    let to_centre = centre - sun;
    let opposite = sun + to_centre * 2.0;
    for (var i = 0u; i < count && i < MAX_FLARE_ELEMENTS; i = i + 1u) {
        let offset = data.offsets[i].x;
        let pos = sun * (1.0 - offset) + opposite * offset + data.centre[i].xy;
        // Per-quad half-extent, already in screen-UV (lens_flare.rs divides mesh units by
        // LENS_FLARE_SCREEN_UNITS). Each axis divides by its own screen dimension, so the
        // flare stretches with the aspect ratio as the reference's pixel-space draw does.
        let half = data.offsets[i].yz;
        let local = (uv - pos) / half; // [-1,1] inside the quad
        // Clamp + mask rather than `continue`, so the textureSample stays in
        // uniform control flow (WGSL requires implicit-LOD sampling there).
        let inside = step(abs(local.x), 1.0) * step(abs(local.y), 1.0);
        let quad_uv = clamp(local * 0.5 + vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(1.0));
        // (u0,v0) sits on the quad's min edges and (u1,v1) on its max edges, so a mirrored
        // quad interpolates backwards across the texture.
        let f = data.frame_uv[i];
        let suv = vec2<f32>(mix(f.x, f.z, quad_uv.x), mix(f.y, f.w, quad_uv.y));
        let texel = textureSample(flare_tex, flare_samp, suv);
        // The stage chain, saturating each stage as D3D does. The element's own vertex alpha
        // ramps the chain from the core to the faint ghosts, and SRC_ALPHA+ONE is why it
        // multiplies the added light.
        let stage0 = clamp(data.element_color[i] * texel, vec4<f32>(0.0), vec4<f32>(1.0));
        let stage1 = vec4<f32>(
            stage0.rgb,
            clamp(stage0.a * factor.a * STAGE1_ALPHA_GAIN, 0.0, 1.0),
        );
        col += stage1.rgb * stage1.a * inside;
    }

    // The chain scales by the visible fraction of the sun box: its on-screen share here, times
    // the unoccluded share of that part in sun.w.
    let half = SUN_BOX_HALF_PX / SUN_BOX_REFERENCE_HEIGHT_PX * vec2<f32>(1.0 / aspect, 1.0);
    let overlap = max(min(sun + half, vec2<f32>(1.0)) - max(sun - half, vec2<f32>(0.0)),
        vec2<f32>(0.0));
    let on_screen = overlap.x * overlap.y / (4.0 * half.x * half.y);
    return col * data.sun.w * on_screen;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let frame = textureLoad(scene, vec2<i32>(in.pos.xy), 0i);
    let uv = in.pos.xy / vec2<f32>(textureDimensions(scene));
    let added = flare_gamma(uv);
    // The sum is formed on the stored (gamma) frame value and saturates as the 8-bit target
    // does. Only its linear difference is added back, so pixels the chain misses, including
    // any HDR excess above 1, pass through unchanged.
    let behind = encode(clamp(frame.rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
    let lit = decode(min(behind + added, vec3<f32>(1.0)));
    return vec4<f32>(frame.rgb + lit - decode(behind), frame.a);
}
