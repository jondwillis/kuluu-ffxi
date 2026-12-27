import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings as view_bindings;

struct ActorSurface {
    diffuse: vec4<f32>,
    emissive: vec4<f32>,
    lights: array<vec4<f32>, 4>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> surface: ActorSurface;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var surface_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var surface_sampler: sampler;

fn decode_srgb(stored: vec3<f32>) -> vec3<f32> {
    return select(pow((stored + 0.055) / 1.055, vec3<f32>(2.4)), stored / 12.92, stored <= vec3<f32>(0.04045));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(surface_texture, surface_sampler, in.uv);
    if (texel.a < surface.diffuse.w) {
        discard;
    }
    let normal = normalize((view_bindings::view.view_from_world * vec4<f32>(in.world_normal, 0.0)).xyz);
    var light = 0.0;
    for (var i = 0u; i < 4u; i++) {
        light += surface.lights[i].w * max(dot(normal, surface.lights[i].xyz), 0.0);
    }
    // The product is in the file's bytes; the target encodes linear light.
    let shade = saturate(surface.diffuse.rgb * light + surface.emissive.rgb);
    return vec4<f32>(decode_srgb(texel.rgb * shade), 1.0);
}
