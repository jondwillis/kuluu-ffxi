// Mirror of `SkyBackdrop` (skybox.rs): the dome's ring colours, gamma-encoded, and their
// polar-angle fractions. Zero before a weather record loads.
struct SkyBackdrop {
    colors: array<vec4<f32>, 8>,
    altitudes_packed: array<vec4<f32>, 2>,
};

fn encode(l: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055, l * 12.92, l <= vec3<f32>(0.0031308));
}

fn decode(g: vec3<f32>) -> vec3<f32> {
    return select(pow((g + 0.055) / 1.055, vec3<f32>(2.4)), g / 12.92, g <= vec3<f32>(0.04045));
}

// The gamma-encoded dome colour behind a view ray, by skybox.wesl's own ring lookup.
fn sky_backdrop(sky: SkyBackdrop, ray: vec3<f32>) -> vec3<f32> {
    var rings = sky;
    // skybox.wesl's polar-angle fraction, with retail's truncated pi/2.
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

// A sky-pass layer blending SRCALPHA/ONE into the reference's non-sRGB target adds a
// gamma-encoded amount; added to Bevy's linear frame as is, it lifts a dark night sky several
// times too far. The sum is formed in gamma against the dome behind the fragment, and only its
// linear difference is returned, with the zero alpha Bevy's premultiplied Add mode expects.
fn sky_layer_add(sky: SkyBackdrop, ray: vec3<f32>, linear_rgb: vec3<f32>, alpha: f32) -> vec4<f32> {
    let behind = sky_backdrop(sky, ray);
    let added = encode(linear_rgb) * alpha;
    return vec4<f32>(decode(min(behind + added, vec3<f32>(1.0))) - decode(behind), 0.0);
}
