// The additive screen colour (stage 0x72, cutscene.rs ScreenAdd). The reference
// adds the colour to the display-encoded frame and the sum saturates, so a
// falling colour holds full white until the darkest pixels leave the clamp.

struct Settings {
    color: vec4<f32>,
}
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(2) var<uniform> settings: Settings;

fn to_srgb(v: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - 0.055, 12.92 * v, v <= vec3<f32>(0.0031308));
}

fn to_linear(v: vec3<f32>) -> vec3<f32> {
    return select(pow((v + 0.055) / 1.055, vec3<f32>(2.4)), v / 12.92, v <= vec3<f32>(0.04045));
}

@fragment
fn fragment(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = textureLoad(scene, vec2<i32>(pixel.xy), 0);
    let encoded = to_srgb(clamp(texel.rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
    let sum = clamp(encoded + settings.color.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(to_linear(sum), texel.a);
}
