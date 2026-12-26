//! Graphics settings data: the stored preference, its menu rows, and the enhancement
//! lever owners that gate it.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::view::Tonemapping;
use serde::{Deserialize, Serialize};

/// The word every surface uses for "matches the original client". Menus, the
/// launcher and slash-command replies import these instead of retyping them
/// (pinned by ui_never_says_retail).
pub const VANILLA: &str = "Vanilla";
pub const ENHANCED: &str = "Enhanced";
pub const REDUCED: &str = "Reduced";

/// How one *value* of a setting relates to the original client. This is an
/// attribute of each choice, not of the row: a row may offer several Vanilla
/// choices (where the original client exposed the knob too) and several
/// Enhanced ones (every anisotropic tier).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Parity {
    /// Matches the original client.
    Vanilla,
    /// Goes beyond the original client.
    Enhanced,
    /// Drops below the original client to buy performance.
    Reduced,
    /// Host/platform knob the original client had no say over (window mode,
    /// VSync, frame cap, UI scale). No parity claim either way.
    #[default]
    Neutral,
}

impl Parity {
    pub const fn tag(self) -> Option<&'static str> {
        match self {
            Parity::Vanilla => Some(VANILLA),
            Parity::Enhanced => Some(ENHANCED),
            Parity::Reduced => Some(REDUCED),
            Parity::Neutral => None,
        }
    }

    /// `Enhanced` rows sort into their own menu group; everything else stays
    /// in the parity-faithful body of the page.
    pub const fn is_enhanced(self) -> bool {
        matches!(self, Parity::Enhanced)
    }
}

/// Which side of a two-state row matches the original client. `Off` being the
/// faithful choice is as ordinary as `On` being it: the original client
/// anti-aliases nothing and draws no zone shadow map, so those rows are
/// `VanillaOff` and read "Off (Vanilla)" / "On (Enhanced)". Rows the original
/// client carried on by default (its per-model shadow decal) are `VanillaOn`, where
/// turning them off reads "Off (Reduced)".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoolParity {
    VanillaOn,
    VanillaOff,
    #[default]
    Neutral,
}

impl BoolParity {
    pub const fn of(self, on: bool) -> Parity {
        match (self, on) {
            (BoolParity::VanillaOn, true) | (BoolParity::VanillaOff, false) => Parity::Vanilla,
            (BoolParity::VanillaOn, false) => Parity::Reduced,
            (BoolParity::VanillaOff, true) => Parity::Enhanced,
            (BoolParity::Neutral, _) => Parity::Neutral,
        }
    }
}

/// The one place a value string and its parity are joined, so no call site
/// spells its own "(Enhanced)" suffix.
pub fn parity_label(name: &str, parity: Parity) -> String {
    match parity.tag() {
        Some(tag) => format!("{name} ({tag})"),
        None => name.to_string(),
    }
}

/// A menu value that carries a parity claim. Implemented by every settings
/// enum so `value_label` can render them all through one path.
pub trait ParityValue: Copy {
    fn name(self) -> &'static str;
    fn parity(self) -> Parity;
    fn label(self) -> String {
        parity_label(self.name(), self.parity())
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatLayout {
    #[default]
    Unified,
    Tabbed,
    Vertical,
    SideBySide,
}

impl ChatLayout {
    pub const SLOTS: &[Self] = &[
        Self::Unified,
        Self::Tabbed,
        Self::Vertical,
        Self::SideBySide,
    ];
}

impl ParityValue for ChatLayout {
    fn name(self) -> &'static str {
        match self {
            Self::Unified => "Unified",
            Self::Tabbed => "Tabbed",
            Self::Vertical => "Vertical",
            Self::SideBySide => "Side by side",
        }
    }

    /// One unified log is the original client's layout (kuluu-gpbu); the split
    /// and tabbed arrangements are this client's own.
    fn parity(self) -> Parity {
        match self {
            Self::Unified => Parity::Vanilla,
            Self::Tabbed | Self::Vertical | Self::SideBySide => Parity::Enhanced,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QualityPreset {
    Minimum,
    #[default]
    Low,
    Medium,
    High,
    Ultra,
    Maximum,

    Custom,
}

impl ParityValue for QualityPreset {
    fn name(self) -> &'static str {
        match self {
            QualityPreset::Minimum => "Minimum",
            QualityPreset::Low => "Low",
            QualityPreset::Medium => "Medium",
            QualityPreset::High => "High",
            QualityPreset::Ultra => "Ultra",
            QualityPreset::Maximum => "Maximum",
            QualityPreset::Custom => "Custom",
        }
    }

    /// A tier bundles levers that individually carry parity; the tier name
    /// itself claims nothing.
    fn parity(self) -> Parity {
        Parity::Neutral
    }
}

/// The second preset axis beside [`QualityPreset`]. `Reference` keeps every
/// authored reference effect at every quality level; quality then changes only
/// cost levers and reference Config fields. `Enhanced` keeps the Kuluu
/// enhancement levers each level selects, and covers any explicit departure
/// from the reference, including reductions such as Dynamic Lights Off.
/// See docs/graphics-presets.md for the lever classification.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FidelityMode {
    #[default]
    Reference,
    Enhanced,
}

impl ParityValue for FidelityMode {
    fn name(self) -> &'static str {
        match self {
            FidelityMode::Reference => VANILLA,
            FidelityMode::Enhanced => ENHANCED,
        }
    }

    /// The value names already are the parity words, so they stay untagged.
    fn parity(self) -> Parity {
        Parity::Neutral
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AaMode {
    #[default]
    Off,
    Msaa2,
    Msaa4,
    Msaa8,

    Taa,

    /// NVIDIA DLSS Super Resolution: upscaling + anti-aliasing in one. Only
    /// reachable through the Graphics menu's explicit DLSS on/off row, and
    /// only while `dlss_selectable()` (runtime capability AND the Retail+
    /// gate); the variant itself is unconditional so a graphics.json written
    /// with DLSS on still deserializes on any build (where it behaves as Off).
    Dlss,
}

impl ParityValue for AaMode {
    fn name(self) -> &'static str {
        match self {
            AaMode::Off => "Off",
            AaMode::Msaa2 => "MSAA 2x",
            AaMode::Msaa4 => "MSAA 4x",
            AaMode::Msaa8 => "MSAA 8x",
            AaMode::Taa => "TAA",
            AaMode::Dlss => "DLSS",
        }
    }

    /// The original client anti-aliases nothing, so `Off` is the faithful
    /// choice and every mode above it is this client's addition.
    fn parity(self) -> Parity {
        match self {
            AaMode::Off => Parity::Vanilla,
            AaMode::Msaa2 | AaMode::Msaa4 | AaMode::Msaa8 | AaMode::Taa | AaMode::Dlss => {
                Parity::Enhanced
            }
        }
    }
}

/// DLSS Super Resolution performance/quality tier. Mirrors
/// `dlss_wgpu::DlssPerfQualityMode` one-to-one (mapping lives in
/// `graphics::dlss`, dlss-feature builds only); defined unconditionally so the
/// persisted graphics.json round-trips on default builds too.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DlssQuality {
    /// Let DLSS pick a tier from the output resolution (NVIDIA's
    /// recommendation and dlss_wgpu's default).
    #[default]
    Auto,
    /// Anti-aliasing only, no upscaling (native-res DLSS).
    Dlaa,
    Quality,
    Balanced,
    Performance,
    UltraPerformance,
}

impl ParityValue for DlssQuality {
    fn name(self) -> &'static str {
        match self {
            DlssQuality::Auto => "Auto",
            DlssQuality::Dlaa => "DLAA",
            DlssQuality::Quality => "Quality",
            DlssQuality::Balanced => "Balanced",
            DlssQuality::Performance => "Performance",
            DlssQuality::UltraPerformance => "Ultra Perf",
        }
    }

    /// The row already sits in the Enhanced group, so its tiers stay unsuffixed.
    fn parity(self) -> Parity {
        Parity::Neutral
    }
}

/// How zone-line transition triggers are drawn. Retail shows nothing (you walk
/// into an invisible boundary), so `Off` is the faithful default. `Pillar` is a
/// debug glow column; `Gate` draws the real oriented trigger footprint
/// (`scale_x` × `scale_z`, yawed by `rotation`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoneLineDisplay {
    #[default]
    Off,
    Pillar,
    Gate,
}

impl ParityValue for ZoneLineDisplay {
    fn name(self) -> &'static str {
        match self {
            ZoneLineDisplay::Off => "Off",
            ZoneLineDisplay::Pillar => "Pillar",
            ZoneLineDisplay::Gate => "Gate",
        }
    }

    fn parity(self) -> Parity {
        match self {
            ZoneLineDisplay::Off => Parity::Vanilla,
            ZoneLineDisplay::Pillar | ZoneLineDisplay::Gate => Parity::Enhanced,
        }
    }
}

/// The zone's DAT Generator point lights (braziers, lamps, lanterns). All
/// three states drive the same light set: `Off` feeds the shaders none,
/// `Vanilla` feeds them to the FFXI zone/actor materials only, and `Enhanced`
/// additionally makes them real Bevy `PointLight`s so they cast cube shadow
/// maps and flicker (`zone_point_lights.rs`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DynamicLights {
    Off,
    #[serde(alias = "Few", alias = "Many")]
    #[default]
    Vanilla,
    Enhanced,
}

impl ParityValue for DynamicLights {
    fn name(self) -> &'static str {
        match self {
            DynamicLights::Off => "Off",
            DynamicLights::Vanilla => "Lamps",
            DynamicLights::Enhanced => "Lamps + Shadows",
        }
    }

    fn parity(self) -> Parity {
        match self {
            DynamicLights::Off => Parity::Reduced,
            DynamicLights::Vanilla => Parity::Vanilla,
            DynamicLights::Enhanced => Parity::Enhanced,
        }
    }
}

impl DynamicLights {
    pub const fn faithful_enabled(self) -> bool {
        !matches!(self, DynamicLights::Off)
    }

    /// Retail casts no shadow map at all (see `zone_shadow_cast`), so shadows thrown by the
    /// DAT's point lights are the Enhanced half of this setting.
    pub const fn point_shadows_enabled(self) -> bool {
        matches!(self, DynamicLights::Enhanced)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MinimapRadar {
    #[default]
    Vanilla,
    Enhanced,
}

impl ParityValue for MinimapRadar {
    fn name(self) -> &'static str {
        match self {
            MinimapRadar::Vanilla => "Compass",
            MinimapRadar::Enhanced => "Terrain Map",
        }
    }

    fn parity(self) -> Parity {
        match self {
            MinimapRadar::Vanilla => Parity::Vanilla,
            MinimapRadar::Enhanced => Parity::Enhanced,
        }
    }
}

impl MinimapRadar {
    pub const fn panel_visible(self) -> bool {
        matches!(self, MinimapRadar::Enhanced)
    }

