import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings as view_bindings;

struct ActorSurface {
    diffuse: vec4<f32>,
    emissive: vec4<f32>,
    lights: array<vec4<f32>, 4>,
    // How much of the highlight shows, then the texture coordinate that picks its column.
    highlight: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> surface: ActorSurface;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var surface_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var surface_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var highlight_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var highlight_sampler: sampler;

fn decode_srgb(stored: vec3<f32>) -> vec3<f32> {
    return select(pow((stored + 0.055) / 1.055, vec3<f32>(2.4)), stored / 12.92, stored <= vec3<f32>(0.04045));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(surface_texture, surface_sampler, in.uv);
    if (texel.a < surface.diffuse.w) {
        discard;
    }
    let view_from_world = view_bindings::view.view_from_world;
    let normal = normalize((view_from_world * vec4<f32>(in.world_normal, 0.0)).xyz);
    var light = 0.0;
    for (var i = 0u; i < 4u; i++) {
        light += surface.lights[i].w * max(dot(normal, surface.lights[i].xyz), 0.0);
    }
    // The product is in the file's bytes; the target encodes linear light.
    let shade = saturate(surface.diffuse.rgb * light + surface.emissive.rgb);
    let strand = (view_from_world * vec4<f32>(in.world_tangent.xyz, 0.0)).xyz;
    let sight = normalize((view_from_world * in.world_position).xyz);
    let key = surface.lights[0].xyz;
    let place = vec2<f32>(dot(surface.highlight.yz, in.uv), dot(sight - key, strand));
    let shine = textureSample(highlight_texture, highlight_sampler, place).rgb
        * surface.highlight.x * max(dot(normal, key), 0.0);
    return vec4<f32>(decode_srgb(saturate(texel.rgb * shade + shine)), 1.0);
}
