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
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::settings::{
    apply_anti_aliasing_system, apply_bloom_system, apply_volumetric_fog_system, AaMode,
    CharacterRenderPath, DynamicLights, GraphicsField, GraphicsSettings, TextureFiltering,
};

/// A graphics lever with no reference counterpart and one plugin owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnhancedLever {
    /// MSAA, TAA and DLSS super resolution (`anti_aliasing`, `dlss_quality`).
    AntiAliasing,
    /// DLSS neural uplift and its strengths. It also needs [`Self::AntiAliasing`].
    NeuralUplift,
    Bloom,
    /// Volumetric fog and its step count.
    VolumetricFog,
    /// Depth of field and its aperture.
    DepthOfField,
    /// Actor meshes cast into the sun shadow map. The baseline ground shadow yields.
    CharacterShadowCast,
    /// Static zone placements cast into the sun shadow map.
    ZoneShadowCast,
    /// The Kuluu "Realistic" character shading model.
    RealisticShading,
    /// The dissolve reveal for arriving actors. The baseline fade stays.
    ActorArrival,
    /// Synthetic lamp flicker under Lamps + Shadows.
    LampFlicker,
    /// Mipmaps and anisotropic filtering beyond the reference bilinear sampling.
    TextureFiltering,
    /// The Bevy standard character render path.
    CharacterRenderPath,
    /// Point-light shadows: the Lamps + Shadows light mode and its shadowed-light count.
    PointShadows,
}

impl EnhancedLever {
    pub const ALL: [Self; 13] = [
        Self::AntiAliasing,
        Self::NeuralUplift,
        Self::Bloom,
        Self::VolumetricFog,
        Self::DepthOfField,
        Self::CharacterShadowCast,
        Self::ZoneShadowCast,
        Self::RealisticShading,
        Self::ActorArrival,
        Self::LampFlicker,
        Self::TextureFiltering,
        Self::CharacterRenderPath,
        Self::PointShadows,
    ];

    const fn bit(self) -> u16 {
        1 << self as u16
    }

    /// The lever a menu row edits, or `None` for a row that no enhancement plugin owns.
    pub fn of_field(field: GraphicsField) -> Option<Self> {
        use GraphicsField as F;
        Some(match field {
            F::AntiAliasing | F::Dlss | F::DlssQuality => Self::AntiAliasing,
            F::DlssNeuralUplift | F::DlssNrIntensity | F::DlssNrLocalTone | F::DlssNrStructure => {
                Self::NeuralUplift
            }
            F::BloomIntensity => Self::Bloom,
            F::VolumetricFog | F::FogStepCount => Self::VolumetricFog,
            F::DepthOfField | F::DofAperture => Self::DepthOfField,
            F::CharacterShadowCast => Self::CharacterShadowCast,
            F::ZoneShadowCast => Self::ZoneShadowCast,
            F::CharacterLighting => Self::RealisticShading,
            F::ActorArrival => Self::ActorArrival,
            F::LightFlicker => Self::LampFlicker,
            F::TextureFiltering => Self::TextureFiltering,
            // The Dynamic Lights row keeps its reference values; see `EnhancedGraphicsOwners::cycle`.
            F::ShadowedLights => Self::PointShadows,
            _ => return None,
        })
    }

    /// Sets this lever to its reference value. Sub-levers, such as the fog step count
    /// or the DLSS tier, keep their values; they are inert at the reference value.
    pub fn clamp(self, settings: &mut GraphicsSettings) {
        match self {
            // DLSS clamps with the other modes: the reference anti-aliases nothing.
            Self::AntiAliasing => settings.anti_aliasing = AaMode::Off,
            Self::NeuralUplift => settings.neural_uplift = false,
            Self::Bloom => settings.bloom_intensity = 0.0,
            Self::VolumetricFog => settings.volumetric_fog = false,
            Self::DepthOfField => settings.depth_of_field = false,
            Self::CharacterShadowCast => settings.character_shadow_cast = false,
            Self::ZoneShadowCast => settings.zone_shadow_cast = false,
            Self::RealisticShading => settings.realistic_character_lighting = false,
            Self::ActorArrival => settings.enhanced_actor_arrival = false,
            // Flicker is inert at the reference light mode, and absent without its
            // plugin. The value is kept so that a Reference preset stays clean.
            Self::LampFlicker => {}
            Self::TextureFiltering => settings.texture_filtering = TextureFiltering::Vanilla,
            Self::CharacterRenderPath => {
                settings.character_render_path = CharacterRenderPath::FfxiFaithful
            }
            Self::PointShadows => {
                if settings.dynamic_lights.point_shadows_enabled() {
                    settings.dynamic_lights = DynamicLights::Vanilla;
                }
            }
        }
    }
}