    pub const fn entity_radar(self) -> bool {
        matches!(self, MinimapRadar::Enhanced)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CharacterRenderPath {
    BevyStandard,

    #[default]
    FfxiFaithful,
}

impl ParityValue for CharacterRenderPath {
    fn name(self) -> &'static str {
        match self {
            CharacterRenderPath::BevyStandard => "Bevy",
            CharacterRenderPath::FfxiFaithful => "FFXI",
        }
    }

    fn parity(self) -> Parity {
        match self {
            CharacterRenderPath::BevyStandard => Parity::Enhanced,
            CharacterRenderPath::FfxiFaithful => Parity::Vanilla,
        }
    }
}

/// Texture magnification/minification filtering for zone & model textures.
/// `Vanilla` is one level with no anisotropy: zone textures minify by point as
/// the reference does, everything else is bilinear. Each `Aniso*` level adds
/// both mips and anisotropic filtering (see `mipmaps`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextureFiltering {
    #[default]
    Vanilla,
    Aniso2x,
    Aniso4x,
    Aniso8x,
    Aniso16x,
}

impl ParityValue for TextureFiltering {
    fn name(self) -> &'static str {
        match self {
            TextureFiltering::Vanilla => "Bilinear",
            TextureFiltering::Aniso2x => "Aniso 2x",
            TextureFiltering::Aniso4x => "Aniso 4x",
            TextureFiltering::Aniso8x => "Aniso 8x",
            TextureFiltering::Aniso16x => "Aniso 16x",
        }
    }

    fn parity(self) -> Parity {
        match self {
            TextureFiltering::Vanilla => Parity::Vanilla,
            TextureFiltering::Aniso2x
            | TextureFiltering::Aniso4x
            | TextureFiltering::Aniso8x
            | TextureFiltering::Aniso16x => Parity::Enhanced,
        }
    }
}

impl TextureFiltering {
    /// Sampler `anisotropy_clamp` (1 disables anisotropic filtering).
    pub const fn anisotropy(self) -> u16 {
        match self {
            TextureFiltering::Vanilla => 1,
            TextureFiltering::Aniso2x => 2,
            TextureFiltering::Aniso4x => 4,
            TextureFiltering::Aniso8x => 8,
            TextureFiltering::Aniso16x => 16,
        }
    }

    /// `Vanilla` has no mip chain; the anisotropic levels add mips so anisotropy
    /// has levels to sample.
    pub const fn mipmaps(self) -> bool {
        !matches!(self, TextureFiltering::Vanilla)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphicsField {
    Preset,
    Fidelity,
    ShadowMapSize,
    ShadowCascadeCount,
    ShadowMaxDistance,
    AntiAliasing,
    TextureFiltering,
    BloomIntensity,
    VolumetricFog,
    FogStepCount,
    DrawDistanceScale,
    VSync,
    FrameRateCap,
    Fov,
    UiScale,
    CameraSpring,
    ChatLayout,
    Vibration,
    DebugChat,
    Fullscreen,
    Windowed,

    DynamicLights,
    ShadowedLights,
    LightFlicker,
    ModelLightCount,

    CharacterLighting,

    CharacterShadowReceive,
    CharacterShadowCast,
    ZoneShadowCast,

    DepthOfField,
    DofAperture,

    ZoneLineDisplay,
    ActorArrival,

    MinimapRadar,

    RenderScale,

    /// DLSS on/off toggle in the main graphics list (a mirror of
    /// `anti_aliasing == AaMode::Dlss`; N/A while unsupported).
    Dlss,

    /// SR performance/quality tier — the one live knob.
    DlssQuality,
    /// DLSS 5 Neural Uplift (NR) master toggle. Live on dlss builds with an
    /// RTX GPU + `nvngx_dlssnr.dll` staged next to the exe; N/A otherwise.
    /// Drives the NR pipeline in `graphics/dlss_nr.rs`.
    DlssNeuralUplift,
    /// NR enhancement strength (the addon's "NR Intensity"; 1.0 reads as
    /// "no visible effect", kuluu default 1.01). Live while supported.
    DlssNrIntensity,
    /// NR local tone-mapping strength. Live while supported.
    DlssNrLocalTone,
    /// NR local structure (edge) strength. Live while supported.
    DlssNrStructure,
}

impl GraphicsField {
    pub const fn label(self) -> &'static str {
        match self {
            GraphicsField::Preset => "Preset",
            GraphicsField::Fidelity => "Fidelity",
            GraphicsField::ShadowMapSize => "Shadow Quality",
            GraphicsField::ShadowCascadeCount => "Shadow Cascades",
            GraphicsField::ShadowMaxDistance => "Shadow Distance",
            GraphicsField::AntiAliasing => "Anti-Aliasing",
            GraphicsField::TextureFiltering => "Texture Filtering",
            GraphicsField::BloomIntensity => "Bloom",
            GraphicsField::VolumetricFog => "Volumetric Fog",
            GraphicsField::FogStepCount => "Fog Quality",
            GraphicsField::DrawDistanceScale => "Draw Distance",
            GraphicsField::VSync => "VSync",
            GraphicsField::FrameRateCap => "Frame Rate Cap",
            GraphicsField::Fov => "FOV",
            GraphicsField::UiScale => "UI Scale",
            GraphicsField::CameraSpring => "Camera Spring",
            GraphicsField::ChatLayout => "Chat Layout",
            GraphicsField::Vibration => "Vibration",
            GraphicsField::DebugChat => "Debug Chat",
            GraphicsField::Fullscreen => "Fullscreen",
            GraphicsField::Windowed => "Windowed",
            GraphicsField::DynamicLights => "Dynamic Lights",
            GraphicsField::ShadowedLights => "  Shadowed Lights",
            GraphicsField::LightFlicker => "  Flicker",
            GraphicsField::ModelLightCount => "  Lights per Model",
            GraphicsField::CharacterLighting => "Shading",
            GraphicsField::CharacterShadowReceive => "Model Shadow Receiving",
            GraphicsField::CharacterShadowCast => "Model Shadow Casting",
            GraphicsField::ZoneShadowCast => "Zone Shadow Casting",
            GraphicsField::DepthOfField => "Depth of Field",
            GraphicsField::DofAperture => "DoF Aperture",
            GraphicsField::ZoneLineDisplay => "Zone Lines",
            GraphicsField::ActorArrival => "Actor Arrival",
            GraphicsField::MinimapRadar => "Minimap",
            GraphicsField::RenderScale => "Render Scale",
            GraphicsField::Dlss => "DLSS",
            GraphicsField::DlssQuality => "DLSS Quality",
            GraphicsField::DlssNeuralUplift => "Neural Uplift",
            GraphicsField::DlssNrIntensity => "NR Intensity",
            GraphicsField::DlssNrLocalTone => "Local Tone Strength",
            GraphicsField::DlssNrStructure => "Structure Strength",
        }
    }

    /// Rows that live in the DLSS Config surface (a pushed submenu in-game, a
    /// disclosure in the launcher) rather than the main graphics list.
    pub const fn is_dlss_config(self) -> bool {
        matches!(
            self,
            GraphicsField::DlssQuality
                | GraphicsField::DlssNeuralUplift
                | GraphicsField::DlssNrIntensity
                | GraphicsField::DlssNrLocalTone
                | GraphicsField::DlssNrStructure
        )
    }

    /// Which way round a two-state row's parity runs. Rows that aren't
    /// on/off, and host knobs the original client had no say over, are
    /// `Neutral` and render an untagged value.
    pub const fn bool_parity(self) -> BoolParity {
        match self {
            // research/XIClient/src/XIClient/include/World/Model/ModelInstance.h
            // ModelInstance::shadowRenderer: the original client draws a
            // per-model shadow decal, so shadowed models are faithful here.
            GraphicsField::CharacterShadowReceive => BoolParity::VanillaOn,
            // Casting into the sun's shadow map replaces the baseline
            // ground shadow (character_shadow.rs), so it is the enhancement.
            GraphicsField::CharacterShadowCast
            | GraphicsField::VolumetricFog
            | GraphicsField::ZoneShadowCast
            | GraphicsField::DepthOfField
            | GraphicsField::CameraSpring
            | GraphicsField::DebugChat
            | GraphicsField::LightFlicker => BoolParity::VanillaOff,
            _ => BoolParity::Neutral,
        }
    }

    /// Fine-tuning knobs hidden behind the "Advanced" disclosure: the
    /// dynamic-light tuning knobs (children of Dynamic Lights). These are the
    /// indented "  …" rows — rarely touched, so collapsed by default.
    pub const fn is_advanced(self) -> bool {
        matches!(
            self,
            GraphicsField::ShadowedLights
                | GraphicsField::LightFlicker
                | GraphicsField::ModelLightCount
        )
    }
}

pub fn default_ui_scale() -> f32 {
    1.0
}
pub fn default_vibration() -> bool {
    true
}
/// The RenoDX addon's NR Intensity default: 1.0 is the parser default and can
/// read as "no visible effect", so kuluu starts one notch above it.
pub fn default_nr_intensity() -> f32 {
    1.01
}
pub fn default_nr_local_tone() -> f32 {
    1.0
}
pub fn default_nr_structure() -> f32 {
    1.0
}
pub fn default_camera_leash_yalms() -> f32 {
    DEFAULT_CAMERA_LEASH_YALMS
}
pub fn default_camera_spring() -> bool {
    true
}

#[derive(Resource, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GraphicsSettings {
    pub preset: QualityPreset,
    /// The fidelity axis of the preset. A file without this key is migrated by
    /// [`GraphicsSettings::adopt_legacy_preset`].
    #[serde(default)]
    pub fidelity: FidelityMode,
    pub shadow_map_size: u32,
    pub shadow_cascade_count: u32,
    pub shadow_max_distance: f32,
    pub anti_aliasing: AaMode,

    /// DLSS SR quality tier, applied whenever `anti_aliasing == AaMode::Dlss`.
    /// Persisted independently of the on/off state so toggling DLSS off and on
    /// keeps the chosen tier. NOT owned by quality presets — preset cycling
    /// carries it over untouched.
    #[serde(default)]
    pub dlss_quality: DlssQuality,

    /// Experimental NR preference; activation also requires [`Self::nr_selectable`].
    #[serde(default)]
    pub neural_uplift: bool,

    /// NR enhancement strength (addon default 1.01; see `default_nr_intensity`).
    #[serde(default = "default_nr_intensity")]
    pub nr_intensity: f32,

