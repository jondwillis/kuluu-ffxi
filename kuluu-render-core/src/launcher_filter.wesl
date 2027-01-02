// `mode`: 0 title, 1 roster, 2 no filter.
struct Filter {
    mode: u32,
}
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(2) var<uniform> settings: Filter;

fn to_srgb(v: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - 0.055, 12.92 * v, v <= vec3<f32>(0.0031308));
}

fn to_linear(v: vec3<f32>) -> vec3<f32> {
    return select(pow((v + 0.055) / 1.055, vec3<f32>(2.4)), v / 12.92, v <= vec3<f32>(0.04045));
}

@fragment
fn fragment(@builtin(position) pixel: vec4<f32>, @location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let backdrop = textureLoad(scene, vec2<i32>(pixel.xy), 0);
    if settings.mode == 2u {
        return backdrop;
    }
    let size = vec2<f32>(textureDimensions(scene));
    let design_height = select(720.0, 768.0, size.x / size.y <= 4.0 / 3.0);
    let viewport_size = vec2<f32>(design_height * size.x / size.y, design_height);
    let title_uv = (uv * viewport_size + vec2<f32>(15.5)) / (viewport_size + vec2<f32>(30.0));
    let diagonal = title_uv.x + title_uv.y;
    // The two triangles meet along the line connecting the upper-right and lower-left corners.
    let edge = vec2<f32>(64.0, 32.0);
    var tint_alpha = mix(vec2<f32>(127.0, 48.0), edge, min(diagonal, 1.0));
    tint_alpha = mix(tint_alpha, vec2<f32>(48.0, 24.0), max(diagonal - 1.0, 0.0));
    var stripe = (uv.y * design_height - 1.0) / 8.0;
    if settings.mode == 1u {
        let roster_y = (uv.y * 720.0 + 16.5) / 752.0;
        tint_alpha = mix(vec2<f32>(64.0, 16.0), vec2<f32>(127.0, 48.0), roster_y);
        stripe = uv.y * 720.0 / 4.0;
    }
    let texel = select(vec3<f32>(33.0, 24.0, 74.0), vec3<f32>(49.0, 48.0, 90.0), fract(stripe) < 0.5);
    let texture_tint = (tint_alpha.x + 1.0) * (2.0 / 255.0);
    let opacity = (1.5 * tint_alpha.y) / 255.0;
    let encoded = to_srgb(clamp(backdrop.rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
    return vec4<f32>(to_linear(mix(encoded, texel * (texture_tint / 255.0), opacity)), backdrop.a);
}