/// The enhancement levers whose plugin is registered. Built during plugin
/// registration and constant afterwards; absent or empty means no lever is owned.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnhancedGraphicsOwners {
    levers: u16,
}

impl EnhancedGraphicsOwners {
    /// Every lever owned, as in the full Enhanced composition.
    pub fn all() -> Self {
        EnhancedLever::ALL
            .into_iter()
            .fold(Self::default(), Self::with)
    }

    pub fn with(mut self, lever: EnhancedLever) -> Self {
        self.levers |= lever.bit();
        self
    }

    /// Reads the resource, treating its absence as no owners.
    pub fn of(owners: Option<&Self>) -> Self {
        owners.copied().unwrap_or_default()
    }

    pub fn owns(&self, lever: EnhancedLever) -> bool {
        self.levers & lever.bit() != 0
    }

    /// False for a row whose enhancement plugin is absent. Other rows are always owned.
    pub fn owns_field(&self, field: GraphicsField) -> bool {
        EnhancedLever::of_field(field).is_none_or(|lever| self.owns(lever))
    }

    /// The settings the renderers act on: each unowned lever at its reference value.
    pub fn effective(&self, settings: &GraphicsSettings) -> GraphicsSettings {
        let mut effective = settings.clone();
        for lever in EnhancedLever::ALL {
            if !self.owns(lever) {
                lever.clamp(&mut effective);
            }
        }
        effective
    }

    pub fn character_shadow_cast(&self, settings: &GraphicsSettings) -> bool {
        self.owns(EnhancedLever::CharacterShadowCast) && settings.character_shadow_cast
    }

    pub fn zone_shadow_cast(&self, settings: &GraphicsSettings) -> bool {
        self.owns(EnhancedLever::ZoneShadowCast) && settings.zone_shadow_cast
    }

    pub fn realistic_shading(&self, settings: &GraphicsSettings) -> bool {
        self.owns(EnhancedLever::RealisticShading) && settings.realistic_character_lighting
    }

    pub fn volumetric_fog(&self, settings: &GraphicsSettings) -> bool {
        self.owns(EnhancedLever::VolumetricFog) && settings.volumetric_fog
    }

    pub fn point_shadows(&self, settings: &GraphicsSettings) -> bool {
        self.owns(EnhancedLever::PointShadows) && settings.dynamic_lights.point_shadows_enabled()
    }

    pub fn texture_filtering(&self, settings: &GraphicsSettings) -> TextureFiltering {
        if self.owns(EnhancedLever::TextureFiltering) {
            settings.texture_filtering
        } else {
            TextureFiltering::Vanilla
        }
    }

    /// The character path, including the `FFXI_CHARACTER_PATH` override, while its
    /// plugin is present. Otherwise the faithful path.
    pub fn character_path(&self, settings: &GraphicsSettings) -> CharacterRenderPath {
        if self.owns(EnhancedLever::CharacterRenderPath) {
            settings.character_path()
        } else {
            CharacterRenderPath::FfxiFaithful
        }
    }

    /// The menu text for a row: N/A while its enhancement plugin is absent. A shared
    /// row, such as Dynamic Lights, shows the value the renderers act on.
    pub fn value_label(&self, settings: &GraphicsSettings, field: GraphicsField) -> String {
        if self.owns_field(field) {
            self.effective(settings).value_label(field)
        } else {
            "N/A".to_string()
        }
    }