    /// NR local tone-mapping strength.
    #[serde(default = "default_nr_local_tone")]
    pub nr_local_tone_strength: f32,

    /// NR local structure (edge) strength.
    #[serde(default = "default_nr_structure")]
    pub nr_structure_strength: f32,

    /// Runtime capability: true only when the dlss cargo feature is compiled
    /// in AND the renderer initialized DLSS on this machine (RTX GPU, Vulkan,
    /// and the NVIDIA snippet DLLs present). Set once at startup by
    /// `graphics::dlss::update_dlss_availability_system`; not persisted.
    /// Combined with [`Self::dlss_menu_enabled`] it gates everything
    /// user-facing: the DLSS rows only read/cycle while both are true.
    #[serde(skip)]
    pub dlss_supported: bool,

    /// Retail+ menu gate (dev-only Debug menu): when true, the Graphics menu
    /// exposes DLSS — the DLSS row cycles and a persisted `AaMode::Dlss`
    /// takes effect. OFF by default: vanilla parity (retail has no DLSS), so
    /// one dlss-capable build serves both audiences instead of shipping a
    /// separate DLSS release. This does NOT turn DLSS on — it only makes it
    /// selectable; the Graphics menu's own DLSS row still owns on/off.
    /// Persisted here so the choice sticks across runs (camera_spring class).
    #[serde(default)]
    pub dlss_menu_enabled: bool,

    /// Retail+ gate for the mob/pet HP readout on nameplates — both the green
    /// bar under the billboard plate and the "{name} {pct}%" suffix in the UI
    /// plates. OFF by default: retail shows no mob HP, so ours stays hidden
    /// unless explicitly enabled in the dev-only Debug menu. The
    /// `enhanced-mob-hp-under` feature is its compile-time half: without it this
    /// field cannot light either (the row doesn't exist either). Persisted
    /// here so the choice sticks across runs.
    #[serde(default)]
    pub mob_hp_under: bool,

    /// Retail+ gate: the player character ignores knockback displacement (the push and the
    /// flinch ride on, only the travel is dropped). OFF by default — retail knocks players back.
    /// The `enhanced-ignore-knockback-self` feature is its compile-time half: without it this
    /// field has no effect (the row doesn't exist either). Persisted here so the choice sticks
    /// across runs.
    #[serde(default)]
    pub ignore_knockback_self: bool,

    #[serde(default)]
    pub texture_filtering: TextureFiltering,

    pub bloom_intensity: f32,
    // Retail has no volumetric light shafts, so vanilla parity means off at every
    // tier; the toggle stays as an opt-in embellishment.
    pub volumetric_fog: bool,
    pub fog_step_count: u32,
    /// Multiplier on each zone's authored draw distance and fog range, the value
    /// retail's XiArea::GetAnotherSomething holds at 1.0 (dat_mzb.rs
    /// zone_draw_distance, weather.rs zone_distance_fog).
    pub draw_distance_scale: f32,
    pub vsync: bool,

    /// Controller vibration from effects and party calls (kuluu-render-world/src/rumble.rs).
    /// The reference sets this outside the game (docs/controller-vibration-research-20261202.md
    /// section 4), so the Config row is Kuluu's. On by default.
    #[serde(default = "default_vibration")]
    pub vibration: bool,
    /// 0 disables the cap (framepace Auto); RETAIL_FPS-adjacent slots otherwise.
    #[serde(default)]
    pub fps_cap: u32,
    pub fov_deg: f32,
    /// HUD logical-pixel multiplier. Reference metrics stay fixed across
    /// viewport sizes. Bevy applies display DPI separately.
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    /// Camera spring (camera_collision.rs resolve_camera): the eye's
    /// start/stop lag — movement loads it (a slower start), the eye pins
    /// slightly behind while moving, follows, and catches up at the end. The
    /// pull rate is how long the pin takes. Separate from the Camera_leash
    /// row, which is the focus's pause box. On by default, the normal client
    /// behaviour; persisted, a config from before the flip reads on.
    #[serde(default = "default_camera_spring")]
    pub camera_spring: bool,
    /// Chase-camera focus dead zone in yalms (the Debug menu Camera_leash row,
    /// camera_collision.rs resolve_camera): the focus holds still while the
    /// pivot stays inside it and is dragged to its edge once the pivot
    /// leaves. 0 turns the leash off.
    #[serde(default = "default_camera_leash_yalms")]
    pub camera_leash_yalms: f32,
    #[serde(default)]
    pub chat_layout: ChatLayout,
    #[serde(default)]
    pub debug_chat: bool,

    #[serde(default)]
    pub dynamic_lights: DynamicLights,

    /// Enhanced only: how many of the lit DAT point lights nearest the camera render
    /// shadow maps. Each one is six cube faces of shadow casters per frame.
    #[serde(default = "default_shadowed_lights")]
    pub shadowed_lights: u32,

    #[serde(default = "default_light_flicker")]
    pub light_flicker: bool,

    /// How many nearby point lights each skinned model samples. Zone surfaces
    /// are lit by clustered forward binning instead and ignore this.
    #[serde(default = "default_model_light_count", alias = "dynamic_light_count")]
    pub model_light_count: u32,

    #[serde(default)]
    pub character_render_path: CharacterRenderPath,

    #[serde(default)]
    pub realistic_character_lighting: bool,

    #[serde(default = "default_faithful_shadow_receive")]
    pub faithful_shadow_receive: bool,

    #[serde(default = "default_character_shadow_cast")]
    pub character_shadow_cast: bool,

    /// Enhanced: zone placements draw into the sun's cascade shadow map.
    /// Retail casts no shadow map over zone geometry: its ShadowRenderer is a
    /// per-model-instance actor decal
    /// (research/XIClient/src/XIClient/include/World/Model/ModelInstance.h
    /// ModelInstance::shadowRenderer, reached from
    /// research/XIClient/src/XIClient/source/Rendering/ModelRenderer.cpp
    /// ModelRenderer::Draw54). Every visible placement re-drawn per cascade
    /// is the dominant render-thread cost in a town, so no preset turns it on.
    #[serde(default)]
    pub zone_shadow_cast: bool,

    #[serde(default)]
    pub depth_of_field: bool,

    #[serde(default = "default_dof_aperture")]
    pub dof_aperture_f_stops: f32,

    #[serde(default)]
    pub zone_line_display: ZoneLineDisplay,

    #[serde(default)]
    pub enhanced_actor_arrival: bool,

    #[serde(default)]
    pub minimap_radar: MinimapRadar,

    #[serde(default = "default_render_scale")]
    pub render_scale: f32,

    /// Whether the window is fullscreen at all. Display preference like VSync,
    /// doesn't touch the quality preset. `FFXI_FULLSCREEN` env var still wins at
    /// startup. When on, `windowed_fullscreen` picks exclusive vs borderless.
    #[serde(default)]
    pub fullscreen: bool,

    /// When `fullscreen` is on, choose borderless windowed-fullscreen (true)
    /// instead of exclusive/true fullscreen (false). Ignored while windowed.
    #[serde(default)]
    pub windowed_fullscreen: bool,
}

pub const DEFAULT_SHADOWED_LIGHTS: u32 = 2;
pub const SHADOWED_LIGHTS_SLOTS: &[u32] = &[0, 1, 2, 3, 4];
pub const DEFAULT_LIGHT_FLICKER: bool = true;
// How many dynamic point lights illuminate zone/actor surfaces at once (the
// nearest N to the viewer/actor). The old fixed cap was 4; more lights let a
// wider spread of lamps light their surroundings before you reach them. Capped
// by MAX_POINT_LIGHTS (the shader array length).
pub const DEFAULT_MODEL_LIGHT_COUNT: u32 = 8;
pub const MIN_MODEL_LIGHT_COUNT: u32 = 4;
pub const MODEL_LIGHT_COUNT_SLOTS: &[u32] = &[MIN_MODEL_LIGHT_COUNT, 8, 12, 16];

// Lower f-stop = wider aperture = stronger background blur. f/2.8 is a tasteful
// cinematic default once the user opts into DoF.
pub const DEFAULT_DOF_APERTURE: f32 = 2.8;

// 1.0 = render the 3D scene at the window's native resolution (the byte-identical
// default; no off-screen target, no composite camera). Below 1.0 downscales the
// 3D buffer for performance and upscales to the window; above 1.0 supersamples.
pub const DEFAULT_RENDER_SCALE: f32 = 1.0;

// Retail derives its vertical fov from a projection focal length over a fixed
// half-height: fovy = 2*atan2f(192, ProjectionFocalLength)
// (research/XIClient/src/XIClient/source/World/Generator/Effects/CMoElem.cpp CMoElem::VirtOt1 fovy).
pub const RETAIL_PROJECTION_HALF_HEIGHT: f32 = 192.0;
// research/XIClient/src/XIClient/source/World/Camera/CameraManager.cpp CameraManager::ResetCameraState:
// SetProjectionFocalLength(350.0f) is the default; cutscene/zoom effects animate it.
pub const RETAIL_DEFAULT_FOCAL_LENGTH: f32 = 350.0;
// = retail_default_fov_deg(); f32::atan is not const fn, so the derived value is
// pinned by the default_fov_derives_from_retail_focal_length guard test.
pub const DEFAULT_FOV_DEG: f32 = 57.495_83;

// Debug menu Camera_leash row (camera_collision.rs resolve_camera): the
// focus dead zone in yalms. The row steps it by 0.1 yalms; 0 turns the
// leash off. The top used to be 2.0, which capped the row below the slack a locked
// chase camera shows in retail (see LOCKED_EYE_INNER_EDGE_YALMS in the client's camera
// collision module for the retail-side bounds), so it is 4.0 now; nothing that
// shipped at 2.0 changes value.
pub const DEFAULT_CAMERA_LEASH_YALMS: f32 = 0.0;
pub const CAMERA_LEASH_STEP_YALMS: f32 = 0.1;
pub const CAMERA_LEASH_MAX_YALMS: f32 = 4.0;

// The FOV row steps in whole degrees, so anything inside half a step of the
// derived default is the default.
pub const FOV_PARITY_EPSILON_DEG: f32 = 0.5;

pub fn retail_default_fov_deg() -> f32 {
    (2.0 * (RETAIL_PROJECTION_HALF_HEIGHT / RETAIL_DEFAULT_FOCAL_LENGTH).atan()).to_degrees()
}

