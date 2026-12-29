//! Plugin owners for the graphics enhancement levers (docs/graphics-presets.md).
//!
//! Each lever in [`EnhancedLever`] draws something the reference does not. Its plugin
//! registers the systems that exist only for that enhancement and records itself in
//! [`EnhancedGraphicsOwners`]. Shared renderers, such as camera construction and the
//! shadow-caster stamps, read a lever through those owners. An unowned lever acts at
//! its reference value, and its menu row reads N/A.
//!
//! [`GraphicsSettings`] stays the stored preference. Omitting a plugin never rewrites
//! it, so a graphics.json written by an Enhanced build loads unchanged.
//!
//! Composition: [`EnhancedGraphicsPlugins`] is part of `ViewerPlugins` by default. A
//! Reference build omits it with `ViewerPlugins::reference()`. The runtime fidelity
//! axis still clamps the levers while the plugins are present.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

use super::settings::{
    apply_anti_aliasing_system, apply_bloom_system, apply_volumetric_fog_system,
    fit_bloom_to_view_system,
};
use kuluu_render_core::graphics_settings::GraphicsSettings;
pub use kuluu_render_core::graphics_settings::{
    register_owner, EnhancedGraphicsOwners, EnhancedLever, GraphicsLevers,
};
#[cfg(test)]
use kuluu_render_core::graphics_settings::{
    AaMode, CharacterRenderPath, DynamicLights, GraphicsField, TextureFiltering,
};

/// The graphics enhancement plugins outside the lighting and arrival groups. Disable a
/// member to remove its lever. `EnhancedLampFlickerPlugin`, `EnhancedPointShadowsPlugin`
/// and `EnhancedActorArrivalPlugin` belong to their feature groups and register their
/// levers the same way.
pub struct EnhancedGraphicsPlugins;

impl PluginGroup for EnhancedGraphicsPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(EnhancedAntiAliasingPlugin)
            .add(EnhancedNeuralUpliftPlugin)
            .add(EnhancedBloomPlugin)
            .add(EnhancedVolumetricFogPlugin)
            .add(EnhancedDepthOfFieldPlugin)
            .add(EnhancedCharacterShadowCastPlugin)
            .add(EnhancedZoneShadowCastPlugin)
            .add(EnhancedCharacterShadingPlugin)
            .add(EnhancedTextureFilteringPlugin)
            .add(EnhancedCharacterRenderPathPlugin)
    }
}

/// MSAA, TAA and DLSS. Owns the DLSS capability probe, so DLSS stays unsupported,
/// and its rows N/A, without this plugin. The camera respawn on an AA change stays
/// with the shared camera owner, `apply_anti_aliasing_system`, which also respawns
/// for volumetric fog.
pub struct EnhancedAntiAliasingPlugin;

impl Plugin for EnhancedAntiAliasingPlugin {
    fn build(&self, app: &mut App) {
        register_owner(app, EnhancedLever::AntiAliasing);
        #[cfg(all(not(target_arch = "wasm32"), feature = "dlss"))]
        app.add_systems(
            Update,
            super::dlss::update_dlss_availability_system.before(apply_anti_aliasing_system),
        );
    }
}

/// DLSS neural uplift. Registers the NR passes on builds that carry them.
pub struct EnhancedNeuralUpliftPlugin;

impl Plugin for EnhancedNeuralUpliftPlugin {
    fn build(&self, app: &mut App) {
        register_owner(app, EnhancedLever::NeuralUplift);
        // No-op without nvngx_dlssnr.dll (see graphics/dlss_nr.rs).
        #[cfg(all(target_os = "windows", feature = "enhanced-neural-uplift"))]
        super::dlss_nr::register(app);
    }
}

/// Camera bloom. Without this plugin the camera keeps its spawn-time zero-intensity
/// bloom, which adds nothing.
pub struct EnhancedBloomPlugin;

