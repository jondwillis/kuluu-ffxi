//! Bevy 0.20.0's `volumetric_fog.wesl` (bevy_pbr, MIT OR Apache-2.0), changed to
//! march once for each directional light that gives light. Bevy also marches for
//! dark ones and then once more for volumetric point and spot lights. Kuluu has
//! none of those: only the sun and the moon carry `VolumetricLight`.
//!
//! The four pixels of each 2x2 quad share the steps of one march. Each takes every
//! fourth step from its own first step, and `quad_mean` then joins the parts. The
//! quad reads the parts through derivatives, so `fragment` returns only at its end.
//!
//! A postprocessing shader that implements volumetric fog via raymarching and
//! sampling directional light shadow maps.
//!
//! The overall approach is a combination of the volumetric rendering in [1] and
//! the shadow map raymarching in [2]. First, we raytrace the AABB of the fog
//! volume in order to determine how long our ray is. Then we do a raymarch, with
//! physically-based calculations at each step to determine how much light was
//! absorbed, scattered out, and scattered in. To determine in-scattering, we
//! sample the shadow map for the light to determine whether the point was in
//! shadow or not.
//!
//! [1]: https://www.scratchapixel.com/lessons/3d-basic-rendering/volume-rendering-for-developers/intro-volume-rendering.html
//!
//! [2]: http://www.alexandre-pestana.com/volumetric-lights/

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import package::atmosphere::{
    functions::{calculate_visible_sun_ratio, clamp_to_surface},
    bruneton_functions::transmittance_lut_r_mu_to_uv,
};
import package::render::mesh_functions::{get_world_from_local, mesh_position_local_to_clip};
import package::render::mesh_view_bindings::{
    globals, lights, view,
    atmosphere, atmosphere_transmittance_texture, atmosphere_transmittance_sampler
};
import package::render::mesh_view_types::{
    DIRECTIONAL_LIGHT_FLAGS_VOLUMETRIC_BIT,
};
import package::render::shadow_sampling::{
    sample_shadow_map_hardware,
};
import package::render::utils::interleaved_gradient_noise;
import package::render::view_transformations::{
    depth_ndc_to_view_z,
    frag_coord_to_ndc,
    position_ndc_to_view,
    position_ndc_to_world,
    position_view_to_world
};
import bevy_render::maths::orthonormalize;

/// The GPU version of [`VolumetricFog`]. See the comments in
/// `volumetric_fog/mod.rs` for descriptions of the fields here.
struct VolumetricFog {
    clip_from_local: mat4x4<f32>,
    uvw_from_world: mat4x4<f32>,
    far_planes: array<vec4<f32>, 6>,
    fog_color: vec3<f32>,
    light_tint: vec3<f32>,
    ambient_color: vec3<f32>,
    ambient_intensity: f32,
    step_count: u32,
    bounding_radius: f32,
    absorption: f32,
    scattering: f32,
    density_factor: f32,
    density_texture_offset: vec3<f32>,
    scattering_asymmetry: f32,
    light_intensity: f32,
    jitter_strength: f32,
}

@group(1) @binding(0) var<uniform> volumetric_fog: VolumetricFog;

@if(MULTISAMPLED)
@group(1) @binding(1) var depth_texture: texture_depth_multisampled_2d;
@else
@group(1) @binding(1) var depth_texture: texture_depth_2d;

@if(DENSITY_TEXTURE) {
@group(1) @binding(2) var density_texture: texture_3d<f32>;
@group(1) @binding(3) var density_sampler: sampler;
}

/// 1 / (4π)
const FRAC_4_PI: f32 = 0.07957747154594767;

/// The pixels that share one march.
const QUAD_PIXELS: u32 = 4u;

/// The largest difference in ray length, as a fraction of this pixel's ray, at which
/// a quad neighbor still counts. It keeps fog from crossing a silhouette.
const QUAD_RAY_TOLERANCE: f32 = 0.25;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
}