pub fn default_shadowed_lights() -> u32 {
    DEFAULT_SHADOWED_LIGHTS
}
pub fn default_light_flicker() -> bool {
    DEFAULT_LIGHT_FLICKER
}
pub fn default_model_light_count() -> u32 {
    DEFAULT_MODEL_LIGHT_COUNT
}
pub fn default_faithful_shadow_receive() -> bool {
    true
}
pub fn default_character_shadow_cast() -> bool {
    false
}
pub fn default_dof_aperture() -> f32 {
    DEFAULT_DOF_APERTURE
}
pub fn default_render_scale() -> f32 {
    DEFAULT_RENDER_SCALE
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self::for_level(QualityPreset::Low, FidelityMode::Reference)
    }
}

// wgpu/Bevy require power-of-two DirectionalLightShadowMap sizes; a non-PoT slot
// (e.g. 3072) is silently rounded up by bevy_light, so the menu value would lie.
pub const SHADOW_MAP_SIZE_SLOTS: &[u32] = &[1024, 2048, 4096];
pub const SHADOW_CASCADE_COUNT_SLOTS: &[u32] = &[2, 3, 4];
pub const SHADOW_MAX_DISTANCE_SLOTS: &[f32] = &[100.0, 200.0, 300.0, 700.0, 1100.0];
pub const BLOOM_SLOTS: &[f32] = &[0.0, 0.04, 0.08, 0.12, 0.16];
pub const FOG_STEP_SLOTS: &[u32] = &[32, 64, 96, 128];

pub const DRAW_DISTANCE_SCALE_SLOTS: &[f32] = &[
    0.5,
    0.75,
    ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE,
    1.25,
    1.5,
    2.0,
];
pub const FOV_SLOTS: &[f32] = &[
    50.0,
    55.0,
    DEFAULT_FOV_DEG,
    60.0,
    65.0,
    70.0,
    75.0,
    80.0,
    85.0,
    90.0,
    95.0,
    100.0,
];

#[cfg(not(target_arch = "wasm32"))]
pub const AA_SLOTS: &[AaMode] = &[
    AaMode::Off,
    AaMode::Msaa2,
    AaMode::Msaa4,
    AaMode::Msaa8,
    AaMode::Taa,
];

#[cfg(target_arch = "wasm32")]
pub const AA_SLOTS: &[AaMode] = &[AaMode::Off, AaMode::Msaa2, AaMode::Msaa4, AaMode::Msaa8];

pub const DLSS_QUALITY_SLOTS: &[DlssQuality] = &[
    DlssQuality::Auto,
    DlssQuality::Dlaa,
    DlssQuality::Quality,
    DlssQuality::Balanced,
    DlssQuality::Performance,
    DlssQuality::UltraPerformance,
];

pub const PRESET_CYCLE: &[QualityPreset] = &[
    QualityPreset::Minimum,
    QualityPreset::Low,
    QualityPreset::Medium,
    QualityPreset::High,
    QualityPreset::Ultra,
    QualityPreset::Maximum,
];

pub const TEXTURE_FILTERING_CYCLE: &[TextureFiltering] = &[
    TextureFiltering::Vanilla,
    TextureFiltering::Aniso2x,
    TextureFiltering::Aniso4x,
    TextureFiltering::Aniso8x,
    TextureFiltering::Aniso16x,
];

pub const DYNAMIC_LIGHTS_CYCLE: &[DynamicLights] = &[
    DynamicLights::Off,
    DynamicLights::Vanilla,
    DynamicLights::Enhanced,
];

pub const ZONE_LINE_DISPLAY_CYCLE: &[ZoneLineDisplay] = &[
    ZoneLineDisplay::Off,
    ZoneLineDisplay::Pillar,
    ZoneLineDisplay::Gate,
];

pub const MINIMAP_RADAR_CYCLE: &[MinimapRadar] = &[MinimapRadar::Vanilla, MinimapRadar::Enhanced];

pub const DOF_APERTURE_SLOTS: &[f32] = &[1.4, 2.0, 2.8, 4.0, 5.6, 8.0];

/// NR menu slots (RenoDX addon parity): intensity starts at the parser's no-op
/// value and one notch above it; tone/structure span off..double.
pub const NR_INTENSITY_SLOTS: &[f32] = &[0.5, 0.75, 1.0, 1.01, 1.25, 1.5, 2.0];
pub const NR_TONE_STRUCTURE_SLOTS: &[f32] = &[0.0, 0.5, 1.0, 1.5, 2.0];

// Sub-1.0 downscales the 3D buffer (perf); 1.0 is native; >1.0 supersamples (SSAA).
// 1.0 must stay in this list — it's the default and the no-op path.
// 30 matches retail's native cadence; 0 = Off (framepace Auto). A flat cap
// stabilizes pacing on ProMotion panels (measured 2026-07-31: /fps 60 smoothed
// crowd judder even with vsync headroom above 60).
pub const FPS_CAP_SLOTS: &[u32] = &[0, 30, 60, 120];

pub const RENDER_SCALE_SLOTS: &[f32] = &[0.5, 0.67, 0.75, 0.85, 1.0, 1.25, 1.5, 2.0];

impl GraphicsSettings {
    /// Settings for one cell of the preset table: a quality level on one
    /// fidelity axis. A Reference cell is the Enhanced cell after
    /// [`Self::reference_clamped`], at the full Clipping Plane distance.
    pub fn for_level(preset: QualityPreset, fidelity: FidelityMode) -> Self {
        let enhanced = Self::for_preset(preset);
        match fidelity {
            FidelityMode::Enhanced => enhanced,
            FidelityMode::Reference => Self {
                // Kuluu scales the zone fog range with this lever too, and the
                // original fog response to Clipping Plane is unobserved. A
                // lower value darkened the Mog House walls by 40%
                // (artifacts/fk50.36-c7a1), so cells keep the Config default.
                draw_distance_scale: ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE,
                ..enhanced.reference_clamped()
            },
        }
    }

