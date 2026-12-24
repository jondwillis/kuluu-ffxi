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

// Rec.709 luma weights.
const LUMA_WEIGHTS: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

// The blends below pass what an earlier layer added to the dome through one linear factor, but
// a gamma mix has no single factor. They take the one that is exact for a lift of
// `BACKDROP_LIFT`: a tangent at the dome let bright stars through clouds nearly undimmed.
const BACKDROP_LIFT: f32 = 0.4;
// Keeps the secant's divisor off zero at a white dome.
const BACKDROP_LIFT_MIN: f32 = 0.05;

fn lit_backdrop(behind: vec3<f32>) -> vec3<f32> {
    return behind + clamp(vec3<f32>(1.0) - behind, vec3<f32>(BACKDROP_LIFT_MIN), vec3<f32>(BACKDROP_LIFT));
}

// One factor for all channels, weighted by luma.
fn secant_keep(out_step: vec3<f32>, backdrop_step: vec3<f32>) -> f32 {
    return clamp(dot(out_step / backdrop_step, LUMA_WEIGHTS), 0.0, 1.0);
}

// A sky-pass layer blending SRCALPHA/INVSRCALPHA into the reference's non-sRGB target mixes
// gamma values; a mix of linear values lifts the sky where the layer darkens it. The mix is
// formed against the dome behind the fragment and returned premultiplied, for a One /
// OneMinusSrcAlpha blend. Over the bare dome the result is exact. A star or an additive layer
// behind passes through on the secant to `lit_backdrop`. `gamma_rgb` is the stage output as
// retail stores it.
fn sky_layer_blend(sky: SkyBackdrop, ray: vec3<f32>, gamma_rgb: vec3<f32>, alpha: f32) -> vec4<f32> {
    let behind = sky_backdrop(sky, ray);
    let mixed = mix(behind, gamma_rgb, alpha);
    let lit = lit_backdrop(behind);
    let keep = secant_keep(decode(mix(lit, gamma_rgb, alpha)) - decode(mixed), decode(lit) - decode(behind));
    return vec4<f32>(decode(mixed) - keep * decode(behind), 1.0 - keep);
}

// A sky-pass layer blending SRCALPHA/ONE with a reverse subtract takes its gamma-encoded
// stage output away from the frame. The difference is formed against the dome behind the
// fragment and returned premultiplied, for a One / OneMinusSrcAlpha blend. Over the bare dome
// the result is exact. A star or an additive layer behind passes through on the secant to
// `lit_backdrop`.
fn sky_layer_subtract(sky: SkyBackdrop, ray: vec3<f32>, gamma_rgb: vec3<f32>, alpha: f32) -> vec4<f32> {
    let behind = sky_backdrop(sky, ray);
    let taken = gamma_rgb * alpha;
    let left = decode(max(behind - taken, vec3<f32>(0.0)));
    let lit = lit_backdrop(behind);
    let keep = secant_keep(decode(max(lit - taken, vec3<f32>(0.0))) - left, decode(lit) - decode(behind));
    return vec4<f32>(left - keep * decode(behind), 1.0 - keep);
}