@vertex
fn vertex(vertex: Vertex) -> @builtin(position) vec4<f32> {
    return volumetric_fog.clip_from_local * vec4<f32>(vertex.position, 1.0);
}

/// The common Henyey-Greenstein asymmetric phase function [1] [2].
///
/// This determines how much light goes toward the viewer as opposed to away from
/// the viewer. From a visual point of view, it controls how the light shafts
/// appear and disappear as the camera looks at the light source.
///
/// [1]: https://www.scratchapixel.com/lessons/3d-basic-rendering/volume-rendering-for-developers/ray-marching-get-it-right.html
///
/// [2]: https://www.pbr-book.org/4ed/Volume_Scattering/Phase_Functions#TheHenyeyndashGreensteinPhaseFunction
fn henyey_greenstein(neg_LdotV: f32) -> f32 {
    let g = volumetric_fog.scattering_asymmetry;
    let denom = 1.0 + g * g - 2.0 * g * neg_LdotV;
    return FRAC_4_PI * (1.0 - g * g) / (denom * sqrt(denom));
}

/// The mean of `value` over the quad pixels whose rays are about as long as this one.
/// `side` points from this pixel to its horizontal and vertical neighbors.
fn quad_mean(value: vec4<f32>, ray_length: f32, side: vec2<f32>) -> vec4<f32> {
    let across = value + side.x * dpdxFine(value);
    let down = value + side.y * dpdyFine(value);
    let diagonal = across + side.y * dpdyFine(across);
    let length_across = ray_length + side.x * dpdxFine(ray_length);
    let length_down = ray_length + side.y * dpdyFine(ray_length);
    let length_diagonal = length_across + side.y * dpdyFine(length_across);
    let gap = abs(vec3<f32>(length_across, length_down, length_diagonal) - vec3<f32>(ray_length));
    let limit = vec3<f32>(QUAD_RAY_TOLERANCE * max(ray_length, 1.0));
    let w = select(vec3<f32>(0.0), vec3<f32>(1.0), gap <= limit);
    return (value + across * w.x + down * w.y + diagonal * w.z) / (1.0 + w.x + w.y + w.z);
}