    /// The Enhanced cell of a quality level: the preset table from before the
    /// fidelity axis. Enhanced Minimum puts every lever at its cheapest (no
    /// shadow pass casters, no DAT point lights, the shortest view distance).
    pub fn for_preset(preset: QualityPreset) -> Self {
        let aa_default = AaMode::Msaa4;
        match preset {
            QualityPreset::Minimum => Self {
                preset,
                fidelity: FidelityMode::Enhanced,
                shadow_map_size: 1024,
                shadow_cascade_count: 2,
                shadow_max_distance: 100.0,
                anti_aliasing: AaMode::Off,
                dlss_quality: DlssQuality::Auto,
                neural_uplift: false,
                nr_intensity: default_nr_intensity(),
                nr_local_tone_strength: default_nr_local_tone(),
                nr_structure_strength: default_nr_structure(),
                dlss_supported: false,
                dlss_menu_enabled: false,
                mob_hp_under: false,
                ignore_knockback_self: false,
                texture_filtering: TextureFiltering::Vanilla,
                bloom_intensity: 0.0,
                volumetric_fog: false,
                fog_step_count: 32,
                draw_distance_scale: 0.5,
                vsync: true,
                vibration: true,
                fps_cap: 0,
                fov_deg: DEFAULT_FOV_DEG,
                ui_scale: 1.0,
                camera_spring: true,
                camera_leash_yalms: DEFAULT_CAMERA_LEASH_YALMS,
                chat_layout: ChatLayout::default(),
                debug_chat: false,
                dynamic_lights: DynamicLights::Off,
                shadowed_lights: 0,
                light_flicker: false,
                model_light_count: MIN_MODEL_LIGHT_COUNT,
                character_render_path: CharacterRenderPath::FfxiFaithful,
                realistic_character_lighting: false,
                faithful_shadow_receive: false,
                character_shadow_cast: false,
                zone_shadow_cast: false,
                depth_of_field: false,
                dof_aperture_f_stops: DEFAULT_DOF_APERTURE,
                zone_line_display: ZoneLineDisplay::Off,
                enhanced_actor_arrival: false,
                minimap_radar: MinimapRadar::Vanilla,
                render_scale: DEFAULT_RENDER_SCALE,
                fullscreen: false,
                windowed_fullscreen: false,
            },
            QualityPreset::Low => Self {
                preset,
                fidelity: FidelityMode::Enhanced,
                shadow_map_size: 1024,
                shadow_cascade_count: 2,
                shadow_max_distance: 200.0,
                anti_aliasing: AaMode::Off,
                dlss_quality: DlssQuality::Auto,
                neural_uplift: false,
                nr_intensity: default_nr_intensity(),
                nr_local_tone_strength: default_nr_local_tone(),
                nr_structure_strength: default_nr_structure(),
                dlss_supported: false,
                dlss_menu_enabled: false,
                mob_hp_under: false,
                ignore_knockback_self: false,
                texture_filtering: TextureFiltering::Vanilla,
                bloom_intensity: 0.0,
                volumetric_fog: false,
                fog_step_count: 32,
                draw_distance_scale: ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE,
                vsync: true,
                vibration: true,
                fps_cap: 0,
                fov_deg: DEFAULT_FOV_DEG,
                ui_scale: 1.0,
                camera_spring: true,
                camera_leash_yalms: DEFAULT_CAMERA_LEASH_YALMS,
                chat_layout: ChatLayout::default(),
                debug_chat: false,
                dynamic_lights: DynamicLights::Vanilla,
                shadowed_lights: DEFAULT_SHADOWED_LIGHTS,
                light_flicker: DEFAULT_LIGHT_FLICKER,
                model_light_count: DEFAULT_MODEL_LIGHT_COUNT,
                character_render_path: CharacterRenderPath::FfxiFaithful,
                realistic_character_lighting: false,
                faithful_shadow_receive: true,
                character_shadow_cast: false,
                zone_shadow_cast: false,
                depth_of_field: false,
                dof_aperture_f_stops: DEFAULT_DOF_APERTURE,
                zone_line_display: ZoneLineDisplay::Off,
                enhanced_actor_arrival: false,
                minimap_radar: MinimapRadar::Vanilla,
                render_scale: DEFAULT_RENDER_SCALE,
                fullscreen: false,
                windowed_fullscreen: false,
            },
            QualityPreset::Medium => Self {
                preset,
                fidelity: FidelityMode::Enhanced,
                shadow_map_size: 2048,
                shadow_cascade_count: 3,
                shadow_max_distance: 300.0,
                anti_aliasing: aa_default,
                dlss_quality: DlssQuality::Auto,
                neural_uplift: false,
                nr_intensity: default_nr_intensity(),
                nr_local_tone_strength: default_nr_local_tone(),
                nr_structure_strength: default_nr_structure(),
                dlss_supported: false,
                dlss_menu_enabled: false,
                mob_hp_under: false,
                ignore_knockback_self: false,
                texture_filtering: TextureFiltering::Aniso2x,
                bloom_intensity: 0.04,
                volumetric_fog: false,
                fog_step_count: 64,
                draw_distance_scale: ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE,
                vsync: true,
                vibration: true,
                fps_cap: 0,
                fov_deg: DEFAULT_FOV_DEG,
                ui_scale: 1.0,
                camera_spring: true,
                camera_leash_yalms: DEFAULT_CAMERA_LEASH_YALMS,
                chat_layout: ChatLayout::default(),
                debug_chat: false,
                dynamic_lights: DynamicLights::Vanilla,
                shadowed_lights: DEFAULT_SHADOWED_LIGHTS,
                light_flicker: DEFAULT_LIGHT_FLICKER,
                model_light_count: DEFAULT_MODEL_LIGHT_COUNT,
                character_render_path: CharacterRenderPath::FfxiFaithful,
                realistic_character_lighting: false,
                faithful_shadow_receive: true,
                character_shadow_cast: false,
                zone_shadow_cast: false,
                depth_of_field: false,
                dof_aperture_f_stops: DEFAULT_DOF_APERTURE,
                zone_line_display: ZoneLineDisplay::Off,
                enhanced_actor_arrival: false,
                minimap_radar: MinimapRadar::Vanilla,
                render_scale: DEFAULT_RENDER_SCALE,
                fullscreen: false,
                windowed_fullscreen: false,
            },
            QualityPreset::High => Self {
                preset,
                fidelity: FidelityMode::Enhanced,
                shadow_map_size: 2048,
                shadow_cascade_count: 3,
                shadow_max_distance: 700.0,
                anti_aliasing: aa_default,
                dlss_quality: DlssQuality::Auto,
                neural_uplift: false,
                nr_intensity: default_nr_intensity(),
                nr_local_tone_strength: default_nr_local_tone(),
                nr_structure_strength: default_nr_structure(),
                dlss_supported: false,
                dlss_menu_enabled: false,
                mob_hp_under: false,
                ignore_knockback_self: false,
                texture_filtering: TextureFiltering::Aniso4x,
                bloom_intensity: 0.08,
                volumetric_fog: false,
                fog_step_count: 64,
                draw_distance_scale: ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE,
                vsync: true,
                vibration: true,
                fps_cap: 0,
                fov_deg: DEFAULT_FOV_DEG,
                ui_scale: 1.0,
                camera_spring: true,
                camera_leash_yalms: DEFAULT_CAMERA_LEASH_YALMS,
                chat_layout: ChatLayout::default(),
                debug_chat: false,
                dynamic_lights: DynamicLights::Vanilla,
                shadowed_lights: DEFAULT_SHADOWED_LIGHTS,
                light_flicker: DEFAULT_LIGHT_FLICKER,
                model_light_count: DEFAULT_MODEL_LIGHT_COUNT,
                character_render_path: CharacterRenderPath::FfxiFaithful,
                realistic_character_lighting: false,
                faithful_shadow_receive: true,
                character_shadow_cast: true,
                zone_shadow_cast: false,
                depth_of_field: false,
                dof_aperture_f_stops: DEFAULT_DOF_APERTURE,
                zone_line_display: ZoneLineDisplay::Off,
                enhanced_actor_arrival: false,
                minimap_radar: MinimapRadar::Vanilla,
                render_scale: DEFAULT_RENDER_SCALE,
                fullscreen: false,
                windowed_fullscreen: false,
            },
            QualityPreset::Ultra => Self {
                preset,
                fidelity: FidelityMode::Enhanced,
                shadow_map_size: 4096,
                shadow_cascade_count: 4,
                shadow_max_distance: 1100.0,
                // MSAA8 rather than TAA: TAA needs a motion-vector camera prepass,
                // which forces every zone/character draw through a second geometry
                // pass. No preset should silently pay that — the prepass is opt-in
                // via Depth of Field only. TAA stays available as a manual choice.
                anti_aliasing: AaMode::Msaa8,
                dlss_quality: DlssQuality::Auto,
                neural_uplift: false,
                nr_intensity: default_nr_intensity(),
                nr_local_tone_strength: default_nr_local_tone(),
                nr_structure_strength: default_nr_structure(),
                dlss_supported: false,
                dlss_menu_enabled: false,
                mob_hp_under: false,
                ignore_knockback_self: false,
                texture_filtering: TextureFiltering::Aniso8x,
                bloom_intensity: 0.12,
                volumetric_fog: true,
                fog_step_count: 96,
                draw_distance_scale: 1.5,
                vsync: true,
                vibration: true,
                fps_cap: 0,
                fov_deg: DEFAULT_FOV_DEG,
                ui_scale: 1.0,
                camera_spring: true,
                camera_leash_yalms: DEFAULT_CAMERA_LEASH_YALMS,
                chat_layout: ChatLayout::default(),
                debug_chat: false,
                dynamic_lights: DynamicLights::Enhanced,
                shadowed_lights: 4,
                light_flicker: DEFAULT_LIGHT_FLICKER,
                model_light_count: 12,
                character_render_path: CharacterRenderPath::FfxiFaithful,
                realistic_character_lighting: false,
                faithful_shadow_receive: true,
                character_shadow_cast: true,
                zone_shadow_cast: false,
                depth_of_field: false,
                dof_aperture_f_stops: DEFAULT_DOF_APERTURE,
                zone_line_display: ZoneLineDisplay::Off,
                enhanced_actor_arrival: false,
                minimap_radar: MinimapRadar::Vanilla,
                render_scale: DEFAULT_RENDER_SCALE,
                fullscreen: false,
                windowed_fullscreen: false,
            },

            QualityPreset::Maximum => Self {
                preset,
                fidelity: FidelityMode::Enhanced,
                shadow_map_size: 4096,
                shadow_cascade_count: 4,
                shadow_max_distance: 1100.0,
                anti_aliasing: AaMode::Msaa8,
                dlss_quality: DlssQuality::Auto,
                neural_uplift: false,
                nr_intensity: default_nr_intensity(),
                nr_local_tone_strength: default_nr_local_tone(),
                nr_structure_strength: default_nr_structure(),
                dlss_supported: false,
                dlss_menu_enabled: false,
                mob_hp_under: false,
                ignore_knockback_self: false,
                texture_filtering: TextureFiltering::Aniso16x,
                bloom_intensity: 0.16,
                volumetric_fog: true,
                fog_step_count: 128,
                draw_distance_scale: 2.0,
                vsync: true,
                vibration: true,
                fps_cap: 0,
                fov_deg: DEFAULT_FOV_DEG,
                ui_scale: 1.0,
                camera_spring: true,
                camera_leash_yalms: DEFAULT_CAMERA_LEASH_YALMS,
                chat_layout: ChatLayout::default(),
                debug_chat: false,
                dynamic_lights: DynamicLights::Enhanced,
                shadowed_lights: 4,
                light_flicker: DEFAULT_LIGHT_FLICKER,
                model_light_count: 16,
                character_render_path: CharacterRenderPath::FfxiFaithful,
                realistic_character_lighting: false,
                faithful_shadow_receive: true,
                character_shadow_cast: true,
                zone_shadow_cast: true,
                depth_of_field: true,
                dof_aperture_f_stops: DEFAULT_DOF_APERTURE,
                zone_line_display: ZoneLineDisplay::Off,
                enhanced_actor_arrival: false,
                minimap_radar: MinimapRadar::Vanilla,
                render_scale: DEFAULT_RENDER_SCALE,
                fullscreen: false,
                windowed_fullscreen: false,
            },

            QualityPreset::Custom => Self {
                preset,
                ..Self::for_preset(QualityPreset::Low)
            },
        }
    }

    pub fn character_path(&self) -> CharacterRenderPath {
        match std::env::var("FFXI_CHARACTER_PATH").ok().as_deref() {
            Some("ffxi") | Some("faithful") => CharacterRenderPath::FfxiFaithful,
            Some("bevy") | Some("standard") => CharacterRenderPath::BevyStandard,
            _ => self.character_render_path,
        }
    }

    /// A two-state row's value, tagged by which side is faithful
    /// (`GraphicsField::bool_parity`).
    fn toggle_label(&self, field: GraphicsField, on: bool) -> String {
        parity_label(bool_label(on), field.bool_parity().of(on))
    }