impl Plugin for EnhancedBloomPlugin {
    fn build(&self, app: &mut App) {
        register_owner(app, EnhancedLever::Bloom);
        app.add_systems(
            Update,
            apply_bloom_system
                .before(apply_anti_aliasing_system)
                .run_if(resource_changed::<GraphicsSettings>),
        );
        app.add_systems(
            Update,
            fit_bloom_to_view_system.after(apply_anti_aliasing_system),
        );
    }
}

/// Camera volumetric fog. The zone distance fog stays with the weather systems.
pub struct EnhancedVolumetricFogPlugin;

impl Plugin for EnhancedVolumetricFogPlugin {
    fn build(&self, app: &mut App) {
        register_owner(app, EnhancedLever::VolumetricFog);
        app.add_systems(
            Update,
            apply_volumetric_fog_system
                .before(apply_anti_aliasing_system)
                .run_if(resource_changed::<GraphicsSettings>),
        );
    }

    /// Bevy registers its own shader while the plugins build, so this one goes over it here.
    fn finish(&self, app: &mut App) {
        if let Some(embedded) = app
            .world()
            .get_resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>()
        {
            embedded.insert_asset(
                std::path::PathBuf::new(),
                std::path::Path::new(FOG_SHADER_PATH),
                include_bytes!("volumetric_fog.wesl").as_slice(),
            );
        }
    }
}

/// Where Bevy loads its volumetric fog shader from.
const FOG_SHADER_PATH: &str = "bevy_pbr/volumetric_fog/volumetric_fog.wesl";

/// Bokeh depth of field and its focus tracking.
pub struct EnhancedDepthOfFieldPlugin;

impl Plugin for EnhancedDepthOfFieldPlugin {
    fn build(&self, app: &mut App) {
        register_owner(app, EnhancedLever::DepthOfField);
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            (
                super::settings::apply_depth_of_field_system
                    .after(apply_anti_aliasing_system)
                    .run_if(resource_changed::<GraphicsSettings>),
                super::settings::update_depth_of_field_focus_system,
            ),
        );
    }
}

/// Sun shadow-map casting for actors. The shared caster stamp and the baseline
/// ground shadow read this lever through [`EnhancedGraphicsOwners`], so the
/// ground shadow stays the only character shadow while this plugin is absent.
pub struct EnhancedCharacterShadowCastPlugin;

impl Plugin for EnhancedCharacterShadowCastPlugin {
    fn build(&self, app: &mut App) {
        register_owner(app, EnhancedLever::CharacterShadowCast);
    }
}

/// Sun shadow-map casting for static zone placements. The zone loader stamps
/// `NotShadowCaster` on new placements while this lever is unowned or off. This
/// plugin toggles the stamp on existing placements when the setting changes.
pub struct EnhancedZoneShadowCastPlugin;

impl Plugin for EnhancedZoneShadowCastPlugin {
    fn build(&self, app: &mut App) {
        register_owner(app, EnhancedLever::ZoneShadowCast);
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(Update, crate::dat_mmb::apply_zone_shadow_cast);
    }
}

/// The "Realistic" character shading model in the actor lighting uniform.
pub struct EnhancedCharacterShadingPlugin;

impl Plugin for EnhancedCharacterShadingPlugin {
    fn build(&self, app: &mut App) {
        register_owner(app, EnhancedLever::RealisticShading);
    }
}

/// Mipmaps and anisotropic filtering. New textures read the lever when they load.
/// This plugin patches the zone texture pools when the setting changes.
pub struct EnhancedTextureFilteringPlugin;

impl Plugin for EnhancedTextureFilteringPlugin {
    fn build(&self, app: &mut App) {
        register_owner(app, EnhancedLever::TextureFiltering);
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            crate::dat_mmb::apply_texture_filtering_system
                .run_if(resource_changed::<GraphicsSettings>),
        );
    }
}