    /// Cycles a menu row. A row whose enhancement plugin is absent refuses the step,
    /// so the stored value and the fidelity axis stay as they were. Dynamic Lights
    /// skips Lamps + Shadows while point shadows are unowned.
    pub fn cycle(&self, settings: &mut GraphicsSettings, field: GraphicsField, delta: i32) {
        if !self.owns_field(field) {
            return;
        }
        settings.cycle(field, delta);
        if field == GraphicsField::DynamicLights
            && !self.owns(EnhancedLever::PointShadows)
            && settings.dynamic_lights.point_shadows_enabled()
        {
            settings.cycle(field, delta);
        }
    }
}

/// The stored settings together with their enhancement owners. Dereferences to
/// [`GraphicsSettings`]; read an enhancement lever through the methods here, so an
/// unowned lever reads its reference value.
#[derive(SystemParam)]
pub struct GraphicsLevers<'w> {
    settings: Res<'w, GraphicsSettings>,
    owners: Option<Res<'w, EnhancedGraphicsOwners>>,
}

impl std::ops::Deref for GraphicsLevers<'_> {
    type Target = GraphicsSettings;

    fn deref(&self) -> &GraphicsSettings {
        &self.settings
    }
}

impl GraphicsLevers<'_> {
    pub fn owners(&self) -> EnhancedGraphicsOwners {
        EnhancedGraphicsOwners::of(self.owners.as_deref())
    }

    /// True when the stored settings changed since this system last ran.
    pub fn is_changed(&self) -> bool {
        self.settings.is_changed()
    }

    pub fn effective(&self) -> GraphicsSettings {
        self.owners().effective(&self.settings)
    }

    pub fn character_shadow_cast(&self) -> bool {
        self.owners().character_shadow_cast(&self.settings)
    }

    pub fn zone_shadow_cast(&self) -> bool {
        self.owners().zone_shadow_cast(&self.settings)
    }

    pub fn realistic_shading(&self) -> bool {
        self.owners().realistic_shading(&self.settings)
    }

    pub fn volumetric_fog(&self) -> bool {
        self.owners().volumetric_fog(&self.settings)
    }

    pub fn texture_filtering(&self) -> TextureFiltering {
        self.owners().texture_filtering(&self.settings)
    }

    pub fn point_shadows(&self) -> bool {
        self.owners().point_shadows(&self.settings)
    }

    /// The sampler quality for newly loaded textures.
    pub fn texture_quality(&self) -> crate::zone_texture::TextureQuality {
        let filtering = self.texture_filtering();
        crate::zone_texture::TextureQuality {
            mipmaps: filtering.mipmaps(),
            anisotropy: filtering.anisotropy(),
        }
    }

    pub fn character_path(&self) -> CharacterRenderPath {
        self.owners().character_path(&self.settings)
    }
}

/// Records `lever` as owned. Each enhancement plugin calls it from `build`.
pub(crate) fn register_owner(app: &mut App, lever: EnhancedLever) {
    let mut owners = app
        .world_mut()
        .get_resource_or_init::<EnhancedGraphicsOwners>();
    *owners = owners.with(lever);
}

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
}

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
    fn the_enhancement_plugins_own_every_lever() {
        let mut app = App::new();
        app.add_plugins((
            EnhancedGraphicsPlugins,
            crate::zone_point_lights::EnhancedLampFlickerPlugin,
            crate::zone_point_lights::EnhancedPointShadowsPlugin,
            crate::actor_arrival::EnhancedActorArrivalPlugin,
        ));
        assert_eq!(owners_of(&app), EnhancedGraphicsOwners::all());
    }

    #[test]
    fn the_reference_composition_owns_no_lever() {
        let group = EnhancedGraphicsPlugins
            .build()
            .add(crate::zone_point_lights::EnhancedLampFlickerPlugin)
            .add(crate::zone_point_lights::EnhancedPointShadowsPlugin)
            .add(crate::actor_arrival::EnhancedActorArrivalPlugin);
        let mut app = App::new();
        app.add_plugins(crate::omit_graphics_enhancements(group));
        assert_eq!(owners_of(&app), EnhancedGraphicsOwners::default());
        assert!(app
            .world()
            .get_resource::<EnhancedGraphicsOwners>()
            .is_none());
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