@if(ATMOSPHERE)
fn sample_transmittance_lut(r: f32, mu: f32) -> vec3<f32> {
    let uv = transmittance_lut_r_mu_to_uv(atmosphere, r, mu);
    return textureSampleLevel(
        atmosphere_transmittance_texture,
        atmosphere_transmittance_sampler, uv, 0.0).rgb;
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    // Unpack the `volumetric_fog` settings.
    let uvw_from_world = volumetric_fog.uvw_from_world;
    let fog_color = volumetric_fog.fog_color;
    let ambient_color = volumetric_fog.ambient_color;
    let ambient_intensity = volumetric_fog.ambient_intensity;
    // A whole number of steps for each quad pixel.
    let step_count = (max(volumetric_fog.step_count, 1u) + QUAD_PIXELS - 1u) / QUAD_PIXELS * QUAD_PIXELS;
    let bounding_radius = volumetric_fog.bounding_radius;
    let absorption = volumetric_fog.absorption;
    let scattering = volumetric_fog.scattering;
    let density_factor = volumetric_fog.density_factor;
    let density_texture_offset = volumetric_fog.density_texture_offset;
    let light_tint = volumetric_fog.light_tint;
    let light_intensity = volumetric_fog.light_intensity;
    let jitter_strength = volumetric_fog.jitter_strength;

    // Unpack the view.
    let exposure = view.exposure;

    // Sample the depth to put an upper bound on the length of the ray (as we
    // shouldn't trace through solid objects). If this is multisample, just use
    // sample 0; this is approximate but good enough. A quad at the edge of the
    // target has helper pixels outside it, which take the depth at the edge.
    let frag_coord = position;
    let last_texel = vec2<i32>(textureDimensions(depth_texture)) - vec2<i32>(1);
    let ndc_end_depth_from_buffer =
        textureLoad(depth_texture, min(vec2<i32>(frag_coord.xy), last_texel), 0);
    let view_end_depth_from_buffer = -position_ndc_to_view(
        frag_coord_to_ndc(vec4(position.xy, ndc_end_depth_from_buffer, 1.0))).z;

    // Calculate the start position of the ray. Since we're only rendering front
    // faces of the AABB, this is the current fragment's depth.
    let view_start_pos = position_ndc_to_view(frag_coord_to_ndc(frag_coord));

    // Calculate the end position of the ray. This requires us to raytrace the
    // back faces of the AABB to find the one that our ray intersects.
    var end_depth_view = 0.0;
    for (var plane_index = 0; plane_index < 6; plane_index += 1) {
        let plane = volumetric_fog.far_planes[plane_index];
        let other_plane_a = volumetric_fog.far_planes[(plane_index + 1) % 6];
        let other_plane_b = volumetric_fog.far_planes[(plane_index + 2) % 6];
        let other_plane_c = volumetric_fog.far_planes[(plane_index + 3) % 6];
        let other_plane_d = volumetric_fog.far_planes[(plane_index + 4) % 6];
        let other_plane_e = volumetric_fog.far_planes[(plane_index + 5) % 6];

        // Calculate the intersection of the ray and the plane. The ray must
        // intersect in front of us (t > 0).
        let t = -plane.w / dot(plane.xyz, view_start_pos.xyz);
        if (t < 0.0) {
            continue;
        }
        let hit_pos = view_start_pos.xyz * t;

        // The intersection point must be in front of the other backfaces.
        // If those tests pass, we found our backface.
        if (dot(vec4(hit_pos, 1.0), other_plane_a) >= 0.0 &&
            dot(vec4(hit_pos, 1.0), other_plane_b) >= 0.0 &&
            dot(vec4(hit_pos, 1.0), other_plane_c) >= 0.0 &&
            dot(vec4(hit_pos, 1.0), other_plane_d) >= 0.0 &&
            dot(vec4(hit_pos, 1.0), other_plane_e) >= 0.0)
        {
            end_depth_view = -hit_pos.z;
            break;
        }
    }

    // Starting at the end depth, which we got above, figure out how long the
    // ray we want to trace is and the length of each increment.
    end_depth_view = min(end_depth_view, view_end_depth_from_buffer);

    // We assume world and view have the same scale here.
    let start_depth_view = -depth_ndc_to_view_z(frag_coord.z);

    let ray_length_view = max(0.0, end_depth_view - start_depth_view);
    // If the end is behind the start of the first opaque pixel, then we know it
    // is occluded. It takes no steps, but its quad still reads its derivatives.
    let covered = ray_length_view > 0.0;
    let inv_step_count = 1.0 / f32(step_count);
    let step_size_world = ray_length_view * inv_step_count;

    let directional_light_count = lights.n_directional_lights;

    // Calculate the ray origin (`Ro`) and the ray direction (`Rd`) in NDC,
    // view, and world coordinates.
    let Rd_ndc = vec3(frag_coord_to_ndc(position).xy, 1.0);
    let Rd_view = normalize(position_ndc_to_view(Rd_ndc));
    var Ro_world = position_view_to_world(view_start_pos.xyz);
    let Rd_world = normalize(position_ndc_to_world(Rd_ndc) - view.world_position);

    // Offset by jitter.
    let jitter = interleaved_gradient_noise(position.xy, globals.frame_count) * jitter_strength;
    Ro_world += Rd_world * jitter;

    // Use Beer's law [1] [2] to calculate the maximum amount of light that each
    // directional light could contribute, and modulate that value by the light
    // tint and fog color. (The actual value will in turn be modulated by the
    // phase according to the Henyey-Greenstein formula.)
    //
    // [1]: https://www.scratchapixel.com/lessons/3d-basic-rendering/volume-rendering-for-developers/intro-volume-rendering.html
    //
    // [2]: https://en.wikipedia.org/wiki/Beer%E2%80%93Lambert_law

    let sigma = absorption + scattering;

    // Use Beer's law again to accumulate the ambient light all along the path.
    let ambient = exp(-ray_length_view * sigma) * ambient_color * ambient_intensity;

    // This pixel's share of the march, and where its quad neighbors are.
    let quad_pixel = vec2<u32>(position.xy) & vec2<u32>(1u);
    let first_step = quad_pixel.x + 2u * quad_pixel.y;
    let end_step = select(0u, step_count, covered);
    let side = vec2<f32>(1.0) - 2.0 * vec2<f32>(quad_pixel);

    var scattered = vec3<f32>(0.0);
    // Every march along the ray ends with the same optical depth, so each light
    // starts it again and any one of them gives the background's alpha.
    var optical_depth = 0.0;
    var marched = false;

    // If we have a density texture, transform to its local space.
    @if(DENSITY_TEXTURE)
    let Ro_uvw = (uvw_from_world * vec4(Ro_world, 1.0)).xyz;
    @if(DENSITY_TEXTURE)
    let Rd_step_uvw = mat3x3(uvw_from_world[0].xyz, uvw_from_world[1].xyz, uvw_from_world[2].xyz) *
        (Rd_world * step_size_world);

    for (var light_index = 0u; light_index < directional_light_count; light_index += 1u) {
        // Volumetric lights are all sorted first, so the first time we come to
        // a non-volumetric light, we know we've seen them all.
        let light = &lights.directional_lights[light_index];
        if (((*light).flags & DIRECTIONAL_LIGHT_FLAGS_VOLUMETRIC_BIT) == 0) {
            break;
        }
        // The sun by night and the moon by day add nothing.
        if (all((*light).color.rgb == vec3(0.0)) || (*light).num_cascades == 0u) {
            continue;
        }
        marched = true;

        let L = (*light).direction_to_light.xyz;

        // Offset the depth value by the bias.
        let shadow_origin = vec4<f32>(Ro_world + (*light).shadow_depth_bias * L, 1.0);

        // Compute phase, which determines the fraction of light that's
        // scattered toward the camera instead of away from it.
        let neg_LdotV = dot(normalize(L), Rd_world);
        let phase = henyey_greenstein(neg_LdotV);

        // Each step stands for the whole quad's steps.
        let light_per_density = (*light).color.rgb * phase * fog_color * light_tint *
            scattering * step_size_world * f32(QUAD_PIXELS) * light_intensity * exposure;

        // Directional cascades are orthographic, so the ray stays a straight
        // line in clip space and w stays 1.
        var cascade = 0u;
        var far_bound = (*light).cascades[0].far_bound;
        var clip_origin = ((*light).cascades[0].clip_from_world * shadow_origin).xyz;
        var clip_dir = ((*light).cascades[0].clip_from_world * vec4<f32>(Rd_world, 0.0)).xyz;

        // Start raymarching. A sample's density also covers the steps that the
        // other quad pixels take between it and this pixel's previous sample.
        optical_depth = 0.0;
        var last_density = 0.0;
        var covered_steps = f32(first_step + 1u);
        for (var step = first_step; step < end_step; step += QUAD_PIXELS) {
            // Calculate where we are in the ray.
            let t = f32(step) * step_size_world;

            var density = density_factor;
            // Take the density texture into account, if there is one.
            //
            // The uvs should never go outside the (0, 0, 0) to (1, 1, 1) box,
            // but sometimes due to floating point error they can. Handle this
            // case.
            @if(DENSITY_TEXTURE)
            let P_uvw = Ro_uvw + Rd_step_uvw * f32(step);
            @if(DENSITY_TEXTURE)
            if (all(P_uvw >= vec3(0.0)) && all(P_uvw <= vec3(1.0))) {
                density *= textureSampleLevel(density_texture, density_sampler, P_uvw + density_texture_offset, 0.0).r;
            } else {
                density = 0.0;
            }

            // Process absorption (amount of light absorbed by the fog) and
            // out-scattering (amount of light the fog scattered away).
            optical_depth += density * covered_steps * step_size_world * sigma;
            covered_steps = f32(QUAD_PIXELS);
            last_density = density;

            // The ray only goes away from the camera, so the cascade only goes
            // up. Past the last far bound, the last cascade's box still decides.
            let depth_view = -(view_start_pos.z + Rd_view.z * t);
            let loaded_cascade = cascade;
            while (cascade + 1u < (*light).num_cascades && depth_view >= far_bound) {
                cascade += 1u;
                far_bound = (*light).cascades[cascade].far_bound;
            }
            if (cascade != loaded_cascade) {
                clip_origin = ((*light).cascades[cascade].clip_from_world * shadow_origin).xyz;
                clip_dir = ((*light).cascades[cascade].clip_from_world * vec4<f32>(Rd_world, 0.0)).xyz;
            }

            // Compute in-scattering (amount of light other fog particles
            // scattered into this ray). Outside the shadow map entirely, there
            // is none.
            let shadow_ndc = clip_origin + clip_dir * t;
            if (all(abs(shadow_ndc.xy) <= vec2<f32>(1.0)) && shadow_ndc.z >= 0.0 && shadow_ndc.z <= 1.0) {
                let shadow_uv = shadow_ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
                let array_index = i32((*light).depth_texture_base_index + cascade);
                let light_visibility = sample_shadow_map_hardware(shadow_uv, shadow_ndc.z, array_index);

                // The exponent joins the attenuation toward the light with that
                // toward the camera.
                var sample_light = light_per_density * density * light_visibility *
                    exp(-density * bounding_radius * sigma - optical_depth);

@if(ATMOSPHERE) {
                // attenuate by atmospheric scattering
                let P = shadow_origin.xyz + Rd_world * t;
                let P_as = (atmosphere.world_to_atmosphere * vec4(P, 1.0)).xyz;
                let P_clamped = clamp_to_surface(atmosphere, P_as);
                let r = length(P_clamped);
                let local_up = normalize(P_clamped);
                let mu_light = dot(L, local_up);

                let transmittance = sample_transmittance_lut(r, mu_light);
                let sun_visibility = calculate_visible_sun_ratio(atmosphere, r, mu_light, (*light).sun_disk_angular_size);
                sample_light *= transmittance * sun_visibility;
}

                // Accumulate the light.
                scattered += sample_light;
            }
        }
        // The last sample also stands for the steps after it.
        optical_depth += last_density * f32(QUAD_PIXELS - 1u - first_step) * step_size_world * sigma;
    }

    // With no lit body, only the density along the ray remains to be summed.
    if (!marched) {
        var last_density = 0.0;
        var covered_steps = f32(first_step + 1u);
        for (var step = first_step; step < end_step; step += QUAD_PIXELS) {
            var density = density_factor;
            @if(DENSITY_TEXTURE)
            let P_uvw = Ro_uvw + Rd_step_uvw * f32(step);
            @if(DENSITY_TEXTURE)
            if (all(P_uvw >= vec3(0.0)) && all(P_uvw <= vec3(1.0))) {
                density *= textureSampleLevel(density_texture, density_sampler, P_uvw + density_texture_offset, 0.0).r;
            } else {
                density = 0.0;
            }
            optical_depth += density * covered_steps * step_size_world * sigma;
            covered_steps = f32(QUAD_PIXELS);
            last_density = density;
        }
        optical_depth += last_density * f32(QUAD_PIXELS - 1u - first_step) * step_size_world * sigma;
    }

    // We're done! Return the color with alpha so it can be blended onto the
    // render target. The ambient light needs no march, so each pixel keeps its own.
    let share = select(vec4<f32>(0.0), vec4<f32>(scattered, 1.0 - exp(-optical_depth)), covered);
    let haze = quad_mean(share, ray_length_view, side);
    return select(vec4<f32>(0.0), vec4<f32>(haze.rgb + ambient, haze.a), covered);
}
