// Screen-space lens flare at the sun, drawn over the processed frame.
//
// A full-screen pass over the processed frame (lens_flare.rs draw_lens_flare). The sun's screen
// position comes from the render-world view, so the flare cannot lag the camera. The chain
// scales by the visible fraction of a screen box around the sun, read from the view's scene
// depth once per draw in the vertex stage.
//
// The chain is data-driven off the active weather's lf0x lens-flare sprite sheet: each
// authored quad is additive and textured, anchored along the sun→screen-centre axis at
// sun*(1-offset)+opposite*offset, with its mesh units scaled by viewport/16 as the
// reference draws it. Retail draws no flare where a zone ships no sheet, so lens_flare.rs
// skips the pass instead of substituting anything. The pass also adds the reference's
// full-screen sun glare, which the same sheet and visible count gate.

const MAX_FLARE_ELEMENTS: u32 = 32u;

struct LensFlareUniform {
    // xy = sun position in screen UV (y down), zw = target size in pixels.
    sun: vec4<f32>,
    // xy = scene-depth pixels per target pixel; z = near plane; w = sky distance.
    depth: vec4<f32>,
    // xy = view-space ray slope per NDC unit (1 / clip_from_view diagonal); zw unused.
    ray_slope: vec4<f32>,
    // Stage-1 TEXTUREFACTOR F: the 0x39 generator's authored colour.
    texture_factor: vec4<f32>,
    // x = element count, yzw unused.
    flare_params: vec4<f32>,
    // rgb = full-screen glare levels per unit of visible count (lens_flare.rs sun_glare_rate).
    glare: vec4<f32>,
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

// The sun visibility box (lens_flare.rs SUN_BOX_HALF_PX and its neighbours): half-size in
// pixels at a 720-pixel-tall viewport, sampled at the centre of each cell of a tap grid.
const SUN_BOX_HALF_PX: vec2<f32> = vec2<f32>(40.0, 22.5);
const SUN_BOX_REFERENCE_HEIGHT_PX: f32 = 720.0;
const SUN_BOX_COLUMNS: u32 = 16u;
const SUN_BOX_ROWS: u32 = 9u;

@group(0) @binding(0) var<uniform> data: LensFlareUniform;
// Unconverted texel bytes, as the reference's stages read them.
@group(0) @binding(1) var flare_tex: texture_2d<f32>;
@group(0) @binding(2) var flare_samp: sampler;
// The processed frame, linear.
@group(0) @binding(3) var scene: texture_2d<f32>;
// The view's scene depth (reversed-Z), read with textureLoad. Under an upscaler the valid
// depth fills only a top-left sub-rect, which data.depth.xy maps onto.
@if(!MULTISAMPLED_DEPTH)
@group(0) @binding(4) var scene_depth: texture_depth_2d;
@if(MULTISAMPLED_DEPTH)
@group(0) @binding(4) var scene_depth: texture_depth_multisampled_2d;

fn encode(l: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055, l * 12.92, l <= vec3<f32>(0.0031308));
}

fn decode(g: vec3<f32>) -> vec3<f32> {
    return select(pow((g + 0.055) / 1.055, vec3<f32>(2.4)), g / 12.92, g <= vec3<f32>(0.04045));
}

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    // Visible fraction of the sun box, the same at every vertex.
    @location(0) @interpolate(flat) visible: f32,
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
    out.visible = sun_box_visible_fraction();
    return out;
}

// Whether a scene-depth value lies at or past the sky layers. The opaque sky dome and sun disc
// write depth, so a tap shows sky when its surface is at least data.depth.w from the eye. That
// distance is the reversed-Z view depth (near / depth) times the ray's length per unit of view
// depth. The comparison is cross-multiplied, so the cleared value 0 also counts as sky.
fn is_sky(depth: f32, ray_length: f32) -> bool {
    return depth * data.depth.w <= data.depth.z * ray_length;
}