    /// The menu text for one row. Arm notes: AntiAliasing reads "DLSS (N/A)"
    /// when a json landed us on Dlss while this machine/build can't run it or
    /// the Vanilla+ gate is closed; the off end of the bloom slider is the
    /// faithful one (the original client has no bloom); Fov spells "deg"
    /// rather than the degree sign (the bundled menu font has no glyph for
    /// it); RenderScale reads "DLSS" while active (DLSS owns internal
    /// resolution; the manual scale is parked until DLSS is off); the Dlss
    /// row reads N/A while the runtime can't run it or the Retail+ gate is
    /// closed; the live NR rows read N/A while not selectable, values
    /// otherwise (the knobs stay adjustable before the toggle flips on).
    pub fn value_label(&self, field: GraphicsField) -> String {
        match field {
            GraphicsField::Preset => self.preset.label(),
            GraphicsField::Fidelity => self.fidelity.label(),
            GraphicsField::ShadowMapSize => format!("{}px", self.shadow_map_size),
            GraphicsField::ShadowCascadeCount => format!("{}", self.shadow_cascade_count),
            GraphicsField::ShadowMaxDistance => format!("{:.0}m", self.shadow_max_distance),
            GraphicsField::AntiAliasing => {
                if matches!(self.anti_aliasing, AaMode::Dlss) && !self.dlss_selectable() {
                    "DLSS (N/A)".to_string()
                } else {
                    self.anti_aliasing.label()
                }
            }
            GraphicsField::TextureFiltering => self.texture_filtering.label(),
            GraphicsField::BloomIntensity => {
                if self.bloom_intensity <= 1e-3 {
                    parity_label("Off", Parity::Vanilla)
                } else {
                    parity_label(&format!("{:.2}", self.bloom_intensity), Parity::Enhanced)
                }
            }
            GraphicsField::VolumetricFog => self.toggle_label(field, self.volumetric_fog),
            GraphicsField::FogStepCount => format!("{}", self.fog_step_count),
            GraphicsField::DrawDistanceScale => {
                if self.draw_distance_scale == ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE {
                    format!("{:.2}x (vanilla)", self.draw_distance_scale)
                } else {
                    format!("{:.2}x", self.draw_distance_scale)
                }
            }
            GraphicsField::VSync => self.toggle_label(field, self.vsync),
            GraphicsField::Fullscreen => self.toggle_label(field, self.fullscreen),
            GraphicsField::Windowed => self.toggle_label(field, self.windowed_fullscreen),
            GraphicsField::FrameRateCap => match self.fps_cap {
                0 => "Off".into(),
                n => format!("{n} fps"),
            },
            GraphicsField::Fov => {
                let name = format!("{:.0} deg", self.fov_deg);
                let parity = if (self.fov_deg - DEFAULT_FOV_DEG).abs() < FOV_PARITY_EPSILON_DEG {
                    Parity::Vanilla
                } else {
                    Parity::Enhanced
                };
                parity_label(&name, parity)
            }
            GraphicsField::UiScale => format!("{:.0}%", self.ui_scale * 100.0),
            GraphicsField::CameraSpring => self.toggle_label(field, self.camera_spring),
            GraphicsField::ChatLayout => self.chat_layout.label(),
            GraphicsField::Vibration => self.toggle_label(field, self.vibration),
            GraphicsField::DebugChat => self.toggle_label(field, self.debug_chat),

            GraphicsField::DynamicLights => {
                if self.dynamic_lights == DynamicLights::Enhanced && !self.lights_fine_is_default()
                {
                    parity_label("Custom", Parity::Enhanced)
                } else {
                    self.dynamic_lights.label()
                }
            }
            GraphicsField::ShadowedLights => format!("{}", self.shadowed_lights),
            GraphicsField::LightFlicker => self.toggle_label(field, self.light_flicker),
            GraphicsField::ModelLightCount => format!("{}", self.model_light_count),

            GraphicsField::CharacterLighting => {
                if self.realistic_character_lighting {
                    parity_label("Realistic", Parity::Enhanced)
                } else {
                    parity_label("FFXI", Parity::Vanilla)
                }
            }
            GraphicsField::CharacterShadowReceive => {
                self.toggle_label(field, self.faithful_shadow_receive)
            }
            GraphicsField::CharacterShadowCast => {
                self.toggle_label(field, self.character_shadow_cast)
            }
            GraphicsField::ZoneShadowCast => self.toggle_label(field, self.zone_shadow_cast),
            GraphicsField::DepthOfField => self.toggle_label(field, self.depth_of_field),
            GraphicsField::DofAperture => format!("f/{:.1}", self.dof_aperture_f_stops),
            GraphicsField::ZoneLineDisplay => self.zone_line_display.label(),
            GraphicsField::ActorArrival => {
                if self.enhanced_actor_arrival {
                    parity_label("Luminous", Parity::Enhanced)
                } else {
                    parity_label("Fade", Parity::Vanilla)
                }
            }
            GraphicsField::MinimapRadar => self.minimap_radar.label(),
            GraphicsField::RenderScale => {
                if self.dlss_active() {
                    "DLSS".to_string()
                } else {
                    format!("{:.0}%", self.render_scale * 100.0)
                }
            }
            GraphicsField::Dlss => {
                if !self.dlss_selectable() {
                    "N/A".to_string()
                } else if matches!(self.anti_aliasing, AaMode::Dlss) {
                    "On".to_string()
                } else {
                    "Off".to_string()
                }
            }
            GraphicsField::DlssQuality => {
                if self.dlss_selectable() {
                    self.dlss_quality.label()
                } else {
                    "N/A".to_string()
                }
            }
            GraphicsField::DlssNeuralUplift => {
                if !self.nr_selectable() {
                    "N/A".to_string()
                } else {
                    bool_label(self.neural_uplift).into()
                }
            }
            GraphicsField::DlssNrIntensity => {
                if self.nr_selectable() {
                    format!("{:.2}", self.nr_intensity)
                } else {
                    "N/A".to_string()
                }
            }
            GraphicsField::DlssNrLocalTone => {
                if self.nr_selectable() {
                    format!("{:.2}", self.nr_local_tone_strength)
                } else {
                    "N/A".to_string()
                }
            }
            GraphicsField::DlssNrStructure => {
                if self.nr_selectable() {
                    format!("{:.2}", self.nr_structure_strength)
                } else {
                    "N/A".to_string()
                }
            }
        }
    }

    /// Cycles one menu row by `delta` slots, then keeps the fidelity axis
    /// honest. Preset and Fidelity rows land on a clamped cell in Reference.
    /// Any other row that leaves a Reference cell switches the axis to
    /// Enhanced, so Reference never draws an enhancement or a reduction.
    pub fn cycle(&mut self, field: GraphicsField, delta: i32) {
        let before = self.clone();
        self.cycle_lever(field, delta);
        // A refused or zero step leaves the selection as it was.
        if *self == before {
            return;
        }
        match field {
            GraphicsField::Preset | GraphicsField::Fidelity => {
                if self.fidelity == FidelityMode::Reference {
                    *self = self.reference_clamped();
                }
            }
            _ => self.reconcile_fidelity(),
        }
    }

    /// A copy on the Reference axis: every enhancement lever at its reference
    /// value, cost levers and reference Config fields unchanged. The
    /// classification behind each line is in docs/graphics-presets.md.
    pub fn reference_clamped(&self) -> Self {
        let mut clamped = Self {
            fidelity: FidelityMode::Reference,
            // Clipping Plane spans 0.50 to 1.00 of the authored distance.
            draw_distance_scale: self
                .draw_distance_scale
                .min(ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE),
            fov_deg: DEFAULT_FOV_DEG,
            // Off removes authored lamps and Lamps + Shadows adds point shadows.
            dynamic_lights: DynamicLights::Vanilla,
            ..self.clone()
        };
        for lever in EnhancedLever::ALL {
            lever.clamp(&mut clamped);
        }
        clamped
    }

    /// True when these levers equal their Reference clamp, whichever axis is
    /// selected.
    pub fn is_reference_clean(&self) -> bool {
        let reference = self.reference_clamped();
        Self {
            fidelity: FidelityMode::Reference,
            ..self.clone()
        } == reference
    }

    /// Moves a Reference selection to Enhanced when a direct write (a slash
    /// command, a hand-edited file) left an enhancement or reduction on.
    pub fn reconcile_fidelity(&mut self) {
        if self.fidelity == FidelityMode::Reference && !self.is_reference_clean() {
            self.fidelity = FidelityMode::Enhanced;
        }
    }

    /// Gives a graphics.json written before the fidelity axis its axis. The
    /// Minimum preset becomes Reference Minimum, which restores the authored
    /// lamps the old Minimum turned off. Every other preset, Custom included,
    /// keeps its levers on the Enhanced axis.
    pub fn adopt_legacy_preset(&mut self) {
        if self.preset == QualityPreset::Minimum {
            *self = Self {
                draw_distance_scale: ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE,
                ..self.reference_clamped()
            };
        } else {
            self.fidelity = FidelityMode::Enhanced;
        }
    }

