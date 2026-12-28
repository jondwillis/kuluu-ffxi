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