// Share of the scene-depth samples at pixel `px` that show sky.
@if(!MULTISAMPLED_DEPTH)
fn sky_coverage(px: vec2<i32>, ray_length: f32) -> f32 {
    return select(0.0, 1.0, is_sky(textureLoad(scene_depth, px, 0), ray_length));
}

@if(MULTISAMPLED_DEPTH)
fn sky_coverage(px: vec2<i32>, ray_length: f32) -> f32 {
    let samples = i32(textureNumSamples(scene_depth));
    var sky = 0.0;
    for (var i = 0; i < samples; i = i + 1) {
        sky += select(0.0, 1.0, is_sky(textureLoad(scene_depth, px, i), ray_length));
    }
    return sky / f32(samples);
}

// The reference's flare scale: the share of an 80x45 box (at 720 rows, scaled with the
// viewport height) centred on the sun that shows sky. Off-screen taps count as hidden, so
// screen-edge clipping and occlusion form one fraction.
fn sun_box_visible_fraction() -> f32 {
    let size = data.sun.zw;
    let depth_size = vec2<i32>(textureDimensions(scene_depth));
    let sun_px = data.sun.xy * size;
    let half = SUN_BOX_HALF_PX * (size.y / SUN_BOX_REFERENCE_HEIGHT_PX);
    let cell = half * 2.0 / vec2<f32>(f32(SUN_BOX_COLUMNS), f32(SUN_BOX_ROWS));
    var visible = 0.0;
    for (var row = 0u; row < SUN_BOX_ROWS; row = row + 1u) {
        for (var col = 0u; col < SUN_BOX_COLUMNS; col = col + 1u) {
            let px = sun_px - half + cell * (vec2<f32>(f32(col), f32(row)) + 0.5);
            if (all(px >= vec2<f32>(0.0)) && all(px < size)) {
                let ndc = vec2<f32>(px.x / size.x * 2.0 - 1.0, 1.0 - px.y / size.y * 2.0);
                let ray_length = length(vec3<f32>(ndc * data.ray_slope.xy, 1.0));
                let depth_px = min(vec2<i32>(px * data.depth.xy), depth_size - 1);
                visible += sky_coverage(depth_px, ray_length);
            }
        }
    }
    return visible / f32(SUN_BOX_COLUMNS * SUN_BOX_ROWS);
}

// The chain's summed stage output at screen position `uv`, as the reference stores it, scaled
// by the sun box's `visible` fraction.
fn flare_gamma(uv: vec2<f32>, visible: f32) -> vec3<f32> {
    let sun = data.sun.xy;
    let centre = vec2<f32>(0.5, 0.5);
    let factor = data.texture_factor;

    var col = vec3<f32>(0.0);

    // Each authored quad is anchored at sun*(1-offset) + opposite*offset along the
    // sun->screen-centre axis (opposite = sun + 2*to_centre) and keeps its own centre and
    // extent from the mesh.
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
    return col * visible;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let frame = textureLoad(scene, vec2<i32>(in.pos.xy), 0i);
    let uv = in.pos.xy / vec2<f32>(textureDimensions(scene));
    // The full-screen sun glare: whole display levels for the reference's visible count, which
    // runs 0 to 256 in steps of 4 (lens_flare.rs sun_box_count and sun_glare_level).
    let count = floor(clamp(in.visible, 0.0, 1.0) * 64.0) * 4.0;
    let glare = floor(data.glare.rgb * count) / 255.0;
    let added = flare_gamma(uv, in.visible) + glare;
    // The sum is formed on the stored (gamma) frame value and saturates as the 8-bit target
    // does. Only its linear difference is added back, so a pixel with nothing added, and any
    // HDR excess above 1, passes through unchanged.
    let behind = encode(clamp(frame.rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
    let lit = decode(min(behind + added, vec3<f32>(1.0)));
    return vec4<f32>(frame.rgb + lit - decode(behind), frame.a);
}