    /// Cycles one row's value; [`Self::cycle`] wraps it. Preset pulls the per-frame-cost
    /// lighting/shadow levers (light mode, zone casting, the realistic
    /// shading path) from the preset so "Low" means low, while the Enhanced
    /// fine knobs and shadow receipt stay sticky (inert or cheap); presets do
    /// not own DLSS (no preset turns it on or off; the preset's own
    /// anti_aliasing applies only when DLSS wasn't the active mode going in)
    /// nor NR (DLSS-family) nor the Retail+ gates (user choices). The
    /// AntiAliasing cycler excludes Dlss: the explicit DLSS on/off row owns
    /// that transition, and a json landing us on Dlss cycles from slot 0, so
    /// one click lands on a real mode. RenderScale and the Dlss row refuse
    /// while DLSS owns internal resolution or isn't selectable; turning
    /// DLSS off lands on AA Off. DlssQuality flows into the live camera via
    /// the AA respawn key, with no preset reset. The live NR rows refuse
    /// while not selectable.
    fn cycle_lever(&mut self, field: GraphicsField, delta: i32) {
        match field {
            GraphicsField::Preset => {
                let (sl, lf) = (self.shadowed_lights, self.light_flicker);
                let receive = self.faithful_shadow_receive;
                let zld = self.zone_line_display;
                let arrival = self.enhanced_actor_arrival;
                let minimap_radar = self.minimap_radar;
                let chat_layout = self.chat_layout;
                let debug_chat = self.debug_chat;
                let ui_scale = self.ui_scale;
                let vsync = self.vsync;
                let vibration = self.vibration;
                let fps_cap = self.fps_cap;
                let was_dlss = matches!(self.anti_aliasing, AaMode::Dlss);
                let dlss_quality = self.dlss_quality;
                let dlss_supported = self.dlss_supported;
                let (dlss_menu_enabled, mob_hp_under) = (self.dlss_menu_enabled, self.mob_hp_under);
                let nr = (
                    self.neural_uplift,
                    self.nr_intensity,
                    self.nr_local_tone_strength,
                    self.nr_structure_strength,
                );
                let next =
                    cycle_slot(self.preset, PRESET_CYCLE, delta).unwrap_or(QualityPreset::Low);
                *self = Self::for_level(next, self.fidelity);
                self.shadowed_lights = sl;
                self.light_flicker = lf;
                self.faithful_shadow_receive = receive;
                self.zone_line_display = zld;
                self.enhanced_actor_arrival = arrival;
                self.minimap_radar = minimap_radar;
                self.ui_scale = ui_scale;
                self.chat_layout = chat_layout;
                self.debug_chat = debug_chat;
                self.vsync = vsync;
                self.vibration = vibration;
                self.fps_cap = fps_cap;
                self.dlss_quality = dlss_quality;
                self.dlss_supported = dlss_supported;
                self.dlss_menu_enabled = dlss_menu_enabled;
                self.mob_hp_under = mob_hp_under;
                (
                    self.neural_uplift,
                    self.nr_intensity,
                    self.nr_local_tone_strength,
                    self.nr_structure_strength,
                ) = nr;
                if was_dlss {
                    self.anti_aliasing = AaMode::Dlss;
                }
            }
            GraphicsField::Fidelity => {
                if delta == 0 {
                    return;
                }
                self.fidelity = match self.fidelity {
                    FidelityMode::Reference => FidelityMode::Enhanced,
                    FidelityMode::Enhanced => FidelityMode::Reference,
                };
                // A named level takes its cell on the new axis. Custom keeps
                // its levers; the Reference clamp in `cycle` still applies.
                if self.preset != QualityPreset::Custom {
                    self.cycle_lever(GraphicsField::Preset, 0);
                }
            }
            GraphicsField::ShadowMapSize => {
                self.shadow_map_size =
                    cycle_slot_u32(self.shadow_map_size, SHADOW_MAP_SIZE_SLOTS, delta);
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::ShadowCascadeCount => {
                self.shadow_cascade_count =
                    cycle_slot_u32(self.shadow_cascade_count, SHADOW_CASCADE_COUNT_SLOTS, delta);
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::ShadowMaxDistance => {
                self.shadow_max_distance =
                    cycle_slot_f32(self.shadow_max_distance, SHADOW_MAX_DISTANCE_SLOTS, delta);
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::AntiAliasing => {
                self.anti_aliasing =
                    cycle_slot(self.anti_aliasing, AA_SLOTS, delta).unwrap_or(AaMode::Msaa4);
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::TextureFiltering => {
                self.texture_filtering =
                    cycle_slot(self.texture_filtering, TEXTURE_FILTERING_CYCLE, delta)
                        .unwrap_or(TextureFiltering::Aniso4x);
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::BloomIntensity => {
                self.bloom_intensity = cycle_slot_f32(self.bloom_intensity, BLOOM_SLOTS, delta);
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::VolumetricFog => {
                self.volumetric_fog = !self.volumetric_fog;
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::FogStepCount => {
                self.fog_step_count = cycle_slot_u32(self.fog_step_count, FOG_STEP_SLOTS, delta);
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::DrawDistanceScale => {
                self.draw_distance_scale =
                    cycle_slot_f32(self.draw_distance_scale, DRAW_DISTANCE_SCALE_SLOTS, delta);
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::VSync => {
                self.vsync = !self.vsync;
            }
            GraphicsField::Fullscreen => {
                // A quality preset shouldn't be reset just because the user
                // toggled fullscreen — this is a display preference, not a
                // preset-influencing knob. Same treatment as VSync.
                self.fullscreen = !self.fullscreen;
            }
            GraphicsField::Windowed => {
                // Chooses borderless (windowed) fullscreen vs exclusive. Only
                // has a visible effect while Fullscreen is on; when windowed
                // the flag is stored but the window stays a normal window.
                self.windowed_fullscreen = !self.windowed_fullscreen;
            }
            GraphicsField::FrameRateCap => {
                self.fps_cap = cycle_slot_u32(self.fps_cap, FPS_CAP_SLOTS, delta);
            }
            GraphicsField::CameraSpring => {
                if delta != 0 {
                    self.camera_spring = !self.camera_spring;
                }
            }
            GraphicsField::Vibration => {
                if delta != 0 {
                    self.vibration = !self.vibration;
                }
            }
            GraphicsField::DebugChat => {
                if delta != 0 {
                    self.debug_chat = !self.debug_chat;
                }
            }
            GraphicsField::ChatLayout => {
                self.chat_layout =
                    cycle_slot(self.chat_layout, ChatLayout::SLOTS, delta).unwrap_or_default();
            }
            GraphicsField::UiScale => {
                self.ui_scale = cycle_slot_f32(
                    self.ui_scale,
                    &[0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0],
                    delta,
                );
            }
            GraphicsField::Fov => {
                self.fov_deg = cycle_slot_f32(self.fov_deg, FOV_SLOTS, delta);
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::DynamicLights => {
                self.dynamic_lights = cycle_slot(self.dynamic_lights, DYNAMIC_LIGHTS_CYCLE, delta)
                    .unwrap_or(DynamicLights::Vanilla);
                self.shadowed_lights = DEFAULT_SHADOWED_LIGHTS;
                self.light_flicker = DEFAULT_LIGHT_FLICKER;
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::ShadowedLights => {
                self.shadowed_lights =
                    cycle_slot_u32(self.shadowed_lights, SHADOWED_LIGHTS_SLOTS, delta);
            }
            GraphicsField::LightFlicker => {
                self.light_flicker = !self.light_flicker;
            }
            GraphicsField::ModelLightCount => {
                self.model_light_count =
                    cycle_slot_u32(self.model_light_count, MODEL_LIGHT_COUNT_SLOTS, delta);
            }
            GraphicsField::CharacterLighting => {
                self.realistic_character_lighting = !self.realistic_character_lighting;
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::CharacterShadowReceive => {
                self.faithful_shadow_receive = !self.faithful_shadow_receive;
            }
            GraphicsField::CharacterShadowCast => {
                self.character_shadow_cast = !self.character_shadow_cast;
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::ZoneShadowCast => {
                self.zone_shadow_cast = !self.zone_shadow_cast;
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::DepthOfField => {
                self.depth_of_field = !self.depth_of_field;
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::DofAperture => {
                self.dof_aperture_f_stops =
                    cycle_slot_f32(self.dof_aperture_f_stops, DOF_APERTURE_SLOTS, delta);
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::ActorArrival => {
                const ARRIVAL_SLOTS: &[bool] = &[false, true];
                self.enhanced_actor_arrival =
                    cycle_slot(self.enhanced_actor_arrival, ARRIVAL_SLOTS, delta).unwrap_or(false);
            }
            GraphicsField::ZoneLineDisplay => {
                self.zone_line_display =
                    cycle_slot(self.zone_line_display, ZONE_LINE_DISPLAY_CYCLE, delta)
                        .unwrap_or(ZoneLineDisplay::Off);
            }
            GraphicsField::MinimapRadar => {
                self.minimap_radar = cycle_slot(self.minimap_radar, MINIMAP_RADAR_CYCLE, delta)
                    .unwrap_or(MinimapRadar::Vanilla);
            }
            GraphicsField::RenderScale => {
                if self.dlss_active() {
                    return;
                }
                self.render_scale = cycle_slot_f32(self.render_scale, RENDER_SCALE_SLOTS, delta);
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::Dlss => {
                if !self.dlss_selectable() {
                    return;
                }
                self.anti_aliasing = if matches!(self.anti_aliasing, AaMode::Dlss) {
                    AaMode::Off
                } else {
                    AaMode::Dlss
                };
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::DlssQuality => {
                if !self.dlss_selectable() {
                    return;
                }
                self.dlss_quality = cycle_slot(self.dlss_quality, DLSS_QUALITY_SLOTS, delta)
                    .unwrap_or(DlssQuality::Auto);
            }
            GraphicsField::DlssNeuralUplift => {
                if !self.nr_selectable() {
                    return;
                }
                self.neural_uplift = !self.neural_uplift;
                self.preset = QualityPreset::Custom;
            }
            GraphicsField::DlssNrIntensity => {
                if !self.nr_selectable() {
                    return;
                }
                self.nr_intensity = cycle_slot_f32(self.nr_intensity, NR_INTENSITY_SLOTS, delta);
            }
            GraphicsField::DlssNrLocalTone => {
                if !self.nr_selectable() {
                    return;
                }
                self.nr_local_tone_strength =
                    cycle_slot_f32(self.nr_local_tone_strength, NR_TONE_STRUCTURE_SLOTS, delta);
            }
            GraphicsField::DlssNrStructure => {
                if !self.nr_selectable() {
                    return;
                }
                self.nr_structure_strength =
                    cycle_slot_f32(self.nr_structure_strength, NR_TONE_STRUCTURE_SLOTS, delta);
            }
        }
    }

    /// Capability is runtime-detected, not a preference: a menu reset must
    /// not un-detect DLSS support (the availability system only writes it
    /// once at startup). The Vanilla+ gates are user choices too — a reset
    /// returns quality knobs to Minimum on the selected fidelity axis but
    /// keeps the menu and Mob-HP decisions.
    pub fn reset_to_minimum(&mut self) {
        let dlss_supported = self.dlss_supported;
        let dlss_menu_enabled = self.dlss_menu_enabled;
        let mob_hp_under = self.mob_hp_under;
        let config = (
            self.minimap_radar,
            self.ui_scale,
            self.chat_layout,
            self.debug_chat,
            self.vibration,
        );
        *self = Self::for_level(QualityPreset::Minimum, self.fidelity);
        (
            self.minimap_radar,
            self.ui_scale,
            self.chat_layout,
            self.debug_chat,
            self.vibration,
        ) = config;
        self.dlss_supported = dlss_supported;
        self.dlss_menu_enabled = dlss_menu_enabled;
        self.mob_hp_under = mob_hp_under;
    }

    /// Reset only the DLSS Config surface: quality back to Auto, NR toggle off
    /// with its knobs back to defaults. The inert placeholders have no state
    /// to reset; SR on/off (the AA mode) is a main-list concern and stays put.
    pub fn reset_dlss_config(&mut self) {
        self.dlss_quality = DlssQuality::Auto;
        self.neural_uplift = false;
        self.nr_intensity = default_nr_intensity();
        self.nr_local_tone_strength = default_nr_local_tone();
        self.nr_structure_strength = default_nr_structure();
    }

    // Retail outputs colour directly with no filmic tonemap; a filmic curve desaturates
    // and flattens the authored palette.
    pub fn tonemapping(&self) -> Tonemapping {
        Tonemapping::Linear
    }

    pub fn lights_fine_is_default(&self) -> bool {
        self.shadowed_lights == DEFAULT_SHADOWED_LIGHTS
            && self.light_flicker == DEFAULT_LIGHT_FLICKER
    }

    /// The multisample count for the current AA mode. Dlss maps to Msaa::Off:
    /// the DLSS pass is the anti-aliasing — multisampling under it would burn
    /// fill for samples the upscaler ignores. (When Dlss is set but
    /// unsupported this also means no AA, which the menu makes visible as
    /// "DLSS (N/A)" so the user knows to cycle away.)
    pub fn msaa(&self) -> Msaa {
        match self.anti_aliasing {
            AaMode::Off | AaMode::Taa | AaMode::Dlss => Msaa::Off,
            AaMode::Msaa2 => Msaa::Sample2,
            AaMode::Msaa4 => Msaa::Sample4,
            AaMode::Msaa8 => Msaa::Sample8,
        }
    }

    pub fn wants_taa(&self) -> bool {
        matches!(self.anti_aliasing, AaMode::Taa)
    }

    /// DLSS is usable in the menu: runtime-capable AND the Retail+ gate is
    /// open. Every user-facing DLSS surface keys off this — with the gate off
    /// (the default) the rows read N/A and refuse to cycle even on capable
    /// machines, which is what lets one dlss build serve both audiences.
    pub fn dlss_selectable(&self) -> bool {
        self.dlss_menu_enabled && self.dlss_supported
    }

    /// DLSS is chosen AND this build/machine can actually run it AND the
    /// Retail+ gate is open. The single gate every consumer keys off (camera
    /// respawn, render-scale composite, nameplate pass): intent without a
    /// working runtime — or with the menu gate closed — is a no-op, so a
    /// dlss-build json loaded on a default build changes nothing.
    pub fn dlss_active(&self) -> bool {
        matches!(self.anti_aliasing, AaMode::Dlss) && self.dlss_selectable()
    }

    pub fn nr_selectable(&self) -> bool {
        cfg!(all(
            target_os = "windows",
            feature = "enhanced-neural-uplift"
        )) && self.dlss_selectable()
    }

    pub fn nr_active(&self) -> bool {
        self.neural_uplift && self.nr_selectable() && self.dlss_active()
    }

    /// Clamped render-scale factor (3D-buffer resolution ÷ window resolution).
    pub fn render_scale(&self) -> f32 {
        self.render_scale.clamp(0.25, 2.0)
    }

    /// True when the 3D buffer should be rendered off-window and (up/down)scaled.
    /// At exactly 1.0 the camera renders straight to the window (no extra passes).
    /// False while DLSS is active: DLSS owns internal resolution and upscaling,
    /// so the manual composite path must stand down or the frame gets scaled
    /// twice. This is the single gate every render-scale system keys off, so
    /// returning false here tears the composite down and blocks the pointer
    /// remap in one place.
    pub fn wants_render_scale(&self) -> bool {
        !self.dlss_active() && (self.render_scale() - 1.0).abs() > 1e-3
    }
}

/// Header for the trailing group of rows the original client has no
/// equivalent for at all — not a knob it set differently, a knob it didn't have.
pub const ENHANCED_SECTION: &str = "Enhanced (no Vanilla equivalent)";

/// One titled run of rows on a settings page. The section list is the single
/// source of both page order and grouping: rows are derived from it, so there
/// is no second label array to keep in lockstep.
pub struct GraphicsSection {
    pub header: &'static str,
    pub fields: &'static [GraphicsField],
}

pub const GRAPHICS_SECTIONS: &[GraphicsSection] = &[
    GraphicsSection {
        header: "Quality",
        fields: &[GraphicsField::Preset, GraphicsField::Fidelity],
    },
    GraphicsSection {
        header: "Display",
        fields: &[
            GraphicsField::Fullscreen,
            GraphicsField::Windowed,
            GraphicsField::VSync,
            GraphicsField::FrameRateCap,
            GraphicsField::RenderScale,
            GraphicsField::Fov,
        ],
    },
    GraphicsSection {
        header: "World",
        fields: &[
            GraphicsField::DrawDistanceScale,
            GraphicsField::TextureFiltering,
        ],
    },
    GraphicsSection {
        header: "Lighting",
        fields: &[
            GraphicsField::DynamicLights,
            GraphicsField::ShadowedLights,
            GraphicsField::LightFlicker,
            GraphicsField::ModelLightCount,
        ],
    },
    GraphicsSection {
        header: "Shadows & Shading",
        fields: &[
            GraphicsField::CharacterLighting,
            GraphicsField::CharacterShadowReceive,
            GraphicsField::CharacterShadowCast,
            GraphicsField::ShadowMapSize,
            GraphicsField::ShadowCascadeCount,
            GraphicsField::ShadowMaxDistance,
        ],
    },
    GraphicsSection {
        header: ENHANCED_SECTION,
        fields: &[
            GraphicsField::AntiAliasing,
            GraphicsField::Dlss,
            GraphicsField::BloomIntensity,
            GraphicsField::VolumetricFog,
            GraphicsField::FogStepCount,
            GraphicsField::DepthOfField,
            GraphicsField::DofAperture,
            GraphicsField::ZoneShadowCast,
            GraphicsField::CameraSpring,
            GraphicsField::ActorArrival,
        ],
    },
];

pub const CONFIG_SECTIONS: &[GraphicsSection] = &[
    GraphicsSection {
        header: "Interface",
        fields: &[
            GraphicsField::MinimapRadar,
            GraphicsField::UiScale,
            GraphicsField::ChatLayout,
            GraphicsField::Vibration,
        ],
    },
    GraphicsSection {
        header: ENHANCED_SECTION,
        fields: &[GraphicsField::DebugChat, GraphicsField::ZoneLineDisplay],
    },
];

/// The DLSS Config surface: a pushed submenu in-game, a disclosure block in
/// the launcher.
pub const DLSS_CONFIG_SECTIONS: &[GraphicsSection] = &[
    GraphicsSection {
        header: "Super Resolution",
        fields: &[GraphicsField::DlssQuality],
    },
    GraphicsSection {
        header: "Neural Uplift",
        fields: &[
            GraphicsField::DlssNeuralUplift,
            GraphicsField::DlssNrIntensity,
            GraphicsField::DlssNrLocalTone,
            GraphicsField::DlssNrStructure,
        ],
    },
];

/// A row that runs something instead of cycling a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    DlssConfig,
    ResetToMinimum,
    ResetDlssConfig,
    Controls,
}

impl MenuAction {
    pub const fn label(self) -> &'static str {
        match self {
            MenuAction::DlssConfig => "DLSS Config",
            MenuAction::ResetToMinimum => "Reset to Minimum",
            MenuAction::ResetDlssConfig => "Reset DLSS Config",
            MenuAction::Controls => "Controls",
        }
    }
}

/// One rendered line of a settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuRow {
    Header(&'static str),
    Field(GraphicsField),
    Action(MenuAction),
}

impl MenuRow {
    pub const fn label(self) -> &'static str {
        match self {
            MenuRow::Header(h) => h,
            MenuRow::Field(f) => f.label(),
            MenuRow::Action(a) => a.label(),
        }
    }

    /// Headers are chrome: the cursor skips them and they render no value.
    pub const fn is_selectable(self) -> bool {
        !matches!(self, MenuRow::Header(_))
    }

    pub const fn field(self) -> Option<GraphicsField> {
        match self {
            MenuRow::Field(f) => Some(f),
            _ => None,
        }
    }
}

/// The menu rows for a page: one header per section followed by its kept
/// fields. The DLSS config surface belongs to the DLSS row, so it sits
/// directly under it rather than at the foot of a long page.
pub fn section_rows(
    sections: &'static [GraphicsSection],
    keep: impl Fn(GraphicsField) -> bool,
) -> Vec<MenuRow> {
    let mut rows = Vec::new();
    for section in sections {
        let mut body: Vec<MenuRow> = section
            .fields
            .iter()
            .copied()
            .filter(|f| keep(*f))
            .map(MenuRow::Field)
            .collect();
        if body.is_empty() {
            continue;
        }
        rows.push(MenuRow::Header(section.header));
        if let Some(i) = body
            .iter()
            .position(|r| *r == MenuRow::Field(GraphicsField::Dlss))
        {
            body.insert(i + 1, MenuRow::Action(MenuAction::DlssConfig));
        }
        rows.append(&mut body);
    }
    rows
}

/// The Graphics page as it appears in this build: a build that can't run DLSS
/// advertises neither the DLSS row nor its config row.
pub fn graphics_rows(dlss_supported: bool) -> Vec<MenuRow> {
    let mut rows = section_rows(GRAPHICS_SECTIONS, |f| {
        dlss_supported || !matches!(f, GraphicsField::Dlss)
    });
    rows.push(MenuRow::Action(MenuAction::ResetToMinimum));
    rows
}

pub fn config_rows() -> Vec<MenuRow> {
    let mut rows = section_rows(CONFIG_SECTIONS, |_| true);
    rows.push(MenuRow::Action(MenuAction::Controls));
    rows
}

pub fn dlss_config_rows() -> Vec<MenuRow> {
    let mut rows = section_rows(DLSS_CONFIG_SECTIONS, |_| true);
    rows.push(MenuRow::Action(MenuAction::ResetDlssConfig));
    rows
}

/// Every field of a page in section order, headers dropped. The launcher
/// iterates these to spawn one value row per option.
pub fn section_fields(sections: &'static [GraphicsSection]) -> Vec<GraphicsField> {
    sections
        .iter()
        .flat_map(|s| s.fields.iter().copied())
        .collect()
}

pub fn graphics_fields() -> Vec<GraphicsField> {
    section_fields(GRAPHICS_SECTIONS)
}

pub fn config_fields() -> Vec<GraphicsField> {
    section_fields(CONFIG_SECTIONS)
}

pub fn dlss_config_fields() -> Vec<GraphicsField> {
    section_fields(DLSS_CONFIG_SECTIONS)
}

pub fn cycle_slot<T: PartialEq + Copy>(current: T, slots: &[T], delta: i32) -> Option<T> {
    if slots.is_empty() {
        return None;
    }
    let n = slots.len() as i32;
    let i = slots.iter().position(|x| *x == current).unwrap_or(0) as i32;
    let next = (i + delta).rem_euclid(n);
    Some(slots[next as usize])
}

pub fn cycle_slot_u32(current: u32, slots: &[u32], delta: i32) -> u32 {
    cycle_slot(current, slots, delta).unwrap_or(current)
}

pub fn cycle_slot_f32(current: f32, slots: &[f32], delta: i32) -> f32 {
    if slots.is_empty() {
        return current;
    }
    let n = slots.len() as i32;
    let i = slots
        .iter()
        .position(|x| (x - current).abs() < 1e-3)
        .unwrap_or(0) as i32;
    let next = (i + delta).rem_euclid(n);
    slots[next as usize]
}

pub fn bool_label(b: bool) -> &'static str {
    if b {
        "On"
    } else {
        "Off"
    }
}

/// Process-wide launch override kept outside persisted graphics preferences.
#[derive(Resource, Default)]
pub struct FullscreenOverride(pub bool);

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

    /// True when the enhanced actor arrival plugin is registered and the setting selects
    /// it. Otherwise the baseline owner takes arrivals and withholds them at zone arrival.
    pub fn selects_enhanced_arrival(
        owners: Option<&Self>,
        settings: Option<&GraphicsSettings>,
    ) -> bool {
        Self::of(owners).owns(EnhancedLever::ActorArrival)
            && settings.is_some_and(|s| s.enhanced_actor_arrival)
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
    pub fn texture_quality(&self) -> TextureQuality {
        let filtering = self.texture_filtering();
        TextureQuality {
            mipmaps: filtering.mipmaps(),
            anisotropy: filtering.anisotropy(),
        }
    }

    pub fn character_path(&self) -> CharacterRenderPath {
        self.owners().character_path(&self.settings)
    }
}

/// Records `lever` as owned. Each enhancement plugin calls it from `build`.
pub fn register_owner(app: &mut App, lever: EnhancedLever) {
    let mut owners = app
        .world_mut()
        .get_resource_or_init::<EnhancedGraphicsOwners>();
    *owners = owners.with(lever);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureQuality {
    /// Generate a mip chain. The reference baseline uploads one zone texture
    /// level (docs/zone-render-gap-research-20261202.md, item 3); mips trade
    /// that level's distance shimmer for a softer far field.
    pub mipmaps: bool,
    /// `1` disables anisotropic filtering. Anisotropy only helps with mips.
    pub anisotropy: u16,
}

impl Default for TextureQuality {
    fn default() -> Self {
        Self {
            mipmaps: false,
            anisotropy: 1,
        }
    }
}
