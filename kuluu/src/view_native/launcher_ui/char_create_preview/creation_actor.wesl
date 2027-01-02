import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings as view_bindings;

struct ActorSurface {
    diffuse: vec4<f32>,
    emissive: vec4<f32>,
    lights: array<vec4<f32>, 4>,
    // How much of the highlight shows, then the texture coordinate that picks its column.
    highlight: vec4<f32>,
    // How much of the reflection shows, how far its coordinate spreads, its
    // least share of the texture alpha, and 1 for world axes or 0 for the key light's.
    reflection: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> surface: ActorSurface;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var surface_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var surface_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var gloss_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var gloss_sampler: sampler;

fn decode_srgb(stored: vec3<f32>) -> vec3<f32> {
    return select(pow((stored + 0.055) / 1.055, vec3<f32>(2.4)), stored / 12.92, stored <= vec3<f32>(0.04045));
}

// Where the mirrored sight line meets the reflection map, and in z whether it shows there.
fn reflected(in: VertexOutput) -> vec3<f32> {
    let sight = normalize(in.world_position.xyz - view_bindings::view.world_position);
    let mirrored = reflect(sight, normalize(in.world_normal));
    if (surface.reflection.w > 0.5) {
        return vec3<f32>((mirrored.xy * surface.reflection.y + 1.0) * 0.5, 1.0);
    }
    let seen = (view_bindings::view.view_from_world * vec4<f32>(mirrored, 0.0)).xyz;
    // The maps are round, so the turn of the axes about the key light is free.
    let key = normalize(surface.lights[0].xyz);
    let across = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), key));
    let place = vec2<f32>(dot(seen, across), dot(seen, cross(key, across)));
    return vec3<f32>((place * surface.reflection.y + 1.0) * 0.5, step(0.0, dot(seen, key)));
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
    let shine = textureSample(gloss_texture, gloss_sampler, place).rgb
        * surface.highlight.x * max(dot(normal, key), 0.0);
    let mirror = reflected(in);
    let sheen = textureSample(gloss_texture, gloss_sampler, mirror.xy).rgb
        * surface.reflection.x * mirror.z * max(texel.a, surface.reflection.z);
    return vec4<f32>(decode_srgb(saturate(texel.rgb * shade + shine + sheen)), 1.0);
}
