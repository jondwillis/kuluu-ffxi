// Mirror of `SkyBackdrop` (skybox.rs): the dome's ring colours, gamma-encoded, and their
// polar-angle fractions. Zero before a weather record loads.
struct SkyBackdrop {
    colors: array<vec4<f32>, 8>,
    altitudes_packed: array<vec4<f32>, 2>,
};

fn decode(g: vec3<f32>) -> vec3<f32> {
    return select(pow((g + 0.055) / 1.055, vec3<f32>(2.4)), g / 12.92, g <= vec3<f32>(0.04045));
}

// The gamma-encoded dome colour behind a view ray. The dome (skybox.wesl) and the additive
// sky layers share this lookup.
fn sky_backdrop(sky: SkyBackdrop, ray: vec3<f32>) -> vec3<f32> {
    var rings = sky;
    // Ring elevations are polar-angle fractions, not sines: the dome is a lathe with each ring
    // at angle = elevation * pi/2. A view ray's y is sin(angle), so the lookup inverts it, with
    // retail's truncated pi/2. Rays below the horizon clamp to the first ring.
    let altitude = asin(clamp(ray.y, 0.0, 1.0)) / 1.57075;
    var lo = 0u;
    for (var i = 1u; i < 8u; i = i + 1u) {
        if (rings.altitudes_packed[i / 4u][i % 4u] <= altitude) {
            lo = i;
        }
    }
    let hi = min(lo + 1u, 7u);
    let lo_alt = rings.altitudes_packed[lo / 4u][lo % 4u];
    let hi_alt = rings.altitudes_packed[hi / 4u][hi % 4u];
    let t = clamp((altitude - lo_alt) / max(hi_alt - lo_alt, 0.0001), 0.0, 1.0);
    return mix(rings.colors[lo].rgb, rings.colors[hi].rgb, t);
}

// A sky-pass layer blending SRCALPHA/ONE into the reference's non-sRGB target adds its
// gamma-encoded stage output; added to Bevy's linear frame as is, it lifts a dark night sky
// several times too far. The sum is formed in gamma against the dome behind the fragment, and
// only its linear difference is returned, with the zero alpha Bevy's premultiplied Add mode
// expects. `gamma_rgb` is the stage output as retail stores it, not a linear colour.
fn sky_layer_add(sky: SkyBackdrop, ray: vec3<f32>, gamma_rgb: vec3<f32>, alpha: f32) -> vec4<f32> {
    let behind = sky_backdrop(sky, ray);
    let added = gamma_rgb * alpha;
    return vec4<f32>(decode(min(behind + added, vec3<f32>(1.0))) - decode(behind), 0.0);
}

// d decode / d g: how far one gamma step moves the linear value at `g`.
fn decode_slope(g: vec3<f32>) -> vec3<f32> {
    return select(2.4 / 1.055 * pow((g + 0.055) / 1.055, vec3<f32>(1.4)), vec3<f32>(1.0 / 12.92), g <= vec3<f32>(0.04045));
}

// Rec.709 luma weights.
const LUMA_WEIGHTS: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

// A sky-pass layer blending SRCALPHA/INVSRCALPHA into the reference's non-sRGB target mixes
// gamma values; a mix of linear values lifts the sky where the layer darkens it. The mix is
// formed against the dome behind the fragment and returned premultiplied, for a One /
// OneMinusSrcAlpha blend. Over the bare dome the result is exact. A backdrop lifted by an
// earlier additive layer passes through on the mix's tangent, one factor for all channels
// (Rec.709 luma weights). `gamma_rgb` is the stage output as retail stores it.
fn sky_layer_blend(sky: SkyBackdrop, ray: vec3<f32>, gamma_rgb: vec3<f32>, alpha: f32) -> vec4<f32> {
    let behind = sky_backdrop(sky, ray);
    let mixed = mix(behind, gamma_rgb, alpha);
    let slopes = decode_slope(mixed) * (1.0 - alpha) / decode_slope(behind);
    let keep = clamp(dot(slopes, LUMA_WEIGHTS), 0.0, 1.0);
    return vec4<f32>(decode(mixed) - keep * decode(behind), 1.0 - keep);
}

// How far above the dome, in gamma, `sky_layer_subtract` takes the lit end of its secant.
const SUBTRACT_LIFT: f32 = 0.4;

// A sky-pass layer blending SRCALPHA/ONE with a reverse subtract takes its gamma-encoded
// stage output away from the frame. The difference is formed against the dome behind the
// fragment and returned premultiplied, for a One / OneMinusSrcAlpha blend. Over the bare dome
// the result is exact. A backdrop lifted by a star or an additive layer passes through on the
// secant to a backdrop `SUBTRACT_LIFT` brighter than the dome.
fn sky_layer_subtract(sky: SkyBackdrop, ray: vec3<f32>, gamma_rgb: vec3<f32>, alpha: f32) -> vec4<f32> {
    let behind = sky_backdrop(sky, ray);
    let taken = gamma_rgb * alpha;
    let left = decode(max(behind - taken, vec3<f32>(0.0)));
    let lifted = behind + SUBTRACT_LIFT;
    let slopes = (decode(max(lifted - taken, vec3<f32>(0.0))) - left) / (decode(lifted) - decode(behind));
    let keep = clamp(dot(slopes, LUMA_WEIGHTS), 0.0, 1.0);
    return vec4<f32>(left - keep * decode(behind), 1.0 - keep);
}