/// The Bevy standard character render path. The path systems stay in the viewer
/// core and read this lever, so the faithful path draws while this plugin is absent.
pub struct EnhancedCharacterRenderPathPlugin;

impl Plugin for EnhancedCharacterRenderPathPlugin {
    fn build(&self, app: &mut App) {
        register_owner(app, EnhancedLever::CharacterRenderPath);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The replacement keeps Bevy's bindings, so another Bevy version needs a new copy.
    #[test]
    fn the_fog_shader_was_copied_from_the_locked_bevy() {
        let lock = include_str!("../../../Cargo.lock");
        assert!(lock.contains("name = \"bevy_pbr\"\nversion = \"0.20.0\""));
    }

    #[test]
    fn the_fog_plugin_replaces_the_shader_that_bevy_registered() {
        use bevy::asset::io::embedded::EmbeddedAssetRegistry;
        let mut app = App::new();
        app.init_resource::<EmbeddedAssetRegistry>();
        EnhancedVolumetricFogPlugin.finish(&mut app);
        let registry = app.world().resource::<EmbeddedAssetRegistry>();
        let shader = registry
            .remove_asset(std::path::Path::new(FOG_SHADER_PATH))
            .expect("the shader is registered");
        assert_eq!(shader.value(), include_bytes!("volumetric_fog.wesl"));
    }

    const FOG_SHADER: &str = include_str!("volumetric_fog.wesl");
    const QUAD_PIXELS: u32 = 4;
    const QUAD_RAY_TOLERANCE: f32 = 0.25;

    /// The Bevy modules that the fog shader imports, reduced to the items it names.
    #[cfg(not(target_arch = "wasm32"))]
    const FOG_IMPORTS: [(&str, &str); 11] = [
        (
            "bevy_core_pipeline/fullscreen_vertex_shader",
            "struct FullscreenVertexOutput { @builtin(position) position: vec4<f32> }",
        ),
        (
            "bevy_render/maths",
            "fn orthonormalize(z: vec3<f32>) -> mat3x3<f32> { return mat3x3<f32>(z, z, z); }",
        ),
        (
            "bevy_pbr/atmosphere/types",
            "struct Atmosphere { inner_radius: f32, world_to_atmosphere: mat4x4<f32> }",
        ),
        (
            "bevy_pbr/atmosphere/functions",
            "import package::atmosphere::types::Atmosphere;
fn calculate_visible_sun_ratio(a: Atmosphere, r: f32, mu: f32, size: f32) -> f32 {
    return a.inner_radius * r * mu * size;
}
fn clamp_to_surface(a: Atmosphere, position: vec3<f32>) -> vec3<f32> {
    return position * a.inner_radius;
}",
        ),
        (
            "bevy_pbr/atmosphere/bruneton_functions",
            "import package::atmosphere::types::Atmosphere;
fn transmittance_lut_r_mu_to_uv(a: Atmosphere, r: f32, mu: f32) -> vec2<f32> {
    return vec2<f32>(r, mu) * a.inner_radius;
}",
        ),
        (
            "bevy_pbr/render/mesh_functions",
            "fn get_world_from_local(i: u32) -> mat4x4<f32> { return mat4x4<f32>(); }
fn mesh_position_local_to_clip(m: mat4x4<f32>, p: vec4<f32>) -> vec4<f32> { return m * p; }",
        ),
        (
            "bevy_pbr/render/mesh_view_types",
            "const DIRECTIONAL_LIGHT_FLAGS_VOLUMETRIC_BIT: u32 = 2u;
struct DirectionalCascade { clip_from_world: mat4x4<f32>, texel_size: f32, far_bound: f32 }
struct DirectionalLight {
    cascades: array<DirectionalCascade, 4>,
    color: vec4<f32>,
    direction_to_light: vec3<f32>,
    flags: u32,
    shadow_depth_bias: f32,
    num_cascades: u32,
    depth_texture_base_index: u32,
    sun_disk_angular_size: f32,
}
struct Lights { directional_lights: array<DirectionalLight, 10>, n_directional_lights: u32 }
struct Globals { frame_count: u32 }
struct View { world_position: vec3<f32>, exposure: f32 }",
        ),
        (
            "bevy_pbr/render/mesh_view_bindings",
            "import package::atmosphere::types::Atmosphere;
import package::render::mesh_view_types::{Globals, Lights, View};
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> lights: Lights;
@group(0) @binding(11) var<uniform> globals: Globals;
@group(0) @binding(31) var atmosphere_transmittance_texture: texture_2d<f32>;
@group(0) @binding(32) var atmosphere_transmittance_sampler: sampler;
@group(0) @binding(33) var<storage> atmosphere: Atmosphere;",
        ),
        (
            "bevy_pbr/render/shadow_sampling",
            "fn sample_shadow_map_hardware(uv: vec2<f32>, depth: f32, array_index: i32) -> f32 {
    return uv.x * uv.y * depth * f32(array_index);
}",
        ),
        (
            "bevy_pbr/render/utils",
            "fn interleaved_gradient_noise(pixel: vec2<f32>, frame: u32) -> f32 {
    return pixel.x * pixel.y * f32(frame);
}",
        ),
        (
            "bevy_pbr/render/view_transformations",
            "fn depth_ndc_to_view_z(depth: f32) -> f32 { return -depth; }
fn frag_coord_to_ndc(p: vec4<f32>) -> vec3<f32> { return p.xyz; }
fn position_ndc_to_view(p: vec3<f32>) -> vec3<f32> { return p; }
fn position_ndc_to_world(p: vec3<f32>) -> vec3<f32> { return p; }
fn position_view_to_world(p: vec3<f32>) -> vec3<f32> { return p; }",
        ),
    ];

    /// Compiles every variant through Bevy's shader cache and wgpu's validator. The
    /// imports are stand-ins, so this checks only the fog shader's own code.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn every_fog_shader_variant_validates() {
        use bevy::asset::{uuid::Uuid, AssetId};
        use bevy::shader::{Shader, ShaderCache, ShaderCacheSource, ShaderDefVal};
        use wgpu::naga;

        let id = |n: usize| -> AssetId<Shader> {
            AssetId::Uuid {
                uuid: Uuid::from_u128(n as u128 + 1),
            }
        };
        let mut cache: ShaderCache<String, ()> =
            ShaderCache::new((), |_, source, _| match source {
                ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
                ShaderCacheSource::SpirV(_) => panic!("the fog shader is not SPIR-V"),
            });
        for (n, (module, source)) in FOG_IMPORTS.into_iter().enumerate() {
            let path = format!("embedded://{module}.wesl");
            cache.set_shader(id(n), Shader::from_wesl(source, path));
        }
        let fog = id(FOG_IMPORTS.len());
        cache.set_shader(
            fog,
            Shader::from_wesl(FOG_SHADER, format!("embedded://{FOG_SHADER_PATH}")),
        );

        let names = ["MULTISAMPLED", "DENSITY_TEXTURE", "ATMOSPHERE"];
        for mask in 0..1usize << names.len() {
            let defs: Vec<ShaderDefVal> = names
                .into_iter()
                .enumerate()
                .map(|(bit, name)| ShaderDefVal::Bool(name.into(), mask & (1 << bit) != 0))
                .collect();
            let wgsl = cache
                .get(mask, fog, &defs)
                .unwrap_or_else(|error| panic!("{defs:?}: {error}"));
            let module = naga::front::wgsl::parse_str(&wgsl)
                .unwrap_or_else(|error| panic!("{defs:?}: {}", error.emit_to_string(&wgsl)));
            assert_eq!(module.entry_points.len(), 2, "{defs:?}");
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap_or_else(|error| panic!("{defs:?}: {error:?}"));
        }
    }

    /// Pins the shader statements that the CPU mirrors below repeat.
    #[test]
    fn the_fog_mirrors_match_the_shader() {
        for want in [
            "const QUAD_PIXELS: u32 = 4u;",
            "const QUAD_RAY_TOLERANCE: f32 = 0.25;",
            "let limit = vec3<f32>(QUAD_RAY_TOLERANCE * max(ray_length, 1.0));",
            "let first_step = quad_pixel.x + 2u * quad_pixel.y;",
            "let shadow_ndc = clip_origin + clip_dir * t;",
            "while (cascade + 1u < (*light).num_cascades && depth_view >= far_bound) {",
        ] {
            assert_eq!(FOG_SHADER.matches(want).count(), 1, "{want}");
        }
        // The lit march and the density-only march share one step plan.
        for want in [
            "var covered_steps = f32(first_step + 1u);",
            "for (var step = first_step; step < end_step; step += QUAD_PIXELS) {",
            "optical_depth += density * covered_steps * step_size_world * sigma;",
            "covered_steps = f32(QUAD_PIXELS);",
            "optical_depth += last_density * f32(QUAD_PIXELS - 1u - first_step) * step_size_world * sigma;",
        ] {
            assert_eq!(FOG_SHADER.matches(want).count(), 2, "{want}");
        }
    }

    /// An early exit would leave the rest of the quad with undefined derivatives.
    #[test]
    fn the_fog_fragment_returns_only_at_its_end() {
        let (_, body) = FOG_SHADER.split_once("fn fragment(").unwrap();
        let body = body.trim_end().strip_suffix("\n}").unwrap();
        assert_eq!(body.matches("return ").count(), 1);
        assert!(!body.contains("discard"));
        assert!(body
            .lines()
            .last()
            .unwrap()
            .trim_start()
            .starts_with("return "));
    }

    #[test]
    fn a_fog_quad_takes_every_step_once_and_each_pixel_covers_the_ray() {
        use kuluu_render_core::graphics_settings::FOG_STEP_SLOTS;
        for &step_count in FOG_STEP_SLOTS {
            assert_eq!(step_count.next_multiple_of(QUAD_PIXELS), step_count);
            let mut taken = Vec::new();
            for first_step in 0..QUAD_PIXELS {
                let mut covered = 0;
                let mut covered_steps = first_step + 1;
                for step in (first_step..step_count).step_by(QUAD_PIXELS as usize) {
                    taken.push(step);
                    covered += covered_steps;
                    covered_steps = QUAD_PIXELS;
                    assert_eq!(covered, step + 1);
                }
                assert_eq!(covered + QUAD_PIXELS - 1 - first_step, step_count);
            }
            taken.sort_unstable();
            assert_eq!(taken, (0..step_count).collect::<Vec<_>>());
        }
    }

    /// `quad_mean` for one pixel, on `(value, ray length)` pairs.
    fn quad_mean(own: (f32, f32), others: [(f32, f32); 3]) -> f32 {
        let limit = QUAD_RAY_TOLERANCE * own.1.max(1.0);
        let (sum, count) = others
            .into_iter()
            .filter(|other| (other.1 - own.1).abs() <= limit)
            .fold((own.0, 1.0), |(sum, count), other| {
                (sum + other.0, count + 1.0)
            });
        sum / count
    }

    #[test]
    fn a_fog_quad_averages_only_rays_of_about_one_length() {
        let near = [(2.0, 100.0), (3.0, 110.0), (6.0, 90.0)];
        assert_eq!(quad_mean((1.0, 100.0), near), 3.0);
        let edge = [(2.0, 100.0), (3.0, 110.0), (50.0, 1000.0)];
        assert_eq!(quad_mean((1.0, 100.0), edge), 2.0);
        // The far pixel of that quad keeps its own value.
        let far = [(1.0, 100.0), (2.0, 100.0), (3.0, 110.0)];
        assert_eq!(quad_mean((50.0, 1000.0), far), 50.0);
    }

    #[test]
    fn a_fog_ray_is_a_straight_line_in_a_cascade() {
        let light = Transform::from_xyz(30.0, 200.0, -40.0).looking_at(Vec3::ZERO, Vec3::Y);
        // An orthographic box of 600 x 600 x 1000 around the light, with depth from 0 to 1.
        let clip_from_light = Mat4::from_translation(Vec3::new(0.0, 0.0, 0.5))
            * Mat4::from_scale(Vec3::new(1.0 / 300.0, 1.0 / 300.0, 1.0 / 1000.0));
        let clip_from_world = clip_from_light * light.to_matrix().inverse();
        let origin = Vec3::new(12.0, 5.0, -8.0);
        let dir = Vec3::new(0.3, -0.1, 0.9).normalize();
        let clip_origin = (clip_from_world * origin.extend(1.0)).truncate();
        let clip_dir = (clip_from_world * dir.extend(0.0)).truncate();
        for t in [0.0, 1.5, 40.0, 250.0] {
            let full = clip_from_world * (origin + dir * t).extend(1.0);
            assert!((full.w - 1.0).abs() < 1e-6);
            let line = clip_origin + clip_dir * t;
            assert!(line.abs_diff_eq(full.truncate(), 1e-4), "{t}");
        }
    }

    #[test]
    fn the_rising_cascade_search_matches_the_full_search() {
        let far_bounds = [10.0f32, 60.0, 200.0, 700.0];
        // Bevy's `get_cascade_index`, held to the last cascade past its far bound.
        let full = |depth: f32| {
            far_bounds
                .iter()
                .position(|&bound| depth < bound)
                .unwrap_or(far_bounds.len() - 1)
        };
        for stride in [3.0f32, 31.0, 150.0] {
            let mut cascade = 0;
            for step in 0..32 {
                let depth = step as f32 * stride;
                while cascade + 1 < far_bounds.len() && depth >= far_bounds[cascade] {
                    cascade += 1;
                }
                assert_eq!(cascade, full(depth), "{depth}");
            }
        }
    }

    fn enhanced_settings() -> GraphicsSettings {
        GraphicsSettings {
            anti_aliasing: AaMode::Msaa4,
            neural_uplift: true,
            bloom_intensity: 0.3,
            volumetric_fog: true,
            depth_of_field: true,
            character_shadow_cast: true,
            zone_shadow_cast: true,
            realistic_character_lighting: true,
            enhanced_actor_arrival: true,
            texture_filtering: TextureFiltering::Aniso8x,
            character_render_path: CharacterRenderPath::BevyStandard,
            dynamic_lights: DynamicLights::Enhanced,
            ..GraphicsSettings::default()
        }
    }

    fn owners_of(app: &App) -> EnhancedGraphicsOwners {
        EnhancedGraphicsOwners::of(app.world().get_resource::<EnhancedGraphicsOwners>())
    }

    #[test]
    fn a_disabled_member_removes_only_its_lever() {
        let mut app = App::new();
        app.add_plugins(
            EnhancedGraphicsPlugins
                .build()
                .disable::<EnhancedBloomPlugin>(),
        );
        let owners = owners_of(&app);
        let mut full = App::new();
        full.add_plugins(EnhancedGraphicsPlugins);
        let full = owners_of(&full);
        assert!(!owners.owns(EnhancedLever::Bloom));
        for lever in EnhancedLever::ALL {
            if lever != EnhancedLever::Bloom {
                assert_eq!(owners.owns(lever), full.owns(lever), "{lever:?}");
            }
        }
    }

    #[test]
    fn unowned_levers_act_at_their_reference_value() {
        let stored = enhanced_settings();
        let none = EnhancedGraphicsOwners::default();
        let effective = none.effective(&stored);
        assert_eq!(effective.anti_aliasing, AaMode::Off);
        assert!(!effective.neural_uplift);
        assert_eq!(effective.bloom_intensity, 0.0);
        assert!(!effective.volumetric_fog);
        assert!(!effective.depth_of_field);
        assert!(!none.character_shadow_cast(&stored));
        assert!(!none.zone_shadow_cast(&stored));
        assert!(!none.realistic_shading(&stored));
        assert!(!none.volumetric_fog(&stored));
        assert!(!effective.enhanced_actor_arrival);
        assert_eq!(effective.dynamic_lights, DynamicLights::Vanilla);
        assert!(!none.point_shadows(&stored));
        assert_eq!(effective.texture_filtering, TextureFiltering::Vanilla);
        assert_eq!(none.texture_filtering(&stored), TextureFiltering::Vanilla);
        assert_eq!(
            effective.character_render_path,
            CharacterRenderPath::FfxiFaithful
        );
        assert_eq!(
            none.character_path(&stored),
            CharacterRenderPath::FfxiFaithful
        );
        // The stored preference is unchanged, so a later Enhanced build reads it.
        assert_eq!(stored.anti_aliasing, AaMode::Msaa4);

        let all = EnhancedGraphicsOwners::all();
        assert_eq!(all.effective(&stored).anti_aliasing, AaMode::Msaa4);
        assert!(all.character_shadow_cast(&stored));
        assert_eq!(all.texture_filtering(&stored), TextureFiltering::Aniso8x);
    }

    #[test]
    fn dynamic_lights_skips_lamps_and_shadows_while_point_shadows_are_unowned() {
        let none = EnhancedGraphicsOwners::default();
        let mut settings = GraphicsSettings {
            dynamic_lights: DynamicLights::Enhanced,
            ..GraphicsSettings::default()
        };
        // The stored Lamps + Shadows draws, and reads, as Lamps.
        let lamps = GraphicsSettings {
            dynamic_lights: DynamicLights::Vanilla,
            ..settings.clone()
        };
        assert_eq!(
            none.value_label(&settings, GraphicsField::DynamicLights),
            lamps.value_label(GraphicsField::DynamicLights)
        );
        for delta in [1, -1] {
            for _ in 0..6 {
                none.cycle(&mut settings, GraphicsField::DynamicLights, delta);
                assert_ne!(settings.dynamic_lights, DynamicLights::Enhanced);
            }
        }
        let all = EnhancedGraphicsOwners::all();
        let seen: Vec<_> = (0..3)
            .map(|_| {
                all.cycle(&mut settings, GraphicsField::DynamicLights, 1);
                settings.dynamic_lights
            })
            .collect();
        assert!(seen.contains(&DynamicLights::Enhanced));
    }

    #[test]
    fn unowned_rows_read_na_and_refuse_a_step() {
        let none = EnhancedGraphicsOwners::default();
        let mut settings = enhanced_settings();
        for field in [
            GraphicsField::AntiAliasing,
            GraphicsField::BloomIntensity,
            GraphicsField::VolumetricFog,
            GraphicsField::DepthOfField,
            GraphicsField::CharacterShadowCast,
            GraphicsField::ZoneShadowCast,
            GraphicsField::CharacterLighting,
            GraphicsField::ActorArrival,
            GraphicsField::LightFlicker,
            GraphicsField::TextureFiltering,
            GraphicsField::ShadowedLights,
        ] {
            assert_eq!(none.value_label(&settings, field), "N/A", "{field:?}");
            let before = settings.clone();
            none.cycle(&mut settings, field, 1);
            assert_eq!(settings.value_label(field), before.value_label(field));
        }
        // Rows without an enhancement owner keep their value and stay editable.
        let field = GraphicsField::ShadowMapSize;
        assert!(none.owns_field(field));
        assert_eq!(
            none.value_label(&settings, field),
            settings.value_label(field)
        );
    }
}
