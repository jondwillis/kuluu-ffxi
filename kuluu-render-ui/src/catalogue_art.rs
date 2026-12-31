//! Passive, source-qualified catalogue compositions over the shared prepared UI atlas.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use ffxi_dat::catalogue_icons::{
    CatalogueIcon, CatalogueIconFamily, CatalogueIconOption, CatalogueIconSelectors,
    OriginalCommandIconTable,
};
use ffxi_dat::command_text::CommandOrdinal;
use ffxi_dat::ui_element::{find_texture, find_ui_element_group, UiQuadBlend};
use ffxi_dat::DatRoot;

use crate::byte_space_ui::{ByteSpaceUiAlphaTest, ByteSpaceUiBlend};
use crate::ui_element_atlas::{
    read_ui_dats, PreparedUiBindingsContext, PreparedUiContext, PreparedUiElement,
    PreparedUiMaterial, PreparedUiQuad, PreparedUiSampling, PreparedUiTextureSource,
    UiElementAtlas, UiElementDatRoot,
};
use kuluu_render_core::dat_root::ItemDatRoot;
use kuluu_render_core::schedule_sets::MenuNavigationSet;

// Static catalogue resources. Each frame, texture and glyph check qualifies the content it
// consumes; whole-file identity does not, since installs append records (November retail)
// or revise unrelated groups (HorizonXI 39542).
const SOURCES: [u32; 5] = [1, 13, 39542, 39551, 39560];

// Body skin resources; the selected theme remains explicit input.
const SKINS: [u32; 8] = [14, 15, 16, 17, 18, 19, 20, 21];

/// Explicit selected skin resource. No live theme is inferred from startup or capture defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogueTheme(u32);
impl CatalogueTheme {
    pub fn from_file_id(file_id: u32) -> Result<Self, CatalogueArtError> {
        if SKINS.contains(&file_id) {
            Ok(Self(file_id))
        } else {
            Err(CatalogueArtError::UnsupportedTheme(file_id))
        }
    }
    pub fn file_id(self) -> u32 {
        self.0
    }
}

/// Missing input and None both mean that the active theme is unknown.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogueArtTheme(pub Option<CatalogueTheme>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogueKind {
    Magic,
    Abilities,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CatalogueBody {
    MagicCategories,
    AbilityCategories,
    ContextMagicCategories,
    ContextAbilityCategories,
    MagicOptions,
    AbilityOptions,
    List,
    Counter,
    Confirmation,
    CastingTime,
    QuickCommands,
    /// Only the captured highlighted palette is qualified; focus policy remains consumer-owned.
    ChatModes,
}
/// Explicit template choice; no native focus decision is inferred by the asset provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CatalogueBodyStyle {
    Standard,
    Highlighted,
}
/// Qualified profile for the observed normal framed catalogue surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CatalogueBodyProfile {
    NormalFramed,
}

impl CatalogueBodyStyle {
    fn template(self) -> usize {
        match self {
            Self::Standard => 0,
            Self::Highlighted => 9,
        }
    }
}

impl CatalogueBody {
    fn size(self) -> Vec2 {
        Vec2::new(
            match self {
                Self::List => 182.0,
                Self::CastingTime => 128.0,
                Self::ChatModes => 252.0,
                _ => 112.0,
            },
            match self {
                Self::MagicCategories => 138.0,
                Self::AbilityCategories => 106.0,
                Self::ContextMagicCategories => 120.0,
                Self::ContextAbilityCategories => 90.0,
                Self::MagicOptions => 58.0,
                Self::AbilityOptions | Self::Counter | Self::Confirmation => 42.0,
                Self::List => 200.0,
                Self::CastingTime => 24.0,
                Self::QuickCommands => 88.0,
                Self::ChatModes => 120.0,
            },
        )
    }
    fn binding(self) -> (&'static str, usize) {
        match self {
            Self::MagicCategories => ("menu    comwin", 7),
            Self::AbilityCategories => ("menu    comwin", 5),
            Self::ContextMagicCategories => ("menu    frames", 96),
            Self::ContextAbilityCategories => ("menu    comwin", 4),
            Self::MagicOptions => ("menu    windowps", 462),
            Self::AbilityOptions => ("menu    windowps", 463),
            Self::List | Self::Counter => ("menu    win00", 0),
            Self::Confirmation => ("menu    comwin", 1),
            Self::CastingTime => ("menu    framesus", 58),
            Self::QuickCommands => ("menu    frames", 166),
            Self::ChatModes => ("menu    frames", 195),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogueCaption {
    Chat,
    Magic,
    Abilities,
    Items,
    WhiteMagic,
    BlackMagic,
    Songs,
    Ninjutsu,
    Summoning,
    BlueMagic,
    Geomancy,
    Trust,
    JobTraits,
    JobAbilities,
    WeaponSkills,
    RangedAttack,
    Mount,
    PetCommand,
    Auto,
    Manual,
    Yes,
    No,
    Commands,
}
impl CatalogueCaption {
    fn binding(self) -> (&'static str, usize) {
        let frame = match self {
            Self::Chat => 1,
            Self::Magic => 7,
            Self::Abilities => 4,
            Self::Items => 10,
            Self::WhiteMagic => 8,
            Self::BlackMagic => 9,
            Self::Songs => 14,
            Self::Ninjutsu => 12,
            Self::Summoning => 11,
            Self::BlueMagic => 15,
            Self::Geomancy => 496,
            Self::Trust => 505,
            Self::JobTraits => 164,
            Self::JobAbilities => 161,
            Self::WeaponSkills => 160,
            Self::RangedAttack => 162,
            Self::Mount => 551,
            Self::PetCommand => 163,
            Self::Auto => return ("menu    windowps", 144),
            Self::Manual => return ("menu    windowps", 145),
            Self::Yes => return ("menu    windowps", 68),
            Self::No => return ("menu    windowps", 69),
            Self::Commands => return ("menu    comwin", 16),
        };
        ("menu    keytops3", frame)
    }
}
const QUICK_CAPTIONS: [CatalogueCaption; 5] = [
    CatalogueCaption::Chat,
    CatalogueCaption::Magic,
    CatalogueCaption::Abilities,
    CatalogueCaption::Trust,
    CatalogueCaption::Items,
];

/// Observed chat captions. Positive shell and Unity memberships are not qualified variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CatalogueChatCaption {
    Say,
    Tell,
    Party,
    Linkshell1Unavailable,
    Linkshell2Unavailable,
    UnityUnavailable,
    Shout,
}
impl CatalogueChatCaption {
    fn binding(self) -> FrameKey {
        let frame = match self {
            Self::Say => 28,
            Self::Tell => 31,
            Self::Party => 34,
            Self::Linkshell1Unavailable => 331,
            Self::Linkshell2Unavailable => 519,
            Self::UnityUnavailable => 521,
            Self::Shout => 43,
        };
        ("menu    keytops3", frame)
    }
}
const CHAT_CAPTIONS: [CatalogueChatCaption; 7] = [
    CatalogueChatCaption::Say,
    CatalogueChatCaption::Tell,
    CatalogueChatCaption::Party,
    CatalogueChatCaption::Linkshell1Unavailable,
    CatalogueChatCaption::Linkshell2Unavailable,
    CatalogueChatCaption::UnityUnavailable,
    CatalogueChatCaption::Shout,
];

/// Fixed observed empty-membership labels, with panel-local placement and emitted colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CatalogueChatStatus {
    NoLinkshell1,
    NoLinkshell2,
    NoUnity,
}
impl CatalogueChatStatus {
    fn glyphs(self) -> &'static [[u16; 8]] {
        match self {
            Self::NoLinkshell1 | Self::NoLinkshell2 => &NO_LINKSHELL_GLYPHS,
            Self::NoUnity => &NO_UNITY_GLYPHS,
        }
    }
    fn offset(self) -> Vec2 {
        if self == Self::NoLinkshell2 {
            Vec2::new(0.0, 16.0)
        } else {
            Vec2::ZERO
        }
    }
    fn color(self) -> [u8; 4] {
        if self == Self::NoUnity {
            [128, 48, 64, 192]
        } else {
            [128, 128, 128, 192]
        }
    }
    fn blend(self, glyph_index: usize) -> ByteSpaceUiBlend {
        // The third quad uses additive blending in each fixed captured label.
        match (self, glyph_index) {
            (Self::NoLinkshell1 | Self::NoLinkshell2 | Self::NoUnity, 2) => {
                ByteSpaceUiBlend::SourceAlphaAdditive
            }
            _ => ByteSpaceUiBlend::SourceAlphaOver,
        }
    }
}
/// Authored captions for the seven-row Magic and five-row Abilities context panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CatalogueContextCaption {
    WhiteMagic,
    BlackMagic,
    Songs,
    Ninjutsu,
    Summoning,
    BlueMagic,
    Geomancy,
    JobAbilities,
    WeaponSkills,
    RangedAttack,
    Mount,
    PetCommand,
}
impl CatalogueContextCaption {
    fn binding(self) -> FrameKey {
        let caption = match self {
            Self::WhiteMagic => CatalogueCaption::WhiteMagic,
            Self::BlackMagic => CatalogueCaption::BlackMagic,
            Self::Songs => CatalogueCaption::Songs,
            Self::Ninjutsu => CatalogueCaption::Ninjutsu,
            Self::Summoning => CatalogueCaption::Summoning,
            Self::BlueMagic => CatalogueCaption::BlueMagic,
            Self::Geomancy => CatalogueCaption::Geomancy,
            Self::JobAbilities => CatalogueCaption::JobAbilities,
            Self::WeaponSkills => CatalogueCaption::WeaponSkills,
            Self::RangedAttack => CatalogueCaption::RangedAttack,
            Self::Mount => CatalogueCaption::Mount,
            Self::PetCommand => CatalogueCaption::PetCommand,
        };
        caption.binding()
    }
}
const CONTEXT_MAGIC_CAPTIONS: [CatalogueContextCaption; 7] = [
    CatalogueContextCaption::WhiteMagic,
    CatalogueContextCaption::BlackMagic,
    CatalogueContextCaption::Songs,
    CatalogueContextCaption::Ninjutsu,
    CatalogueContextCaption::Summoning,
    CatalogueContextCaption::BlueMagic,
    CatalogueContextCaption::Geomancy,
];
const CONTEXT_ABILITY_CAPTIONS: [CatalogueContextCaption; 5] = [
    CatalogueContextCaption::JobAbilities,
    CatalogueContextCaption::WeaponSkills,
    CatalogueContextCaption::RangedAttack,
    CatalogueContextCaption::Mount,
    CatalogueContextCaption::PetCommand,
];

const CHAT_STATUSES: [CatalogueChatStatus; 3] = [
    CatalogueChatStatus::NoLinkshell1,
    CatalogueChatStatus::NoLinkshell2,
    CatalogueChatStatus::NoUnity,
];
// Each row records local x/y, width/height, and full-sheet UV pixel bounds.
const NO_LINKSHELL_GLYPHS: [[u16; 8]; 12] = [
    [79, 54, 9, 11, 233, 155, 252, 178],
    [87, 54, 9, 11, 21, 227, 40, 250],
    [95, 54, 4, 8, 0, 0, 4, 8],
    [98, 54, 9, 11, 185, 155, 204, 178],
    [106, 54, 5, 11, 173, 203, 184, 226],
    [110, 54, 9, 11, 0, 227, 19, 250],
    [118, 54, 9, 11, 200, 203, 219, 226],
    [126, 54, 9, 11, 97, 227, 116, 250],
    [134, 54, 9, 11, 154, 203, 173, 226],
    [142, 54, 9, 11, 100, 203, 119, 226],
    [150, 54, 6, 11, 219, 203, 231, 226],
    [155, 54, 6, 11, 219, 203, 231, 226],
];
const NO_UNITY_GLYPHS: [[u16; 8]; 8] = [
    [80, 86, 9, 11, 233, 155, 252, 178],
    [88, 86, 9, 11, 21, 227, 40, 250],
    [96, 86, 4, 8, 0, 0, 4, 8],
    [99, 86, 9, 11, 134, 179, 153, 202],
    [107, 86, 9, 11, 0, 227, 19, 250],
    [115, 86, 5, 11, 173, 203, 184, 226],
    [119, 86, 6, 11, 118, 227, 131, 250],
    [124, 86, 9, 13, 210, 227, 229, 254],
];

/// The only qualified ordinary catalogue face. Selection remains explicit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CatalogueOrdinaryFace {
    OctoberEnglish,
}

#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogueOrdinaryFaceSelection(pub Option<CatalogueOrdinaryFace>);

/// Printable ASCII identity within the recorded ordinary font alphabet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CatalogueOrdinaryGlyph(char);
impl CatalogueOrdinaryGlyph {
    pub fn from_char(character: char) -> Result<Self, CatalogueArtError> {
        if (' '..='~').contains(&character) {
            Ok(Self(character))
        } else {
            Err(CatalogueArtError::UnsupportedOrdinaryGlyph(character))
        }
    }
    pub fn character(self) -> char {
        self.0
    }
    pub fn index(self) -> usize {
        self.0 as usize - 32
    }
    pub fn advance(self) -> f32 {
        f32::from(ORDINARY_ADVANCES[self.index()])
    }
}

const ORDINARY_ADVANCES: [u8; 95] = [
    7, 7, 7, 10, 8, 13, 11, 5, 8, 8, 9, 9, 5, 8, 5, 7, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 5, 5, 9, 9, 9,
    9, 11, 11, 11, 10, 10, 10, 9, 11, 10, 6, 9, 11, 10, 12, 10, 11, 10, 12, 11, 10, 10, 10, 11, 14,
    11, 11, 11, 8, 8, 8, 9, 9, 7, 9, 9, 9, 9, 9, 7, 9, 9, 5, 6, 9, 5, 12, 9, 10, 9, 9, 6, 8, 7, 9,
    9, 11, 9, 9, 8, 7, 6, 7, 12,
];
const ORDINARY_TEXTURE: &str = "font    moji";
const ORDINARY_PAYLOAD_SHA256: &str =
    "a0ea6385b3bb44c37c6a2de9b03017f9d6feaaee21f423f85a748eb190cef4ab";

const COUNTER_GLYPHS: &str = "0123456789:MP CostNex";

/// Character identity within the observed English counter alphabet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CatalogueGlyph(char);
impl CatalogueGlyph {
    pub fn from_char(character: char) -> Result<Self, CatalogueArtError> {
        if COUNTER_GLYPHS.contains(character) {
            Ok(Self(character))
        } else {
            Err(CatalogueArtError::UnsupportedGlyph(character))
        }
    }
    pub fn character(self) -> char {
        self.0
    }
    pub fn frame(self) -> usize {
        self.0 as usize - 32
    }
    fn binding(self) -> FrameKey {
        ("font    fontshp", self.frame())
    }
}

const STATUS_GLYPHS: &str = " '-ABCDEFGHIJKLMNOPQRSTUVWXYZ`abcdefghijklmnopqrstuvwxyz";

/// Character identity within the qualified English Chat status alphabet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CatalogueStatusGlyph(char);
impl CatalogueStatusGlyph {
    pub fn from_char(character: char) -> Result<Self, CatalogueArtError> {
        if STATUS_GLYPHS.contains(character) {
            Ok(Self(character))
        } else {
            Err(CatalogueArtError::UnsupportedStatusGlyph(character))
        }
    }
    pub fn character(self) -> char {
        self.0
    }
    pub fn frame(self) -> usize {
        self.0 as usize - 32
    }
    fn binding(self) -> FrameKey {
        ("font    fontshp", self.frame())
    }
}

/// Qualified draw operands; selecting a membership state remains consumer-owned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogueStatusTint {
    Normal,
    Linkshell,
    UnityAbsent,
    UnityDimmed,
}
impl CatalogueStatusTint {
    /// Returns the operand for the shared loaded-byte tint operation.
    pub fn argb(self) -> u32 {
        match self {
            Self::Normal => 0x80808080,
            Self::Linkshell => 0x80806060,
            Self::UnityAbsent => 0x80803040,
            Self::UnityDimmed => 0x80404040,
        }
    }
}

/// Complete glyph artwork with an advance; line layout and formatting remain consumer-owned.
#[derive(Debug)]
pub struct PreparedCatalogueGlyph<'a> {
    pub element: &'a PreparedCatalogueElement,
    pub advance: f32,
}

const MAGIC: [CatalogueCaption; 8] = [
    CatalogueCaption::WhiteMagic,
    CatalogueCaption::BlackMagic,
    CatalogueCaption::Songs,
    CatalogueCaption::Ninjutsu,
    CatalogueCaption::Summoning,
    CatalogueCaption::BlueMagic,
    CatalogueCaption::Geomancy,
    CatalogueCaption::Trust,
];
const ABILITIES: [CatalogueCaption; 6] = [
    CatalogueCaption::JobTraits,
    CatalogueCaption::JobAbilities,
    CatalogueCaption::WeaponSkills,
    CatalogueCaption::RangedAttack,
    CatalogueCaption::Mount,
    CatalogueCaption::PetCommand,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogueArtError {
    MissingSource,
    UnknownTheme,
    UnknownBodyStyle,
    UnknownBodyProfile,
    InvalidBodyTemplate {
        resource: u32,
        frame: usize,
    },
    UnsupportedTheme(u32),
    MismatchedSources,
    MissingAtlas,
    MissingImages,
    MissingResource(u32),
    MissingTexture {
        resource: u32,
        texture: String,
    },
    DuplicatePublicationKey,
    ProviderAlreadyClaimed {
        owner: &'static str,
        contender: &'static str,
    },
    WrongProvider,
    UnqualifiedDependency(u32),
    MissingElement {
        group: &'static str,
        frame: usize,
    },
    EmptyElement,
    ComponentCount {
        expected: usize,
        actual: usize,
    },
    InvalidGeometry,
    MissingPreparedImage,
    PreparedTextureMismatch,
    UnsupportedMaterial([u8; 4]),
    MissingAuthoredMaterial,
    UnexpectedAuthoredMaterial,
    UnknownIconOption,
    UnsupportedGlyph(char),
    UnknownOrdinaryFace,
    UnsupportedOrdinaryGlyph(char),
    UnsupportedStatusGlyph(char),
    InvalidOrdinaryFont,
    CommandMetadata(String),
    MissingCommand(CommandOrdinal),
}

/// Direct semantic draws lack authored metadata and cannot use this shape decoder.
/// [`UiQuadBlend::Inherited`] draws source-alpha over, a fallback the reference
/// result has not been observed for (lobby sheets only).
pub fn catalogue_blend(
    material: Option<PreparedUiMaterial>,
) -> Result<ByteSpaceUiBlend, CatalogueArtError> {
    let material = material.ok_or(CatalogueArtError::MissingAuthoredMaterial)?;
    let blend = UiQuadBlend::decode(
        material.alpha_blend_enabled,
        material.source_blend_factor,
        material.dest_blend_factor,
        material.blend_operation,
    )
    .ok_or(CatalogueArtError::UnsupportedMaterial([
        u8::from(material.alpha_blend_enabled),
        material.source_blend_factor as u8,
        material.dest_blend_factor as u8,
        material.blend_operation as u8,
    ]))?;
    Ok(match blend {
        UiQuadBlend::Opaque => ByteSpaceUiBlend::Opaque,
        UiQuadBlend::SourceAlphaOver | UiQuadBlend::Inherited => ByteSpaceUiBlend::SourceAlphaOver,
        UiQuadBlend::SourceAlphaAdditive => ByteSpaceUiBlend::SourceAlphaAdditive,
        UiQuadBlend::SourceAlphaReverseSubtract => ByteSpaceUiBlend::SourceAlphaReverseSubtract,
        UiQuadBlend::SourceAlphaReplace => ByteSpaceUiBlend::SourceAlphaReplace,
    })
}

#[derive(Clone, Debug)]
pub struct PreparedCataloguePart {
    pub prepared: PreparedUiQuad,
    pub blend: ByteSpaceUiBlend,
    pub alpha_test: Option<ByteSpaceUiAlphaTest>,
}

/// Complete ordered draw parts. Placement and tint remain consumer-owned.
#[derive(Clone, Debug)]
pub struct PreparedCatalogueElement {
    parts: Vec<PreparedCataloguePart>,
    bounds: Rect,
    sampling: PreparedUiSampling,
}
impl PreparedCatalogueElement {
    /// Validates ordinary bounded prepared parts without choosing placement, tint or source provenance.
    /// Use try_from_prepared to retain an explicit sampling context.
    pub fn try_from_quads(
        parts: Vec<PreparedUiQuad>,
        images: &Assets<Image>,
    ) -> Result<Self, CatalogueArtError> {
        prepare_complete(parts, images)
    }
    /// Preserves the shared atlas's declared sampling context with every prepared part.
    pub fn try_from_prepared(
        element: PreparedUiElement,
        images: &Assets<Image>,
    ) -> Result<Self, CatalogueArtError> {
        let mut complete = prepare_complete(element.quads, images)?;
        complete.sampling = element.sampling;
        Ok(complete)
    }
    /// Validates a direct semantic draw without inventing authored shape metadata.
    pub fn try_from_direct_quad(
        prepared: PreparedUiQuad,
        sampling: PreparedUiSampling,
        blend: ByteSpaceUiBlend,
        alpha_test: Option<ByteSpaceUiAlphaTest>,
        images: &Assets<Image>,
    ) -> Result<Self, CatalogueArtError> {
        if prepared.material.is_some() {
            return Err(CatalogueArtError::UnexpectedAuthoredMaterial);
        }
        let bounds = prepared_quad_bounds(&prepared, images)?;
        Ok(Self {
            parts: vec![PreparedCataloguePart {
                prepared,
                blend,
                alpha_test,
            }],
            bounds,
            sampling,
        })
    }
    pub fn sampling(&self) -> PreparedUiSampling {
        self.sampling
    }
    pub fn parts(&self) -> &[PreparedCataloguePart] {
        &self.parts
    }
    pub fn bounds(&self) -> Rect {
        self.bounds
    }
}

pub struct CatalogueCaptionPlacement<'a> {
    pub caption: CatalogueCaption,
    pub resting_origin: Vec2,
    pub element: &'a PreparedCatalogueElement,
}
pub struct PreparedCatalogueSurface<'a> {
    pub body: &'a PreparedCatalogueElement,
    pub captions: Vec<CatalogueCaptionPlacement<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogueArtKey {
    Body(CatalogueBody, CatalogueBodyStyle, CatalogueBodyProfile),
    Caption(CatalogueCaption),
    QuickCaption(CatalogueCaption),
    ChatCaption(CatalogueChatCaption),
    ChatTellIndicator,
    ChatStatus(CatalogueChatStatus),
    ContextCaption(CatalogueContextCaption),
    ContextAbilityOverlay,
    Glyph(CatalogueGlyph),
    StatusGlyph(CatalogueStatusGlyph),
    OrdinaryGlyph(CatalogueOrdinaryFace, CatalogueOrdinaryGlyph),
    Icon(CatalogueIcon),
}
impl CatalogueArtKey {
    fn binding(self) -> PublicationKey {
        match self {
            Self::Body(body, style, profile) => PublicationKey::Body(body, style, profile),
            Self::Caption(caption) => PublicationKey::Frame(caption.binding()),
            Self::QuickCaption(caption) => PublicationKey::QuickCaption(caption.binding()),
            Self::ChatCaption(caption) => PublicationKey::ChatCaption(caption),
            Self::ChatTellIndicator => PublicationKey::ChatTellIndicator,
            Self::ChatStatus(status) => PublicationKey::ChatStatus(status),
            Self::ContextCaption(caption) => PublicationKey::ContextCaption(caption),
            Self::ContextAbilityOverlay => PublicationKey::ContextAbilityOverlay,
            Self::Glyph(glyph) => PublicationKey::Frame(glyph.binding()),
            Self::StatusGlyph(glyph) => PublicationKey::StatusGlyph(glyph),
            Self::OrdinaryGlyph(face, glyph) => PublicationKey::OrdinaryGlyph(face, glyph),
            Self::Icon(icon) => {
                PublicationKey::Frame((icon.family.element_group(), usize::from(icon.frame)))
            }
        }
    }
}

pub type CatalogueCommandIcons = Option<Result<Arc<OriginalCommandIconTable>, String>>;

/// One statically selected provider publishes an entire generation before menu consumers run.
/// Command metadata can remain available while artwork dependencies are unavailable.
/// The selected provider owns source qualification; complete surface getters retain per-frame failures.
pub enum CatalogueArtPublication {
    Ready {
        source: Arc<DatRoot>,
        theme: Option<CatalogueTheme>,
        entries: Vec<(
            CatalogueArtKey,
            Result<PreparedCatalogueElement, CatalogueArtError>,
        )>,
        command_icons: CatalogueCommandIcons,
    },
    Unavailable {
        error: CatalogueArtError,
        command_icons: CatalogueCommandIcons,
    },
}

type FrameKey = (&'static str, usize);
// Procedural surfaces can share a template while retaining different dimensions and tails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PublicationKey {
    Body(CatalogueBody, CatalogueBodyStyle, CatalogueBodyProfile),
    Frame(FrameKey),
    QuickCaption(FrameKey),
    ChatCaption(CatalogueChatCaption),
    ChatTellIndicator,
    ChatStatus(CatalogueChatStatus),
    ContextCaption(CatalogueContextCaption),
    ContextAbilityOverlay,
    StatusGlyph(CatalogueStatusGlyph),
    OrdinaryGlyph(CatalogueOrdinaryFace, CatalogueOrdinaryGlyph),
}
impl PublicationKey {
    fn diagnostic_frame(self) -> FrameKey {
        match self {
            Self::Body(body, _, _) => body.binding(),
            Self::Frame(frame) | Self::QuickCaption(frame) => frame,
            Self::ChatCaption(caption) => caption.binding(),
            Self::ChatTellIndicator => ("menu    frames", 26),
            Self::ChatStatus(_) => ("font    font", 0),
            Self::ContextCaption(caption) => caption.binding(),
            Self::ContextAbilityOverlay => ("menu    comwin", 20),
            Self::StatusGlyph(glyph) => glyph.binding(),
            Self::OrdinaryGlyph(_, glyph) => (ORDINARY_TEXTURE, glyph.index()),
        }
    }
}
type FrameResult = Result<PreparedCatalogueElement, CatalogueArtError>;

#[derive(Default)]
struct Sources {
    theme: Option<CatalogueTheme>,
    ordinary_face: Option<CatalogueOrdinaryFace>,
    item: Option<Arc<DatRoot>>,
    ui: Option<Arc<DatRoot>>,
    atlas: bool,
    images: bool,
    owned_lettering: bool,
}
fn same_arc(left: Option<&Arc<DatRoot>>, right: Option<&Arc<DatRoot>>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        _ => false,
    }
}
impl Sources {
    fn same(&self, other: &Self) -> bool {
        self.theme == other.theme
            && self.ordinary_face == other.ordinary_face
            && same_arc(self.item.as_ref(), other.item.as_ref())
            && same_arc(self.ui.as_ref(), other.ui.as_ref())
            && self.atlas == other.atlas
            && self.images == other.images
            && self.owned_lettering == other.owned_lettering
    }
    fn ready(&self) -> Result<(), CatalogueArtError> {
        match (self.item.as_ref(), self.ui.as_ref()) {
            (Some(item), Some(ui)) if Arc::ptr_eq(item, ui) => (),
            (Some(_), Some(_)) => return Err(CatalogueArtError::MismatchedSources),
            _ => return Err(CatalogueArtError::MissingSource),
        }
        if !self.atlas {
            return Err(CatalogueArtError::MissingAtlas);
        }
        if !self.images {
            return Err(CatalogueArtError::MissingImages);
        }
        Ok(())
    }
}

#[derive(Debug)]
struct ProviderClaim {
    name: &'static str,
}

/// Publication authority for one capability instance. Tokens cannot be cloned or constructed by callers.
#[derive(Debug)]
pub struct CatalogueArtProviderToken {
    claim: Arc<ProviderClaim>,
}

/// Semantic publication shared by statically selected asset providers.
#[derive(Resource)]
pub struct CatalogueArt {
    theme: Option<CatalogueTheme>,
    owner: Option<Arc<ProviderClaim>>,
    source: Option<Arc<DatRoot>>,
    unavailable: Option<CatalogueArtError>,
    generation: u64,
    frames: BTreeMap<PublicationKey, FrameResult>,
    command_icons: CatalogueCommandIcons,
}
impl Default for CatalogueArt {
    fn default() -> Self {
        Self {
            theme: None,
            owner: None,
            source: None,
            unavailable: Some(CatalogueArtError::MissingSource),
            generation: 0,
            frames: BTreeMap::new(),
            command_icons: None,
        }
    }
}

#[derive(Resource, Default)]
struct DefaultCatalogueArtState {
    token: Option<CatalogueArtProviderToken>,
    sources: Sources,
    command_source: Option<Arc<DatRoot>>,
    command_icons: CatalogueCommandIcons,
}

impl CatalogueArt {
    /// Claims one writer for this capability's lifetime. Static composition must omit every other provider.
    pub fn claim_provider<P: 'static>(
        &mut self,
    ) -> Result<CatalogueArtProviderToken, CatalogueArtError> {
        let name = std::any::type_name::<P>();
        if let Some(owner) = &self.owner {
            return Err(CatalogueArtError::ProviderAlreadyClaimed {
                owner: owner.name,
                contender: name,
            });
        }
        let claim = Arc::new(ProviderClaim { name });
        self.owner = Some(claim.clone());
        Ok(CatalogueArtProviderToken { claim })
    }
    pub fn selected_theme(&self) -> Option<CatalogueTheme> {
        self.theme
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    /// Replaces one complete publication atomically; malformed duplicate keys preserve the previous generation.
    /// Requires the token returned by this capability's exclusive claim.
    pub fn publish(
        &mut self,
        token: &CatalogueArtProviderToken,
        publication: CatalogueArtPublication,
    ) -> Result<(), CatalogueArtError> {
        if !self
            .owner
            .as_ref()
            .is_some_and(|owner| Arc::ptr_eq(owner, &token.claim))
        {
            return Err(CatalogueArtError::WrongProvider);
        }
        let (source, theme, unavailable, frames, command_icons) = match publication {
            CatalogueArtPublication::Ready {
                source,
                theme,
                entries,
                command_icons,
            } => {
                let mut frames = BTreeMap::new();
                for (key, value) in entries {
                    if frames.insert(key.binding(), value).is_some() {
                        return Err(CatalogueArtError::DuplicatePublicationKey);
                    }
                }
                (Some(source), theme, None, frames, command_icons)
            }
            CatalogueArtPublication::Unavailable {
                error,
                command_icons,
            } => (None, None, Some(error), BTreeMap::new(), command_icons),
        };
        let generation = self
            .generation
            .checked_add(1)
            .expect("catalogue art generation exhausted");
        *self = Self {
            owner: self.owner.clone(),
            theme,
            source,
            unavailable,
            generation,
            frames,
            command_icons,
        };
        Ok(())
    }
    /// Checks source identity, not readiness of every requested frame.
    pub fn matches_sources(&self, item: &ItemDatRoot, ui: &UiElementDatRoot) -> bool {
        self.unavailable.is_none()
            && self.source.is_some()
            && same_arc(self.source.as_ref(), item.0.as_ref())
            && same_arc(self.source.as_ref(), ui.0.as_ref())
    }
    fn frame(&self, key: PublicationKey) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        if let Some(error) = &self.unavailable {
            return Err(error.clone());
        }
        match self.frames.get(&key) {
            Some(Ok(frame)) => Ok(frame),
            Some(Err(error)) => Err(error.clone()),
            None => {
                let (group, frame) = key.diagnostic_frame();
                Err(CatalogueArtError::MissingElement { group, frame })
            }
        }
    }
    /// Missing style remains unavailable; the provider does not select a default window state.
    pub fn body(
        &self,
        body: CatalogueBody,
        style: Option<CatalogueBodyStyle>,
        profile: Option<CatalogueBodyProfile>,
    ) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        let style = style.ok_or(CatalogueArtError::UnknownBodyStyle)?;
        let profile = profile.ok_or(CatalogueArtError::UnknownBodyProfile)?;
        self.frame(PublicationKey::Body(body, style, profile))
    }
    pub fn caption(
        &self,
        caption: CatalogueCaption,
    ) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        self.frame(PublicationKey::Frame(caption.binding()))
    }
    /// Returns Commands caption metadata without changing the legacy category-caption contract.
    pub fn quick_caption(
        &self,
        caption: CatalogueCaption,
    ) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        self.frame(PublicationKey::QuickCaption(caption.binding()))
    }
    /// The unavailable variants identify artwork and do not decide membership availability.
    pub fn chat_caption(
        &self,
        caption: CatalogueChatCaption,
    ) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        self.frame(PublicationKey::ChatCaption(caption))
    }
    /// Includes the captured panel-local position; it does not contain pointer animation.
    pub fn chat_tell_indicator(&self) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        self.frame(PublicationKey::ChatTellIndicator)
    }
    /// Returns only the fixed observed empty-membership labels, including their panel-local position.
    pub fn chat_status(
        &self,
        status: CatalogueChatStatus,
    ) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        self.frame(PublicationKey::ChatStatus(status))
    }
    /// Returns complete contextual caption parts; focus shifts and tint remain consumer-owned.
    pub fn context_caption(
        &self,
        caption: CatalogueContextCaption,
    ) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        self.frame(PublicationKey::ContextCaption(caption))
    }
    /// Returns the complete overlay drawn after contextual Abilities captions.
    pub fn context_ability_overlay(&self) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        self.frame(PublicationKey::ContextAbilityOverlay)
    }

    /// The ordinary category heading shares the complete authored contextual element.
    pub fn ability_category_header(&self) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        self.frame(PublicationKey::ContextAbilityOverlay)
    }
    /// Returns the authored offset and shape unchanged, with width-minus-one spacing.
    pub fn glyph(&self, character: char) -> Result<PreparedCatalogueGlyph<'_>, CatalogueArtError> {
        let glyph = CatalogueGlyph::from_char(character)?;
        let element = self.frame(PublicationKey::Frame(glyph.binding()))?;
        let advance = element.bounds().width() - 1.0;
        if !advance.is_finite() || advance < 0.0 {
            return Err(CatalogueArtError::InvalidGeometry);
        }
        Ok(PreparedCatalogueGlyph { element, advance })
    }
    /// Returns unit-scale status artwork and authored width-minus-one spacing, without panel placement or draw tint.
    pub fn status_glyph(
        &self,
        character: char,
    ) -> Result<PreparedCatalogueGlyph<'_>, CatalogueArtError> {
        let glyph = CatalogueStatusGlyph::from_char(character)?;
        let element = self.frame(PublicationKey::StatusGlyph(glyph))?;
        let advance = element.bounds().width() - 1.0;
        if !advance.is_finite() || advance < 0.0 {
            return Err(CatalogueArtError::InvalidGeometry);
        }
        Ok(PreparedCatalogueGlyph { element, advance })
    }
    /// Ordinary advances are independent of the full 16-pixel cell width.
    pub fn ordinary_glyph(
        &self,
        face: Option<CatalogueOrdinaryFace>,
        character: char,
    ) -> Result<PreparedCatalogueGlyph<'_>, CatalogueArtError> {
        let face = face.ok_or(CatalogueArtError::UnknownOrdinaryFace)?;
        let glyph = CatalogueOrdinaryGlyph::from_char(character)?;
        let element = self.frame(PublicationKey::OrdinaryGlyph(face, glyph))?;
        Ok(PreparedCatalogueGlyph {
            element,
            advance: glyph.advance(),
        })
    }
    pub fn categories(
        &self,
        kind: CatalogueKind,
        style: Option<CatalogueBodyStyle>,
        profile: Option<CatalogueBodyProfile>,
    ) -> Result<PreparedCatalogueSurface<'_>, CatalogueArtError> {
        let (body, rows): (_, &[CatalogueCaption]) = match kind {
            CatalogueKind::Magic => (CatalogueBody::MagicCategories, &MAGIC),
            CatalogueKind::Abilities => (CatalogueBody::AbilityCategories, &ABILITIES),
        };
        let body = self.body(body, style, profile)?;
        let captions = rows
            .iter()
            .copied()
            .enumerate()
            .map(|(row, caption)| {
                Ok(CatalogueCaptionPlacement {
                    caption,
                    resting_origin: Vec2::new(16.0, 6.0 + 16.0 * row as f32),
                    element: self.caption(caption)?,
                })
            })
            .collect::<Result<_, CatalogueArtError>>()?;
        Ok(PreparedCatalogueSurface { body, captions })
    }
    pub fn options(
        &self,
        kind: CatalogueKind,
        style: Option<CatalogueBodyStyle>,
        profile: Option<CatalogueBodyProfile>,
    ) -> Result<PreparedCatalogueSurface<'_>, CatalogueArtError> {
        let (body, rows): (_, &[CatalogueCaption]) = match kind {
            CatalogueKind::Magic => (
                CatalogueBody::MagicOptions,
                &[CatalogueCaption::Auto, CatalogueCaption::Manual],
            ),
            CatalogueKind::Abilities => {
                (CatalogueBody::AbilityOptions, &[CatalogueCaption::Manual])
            }
        };
        let body = self.body(body, style, profile)?;
        let captions = rows
            .iter()
            .copied()
            .enumerate()
            .map(|(row, caption)| {
                Ok(CatalogueCaptionPlacement {
                    caption,
                    resting_origin: Vec2::new(16.0, 22.0 + 16.0 * row as f32),
                    element: self.caption(caption)?,
                })
            })
            .collect::<Result<_, CatalogueArtError>>()?;
        Ok(PreparedCatalogueSurface { body, captions })
    }
    /// Selectors must come from the caller's qualified catalogue for this same source generation.
    /// No choice is inferred when the original icon option is unavailable.
    pub fn icon(
        &self,
        selectors: CatalogueIconSelectors,
        option: Option<CatalogueIconOption>,
    ) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        let icon = selectors
            .resolve(option)
            .ok_or(CatalogueArtError::UnknownIconOption)?;
        self.icon_binding(icon)
    }
    fn icon_binding(
        &self,
        icon: CatalogueIcon,
    ) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        self.frame(PublicationKey::Frame((
            icon.family.element_group(),
            usize::from(icon.frame),
        )))
    }
    pub fn command_icon(
        &self,
        ordinal: CommandOrdinal,
        option: Option<CatalogueIconOption>,
    ) -> Result<&PreparedCatalogueElement, CatalogueArtError> {
        if option.is_none() {
            return Err(CatalogueArtError::UnknownIconOption);
        }
        let table = self
            .command_icons
            .as_ref()
            .ok_or(CatalogueArtError::MissingSource)?
            .as_ref()
            .map_err(|error| CatalogueArtError::CommandMetadata(error.clone()))?;
        let selectors = table
            .entry(ordinal)
            .ok_or(CatalogueArtError::MissingCommand(ordinal))?;
        self.icon(selectors, option)
    }
    /// The record's command kind and the kind it groups under itself.
    pub fn command_kinds(&self, ordinal: CommandOrdinal) -> Option<(u8, Option<u8>)> {
        let table = self.command_icons.as_ref()?.as_ref().ok()?;
        Some((table.kind(ordinal)?, table.member_kind(ordinal)))
    }
    /// The record's MP cost and TP cost.
    pub fn command_costs(&self, ordinal: CommandOrdinal) -> Option<(u16, u16)> {
        self.command_icons.as_ref()?.as_ref().ok()?.costs(ordinal)
    }
    pub fn command_selectors(
        &self,
        ordinal: CommandOrdinal,
    ) -> Result<CatalogueIconSelectors, CatalogueArtError> {
        self.command_icons
            .as_ref()
            .ok_or(CatalogueArtError::MissingSource)?
            .as_ref()
            .map_err(|error| CatalogueArtError::CommandMetadata(error.clone()))?
            .entry(ordinal)
            .ok_or(CatalogueArtError::MissingCommand(ordinal))
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CatalogueArtSet;
pub struct CatalogueArtPlugin;
pub struct CatalogueArtPlugins;
impl PluginGroup for CatalogueArtPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(CatalogueArtPlugin)
    }
}
impl Plugin for CatalogueArtPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CatalogueArt>();
        let token = app
            .world_mut()
            .resource_mut::<CatalogueArt>()
            .claim_provider::<Self>()
            .expect("CatalogueArt requires exactly one statically selected asset provider");
        app.insert_resource(DefaultCatalogueArtState {
            token: Some(token),
            ..Default::default()
        })
        .configure_sets(Update, CatalogueArtSet.before(MenuNavigationSet::Providers))
        .add_systems(Update, refresh.in_set(CatalogueArtSet))
        .init_resource::<ImagePresenceRevision>()
        .add_systems(
            PreUpdate,
            count_image_presence.run_if(resource_exists::<Messages<AssetEvent<Image>>>),
        );
    }
}

/// Counts image insertions and removals reported by asset events.
///
/// Art readiness checks only whether images exist, while other systems rewrite
/// image contents every frame. Publishers key on this count and the image count
/// instead of the `Assets<Image>` change tick.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImagePresenceRevision(pub u64);

fn count_image_presence(
    mut revision: ResMut<ImagePresenceRevision>,
    mut events: MessageReader<AssetEvent<Image>>,
) {
    let changes = events
        .read()
        .filter(|event| matches!(event, AssetEvent::Added { .. } | AssetEvent::Removed { .. }))
        .count() as u64;
    if changes > 0 {
        revision.0 = revision.0.wrapping_add(changes);
    }
}

fn prepare_complete(parts: Vec<PreparedUiQuad>, images: &Assets<Image>) -> FrameResult {
    if parts.is_empty() {
        return Err(CatalogueArtError::EmptyElement);
    }
    let mut bounds = Rect {
        min: Vec2::splat(f32::INFINITY),
        max: Vec2::splat(f32::NEG_INFINITY),
    };
    let mut complete = Vec::with_capacity(parts.len());
    for prepared in parts {
        let quad_bounds = prepared_quad_bounds(&prepared, images)?;
        bounds.min = bounds.min.min(quad_bounds.min);
        bounds.max = bounds.max.max(quad_bounds.max);
        let blend = catalogue_blend(prepared.material)?;
        // Replace would write zero-alpha texels as black; the reference keeps the background there.
        // The UI pass draws with alpha test greater than zero
        // (docs/combat-vitals-observations.json), which these two need to leave
        // transparent texels alone.
        let alpha_test = matches!(
            blend,
            ByteSpaceUiBlend::SourceAlphaReplace | ByteSpaceUiBlend::Opaque
        )
        .then_some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
        complete.push(PreparedCataloguePart {
            prepared,
            blend,
            alpha_test,
        });
    }
    Ok(PreparedCatalogueElement {
        parts: complete,
        bounds,
        sampling: PreparedUiSampling::BoundedLinearClamp,
    })
}

fn prepared_quad_bounds(
    prepared: &PreparedUiQuad,
    images: &Assets<Image>,
) -> Result<Rect, CatalogueArtError> {
    if !prepared.rect.min.is_finite()
        || !prepared.rect.max.is_finite()
        || !prepared.rect.size().cmpge(Vec2::ZERO).all()
        || !prepared.rotation.as_radians().is_finite()
        || !prepared.uvs.iter().all(|uv| uv.is_finite())
    {
        return Err(CatalogueArtError::InvalidGeometry);
    }
    if images.get(&prepared.image).is_none() {
        return Err(CatalogueArtError::MissingPreparedImage);
    }
    let mut bounds = Rect {
        min: Vec2::splat(f32::INFINITY),
        max: Vec2::splat(f32::NEG_INFINITY),
    };
    let center = prepared.rect.center();
    for corner in [
        prepared.rect.min,
        Vec2::new(prepared.rect.max.x, prepared.rect.min.y),
        Vec2::new(prepared.rect.min.x, prepared.rect.max.y),
        prepared.rect.max,
    ] {
        let position = center + prepared.rotation * (corner - center);
        bounds.min = bounds.min.min(position);
        bounds.max = bounds.max.max(position);
    }
    Ok(bounds)
}

fn border_rects(size: Vec2) -> Vec<(usize, Rect)> {
    let mut result = vec![
        (
            2,
            Rect::from_corners(Vec2::new(24.0, 0.0), Vec2::new(size.x - 24.0, 5.0)),
        ),
        (
            7,
            Rect::from_corners(
                Vec2::new(24.0, size.y - 5.0),
                Vec2::new(size.x - 24.0, size.y),
            ),
        ),
    ];
    if size.y > 48.0 {
        result.extend([
            (
                4,
                Rect::from_corners(Vec2::new(0.0, 24.0), Vec2::new(5.0, size.y - 24.0)),
            ),
            (
                5,
                Rect::from_corners(
                    Vec2::new(size.x - 5.0, 24.0),
                    Vec2::new(size.x, size.y - 24.0),
                ),
            ),
        ]);
    }
    result.extend([
        (1, Rect::from_corners(Vec2::ZERO, Vec2::splat(24.0))),
        (
            3,
            Rect::from_corners(Vec2::new(size.x - 24.0, 0.0), Vec2::new(size.x, 24.0)),
        ),
        (
            6,
            Rect::from_corners(Vec2::new(0.0, size.y - 24.0), Vec2::new(24.0, size.y)),
        ),
        (8, Rect::from_corners(size - Vec2::splat(24.0), size)),
    ]);
    result
}

// Resize geometry and repeated UV extents without cropping the template's corner gradient.
fn fit_template(
    mut quad: PreparedUiQuad,
    origin: UVec2,
    flip: u8,
    rect: Rect,
    texture_size: UVec2,
) -> Result<PreparedUiQuad, CatalogueArtError> {
    if texture_size.min_element() == 0 || flip > 3 {
        return Err(CatalogueArtError::InvalidGeometry);
    }
    let low = origin.as_vec2() / texture_size.as_vec2();
    let high = (origin.as_vec2() + rect.size()) / texture_size.as_vec2();
    let (left, right) = if flip & 1 != 0 {
        (high.x, low.x)
    } else {
        (low.x, high.x)
    };
    let (top, bottom) = if flip & 2 != 0 {
        (high.y, low.y)
    } else {
        (low.y, high.y)
    };
    quad.rect = rect;
    quad.rotation = Rot2::IDENTITY;
    quad.uvs = [
        Vec2::new(left, top),
        Vec2::new(right, top),
        Vec2::new(left, bottom),
        Vec2::new(right, bottom),
    ];
    Ok(quad)
}

fn compose_framed_body(
    authored: Option<PreparedCatalogueElement>,
    fill: PreparedUiQuad,
    borders: Vec<PreparedUiQuad>,
    images: &Assets<Image>,
) -> FrameResult {
    if authored
        .as_ref()
        .is_some_and(|element| element.parts.is_empty())
    {
        return Err(CatalogueArtError::EmptyElement);
    }
    let quads = std::iter::once(fill)
        .chain(borders)
        .chain(
            authored
                .into_iter()
                .flat_map(|element| element.parts.into_iter().skip(1).map(|part| part.prepared)),
        )
        .collect();
    PreparedCatalogueElement::try_from_prepared(
        PreparedUiElement {
            quads,
            sampling: PreparedUiSampling::RepeatNearestMagLinearMin,
        },
        images,
    )
}

// Commands uses an additional exact source without changing shared atlas fallback precedence.
fn catalogue_ui_dats(root: &DatRoot) -> Vec<(u32, Vec<u8>)> {
    let mut dats = read_ui_dats(root);
    if dats.iter().any(|(id, _)| *id == 1) {
        return dats;
    }
    let Ok(location) = root.resolve(1) else {
        return dats;
    };
    if let Ok(bytes) = std::fs::read(location.path_under(root)) {
        dats.push((1, bytes));
    }
    dats
}

fn qualify(file: u32, dats: &[(u32, Vec<u8>)]) -> Result<(), CatalogueArtError> {
    if !SOURCES.contains(&file) {
        return Err(CatalogueArtError::UnqualifiedDependency(file));
    }
    dats.iter()
        .find(|(id, _)| *id == file)
        .ok_or(CatalogueArtError::MissingResource(file))?;
    Ok(())
}

// Shared atlas texture-name caching must not substitute foreign pixels.
struct TextureIdentity {
    size: UVec2,
    rgba_sha256: String,
}
impl TextureIdentity {
    fn from_texture(texture: ffxi_dat::texture::DecodedTexture) -> Self {
        Self {
            size: UVec2::new(texture.width, texture.height),
            rgba_sha256: ffxi_dat::resource_sha256(&texture.rgba),
        }
    }
    fn matches(&self, image: &Image) -> bool {
        image.texture_descriptor.format == bevy::render::render_resource::TextureFormat::Rgba8Unorm
            && image.texture_descriptor.size.width == self.size.x
            && image.texture_descriptor.size.height == self.size.y
            && image
                .data
                .as_ref()
                .is_some_and(|bytes| ffxi_dat::resource_sha256(bytes) == self.rgba_sha256)
    }
}

struct Preparation<'a> {
    skin: Result<(CatalogueTheme, Vec<u8>), CatalogueArtError>,
    dats: &'a [(u32, Vec<u8>)],
    qualified: BTreeMap<u32, Result<(), CatalogueArtError>>,
    groups: BTreeMap<
        (u32, &'static str),
        Result<ffxi_dat::ui_element::UiElementGroup, CatalogueArtError>,
    >,
    textures: BTreeMap<(Option<u32>, u32, String), Result<TextureIdentity, CatalogueArtError>>,
}
impl<'a> Preparation<'a> {
    fn new(dats: &'a [(u32, Vec<u8>)]) -> Self {
        Self {
            skin: Err(CatalogueArtError::UnknownTheme),
            dats,
            qualified: SOURCES
                .iter()
                .map(|file| (*file, qualify(*file, dats)))
                .collect(),
            groups: BTreeMap::new(),
            textures: BTreeMap::new(),
        }
    }
    fn with_theme(
        dats: &'a [(u32, Vec<u8>)],
        root: &DatRoot,
        theme: Option<CatalogueTheme>,
    ) -> Self {
        let mut preparation = Self::new(dats);
        preparation.skin = theme
            .ok_or(CatalogueArtError::UnknownTheme)
            .and_then(|theme| {
                let location = root
                    .resolve(theme.file_id())
                    .map_err(|_| CatalogueArtError::MissingResource(theme.file_id()))?;
                let bytes = std::fs::read(location.path_under(root))
                    .map_err(|_| CatalogueArtError::MissingResource(theme.file_id()))?;
                Ok((theme, bytes))
            });
        preparation
    }
    fn body(
        &mut self,
        body: CatalogueBody,
        style: CatalogueBodyStyle,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> FrameResult {
        let theme = self.skin.as_ref().map_err(Clone::clone)?.0;
        let textures = [
            "menu    newtex",
            "menu    hfr1",
            "menu    corner",
            "menu    vfr1",
        ]
        .map(|name| PreparedUiTextureSource {
            file_id: theme.file_id(),
            name: name.into(),
        })
        .to_vec();
        let authored_file = if matches!(
            body,
            CatalogueBody::QuickCommands
                | CatalogueBody::ChatModes
                | CatalogueBody::ContextMagicCategories
        ) {
            1
        } else {
            39542
        };
        let authored_context = PreparedUiBindingsContext {
            element_file_id: Some(authored_file),
            texture_sources: textures.clone(),
            sampling: PreparedUiSampling::RepeatNearestMagLinearMin,
        };
        let authored = if matches!(body, CatalogueBody::List | CatalogueBody::Counter) {
            None
        } else {
            let mut authored = self.frame_with_bindings(
                authored_file,
                body.binding(),
                atlas,
                root,
                images,
                Some(&authored_context),
            )?;
            if body == CatalogueBody::QuickCommands {
                // Only the five witnessed shadow pairs belong to this bounded panel.
                if authored.parts.len() != 21 {
                    return Err(CatalogueArtError::ComponentCount {
                        expected: 21,
                        actual: authored.parts.len(),
                    });
                }
                authored.parts.truncate(11);
            }
            if body == CatalogueBody::ChatModes && authored.parts.len() != 15 {
                return Err(CatalogueArtError::ComponentCount {
                    expected: 15,
                    actual: authored.parts.len(),
                });
            }
            let contextual_count = match body {
                CatalogueBody::CastingTime | CatalogueBody::ContextMagicCategories => Some(15),
                CatalogueBody::ContextAbilityCategories => Some(11),
                _ => None,
            };
            if let Some(expected) = contextual_count {
                if authored.parts.len() != expected {
                    return Err(CatalogueArtError::ComponentCount {
                        expected,
                        actual: authored.parts.len(),
                    });
                }
            }
            Some(authored)
        };
        let template_context = PreparedUiBindingsContext {
            element_file_id: Some(theme.file_id()),
            texture_sources: textures,
            sampling: PreparedUiSampling::RepeatNearestMagLinearMin,
        };
        let fill_frame = style.template();
        let (fill, component) =
            self.template_quad(fill_frame, &template_context, atlas, root, images)?;
        if component.texture_ref != "menu    newtex" {
            return Err(CatalogueArtError::InvalidBodyTemplate {
                resource: theme.file_id(),
                frame: fill_frame,
            });
        }
        let fill = fit_template(
            fill,
            UVec2::ZERO,
            component.flip_mode,
            Rect::from_corners(Vec2::ZERO, body.size()),
            UVec2::splat(128),
        )?;
        let mut borders = Vec::new();
        for (frame, rect) in border_rects(body.size()) {
            let (quad, component) =
                self.template_quad(frame, &template_context, atlas, root, images)?;
            if !["menu    hfr1", "menu    corner", "menu    vfr1"]
                .contains(&component.texture_ref.as_str())
            {
                return Err(CatalogueArtError::InvalidBodyTemplate {
                    resource: theme.file_id(),
                    frame,
                });
            }
            borders.push(fit_template(
                quad,
                UVec2::new(
                    u32::from(component.uv_offset_x),
                    u32::from(component.uv_offset_y),
                ),
                component.flip_mode,
                rect,
                UVec2::splat(32),
            )?);
        }
        let mut complete = compose_framed_body(authored, fill, borders, images)?;
        if matches!(
            body,
            CatalogueBody::QuickCommands
                | CatalogueBody::ChatModes
                | CatalogueBody::ContextMagicCategories
                | CatalogueBody::ContextAbilityCategories
                | CatalogueBody::CastingTime
        ) {
            for part in &mut complete.parts {
                part.alpha_test = Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
            }
        }
        Ok(complete)
    }
    fn template_quad(
        &mut self,
        frame: usize,
        context: &PreparedUiBindingsContext,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Result<(PreparedUiQuad, ffxi_dat::ui_element::UiElementComponent), CatalogueArtError> {
        let (theme, bytes) = self.skin.as_ref().map_err(Clone::clone)?;
        let file_id = theme.file_id();
        let template = find_ui_element_group(bytes, "menu    win00")
            .and_then(|group| {
                group.elements.get(frame).and_then(|element| {
                    if element.components.len() == 1 {
                        element.components.first().cloned()
                    } else {
                        None
                    }
                })
            })
            .ok_or(CatalogueArtError::InvalidBodyTemplate {
                resource: file_id,
                frame,
            })?;
        let texture = find_texture(bytes, &template.texture_ref).ok_or_else(|| {
            CatalogueArtError::MissingTexture {
                resource: file_id,
                texture: template.texture_ref.clone(),
            }
        })?;
        let expected = if frame == 0 || frame == 9 { 128 } else { 32 };
        if texture.width != expected || texture.height != expected {
            return Err(CatalogueArtError::InvalidBodyTemplate {
                resource: file_id,
                frame,
            });
        }
        let prepared = self.frame_with_bindings(
            file_id,
            ("menu    win00", frame),
            atlas,
            root,
            images,
            Some(context),
        )?;
        if prepared.parts.len() != 1 {
            return Err(CatalogueArtError::ComponentCount {
                expected: 1,
                actual: prepared.parts.len(),
            });
        }
        Ok((
            prepared.parts.into_iter().next().unwrap().prepared,
            template,
        ))
    }
    fn caption(
        &mut self,
        caption: CatalogueCaption,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> FrameResult {
        if caption != CatalogueCaption::Commands {
            return self.frame(39542, caption.binding(), atlas, root, images);
        }
        let theme = self.skin.as_ref().map_err(Clone::clone)?.0;
        let context = PreparedUiBindingsContext {
            element_file_id: Some(39542),
            texture_sources: vec![PreparedUiTextureSource {
                file_id: theme.file_id(),
                name: "menu    hfr1".into(),
            }],
            sampling: PreparedUiSampling::RepeatNearestMagLinearMin,
        };
        self.frame_with_bindings(
            39542,
            caption.binding(),
            atlas,
            root,
            images,
            Some(&context),
        )
    }
    fn quick_caption(
        &mut self,
        caption: CatalogueCaption,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> FrameResult {
        let mut element = self.caption(caption, atlas, root, images)?;
        for part in &mut element.parts {
            part.alpha_test = Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
        }
        Ok(element)
    }
    fn chat_caption(
        &mut self,
        caption: CatalogueChatCaption,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> FrameResult {
        let mut element = self.frame(39542, caption.binding(), atlas, root, images)?;
        for part in &mut element.parts {
            part.alpha_test = Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
        }
        Ok(element)
    }
    fn status_glyph(
        &mut self,
        glyph: CatalogueStatusGlyph,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> FrameResult {
        const FILE: u32 = 39542;
        const TEXTURE: &str = "font    font";
        self.qualified.get(&FILE).unwrap().clone()?;
        let key = glyph.binding();
        // The narrow atlas lookup shares images but still selects the first matching shape group.
        let first_source = self
            .dats
            .iter()
            .find_map(|(file, bytes)| find_ui_element_group(bytes, key.0).map(|_| *file))
            .ok_or(CatalogueArtError::MissingElement {
                group: key.0,
                frame: key.1,
            })?;
        if first_source != FILE {
            return Err(CatalogueArtError::UnqualifiedDependency(first_source));
        }
        let group = self
            .groups
            .entry((FILE, key.0))
            .or_insert_with(|| {
                let (actual, group) = self
                    .dats
                    .iter()
                    .find_map(|(file, bytes)| {
                        find_ui_element_group(bytes, key.0).map(|group| (*file, group))
                    })
                    .ok_or(CatalogueArtError::MissingElement {
                        group: key.0,
                        frame: key.1,
                    })?;
                if actual != FILE {
                    return Err(CatalogueArtError::UnqualifiedDependency(actual));
                }
                Ok(group)
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let element = group
            .elements
            .get(key.1)
            .ok_or(CatalogueArtError::MissingElement {
                group: key.0,
                frame: key.1,
            })?;
        if element.components.len() != 1 {
            return Err(CatalogueArtError::ComponentCount {
                expected: 1,
                actual: element.components.len(),
            });
        }
        if element.components[0].texture_ref != TEXTURE {
            return Err(CatalogueArtError::MissingTexture {
                resource: FILE,
                texture: TEXTURE.into(),
            });
        }
        let identity = self
            .textures
            .entry((Some(FILE), FILE, TEXTURE.into()))
            .or_insert_with(|| {
                let bytes = &self.dats.iter().find(|(file, _)| *file == FILE).unwrap().1;
                find_texture(bytes, TEXTURE)
                    .map(TextureIdentity::from_texture)
                    .ok_or(CatalogueArtError::MissingTexture {
                        resource: FILE,
                        texture: TEXTURE.into(),
                    })
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let context = PreparedUiContext {
            supplemental_texture: Some(PreparedUiTextureSource {
                file_id: FILE,
                name: TEXTURE.into(),
            }),
            sampling: PreparedUiSampling::RepeatNearestMagLinearMin,
        };
        let prepared = atlas
            .ensure_prepared_element_with_context(key.0, key.1, root, &context, images)
            .ok_or(CatalogueArtError::MissingElement {
                group: key.0,
                frame: key.1,
            })?;
        if prepared.quads.len() != 1 {
            return Err(CatalogueArtError::ComponentCount {
                expected: 1,
                actual: prepared.quads.len(),
            });
        }
        let image = images
            .get(&prepared.quads[0].image)
            .ok_or(CatalogueArtError::MissingPreparedImage)?;
        if !identity.matches(image) {
            return Err(CatalogueArtError::PreparedTextureMismatch);
        }
        let mut complete = PreparedCatalogueElement::try_from_prepared(prepared, images)?;
        complete.parts[0].alpha_test = Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
        Ok(complete)
    }
    fn context_caption(
        &mut self,
        caption: CatalogueContextCaption,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> FrameResult {
        let mut element = self.frame(39542, caption.binding(), atlas, root, images)?;
        for part in &mut element.parts {
            part.alpha_test = Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
        }
        Ok(element)
    }
    fn context_ability_overlay(
        &mut self,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> FrameResult {
        let theme = self.skin.as_ref().map_err(Clone::clone)?.0;
        let context = PreparedUiBindingsContext {
            element_file_id: Some(39542),
            texture_sources: vec![PreparedUiTextureSource {
                file_id: theme.file_id(),
                name: "menu    hfr1".into(),
            }],
            sampling: PreparedUiSampling::RepeatNearestMagLinearMin,
        };
        // Recorded comwin banks have equivalent parts; this source choice does not identify the original physical bank.
        let mut element = self.frame_with_bindings(
            39542,
            ("menu    comwin", 20),
            atlas,
            root,
            images,
            Some(&context),
        )?;
        if element.parts.len() != 12 {
            return Err(CatalogueArtError::ComponentCount {
                expected: 12,
                actual: element.parts.len(),
            });
        }
        for part in &mut element.parts {
            part.alpha_test = Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
        }
        Ok(element)
    }
    fn chat_tell_indicator(
        &mut self,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> FrameResult {
        let mut element = self.frame(1, ("menu    frames", 26), atlas, root, images)?;
        let part = element
            .parts
            .first_mut()
            .ok_or(CatalogueArtError::EmptyElement)?;
        part.alpha_test = Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
        part.prepared.rect = Rect::from_corners(Vec2::new(81.0, 25.0), Vec2::new(99.0, 34.0));
        element.parts.truncate(1);
        element.bounds = element.parts[0].prepared.rect;
        Ok(element)
    }
    fn chat_status(
        &mut self,
        status: CatalogueChatStatus,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> FrameResult {
        const NAME: &str = "font    font";
        self.qualified.get(&39542).unwrap().clone()?;
        let bytes = &self.dats.iter().find(|(file, _)| *file == 39542).unwrap().1;
        let texture =
            find_texture(bytes, NAME).ok_or_else(|| CatalogueArtError::MissingTexture {
                resource: 39542,
                texture: NAME.into(),
            })?;
        let identity = TextureIdentity::from_texture(texture);
        if identity.size != UVec2::splat(256) {
            return Err(CatalogueArtError::PreparedTextureMismatch);
        }
        let sampling = PreparedUiSampling::RepeatNearestMagLinearMin;
        let image = atlas
            .ensure_prepared_texture_with_source(
                &PreparedUiTextureSource {
                    file_id: 39542,
                    name: NAME.into(),
                },
                sampling,
                root,
                images,
            )
            .ok_or_else(|| CatalogueArtError::MissingTexture {
                resource: 39542,
                texture: NAME.into(),
            })?;
        if !images
            .get(&image)
            .is_some_and(|image| identity.matches(image))
        {
            return Err(CatalogueArtError::PreparedTextureMismatch);
        }
        let mut parts = Vec::new();
        let mut bounds = Rect {
            min: Vec2::splat(f32::INFINITY),
            max: Vec2::splat(f32::NEG_INFINITY),
        };
        for (glyph_index, &[x, y, width, height, left, top, right, bottom]) in
            status.glyphs().iter().enumerate()
        {
            let origin = Vec2::new(f32::from(x), f32::from(y)) + status.offset();
            let rect = Rect::from_corners(
                origin,
                origin + Vec2::new(f32::from(width), f32::from(height)),
            );
            let low = Vec2::new(f32::from(left), f32::from(top)) / 256.0;
            let high = Vec2::new(f32::from(right), f32::from(bottom)) / 256.0;
            let prepared = PreparedUiQuad {
                image: image.clone(),
                rect,
                rotation: Rot2::IDENTITY,
                uvs: [
                    low,
                    Vec2::new(high.x, low.y),
                    Vec2::new(low.x, high.y),
                    high,
                ],
                loaded_colors: [status.color(); 4],
                material: None,
            };
            prepared_quad_bounds(&prepared, images)?;
            bounds.min = bounds.min.min(rect.min);
            bounds.max = bounds.max.max(rect.max);
            parts.push(PreparedCataloguePart {
                prepared,
                blend: status.blend(glyph_index),
                alpha_test: Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
            });
        }
        Ok(PreparedCatalogueElement {
            parts,
            bounds,
            sampling,
        })
    }
    fn frame(
        &mut self,
        file: u32,
        key: FrameKey,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> FrameResult {
        let context = PreparedUiBindingsContext {
            element_file_id: Some(file),
            texture_sources: Vec::new(),
            sampling: PreparedUiSampling::RepeatNearestMagLinearMin,
        };
        self.frame_with_bindings(file, key, atlas, root, images, Some(&context))
    }
    fn frame_with_bindings(
        &mut self,
        file: u32,
        key: FrameKey,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
        context: Option<&PreparedUiBindingsContext>,
    ) -> FrameResult {
        let selected = self
            .skin
            .as_ref()
            .ok()
            .filter(|(theme, _)| theme.file_id() == file);
        let own_bytes = if let Some((_, bytes)) = selected {
            bytes.as_slice()
        } else {
            self.qualified
                .get(&file)
                .ok_or(CatalogueArtError::UnqualifiedDependency(file))?
                .clone()?;
            self.dats
                .iter()
                .find(|(id, _)| *id == file)
                .ok_or(CatalogueArtError::MissingResource(file))?
                .1
                .as_slice()
        };
        let explicit_element = context.and_then(|context| context.element_file_id);
        if let Some(selected) = explicit_element.filter(|selected| *selected != file) {
            return Err(CatalogueArtError::UnqualifiedDependency(selected));
        }
        let group = self
            .groups
            .entry((file, key.0))
            .or_insert_with(|| {
                if explicit_element.is_some() {
                    return find_ui_element_group(own_bytes, key.0).ok_or(
                        CatalogueArtError::MissingElement {
                            group: key.0,
                            frame: key.1,
                        },
                    );
                }
                let (actual, group) = self
                    .dats
                    .iter()
                    .find_map(|(id, bytes)| {
                        find_ui_element_group(bytes, key.0).map(|group| (*id, group))
                    })
                    .ok_or(CatalogueArtError::MissingElement {
                        group: key.0,
                        frame: key.1,
                    })?;
                if actual != file {
                    return Err(CatalogueArtError::UnqualifiedDependency(actual));
                }
                Ok(group)
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let element = group
            .elements
            .get(key.1)
            .ok_or(CatalogueArtError::MissingElement {
                group: key.0,
                frame: key.1,
            })?;
        for component in &element.components {
            let binding = context.and_then(|context| {
                context
                    .texture_sources
                    .iter()
                    .find(|binding| binding.name == component.texture_ref)
            });
            self.textures
                .entry((
                    binding.map(|binding| binding.file_id),
                    file,
                    component.texture_ref.clone(),
                ))
                .or_insert_with(|| {
                    if let Some(binding) = binding {
                        let (theme, bytes) = self.skin.as_ref().map_err(Clone::clone)?;
                        if binding.file_id != theme.file_id() {
                            return Err(CatalogueArtError::UnqualifiedDependency(binding.file_id));
                        }
                        return find_texture(bytes, &binding.name)
                            .map(TextureIdentity::from_texture)
                            .ok_or_else(|| CatalogueArtError::MissingTexture {
                                resource: binding.file_id,
                                texture: binding.name.clone(),
                            });
                    }
                    if let Some(texture) = find_texture(own_bytes, &component.texture_ref) {
                        return Ok(TextureIdentity::from_texture(texture));
                    }
                    let (dependency, texture) = self
                        .dats
                        .iter()
                        .find_map(|(id, bytes)| {
                            find_texture(bytes, &component.texture_ref)
                                .map(|texture| (*id, texture))
                        })
                        .ok_or_else(|| CatalogueArtError::MissingTexture {
                            resource: file,
                            texture: component.texture_ref.clone(),
                        })?;
                    self.qualified
                        .get(&dependency)
                        .ok_or(CatalogueArtError::UnqualifiedDependency(dependency))?
                        .clone()?;
                    Ok(TextureIdentity::from_texture(texture))
                })
                .as_ref()
                .map_err(Clone::clone)?;
        }
        let prepared = if let Some(context) = context {
            atlas.ensure_prepared_element_with_bindings(key.0, key.1, root, context, images)
        } else {
            atlas
                .ensure_prepared_element(key.0, key.1, root, images)
                .map(|quads| PreparedUiElement {
                    quads,
                    sampling: PreparedUiSampling::BoundedLinearClamp,
                })
        }
        .ok_or(CatalogueArtError::MissingElement {
            group: key.0,
            frame: key.1,
        })?;
        let parts = &prepared.quads;
        if parts.len() != element.components.len() {
            return Err(CatalogueArtError::ComponentCount {
                expected: element.components.len(),
                actual: parts.len(),
            });
        }
        for (part, component) in parts.iter().zip(&element.components) {
            let identity = self
                .textures
                .get(&(
                    context
                        .and_then(|context| {
                            context
                                .texture_sources
                                .iter()
                                .find(|binding| binding.name == component.texture_ref)
                        })
                        .map(|binding| binding.file_id),
                    file,
                    component.texture_ref.clone(),
                ))
                .unwrap()
                .as_ref()
                .map_err(Clone::clone)?;
            let image = images
                .get(&part.image)
                .ok_or(CatalogueArtError::MissingPreparedImage)?;
            if !identity.matches(image) {
                return Err(CatalogueArtError::PreparedTextureMismatch);
            }
        }
        PreparedCatalogueElement::try_from_prepared(prepared, images)
    }
}

fn prepare_ordinary_cell(
    glyph: CatalogueOrdinaryGlyph,
    image: Handle<Image>,
) -> PreparedCatalogueElement {
    let index = glyph.index();
    let origin = Vec2::new((index % 64) as f32 * 16.0, (index / 64) as f32 * 16.0);
    let extent = Vec2::new(1024.0, 2048.0);
    let low = origin / extent;
    let high = (origin + Vec2::splat(16.0)) / extent;
    PreparedCatalogueElement {
        parts: vec![PreparedCataloguePart {
            prepared: PreparedUiQuad {
                image,
                rect: Rect::from_corners(Vec2::ZERO, Vec2::splat(16.0)),
                rotation: Rot2::IDENTITY,
                uvs: [
                    low,
                    Vec2::new(high.x, low.y),
                    Vec2::new(low.x, high.y),
                    high,
                ],
                loaded_colors: [[128; 4]; 4],
                material: None,
            },
            blend: ByteSpaceUiBlend::Additive,
            alpha_test: Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
        }],
        bounds: Rect::from_corners(Vec2::ZERO, Vec2::splat(16.0)),
        sampling: PreparedUiSampling::ClampNearestMagLinearMin,
    }
}

fn qualify_ordinary_payload(bytes: &[u8]) -> Result<(), CatalogueArtError> {
    let payload = ffxi_dat::texture::encoded_dxt3_level0(bytes)
        .map_err(|_| CatalogueArtError::InvalidOrdinaryFont)?;
    if payload.width != 1024
        || payload.height != 2048
        || ffxi_dat::resource_sha256(payload.bytes) != ORDINARY_PAYLOAD_SHA256
    {
        return Err(CatalogueArtError::InvalidOrdinaryFont);
    }
    let fnv = payload
        .bytes
        .iter()
        .fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
        });
    if fnv != 0x7d9fc1e8a2b894d2 {
        return Err(CatalogueArtError::InvalidOrdinaryFont);
    }
    Ok(())
}

fn prepare_ordinary_texture(
    dats: &[(u32, Vec<u8>)],
    atlas: &mut UiElementAtlas,
    root: &UiElementDatRoot,
    images: &mut Assets<Image>,
) -> Result<Handle<Image>, CatalogueArtError> {
    qualify(39542, dats)?;
    let bytes = &dats.iter().find(|(file, _)| *file == 39542).unwrap().1;
    let mut chunks = ffxi_dat::chunk::walk(bytes).flatten().filter(|chunk| {
        chunk.kind == ffxi_dat::ui_element::TEXTURE_KIND
            && ffxi_dat::texture::extract_texture_tokens(chunk.data)
                .is_some_and(|(namespace, local)| namespace == "font" && local == "moji")
    });
    let chunk = chunks
        .next()
        .ok_or(CatalogueArtError::InvalidOrdinaryFont)?;
    if chunks.next().is_some() {
        return Err(CatalogueArtError::InvalidOrdinaryFont);
    }
    let texture = ffxi_dat::texture::decode_texture(chunk.data)
        .map_err(|_| CatalogueArtError::InvalidOrdinaryFont)?;
    if texture.width != 1024
        || texture.height != 2048
        || texture.format_tag != ffxi_dat::texture::TexFormat::Dxt3
    {
        return Err(CatalogueArtError::InvalidOrdinaryFont);
    }
    qualify_ordinary_payload(chunk.data)?;
    let expected = TextureIdentity::from_texture(texture);
    let image = atlas
        .ensure_prepared_texture_with_source(
            &PreparedUiTextureSource {
                file_id: 39542,
                name: ORDINARY_TEXTURE.into(),
            },
            PreparedUiSampling::ClampNearestMagLinearMin,
            root,
            images,
        )
        .ok_or(CatalogueArtError::InvalidOrdinaryFont)?;
    if !images.get(&image).is_some_and(|image| {
        expected.matches(image)
            && matches!(&image.sampler, bevy::image::ImageSampler::Descriptor(sampler)
                if sampler.mag_filter == bevy::image::ImageFilterMode::Nearest
                    && sampler.min_filter == bevy::image::ImageFilterMode::Linear
                    && sampler.address_mode_u == bevy::image::ImageAddressMode::ClampToEdge
                    && sampler.address_mode_v == bevy::image::ImageAddressMode::ClampToEdge)
    }) {
        return Err(CatalogueArtError::PreparedTextureMismatch);
    }
    Ok(image)
}

#[allow(clippy::too_many_arguments)]
fn refresh(
    theme: Option<Res<CatalogueArtTheme>>,
    ordinary_face: Option<Res<CatalogueOrdinaryFaceSelection>>,
    item: Option<Res<ItemDatRoot>>,
    ui: Option<Res<UiElementDatRoot>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    images: Option<ResMut<Assets<Image>>>,
    lettering: Option<Res<crate::ui_font::HudLettering>>,
    mut state: ResMut<DefaultCatalogueArtState>,
    mut art: ResMut<CatalogueArt>,
) {
    let sources = Sources {
        theme: theme.as_ref().and_then(|theme| theme.0),
        ordinary_face: ordinary_face.as_ref().and_then(|face| face.0),
        item: item.as_ref().and_then(|root| root.0.clone()),
        ui: ui.as_ref().and_then(|root| root.0.clone()),
        atlas: atlas.is_some(),
        images: images.is_some(),
        owned_lettering: lettering
            .as_deref()
            .is_some_and(|lettering| *lettering == crate::ui_font::HudLettering::Owned),
    };
    if !same_arc(state.command_source.as_ref(), sources.item.as_ref()) {
        state.command_icons = sources.item.as_ref().map(|root| {
            OriginalCommandIconTable::open(root)
                .map(Arc::new)
                .map_err(|error| error.to_string())
        });
        state.command_source = sources.item.clone();
    }
    if state.sources.same(&sources) {
        return;
    }
    state.sources = sources;
    if let Err(error) = state.sources.ready() {
        art.publish(
            state
                .token
                .as_ref()
                .expect("default provider must claim before polling"),
            CatalogueArtPublication::Unavailable {
                error,
                command_icons: state.command_icons.clone(),
            },
        )
        .expect("unavailable publication has no duplicate keys");
        return;
    }
    let (Some(ui), Some(mut atlas), Some(mut images)) = (ui, atlas, images) else {
        return;
    };
    let source = state.sources.ui.as_ref().unwrap().clone();
    let dats = catalogue_ui_dats(&source);
    let mut preparation = Preparation::with_theme(&dats, &source, state.sources.theme);
    let mut entries = Vec::new();
    for body in [
        CatalogueBody::MagicCategories,
        CatalogueBody::AbilityCategories,
        CatalogueBody::MagicOptions,
        CatalogueBody::AbilityOptions,
        CatalogueBody::List,
        CatalogueBody::Counter,
        CatalogueBody::Confirmation,
        CatalogueBody::CastingTime,
        CatalogueBody::QuickCommands,
        CatalogueBody::ChatModes,
        CatalogueBody::ContextMagicCategories,
        CatalogueBody::ContextAbilityCategories,
    ] {
        for style in [
            CatalogueBodyStyle::Standard,
            CatalogueBodyStyle::Highlighted,
        ] {
            if (matches!(
                body,
                CatalogueBody::QuickCommands | CatalogueBody::CastingTime
            ) && style != CatalogueBodyStyle::Standard)
                || (matches!(
                    body,
                    CatalogueBody::ChatModes
                        | CatalogueBody::ContextMagicCategories
                        | CatalogueBody::ContextAbilityCategories
                ) && style != CatalogueBodyStyle::Highlighted)
            {
                continue;
            }
            entries.push((
                CatalogueArtKey::Body(body, style, CatalogueBodyProfile::NormalFramed),
                preparation.body(body, style, &mut atlas, &ui, &mut images),
            ));
        }
    }
    entries.push((
        CatalogueArtKey::ChatTellIndicator,
        preparation.chat_tell_indicator(&mut atlas, &ui, &mut images),
    ));
    if !state.sources.owned_lettering {
        for caption in MAGIC.into_iter().chain(ABILITIES).chain([
            CatalogueCaption::Auto,
            CatalogueCaption::Manual,
            CatalogueCaption::Yes,
            CatalogueCaption::No,
            CatalogueCaption::Commands,
        ]) {
            entries.push((
                CatalogueArtKey::Caption(caption),
                preparation.caption(caption, &mut atlas, &ui, &mut images),
            ));
        }
        for caption in QUICK_CAPTIONS {
            entries.push((
                CatalogueArtKey::QuickCaption(caption),
                preparation.quick_caption(caption, &mut atlas, &ui, &mut images),
            ));
        }
        for caption in CHAT_CAPTIONS {
            entries.push((
                CatalogueArtKey::ChatCaption(caption),
                preparation.chat_caption(caption, &mut atlas, &ui, &mut images),
            ));
        }
        for status in CHAT_STATUSES {
            entries.push((
                CatalogueArtKey::ChatStatus(status),
                preparation.chat_status(status, &mut atlas, &ui, &mut images),
            ));
        }
        for caption in CONTEXT_MAGIC_CAPTIONS
            .into_iter()
            .chain(CONTEXT_ABILITY_CAPTIONS)
        {
            entries.push((
                CatalogueArtKey::ContextCaption(caption),
                preparation.context_caption(caption, &mut atlas, &ui, &mut images),
            ));
        }
        entries.push((
            CatalogueArtKey::ContextAbilityOverlay,
            preparation.context_ability_overlay(&mut atlas, &ui, &mut images),
        ));
        for character in COUNTER_GLYPHS.chars() {
            let glyph = CatalogueGlyph::from_char(character).expect("supported counter character");
            entries.push((
                CatalogueArtKey::Glyph(glyph),
                preparation.frame(39542, glyph.binding(), &mut atlas, &ui, &mut images),
            ));
        }
        for character in STATUS_GLYPHS.chars() {
            let glyph =
                CatalogueStatusGlyph::from_char(character).expect("supported status character");
            entries.push((
                CatalogueArtKey::StatusGlyph(glyph),
                preparation.status_glyph(glyph, &mut atlas, &ui, &mut images),
            ));
        }
        let ordinary = state
            .sources
            .ordinary_face
            .ok_or(CatalogueArtError::UnknownOrdinaryFace)
            .and_then(|_| prepare_ordinary_texture(&dats, &mut atlas, &ui, &mut images));
        for character in ' '..='~' {
            let glyph =
                CatalogueOrdinaryGlyph::from_char(character).expect("printable ASCII character");
            entries.push((
                CatalogueArtKey::OrdinaryGlyph(CatalogueOrdinaryFace::OctoberEnglish, glyph),
                ordinary
                    .as_ref()
                    .map(|image| prepare_ordinary_cell(glyph, image.clone()))
                    .map_err(Clone::clone),
            ));
        }
    }
    for (family, count) in [
        (CatalogueIconFamily::Magiconw, 677),
        (CatalogueIconFamily::Magico2w, 89),
    ] {
        for frame in 0..count {
            let icon = CatalogueIcon { family, frame };
            let key = CatalogueArtKey::Icon(icon);
            entries.push((
                key,
                preparation.frame(
                    family.file_id(),
                    (family.element_group(), usize::from(frame)),
                    &mut atlas,
                    &ui,
                    &mut images,
                ),
            ));
        }
    }
    art.publish(
        state
            .token
            .as_ref()
            .expect("default provider must claim before polling"),
        CatalogueArtPublication::Ready {
            source,
            theme: state.sources.theme,
            entries,
            command_icons: state.command_icons.clone(),
        },
    )
    .expect("static catalogue bindings are unique");
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::ui_element::BlendFactor;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn material(tuple: [u8; 4]) -> Option<PreparedUiMaterial> {
        Some(PreparedUiMaterial {
            alpha_blend_enabled: tuple[0] != 0,
            source_blend_factor: BlendFactor::from_raw(tuple[1]).unwrap(),
            dest_blend_factor: BlendFactor::from_raw(tuple[2]).unwrap(),
            blend_operation: BlendFactor::from_raw(tuple[3]).unwrap(),
        })
    }
    fn quad(image: Handle<Image>, offset: f32) -> PreparedUiQuad {
        PreparedUiQuad {
            image,
            rect: Rect::new(offset, 0.0, offset + 8.0, 4.0),
            rotation: Rot2::IDENTITY,
            uvs: [
                Vec2::new(0.25, 0.5),
                Vec2::new(0.75, 0.5),
                Vec2::new(0.25, 1.0),
                Vec2::new(0.75, 1.0),
            ],
            loaded_colors: [[31, 128, 255, 73]; 4],
            material: material([1, 0, 1, 1]),
        }
    }
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kuluu-catalogue-art-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join("VTABLE.DAT"), vec![1; 39561]).unwrap();
            std::fs::write(path.join("FTABLE.DAT"), vec![0; 39561 * 2]).unwrap();
            Self(path)
        }
        fn open(&self) -> Arc<DatRoot> {
            Arc::new(DatRoot::open(&self.0).unwrap().with_overlays(Vec::new()))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn app(root: Arc<DatRoot>) -> App {
        let mut app = App::new();
        app.insert_resource(CatalogueArtTheme(Some(
            CatalogueTheme::from_file_id(14).unwrap(),
        )))
        .insert_resource(ItemDatRoot(Some(root.clone())))
        .insert_resource(UiElementDatRoot(Some(root)))
        .init_resource::<UiElementAtlas>()
        .init_resource::<Assets<Image>>()
        .add_plugins(CatalogueArtPlugins);
        app
    }

    #[test]
    fn ordinary_ascii_cells_advances_and_explicit_face_do_not_alias_shape_glyphs() {
        let spec: serde_json::Value = serde_json::from_str(include_str!(
            "../../docs/catalogue-ordinary-font-observations.json"
        ))
        .unwrap();
        let advances = spec["printable_ascii_advances"]["advance_by_code_point"]
            .as_array()
            .unwrap();
        let fixture = Fixture::new();
        let mut images = Assets::<Image>::default();
        let image = images.add(Image::default());
        let face = CatalogueOrdinaryFace::OctoberEnglish;
        let mut art = CatalogueArt::default();
        let token = art.claim_provider::<()>().unwrap();
        let mut keys = std::collections::BTreeSet::new();
        let mut entries = Vec::new();
        for (index, character) in (' '..='~').enumerate() {
            let glyph = CatalogueOrdinaryGlyph::from_char(character).unwrap();
            assert_eq!(glyph.character(), character);
            assert_eq!(glyph.index(), index);
            assert_eq!(glyph.advance(), advances[index].as_u64().unwrap() as f32);
            let key = CatalogueArtKey::OrdinaryGlyph(face, glyph);
            assert!(keys.insert(key.binding()));
            if let Ok(counter) = CatalogueGlyph::from_char(character) {
                assert_ne!(key.binding(), CatalogueArtKey::Glyph(counter).binding());
            }
            let direct = prepare_ordinary_cell(glyph, image.clone());
            let element = PreparedCatalogueElement::try_from_direct_quad(
                direct.parts()[0].prepared.clone(),
                direct.sampling(),
                ByteSpaceUiBlend::Additive,
                Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
                &images,
            )
            .unwrap();
            let part = &element.parts()[0];
            assert_eq!(element.parts().len(), 1);
            assert_eq!(part.prepared.rect, Rect::new(0.0, 0.0, 16.0, 16.0));
            assert_eq!(part.prepared.loaded_colors, [[128; 4]; 4]);
            assert_eq!(part.prepared.material, None);
            assert_eq!(part.blend, ByteSpaceUiBlend::Additive);
            assert_eq!(
                part.alpha_test,
                Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
            );
            let origin = Vec2::new((index % 64) as f32 * 16.0, (index / 64) as f32 * 16.0);
            assert_eq!(part.prepared.uvs[0] * Vec2::new(1024.0, 2048.0), origin);
            assert_eq!(
                part.prepared.uvs[3] * Vec2::new(1024.0, 2048.0),
                origin + Vec2::splat(16.0)
            );
            entries.push((key, Ok(element)));
        }
        art.publish(
            &token,
            CatalogueArtPublication::Ready {
                source: fixture.open(),
                theme: None,
                entries,
                command_icons: None,
            },
        )
        .unwrap();
        for character in ' '..='~' {
            assert!(art.ordinary_glyph(Some(face), character).is_ok());
        }
        assert_eq!(
            art.ordinary_glyph(None, 'A').unwrap_err(),
            CatalogueArtError::UnknownOrdinaryFace
        );
        for character in ['\n', '\u{7f}', 'é', '９'] {
            assert_eq!(
                art.ordinary_glyph(Some(face), character).unwrap_err(),
                CatalogueArtError::UnsupportedOrdinaryGlyph(character)
            );
        }
        assert_eq!(
            [
                "Cure",
                "Cure II",
                "Magic Def. Bonus",
                "Improves defense against magic spells."
            ]
            .iter()
            .map(|s| s.chars().count())
            .sum::<usize>(),
            65
        );
        art.publish(
            &token,
            CatalogueArtPublication::Unavailable {
                error: CatalogueArtError::MissingSource,
                command_icons: None,
            },
        )
        .unwrap();
        assert_eq!(
            art.ordinary_glyph(Some(face), 'A').unwrap_err(),
            CatalogueArtError::MissingSource
        );
    }

    #[test]
    fn direct_preparation_requires_absent_metadata_and_valid_image_geometry() {
        let mut images = Assets::<Image>::default();
        let image = images.add(Image::default());
        let prepare = |quad| {
            PreparedCatalogueElement::try_from_direct_quad(
                quad,
                PreparedUiSampling::ClampNearestMagLinearMin,
                ByteSpaceUiBlend::Additive,
                Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
                &images,
            )
        };
        let authored = quad(image.clone(), 0.0);
        assert_eq!(
            prepare(authored.clone()).unwrap_err(),
            CatalogueArtError::UnexpectedAuthoredMaterial
        );
        let mut direct = authored;
        direct.material = None;
        assert!(prepare(direct.clone()).is_ok());
        direct.uvs[0].x = f32::NAN;
        assert_eq!(
            prepare(direct.clone()).unwrap_err(),
            CatalogueArtError::InvalidGeometry
        );
        direct.uvs[0].x = 0.0;
        direct.image = Handle::default();
        assert_eq!(
            prepare(direct).unwrap_err(),
            CatalogueArtError::MissingPreparedImage
        );
    }

    #[test]
    fn ordinary_face_input_changes_generation_without_requiring_a_font_or_theme_default() {
        let fixture = Fixture::new();
        let mut app = app(fixture.open());
        app.update();
        let initial = app.world().resource::<CatalogueArt>().generation();
        app.insert_resource(CatalogueOrdinaryFaceSelection(Some(
            CatalogueOrdinaryFace::OctoberEnglish,
        )));
        app.update();
        assert_eq!(
            app.world().resource::<CatalogueArt>().generation(),
            initial + 1
        );
        app.world_mut()
            .remove_resource::<CatalogueOrdinaryFaceSelection>();
        app.update();
        assert_eq!(
            app.world().resource::<CatalogueArt>().generation(),
            initial + 2
        );
        assert!(app
            .world()
            .get_resource::<CatalogueOrdinaryFaceSelection>()
            .is_none());
        assert_eq!(
            prepare_ordinary_texture(
                &[(39542, vec![0])],
                &mut UiElementAtlas::default(),
                &UiElementDatRoot(None),
                &mut Assets::<Image>::default()
            )
            .unwrap_err(),
            CatalogueArtError::InvalidOrdinaryFont
        );
    }

    #[test]
    fn counter_glyph_identity_advances_and_source_loss_are_explicit() {
        let fixture = Fixture::new();
        let source = fixture.open();
        let mut images = Assets::<Image>::default();
        let image = images.add(Image::default());
        let mut art = CatalogueArt::default();
        let token = art.claim_provider::<()>().unwrap();
        let mut entries = Vec::new();
        let mut identities = std::collections::BTreeSet::new();
        for character in COUNTER_GLYPHS.chars() {
            let glyph = CatalogueGlyph::from_char(character).unwrap();
            assert_eq!(glyph.character(), character);
            assert_eq!(glyph.frame(), character as usize - 32);
            assert!(identities.insert(CatalogueArtKey::Glyph(glyph).binding()));
            assert_ne!(
                CatalogueArtKey::Glyph(glyph).binding(),
                CatalogueArtKey::Caption(CatalogueCaption::Yes).binding()
            );
            let (width, top, height) = match character {
                ' ' => (4.0, 0.0, 8.0),
                ':' => (5.0, 0.0, 10.0),
                't' => (6.0, 0.0, 11.0),
                'x' => (9.0, 2.0, 9.0),
                _ => (9.0, 0.0, 11.0),
            };
            let mut prepared = quad(image.clone(), 0.0);
            prepared.rect = Rect::new(0.0, top, width, top + height);
            entries.push((
                CatalogueArtKey::Glyph(glyph),
                prepare_complete(vec![prepared], &images),
            ));
        }
        art.publish(
            &token,
            CatalogueArtPublication::Ready {
                source: source.clone(),
                theme: None,
                entries,
                command_icons: None,
            },
        )
        .unwrap();
        assert!(art.matches_sources(
            &ItemDatRoot(Some(source.clone())),
            &UiElementDatRoot(Some(source.clone()))
        ));
        assert!(!art.matches_sources(
            &ItemDatRoot(Some(fixture.open())),
            &UiElementDatRoot(Some(source.clone()))
        ));
        for character in COUNTER_GLYPHS.chars() {
            let glyph = art.glyph(character).unwrap();
            assert_eq!(glyph.element.parts().len(), 1);
            assert_eq!(glyph.advance, glyph.element.bounds().width() - 1.0);
        }
        assert_eq!(art.glyph('0').unwrap().advance, 8.0);
        assert_eq!(art.glyph(':').unwrap().advance, 4.0);
        assert_eq!(art.glyph(' ').unwrap().advance, 3.0);
        assert_eq!(art.glyph('x').unwrap().element.bounds().min.y, 2.0);
        for character in ['A', '-', '\n', 'é', '９'] {
            assert_eq!(
                CatalogueGlyph::from_char(character),
                Err(CatalogueArtError::UnsupportedGlyph(character))
            );
            assert_eq!(
                art.glyph(character).unwrap_err(),
                CatalogueArtError::UnsupportedGlyph(character)
            );
        }
        let replacement_source = fixture.open();
        let replacement = prepare_complete(vec![quad(image.clone(), 4.0)], &images).unwrap();
        let generation = art.generation();
        art.publish(
            &token,
            CatalogueArtPublication::Ready {
                source: replacement_source.clone(),
                theme: None,
                entries: vec![(
                    CatalogueArtKey::Glyph(CatalogueGlyph::from_char('0').unwrap()),
                    Ok(replacement),
                )],
                command_icons: None,
            },
        )
        .unwrap();
        assert_eq!(art.generation(), generation + 1);
        assert!(!art.matches_sources(
            &ItemDatRoot(Some(source.clone())),
            &UiElementDatRoot(Some(source))
        ));
        assert!(art.matches_sources(
            &ItemDatRoot(Some(replacement_source.clone())),
            &UiElementDatRoot(Some(replacement_source))
        ));
        assert_eq!(art.glyph('0').unwrap().element.bounds().min.x, 4.0);
        assert!(matches!(
            art.glyph('8'),
            Err(CatalogueArtError::MissingElement { .. })
        ));
        let generation = art.generation();
        art.publish(
            &token,
            CatalogueArtPublication::Unavailable {
                error: CatalogueArtError::MissingSource,
                command_icons: None,
            },
        )
        .unwrap();
        assert_eq!(art.generation(), generation + 1);
        assert_eq!(
            art.glyph('0').unwrap_err(),
            CatalogueArtError::MissingSource
        );
    }

    #[test]
    fn missing_authored_material_cannot_enter_shape_preparation() {
        assert_eq!(
            catalogue_blend(None),
            Err(CatalogueArtError::MissingAuthoredMaterial)
        );
        let mut images = Assets::<Image>::default();
        let image = images.add(Image::default());
        let mut direct = quad(image, 0.0);
        direct.material = None;
        assert_eq!(
            PreparedCatalogueElement::try_from_quads(vec![direct], &images).unwrap_err(),
            CatalogueArtError::MissingAuthoredMaterial
        );
    }

    #[test]
    fn material_namespace_dispatch_is_exact() {
        for (tuple, blend) in [
            ([0, 0, 2, 1], ByteSpaceUiBlend::Opaque),
            ([1, 0, 1, 1], ByteSpaceUiBlend::SourceAlphaOver),
            ([1, 0, 2, 1], ByteSpaceUiBlend::SourceAlphaAdditive),
            ([1, 2, 0, 1], ByteSpaceUiBlend::SourceAlphaReverseSubtract),
            ([1, 1, 0, 1], ByteSpaceUiBlend::SourceAlphaReverseSubtract),
            ([1, 0, 2, 2], ByteSpaceUiBlend::SourceAlphaReplace),
        ] {
            assert_eq!(catalogue_blend(material(tuple)), Ok(blend));
        }
        for (tuple, blend) in [
            ([0, 0, 1, 1], ByteSpaceUiBlend::Opaque),
            ([0, 1, 2, 2], ByteSpaceUiBlend::Opaque),
            ([1, 0, 2, 0], ByteSpaceUiBlend::Opaque),
            ([1, 2, 0, 0], ByteSpaceUiBlend::SourceAlphaOver),
        ] {
            assert_eq!(catalogue_blend(material(tuple)), Ok(blend));
        }
        for tuple in [[1, 2, 2, 1], [1, 0, 1, 0]] {
            assert_eq!(
                catalogue_blend(material(tuple)),
                Err(CatalogueArtError::UnsupportedMaterial(tuple))
            );
        }
    }

    #[test]
    fn every_installed_ui_component_has_a_catalogue_blend() {
        use ffxi_dat::ui_element::{parse_ui_element_group, UI_ELEMENT_GROUP_KIND};
        let Ok(root) = DatRoot::from_env_or_default() else {
            return;
        };
        let mut components = 0;
        for file in [1, 13, 39541, 39542, 39551, 39560, 79] {
            let Ok(location) = root.resolve(file) else {
                continue;
            };
            let bytes = std::fs::read(location.path_under(&root)).unwrap();
            for chunk in ffxi_dat::chunk::walk(&bytes).flatten() {
                if chunk.kind != UI_ELEMENT_GROUP_KIND {
                    continue;
                }
                let Some(group) = parse_ui_element_group(chunk.data) else {
                    continue;
                };
                for component in group.elements.iter().flat_map(|e| &e.components) {
                    components += 1;
                    assert!(component.blend().is_some(), "{file} {}", group.name);
                }
            }
        }
        if components == 0 {
            return;
        }
        assert!(components > 1000, "{components}");
    }

    #[test]
    fn complete_preparation_preserves_order_colors_uv_geometry_and_material() {
        let mut images = Assets::<Image>::default();
        let image = images.add(Image::default());
        let first = quad(image.clone(), 0.0);
        let mut second = quad(image, 10.0);
        second.material = material([1, 2, 0, 1]);
        second.rotation = Rot2::radians(std::f32::consts::FRAC_PI_2);
        second.loaded_colors[2] = [1, 2, 3, 4];
        let original = vec![first, second];
        let complete = prepare_complete(original.clone(), &images).unwrap();
        assert_eq!(complete.parts().len(), 2);
        assert_eq!(complete.sampling(), PreparedUiSampling::BoundedLinearClamp);
        let contextual = PreparedCatalogueElement::try_from_prepared(
            PreparedUiElement {
                quads: original.clone(),
                sampling: PreparedUiSampling::RepeatNearestMagLinearMin,
            },
            &images,
        )
        .unwrap();
        assert_eq!(
            contextual.sampling(),
            PreparedUiSampling::RepeatNearestMagLinearMin
        );
        assert!(complete.bounds().min.is_finite() && complete.bounds().max.is_finite());
        for (actual, expected) in complete.parts().iter().zip(&original) {
            assert_eq!(actual.prepared.image, expected.image);
            assert_eq!(actual.prepared.rect, expected.rect);
            assert_eq!(actual.prepared.rotation, expected.rotation);
            assert_eq!(actual.prepared.uvs, expected.uvs);
            assert_eq!(actual.prepared.loaded_colors, expected.loaded_colors);
            assert_eq!(actual.prepared.material, expected.material);
        }
        assert!((complete.bounds().min - Vec2::new(0.0, -2.0)).length() < 0.00001);
        assert!((complete.bounds().max - Vec2::new(16.0, 6.0)).length() < 0.00001);
        assert!(complete
            .parts()
            .iter()
            .all(|part| part.alpha_test.is_none()));
        let mut replace = original.clone();
        replace[1].material = material([1, 0, 2, 2]);
        let replace = prepare_complete(replace, &images).unwrap();
        assert_eq!(replace.parts()[0].alpha_test, None);
        assert_eq!(
            replace.parts()[1].blend,
            ByteSpaceUiBlend::SourceAlphaReplace
        );
        assert_eq!(
            replace.parts()[1].alpha_test,
            Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
        );
        let mut unsupported = original.clone();
        unsupported[1].material = material([1, 2, 2, 1]);
        assert_eq!(
            prepare_complete(unsupported, &images).unwrap_err(),
            CatalogueArtError::UnsupportedMaterial([1, 2, 2, 1])
        );
        assert_eq!(
            prepare_complete(Vec::new(), &images).unwrap_err(),
            CatalogueArtError::EmptyElement
        );
        let mut invalid = original.clone();
        invalid[1].uvs[0].x = f32::NAN;
        assert_eq!(
            prepare_complete(invalid, &images).unwrap_err(),
            CatalogueArtError::InvalidGeometry
        );
        images.remove(&original[0].image);
        assert_eq!(
            prepare_complete(original, &images).unwrap_err(),
            CatalogueArtError::MissingPreparedImage
        );
    }

    #[test]
    fn source_replacement_dependency_loss_and_same_arc_errors_have_explicit_generations() {
        let fixture = Fixture::new();
        let source = fixture.open();
        let mut app = app(source.clone());
        app.update();
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 1);
        assert!(matches!(
            app.world().resource::<CatalogueArt>().body(
                CatalogueBody::MagicCategories,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MissingResource(14))
        ));
        app.world_mut()
            .resource_mut::<DefaultCatalogueArtState>()
            .command_icons = Some(Err("retained".into()));
        app.world_mut().resource_mut::<CatalogueArt>().command_icons = Some(Err("retained".into()));
        app.update();
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 1);
        assert!(
            matches!(app.world().resource::<CatalogueArt>().command_selectors(CommandOrdinal(16)), Err(CatalogueArtError::CommandMetadata(error)) if error == "retained")
        );
        app.world_mut().resource_mut::<UiElementDatRoot>().0 = Some(fixture.open());
        app.update();
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 2);
        assert!(matches!(
            app.world().resource::<CatalogueArt>().status_glyph('A'),
            Err(CatalogueArtError::MismatchedSources)
        ));
        assert!(matches!(
            app.world()
                .resource::<CatalogueArt>()
                .context_caption(CatalogueContextCaption::WhiteMagic),
            Err(CatalogueArtError::MismatchedSources)
        ));
        assert!(matches!(
            app.world()
                .resource::<CatalogueArt>()
                .context_ability_overlay(),
            Err(CatalogueArtError::MismatchedSources)
        ));
        assert!(matches!(
            app.world().resource::<CatalogueArt>().body(
                CatalogueBody::MagicCategories,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MismatchedSources)
        ));
        assert!(
            matches!(app.world().resource::<CatalogueArt>().command_selectors(CommandOrdinal(16)), Err(CatalogueArtError::CommandMetadata(error)) if error == "retained")
        );
        app.world_mut().resource_mut::<UiElementDatRoot>().0 = Some(source.clone());
        app.update();
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 3);
        let atlas = app.world_mut().remove_resource::<UiElementAtlas>().unwrap();
        app.update();
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 4);
        assert!(matches!(
            app.world().resource::<CatalogueArt>().body(
                CatalogueBody::MagicCategories,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MissingAtlas)
        ));
        app.insert_resource(atlas);
        app.update();
        let images = app.world_mut().remove_resource::<Assets<Image>>().unwrap();
        app.update();
        assert!(matches!(
            app.world().resource::<CatalogueArt>().body(
                CatalogueBody::MagicCategories,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MissingImages)
        ));
        app.insert_resource(images);
        app.world_mut().resource_mut::<ItemDatRoot>().0 = Some(fixture.open());
        app.update();
        assert!(
            !matches!(app.world().resource::<CatalogueArt>().command_selectors(CommandOrdinal(16)), Err(CatalogueArtError::CommandMetadata(error)) if error == "retained")
        );
        app.world_mut().remove_resource::<ItemDatRoot>();
        app.update();
        assert!(matches!(
            app.world().resource::<CatalogueArt>().body(
                CatalogueBody::MagicCategories,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MissingSource)
        ));
        assert!(matches!(
            app.world()
                .resource::<CatalogueArt>()
                .context_caption(CatalogueContextCaption::WhiteMagic),
            Err(CatalogueArtError::MissingSource)
        ));
        assert!(matches!(
            app.world()
                .resource::<CatalogueArt>()
                .context_ability_overlay(),
            Err(CatalogueArtError::MissingSource)
        ));
        assert!(matches!(
            app.world().resource::<CatalogueArt>().status_glyph('A'),
            Err(CatalogueArtError::MissingSource)
        ));
        assert!(app.world().resource::<CatalogueArt>().frames.is_empty());
        assert!(app
            .world()
            .resource::<CatalogueArt>()
            .command_icons
            .is_none());
    }

    #[test]
    fn omission_and_missing_sources_do_not_install_an_atlas_images_or_runner() {
        let mut omitted = App::new();
        omitted.update();
        assert!(!omitted.world().contains_resource::<CatalogueArt>());
        let mut selected = App::new();
        selected.add_plugins(CatalogueArtPlugins);
        selected.update();
        assert!(!selected.world().contains_resource::<UiElementAtlas>());
        assert!(!selected.world().contains_resource::<Assets<Image>>());
        assert!(!selected
            .world()
            .contains_resource::<crate::byte_space_ui::ByteSpaceUiAvailable>());
        let art = selected.world().resource::<CatalogueArt>();
        assert_eq!(art.generation(), 0);
        assert!(matches!(
            art.categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MissingSource)
        ));
        assert_eq!(
            art.icon(
                CatalogueIconSelectors {
                    primary: 42,
                    alternate: 42
                },
                None
            )
            .unwrap_err(),
            CatalogueArtError::UnknownIconOption
        );
    }

    #[test]
    fn complete_surfaces_have_authored_origins_and_reject_any_missing_caption() {
        let fixture = Fixture::new();
        let source = fixture.open();
        let mut images = Assets::<Image>::default();
        let image = images.add(Image::default());
        let mut art = CatalogueArt::default();
        let token = art.claim_provider::<()>().unwrap();
        let mut entries = Vec::new();
        for body in [
            CatalogueBody::MagicCategories,
            CatalogueBody::AbilityCategories,
            CatalogueBody::MagicOptions,
            CatalogueBody::AbilityOptions,
        ] {
            for style in [
                CatalogueBodyStyle::Standard,
                CatalogueBodyStyle::Highlighted,
            ] {
                entries.push((
                    CatalogueArtKey::Body(body, style, CatalogueBodyProfile::NormalFramed),
                    prepare_complete(vec![quad(image.clone(), 0.0)], &images),
                ));
            }
        }
        for caption in MAGIC
            .into_iter()
            .chain(ABILITIES)
            .chain([CatalogueCaption::Auto, CatalogueCaption::Manual])
        {
            entries.push((
                CatalogueArtKey::Caption(caption),
                prepare_complete(vec![quad(image.clone(), 0.0)], &images),
            ));
        }
        art.publish(
            &token,
            CatalogueArtPublication::Ready {
                source: source.clone(),
                theme: None,
                entries,
                command_icons: None,
            },
        )
        .unwrap();
        assert!(art.matches_sources(
            &ItemDatRoot(Some(source.clone())),
            &UiElementDatRoot(Some(source))
        ));
        assert!(!art.matches_sources(
            &ItemDatRoot(Some(fixture.open())),
            &UiElementDatRoot(Some(fixture.open()))
        ));
        let magic = art
            .categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed),
            )
            .unwrap();
        assert_eq!(magic.captions.len(), 8);
        assert_eq!(magic.captions[0].caption, CatalogueCaption::WhiteMagic);
        assert_eq!(magic.captions[0].resting_origin, Vec2::new(16.0, 6.0));
        assert_eq!(magic.captions[7].resting_origin, Vec2::new(16.0, 118.0));
        let options = art
            .options(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed),
            )
            .unwrap();
        assert_eq!(options.captions[0].resting_origin, Vec2::new(16.0, 22.0));
        assert_eq!(options.captions[1].resting_origin, Vec2::new(16.0, 38.0));
        let ability_options = art
            .options(
                CatalogueKind::Abilities,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed),
            )
            .unwrap();
        assert_eq!(ability_options.captions.len(), 1);
        assert_eq!(
            ability_options.captions[0].caption,
            CatalogueCaption::Manual
        );
        art.frames.remove(&PublicationKey::Frame(
            CatalogueCaption::BlackMagic.binding(),
        ));
        assert!(matches!(
            art.categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MissingElement { .. })
        ));
        assert!(art
            .categories(
                CatalogueKind::Abilities,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .is_ok());
    }

    #[test]
    fn alternate_provider_publishes_replaces_and_clears_without_default_owner_or_runner() {
        #[derive(Resource)]
        struct Request(Option<CatalogueArtPublication>);
        #[derive(Resource)]
        struct Unrelated(u32);
        #[derive(Resource)]
        struct Authority(CatalogueArtProviderToken);
        struct AlternateArtPlugin;
        impl Plugin for AlternateArtPlugin {
            fn build(&self, app: &mut App) {
                app.init_resource::<CatalogueArt>();
                let token = app
                    .world_mut()
                    .resource_mut::<CatalogueArt>()
                    .claim_provider::<Self>()
                    .expect("CatalogueArt requires exactly one statically selected asset provider");
                app.insert_resource(Authority(token))
                    .configure_sets(Update, CatalogueArtSet.before(MenuNavigationSet::Providers))
                    .add_systems(Update, publish.in_set(CatalogueArtSet));
            }
        }
        fn publish(
            mut request: ResMut<Request>,
            authority: Res<Authority>,
            mut art: ResMut<CatalogueArt>,
        ) {
            if let Some(publication) = request.0.take() {
                art.publish(&authority.0, publication).unwrap();
            }
        }
        fn replacement(
            source: Arc<DatRoot>,
            image: Handle<Image>,
            images: &Assets<Image>,
            offset: f32,
            include_options: bool,
        ) -> CatalogueArtPublication {
            let make = |key| {
                (
                    key,
                    Ok(PreparedCatalogueElement::try_from_quads(
                        vec![quad(image.clone(), offset)],
                        images,
                    )
                    .unwrap()),
                )
            };
            let mut entries = vec![make(CatalogueArtKey::Body(
                CatalogueBody::MagicCategories,
                CatalogueBodyStyle::Highlighted,
                CatalogueBodyProfile::NormalFramed,
            ))];
            for caption in [
                CatalogueCaption::WhiteMagic,
                CatalogueCaption::BlackMagic,
                CatalogueCaption::Songs,
                CatalogueCaption::Ninjutsu,
                CatalogueCaption::Summoning,
                CatalogueCaption::BlueMagic,
                CatalogueCaption::Geomancy,
                CatalogueCaption::Trust,
            ] {
                entries.push(make(CatalogueArtKey::Caption(caption)));
            }
            entries.push(make(CatalogueArtKey::ContextCaption(
                CatalogueContextCaption::WhiteMagic,
            )));
            entries.push(make(CatalogueArtKey::StatusGlyph(
                CatalogueStatusGlyph::from_char('A').unwrap(),
            )));
            entries.push(make(CatalogueArtKey::Body(
                CatalogueBody::ContextMagicCategories,
                CatalogueBodyStyle::Highlighted,
                CatalogueBodyProfile::NormalFramed,
            )));
            if include_options {
                entries.push(make(CatalogueArtKey::ContextAbilityOverlay));
                entries.push(make(CatalogueArtKey::Body(
                    CatalogueBody::MagicOptions,
                    CatalogueBodyStyle::Standard,
                    CatalogueBodyProfile::NormalFramed,
                )));
                entries.push(make(CatalogueArtKey::Caption(CatalogueCaption::Auto)));
                entries.push(make(CatalogueArtKey::Caption(CatalogueCaption::Manual)));
            }
            CatalogueArtPublication::Ready {
                source,
                theme: None,
                entries,
                command_icons: None,
            }
        }
        let fixture = Fixture::new();
        let source = fixture.open();
        let mut images = Assets::<Image>::default();
        let image = images.add(Image::default());
        let initial = replacement(source.clone(), image.clone(), &images, 0.0, true);
        let mut app = App::new();
        app.insert_resource(images)
            .insert_resource(Unrelated(17))
            .insert_resource(Request(Some(initial)))
            .add_plugins(AlternateArtPlugin);
        app.update();
        assert!(!app.world().contains_resource::<DefaultCatalogueArtState>());
        assert!(!app.world().contains_resource::<UiElementAtlas>());
        assert!(!app
            .world()
            .contains_resource::<crate::byte_space_ui::ByteSpaceUiAvailable>());
        assert!(app.get_sub_app(bevy::render::RenderApp).is_none());
        let art = app.world().resource::<CatalogueArt>();
        assert_eq!(art.generation(), 1);
        assert_eq!(
            art.context_caption(CatalogueContextCaption::WhiteMagic)
                .unwrap()
                .bounds()
                .min
                .x,
            0.0
        );
        assert!(art.context_ability_overlay().is_ok());
        assert_eq!(art.status_glyph('A').unwrap().element.bounds().min.x, 0.0);
        assert!(matches!(
            art.status_glyph('B'),
            Err(CatalogueArtError::MissingElement { .. })
        ));
        assert_eq!(
            art.categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .unwrap()
            .captions
            .len(),
            8
        );
        assert!(art
            .options(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Standard),
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .is_ok());
        let next = replacement(
            source,
            image,
            app.world().resource::<Assets<Image>>(),
            20.0,
            false,
        );
        app.world_mut().resource_mut::<Request>().0 = Some(next);
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert_eq!(art.generation(), 2);
        assert_eq!(art.status_glyph('A').unwrap().element.bounds().min.x, 20.0);
        assert_eq!(
            art.context_caption(CatalogueContextCaption::WhiteMagic)
                .unwrap()
                .bounds()
                .min
                .x,
            20.0
        );
        assert!(matches!(
            art.context_ability_overlay(),
            Err(CatalogueArtError::MissingElement { .. })
        ));
        assert_eq!(
            art.categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .unwrap()
            .body
            .bounds()
            .min
            .x,
            20.0
        );
        assert!(matches!(
            art.options(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Standard),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MissingElement { .. })
        ));
        app.world_mut().resource_mut::<Request>().0 = Some(CatalogueArtPublication::Unavailable {
            error: CatalogueArtError::MissingSource,
            command_icons: None,
        });
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert_eq!(art.generation(), 3);
        assert!(matches!(
            art.status_glyph('A'),
            Err(CatalogueArtError::MissingSource)
        ));
        assert!(matches!(
            art.context_caption(CatalogueContextCaption::WhiteMagic),
            Err(CatalogueArtError::MissingSource)
        ));
        assert!(matches!(
            art.context_ability_overlay(),
            Err(CatalogueArtError::MissingSource)
        ));
        assert!(matches!(
            art.categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MissingSource)
        ));
        app.update();
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 3);
        assert_eq!(app.world().resource::<Unrelated>().0, 17);
        let duplicate = CatalogueArtKey::Body(
            CatalogueBody::MagicCategories,
            CatalogueBodyStyle::Highlighted,
            CatalogueBodyProfile::NormalFramed,
        );
        let result = app
            .world_mut()
            .resource_scope(|world, mut art: Mut<CatalogueArt>| {
                art.publish(
                    &world.resource::<Authority>().0,
                    CatalogueArtPublication::Ready {
                        source: fixture.open(),
                        theme: None,
                        entries: vec![
                            (duplicate, Err(CatalogueArtError::EmptyElement)),
                            (duplicate, Err(CatalogueArtError::EmptyElement)),
                        ],
                        command_icons: None,
                    },
                )
            });
        assert_eq!(result, Err(CatalogueArtError::DuplicatePublicationKey));
        let art = app.world().resource::<CatalogueArt>();
        assert_eq!(art.generation(), 3);
        assert!(matches!(
            art.categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MissingSource)
        ));
    }

    #[test]
    fn exclusive_claim_rejects_other_owners_and_foreign_capability_tokens() {
        struct First;
        struct Second;
        let mut art = CatalogueArt::default();
        let token = art.claim_provider::<First>().unwrap();
        for error in [
            art.claim_provider::<First>().unwrap_err(),
            art.claim_provider::<Second>().unwrap_err(),
        ] {
            assert!(
                matches!(error, CatalogueArtError::ProviderAlreadyClaimed { owner, .. }
                if owner == std::any::type_name::<First>())
            );
        }
        let unavailable = || CatalogueArtPublication::Unavailable {
            error: CatalogueArtError::MissingImages,
            command_icons: None,
        };
        art.publish(&token, unavailable()).unwrap();
        assert_eq!(art.generation(), 1);
        let mut another = CatalogueArt::default();
        let foreign = another.claim_provider::<First>().unwrap();
        assert_eq!(
            art.publish(&foreign, unavailable()),
            Err(CatalogueArtError::WrongProvider)
        );
        assert_eq!(
            CatalogueArt::default().publish(&token, unavailable()),
            Err(CatalogueArtError::WrongProvider)
        );
        assert_eq!(art.generation(), 1);
        assert!(matches!(
            art.categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MissingImages)
        ));
        art.publish(&token, unavailable()).unwrap();
        assert_eq!(art.generation(), 2);
    }

    #[test]
    fn installing_a_competing_provider_fails_with_both_owner_names() {
        struct CompetingProvider;
        impl Plugin for CompetingProvider {
            fn build(&self, app: &mut App) {
                app.init_resource::<CatalogueArt>();
                app.world_mut()
                    .resource_mut::<CatalogueArt>()
                    .claim_provider::<Self>()
                    .expect("CatalogueArt requires exactly one statically selected asset provider");
            }
        }
        let mut app = App::new();
        app.add_plugins(CatalogueArtPlugin);
        let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            app.add_plugins(CompetingProvider);
        }))
        .unwrap_err();
        let message = failure
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| failure.downcast_ref::<&str>().copied())
            .unwrap();
        assert!(message.contains("exactly one statically selected asset provider"));
        assert!(message.contains(std::any::type_name::<CatalogueArtPlugin>()));
        assert!(message.contains(std::any::type_name::<CompetingProvider>()));
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 0);
    }

    #[test]
    fn explicit_theme_absence_replacement_and_invalid_inputs_do_not_invent_a_default() {
        assert_eq!(CatalogueArtTheme::default(), CatalogueArtTheme(None));
        for invalid in [0, 13, 22, u32::MAX] {
            assert_eq!(
                CatalogueTheme::from_file_id(invalid),
                Err(CatalogueArtError::UnsupportedTheme(invalid))
            );
        }
        for valid in 14..=21 {
            assert_eq!(
                CatalogueTheme::from_file_id(valid).unwrap().file_id(),
                valid
            );
        }
        let fixture = Fixture::new();
        let source = fixture.open();
        let mut app = app(source);
        app.update();
        app.world_mut()
            .resource_mut::<DefaultCatalogueArtState>()
            .command_icons = Some(Err("retained".into()));
        app.world_mut().remove_resource::<CatalogueArtTheme>();
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert_eq!(art.generation(), 2);
        assert_eq!(art.selected_theme(), None);
        assert!(matches!(
            art.body(
                CatalogueBody::MagicCategories,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::UnknownTheme)
        ));
        assert!(matches!(
            art.body(
                CatalogueBody::MagicOptions,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::UnknownTheme)
        ));
        assert!(
            matches!(art.command_selectors(CommandOrdinal(16)), Err(CatalogueArtError::CommandMetadata(error)) if error == "retained")
        );
        app.insert_resource(CatalogueArtTheme(None));
        app.update();
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 2);
        app.insert_resource(CatalogueArtTheme(Some(
            CatalogueTheme::from_file_id(15).unwrap(),
        )));
        app.update();
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 3);
        assert_eq!(
            app.world()
                .resource::<CatalogueArt>()
                .selected_theme()
                .unwrap()
                .file_id(),
            15
        );
        assert!(matches!(
            app.world().resource::<CatalogueArt>().body(
                CatalogueBody::AbilityCategories,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::MissingResource(15))
        ));
        app.update();
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 3);
        app.insert_resource(CatalogueArtTheme(Some(
            CatalogueTheme::from_file_id(14).unwrap(),
        )));
        app.update();
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 4);
        let replacement = fixture.open();
        app.insert_resource(ItemDatRoot(Some(replacement.clone())))
            .insert_resource(UiElementDatRoot(Some(replacement)));
        app.update();
        assert_eq!(app.world().resource::<CatalogueArt>().generation(), 5);
        assert!(
            !matches!(app.world().resource::<CatalogueArt>().command_selectors(CommandOrdinal(16)), Err(CatalogueArtError::CommandMetadata(error)) if error == "retained")
        );
    }

    #[test]
    fn selected_skin_rejects_unparsable_bytes_without_static_texture_fallback() {
        let fixture = Fixture::new();
        let root = fixture.open();
        let path = root.resolve(14).unwrap().path_under(&root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, [0]).unwrap();
        let mut preparation =
            Preparation::with_theme(&[], &root, Some(CatalogueTheme::from_file_id(14).unwrap()));
        // List has no authored frame, so the skin template is the first content read.
        let result = preparation.body(
            CatalogueBody::List,
            CatalogueBodyStyle::Highlighted,
            &mut UiElementAtlas::default(),
            &UiElementDatRoot(Some(root)),
            &mut Assets::<Image>::default(),
        );
        assert_eq!(
            result.unwrap_err(),
            CatalogueArtError::InvalidBodyTemplate {
                resource: 14,
                frame: 9
            }
        );
    }

    #[test]
    fn missing_style_is_unavailable_without_inventing_standard_or_highlighted() {
        let art = CatalogueArt::default();
        assert_eq!(
            art.body(
                CatalogueBody::MagicCategories,
                None,
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .unwrap_err(),
            CatalogueArtError::UnknownBodyStyle
        );
        assert!(matches!(
            art.categories(
                CatalogueKind::Magic,
                None,
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::UnknownBodyStyle)
        ));
        assert!(matches!(
            art.options(
                CatalogueKind::Abilities,
                None,
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::UnknownBodyStyle)
        ));
        assert_ne!(
            CatalogueArtKey::Body(
                CatalogueBody::MagicCategories,
                CatalogueBodyStyle::Standard,
                CatalogueBodyProfile::NormalFramed
            )
            .binding(),
            CatalogueArtKey::Body(
                CatalogueBody::MagicCategories,
                CatalogueBodyStyle::Highlighted,
                CatalogueBodyProfile::NormalFramed
            )
            .binding()
        );
    }

    #[test]
    fn normal_framed_geometry_preserves_template_order_uv_spans_and_authored_tail() {
        let mut images = Assets::<Image>::default();
        let image = images.add(Image::default());
        let source = vec![quad(image.clone(), 0.0), quad(image.clone(), 10.0)];
        let colors = [
            [49, 49, 65, 97],
            [49, 49, 65, 97],
            [97, 97, 128, 192],
            [97, 97, 128, 192],
        ];
        for body in [
            CatalogueBody::MagicCategories,
            CatalogueBody::AbilityCategories,
            CatalogueBody::MagicOptions,
            CatalogueBody::AbilityOptions,
        ] {
            let size = body.size();
            let mut fill = quad(image.clone(), 0.0);
            fill.loaded_colors = colors;
            let fill = fit_template(
                fill,
                UVec2::ZERO,
                0,
                Rect::from_corners(Vec2::ZERO, size),
                UVec2::splat(128),
            )
            .unwrap();
            let placements = border_rects(size);
            let expected = if size.y > 48.0 {
                vec![2, 7, 4, 5, 1, 3, 6, 8]
            } else {
                vec![2, 7, 1, 3, 6, 8]
            };
            assert_eq!(
                placements
                    .iter()
                    .map(|(frame, _)| *frame)
                    .collect::<Vec<_>>(),
                expected
            );
            assert_eq!(placements[0].1, Rect::new(24.0, 0.0, 88.0, 5.0));
            assert_eq!(placements[1].1, Rect::new(24.0, size.y - 5.0, 88.0, size.y));
            let borders = placements
                .iter()
                .map(|(frame, rect)| {
                    let mut prepared = quad(image.clone(), 0.0);
                    prepared.loaded_colors = [[*frame as u8, 27, 93, 97]; 4];
                    prepared.material = material([1, 0, 2, 1]);
                    fit_template(prepared, UVec2::new(0, 1), 0, *rect, UVec2::splat(32)).unwrap()
                })
                .collect();
            let authored =
                PreparedCatalogueElement::try_from_quads(source.clone(), &images).unwrap();
            let result = compose_framed_body(Some(authored), fill, borders, &images).unwrap();
            assert_eq!(result.parts().len(), source.len() + expected.len());
            assert_eq!(result.parts()[0].prepared.loaded_colors, colors);
            assert_eq!(result.parts()[0].prepared.uvs[3], size / 128.0);
            assert_eq!(
                result.sampling(),
                PreparedUiSampling::RepeatNearestMagLinearMin
            );
            for (part, frame) in result.parts()[1..1 + expected.len()].iter().zip(&expected) {
                assert_eq!(part.prepared.loaded_colors, [[*frame as u8, 27, 93, 97]; 4]);
                assert_eq!(part.blend, ByteSpaceUiBlend::SourceAlphaAdditive);
            }
            assert_eq!(
                result.parts()[1].prepared.uvs,
                [
                    Vec2::new(0.0, 1.0 / 32.0),
                    Vec2::new(2.0, 1.0 / 32.0),
                    Vec2::new(0.0, 6.0 / 32.0),
                    Vec2::new(2.0, 6.0 / 32.0)
                ]
            );
            let tail = &result.parts().last().unwrap().prepared;
            assert_eq!(tail.image, source[1].image);
            assert_eq!(tail.rect, source[1].rect);
            assert_eq!(tail.rotation, source[1].rotation);
            assert_eq!(tail.uvs, source[1].uvs);
            assert_eq!(tail.loaded_colors, source[1].loaded_colors);
            assert_eq!(tail.material, source[1].material);
        }
        assert_eq!(border_rects(Vec2::new(112.0, 48.0)).len(), 6);
        let taller = border_rects(Vec2::new(112.0, 49.0));
        assert_eq!(taller.len(), 8);
        assert_eq!(taller[2].1, Rect::new(0.0, 24.0, 5.0, 25.0));
        let flipped = fit_template(
            quad(image, 0.0),
            UVec2::new(1, 1),
            3,
            Rect::new(0.0, 0.0, 24.0, 24.0),
            UVec2::splat(32),
        )
        .unwrap();
        assert_eq!(flipped.uvs[0], Vec2::splat(25.0 / 32.0));
        assert_eq!(flipped.uvs[3], Vec2::splat(1.0 / 32.0));
    }

    #[test]
    fn secondary_procedural_bodies_keep_dimensions_order_and_distinct_publications() {
        let fixture = Fixture::new();
        let mut images = Assets::<Image>::default();
        let image = images.add(Image::default());
        let mut art = CatalogueArt::default();
        let token = art.claim_provider::<()>().unwrap();
        let mut entries = Vec::new();
        for (body, count, tail_count) in [
            (CatalogueBody::List, 9, 0),
            (CatalogueBody::Counter, 7, 0),
            (CatalogueBody::Confirmation, 11, 4),
        ] {
            let fill = fit_template(
                quad(image.clone(), 0.0),
                UVec2::ZERO,
                0,
                Rect::from_corners(Vec2::ZERO, body.size()),
                UVec2::splat(128),
            )
            .unwrap();
            let placements = border_rects(body.size());
            let borders = placements
                .iter()
                .map(|(frame, rect)| {
                    let mut q = quad(image.clone(), 0.0);
                    q.loaded_colors = [[*frame as u8, 27, 93, 97]; 4];
                    q.material = material([1, 0, 2, 1]);
                    fit_template(q, UVec2::new(0, 1), 0, *rect, UVec2::splat(32)).unwrap()
                })
                .collect();
            let source = (0..=tail_count)
                .map(|i| quad(image.clone(), 10.0 * i as f32))
                .collect::<Vec<_>>();
            let authored =
                (tail_count != 0).then(|| prepare_complete(source.clone(), &images).unwrap());
            let complete = compose_framed_body(authored, fill, borders, &images).unwrap();
            assert_eq!(complete.parts().len(), count);
            assert_eq!(complete.parts()[0].prepared.rect.size(), body.size());
            assert_eq!(complete.parts()[0].prepared.uvs[3], body.size() / 128.0);
            for (part, (frame, rect)) in complete.parts()[1..].iter().zip(&placements) {
                assert_eq!(part.prepared.rect, *rect);
                assert_eq!(part.prepared.loaded_colors, [[*frame as u8, 27, 93, 97]; 4]);
            }
            for (part, q) in complete.parts()[1 + placements.len()..]
                .iter()
                .zip(source.iter().skip(1))
            {
                assert_eq!(part.prepared.rect, q.rect);
                assert_eq!(part.prepared.uvs, q.uvs);
                assert_eq!(part.prepared.loaded_colors, q.loaded_colors);
                assert_eq!(part.prepared.material, q.material);
            }
            entries.push((
                CatalogueArtKey::Body(
                    body,
                    CatalogueBodyStyle::Standard,
                    CatalogueBodyProfile::NormalFramed,
                ),
                Ok(complete),
            ));
        }
        assert_eq!(
            CatalogueBody::List.binding(),
            CatalogueBody::Counter.binding()
        );
        art.publish(
            &token,
            CatalogueArtPublication::Ready {
                source: fixture.open(),
                theme: Some(CatalogueTheme::from_file_id(14).unwrap()),
                entries,
                command_icons: None,
            },
        )
        .unwrap();
        for (body, count) in [
            (CatalogueBody::List, 9),
            (CatalogueBody::Counter, 7),
            (CatalogueBody::Confirmation, 11),
        ] {
            assert_eq!(
                art.body(
                    body,
                    Some(CatalogueBodyStyle::Standard),
                    Some(CatalogueBodyProfile::NormalFramed)
                )
                .unwrap()
                .parts()
                .len(),
                count
            );
            assert_eq!(
                art.body(body, None, Some(CatalogueBodyProfile::NormalFramed))
                    .unwrap_err(),
                CatalogueArtError::UnknownBodyStyle
            );
            assert_eq!(
                art.body(body, Some(CatalogueBodyStyle::Standard), None)
                    .unwrap_err(),
                CatalogueArtError::UnknownBodyProfile
            );
        }
    }

    #[test]
    fn missing_normal_framed_profile_cannot_select_a_body_implicitly() {
        let art = CatalogueArt::default();
        assert_eq!(
            art.body(
                CatalogueBody::MagicCategories,
                Some(CatalogueBodyStyle::Highlighted),
                None
            )
            .unwrap_err(),
            CatalogueArtError::UnknownBodyProfile
        );
        assert!(matches!(
            art.categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                None
            ),
            Err(CatalogueArtError::UnknownBodyProfile)
        ));
        assert!(matches!(
            art.options(
                CatalogueKind::Abilities,
                Some(CatalogueBodyStyle::Standard),
                None
            ),
            Err(CatalogueArtError::UnknownBodyProfile)
        ));
    }

    #[test]
    fn lettering_selection_change_republishes_the_generation() {
        let owned = Sources::default();
        let comparison = Sources {
            owned_lettering: true,
            ..Sources::default()
        };
        assert!(owned.same(&Sources::default()));
        assert!(!owned.same(&comparison));
    }

    #[test]
    fn provider_boundary_runs_after_passive_generation_refresh() {
        #[derive(Resource, Default)]
        struct Observed(u64);
        fn observe(art: Res<CatalogueArt>, mut observed: ResMut<Observed>) {
            observed.0 = art.generation();
        }
        let fixture = Fixture::new();
        let mut app = app(fixture.open());
        app.init_resource::<Observed>()
            .add_systems(Update, observe.in_set(MenuNavigationSet::Providers));
        app.update();
        assert_eq!(app.world().resource::<Observed>().0, 1);
    }

    #[test]
    fn prepared_texture_identity_rejects_foreign_cached_bytes_and_formats() {
        let mut image = Image::default();
        image.texture_descriptor.size.width = 1;
        image.texture_descriptor.size.height = 1;
        image.texture_descriptor.format = bevy::render::render_resource::TextureFormat::Rgba8Unorm;
        image.data = Some(vec![1, 2, 3, 4]);
        let identity = TextureIdentity {
            size: UVec2::ONE,
            rgba_sha256: ffxi_dat::resource_sha256(&[1, 2, 3, 4]),
        };
        assert!(identity.matches(&image));
        image.data.as_mut().unwrap()[0] = 5;
        assert!(!identity.matches(&image));
        image.data = Some(vec![1, 2, 3, 4]);
        image.texture_descriptor.format =
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb;
        assert!(!identity.matches(&image));
    }

    #[test]
    fn qualification_admits_present_recorded_sources_and_rejects_unrecorded_dependencies() {
        assert_eq!(
            qualify(39542, &[]),
            Err(CatalogueArtError::MissingResource(39542))
        );
        // Content checks happen per frame, texture and glyph, not per file.
        assert_eq!(qualify(39542, &[(39542, vec![0])]), Ok(()));
        assert_eq!(qualify(13, &[(13, vec![0])]), Ok(()));
        assert_eq!(
            qualify(2, &[(2, vec![0])]),
            Err(CatalogueArtError::UnqualifiedDependency(2))
        );
    }

    fn assert_component_sampling_and_full_sources(
        element: &PreparedCatalogueElement,
        file: u32,
        key: FrameKey,
        dats: &[(u32, Vec<u8>)],
        images: &Assets<Image>,
    ) {
        assert_component_sampling_full_sources_and_alpha(element, file, key, dats, images, None);
    }

    fn assert_component_sampling_full_sources_and_alpha(
        element: &PreparedCatalogueElement,
        file: u32,
        key: FrameKey,
        dats: &[(u32, Vec<u8>)],
        images: &Assets<Image>,
        expected_alpha: Option<ByteSpaceUiAlphaTest>,
    ) {
        assert_eq!(
            element.sampling(),
            PreparedUiSampling::RepeatNearestMagLinearMin
        );
        let bytes = &dats.iter().find(|(id, _)| *id == file).unwrap().1;
        let group = find_ui_element_group(bytes, key.0).unwrap();
        let components = &group.elements[key.1].components;
        assert_eq!(element.parts().len(), components.len());
        for (part, component) in element.parts().iter().zip(components) {
            assert_eq!(part.alpha_test, expected_alpha);
            let center = part.prepared.rect.center();
            let corners = [
                part.prepared.rect.min,
                Vec2::new(part.prepared.rect.max.x, part.prepared.rect.min.y),
                Vec2::new(part.prepared.rect.min.x, part.prepared.rect.max.y),
                part.prepared.rect.max,
            ]
            .map(|point| center + part.prepared.rotation * (point - center));
            for (x, y) in component.positions {
                assert!(corners
                    .iter()
                    .any(|corner| corner.distance(Vec2::new(f32::from(x), f32::from(y))) < 0.001));
            }
            let selected_texture = (key == CatalogueCaption::Commands.binding()
                && component.texture_ref == "menu    hfr1")
                .then(|| {
                    find_texture(
                        &dats.iter().find(|(file, _)| *file == 14).unwrap().1,
                        &component.texture_ref,
                    )
                    .unwrap()
                });
            let texture = selected_texture
                .or_else(|| find_texture(bytes, &component.texture_ref))
                .or_else(|| {
                    dats.iter()
                        .find_map(|(_, bytes)| find_texture(bytes, &component.texture_ref))
                })
                .unwrap();
            let image = images.get(&part.prepared.image).unwrap();
            assert_eq!(image.size(), UVec2::new(texture.width, texture.height));
            assert_eq!(image.data.as_ref().unwrap(), &texture.rgba);
            let bevy::image::ImageSampler::Descriptor(sampler) = &image.sampler else {
                panic!("explicit scoped sampler required");
            };
            assert_eq!(
                sampler.address_mode_u,
                bevy::image::ImageAddressMode::Repeat
            );
            assert_eq!(
                sampler.address_mode_v,
                bevy::image::ImageAddressMode::Repeat
            );
            assert_eq!(sampler.mag_filter, bevy::image::ImageFilterMode::Nearest);
            assert_eq!(sampler.min_filter, bevy::image::ImageFilterMode::Linear);
            let mut left = f32::from(component.uv_offset_x) / texture.width as f32;
            let mut right = (f32::from(component.uv_offset_x) + f32::from(component.uv_width))
                / texture.width as f32;
            let mut top = f32::from(component.uv_offset_y) / texture.height as f32;
            let mut bottom = (f32::from(component.uv_offset_y) + f32::from(component.uv_height))
                / texture.height as f32;
            if component.flip_mode & 1 != 0 {
                std::mem::swap(&mut left, &mut right);
            }
            if component.flip_mode & 2 != 0 {
                std::mem::swap(&mut top, &mut bottom);
            }
            assert_eq!(
                part.prepared.uvs,
                [
                    Vec2::new(left, top),
                    Vec2::new(right, top),
                    Vec2::new(left, bottom),
                    Vec2::new(right, bottom)
                ]
            );
            assert_eq!(
                part.prepared.loaded_colors,
                component
                    .colors
                    .map(crate::ui_element_atlas::load_corner_rgba)
            );
            assert_eq!(
                part.prepared.material,
                Some(PreparedUiMaterial {
                    alpha_blend_enabled: component.alpha_blend_enabled,
                    source_blend_factor: component.source_blend_factor,
                    dest_blend_factor: component.dest_blend_factor,
                    blend_operation: component.blend_operation
                })
            );
        }
    }

    #[test]
    fn status_alphabet_tints_and_publication_do_not_change_counter_roles() {
        let spec: serde_json::Value =
            serde_json::from_str(include_str!("../../docs/chat-status-art-observations.json"))
                .unwrap();
        assert_eq!(
            STATUS_GLYPHS,
            spec["status_font"]["alphabet"].as_str().unwrap()
        );
        assert_eq!(STATUS_GLYPHS.chars().count(), 56);
        let fixture = Fixture::new();
        let mut images = Assets::<Image>::default();
        let image = images.add(Image::default());
        let mut entries = Vec::new();
        let mut keys = std::collections::BTreeSet::new();
        for character in STATUS_GLYPHS.chars() {
            let glyph = CatalogueStatusGlyph::from_char(character).unwrap();
            assert_eq!(glyph.character(), character);
            assert_eq!(glyph.frame(), character as usize - 32);
            let key = CatalogueArtKey::StatusGlyph(glyph);
            assert!(keys.insert(key.binding()));
            assert_ne!(key.binding(), PublicationKey::Frame(glyph.binding()));
            let mut status = prepare_complete(vec![quad(image.clone(), 0.0)], &images).unwrap();
            status.parts[0].alpha_test = Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
            entries.push((key, Ok(status)));
            if let Ok(counter) = CatalogueGlyph::from_char(character) {
                entries.push((
                    CatalogueArtKey::Glyph(counter),
                    prepare_complete(vec![quad(image.clone(), 0.0)], &images),
                ));
            }
        }
        for character in (0..=255).map(char::from).chain(['界', '😀']) {
            if !STATUS_GLYPHS.contains(character) {
                assert_eq!(
                    CatalogueStatusGlyph::from_char(character),
                    Err(CatalogueArtError::UnsupportedStatusGlyph(character))
                );
            }
        }
        assert!(CatalogueGlyph::from_char('A').is_err());
        assert!(CatalogueStatusGlyph::from_char('0').is_err());
        assert!(CatalogueStatusGlyph::from_char(':').is_err());
        let mut art = CatalogueArt::default();
        assert!(matches!(
            art.status_glyph('A'),
            Err(CatalogueArtError::MissingSource)
        ));
        let token = art.claim_provider::<()>().unwrap();
        let source = fixture.open();
        let mut preparation = Preparation::new(&[]);
        let mut atlas = UiElementAtlas::default();
        assert!(matches!(
            preparation.status_glyph(
                CatalogueStatusGlyph::from_char('A').unwrap(),
                &mut atlas,
                &UiElementDatRoot(Some(source.clone())),
                &mut images
            ),
            Err(CatalogueArtError::MissingResource(39542))
        ));
        art.publish(
            &token,
            CatalogueArtPublication::Ready {
                source,
                theme: None,
                entries,
                command_icons: None,
            },
        )
        .unwrap();
        for character in STATUS_GLYPHS.chars() {
            let status = art.status_glyph(character).unwrap();
            assert_eq!(
                status.element.parts()[0].alpha_test,
                Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
            );
            if CatalogueGlyph::from_char(character).is_ok() {
                assert_eq!(
                    art.glyph(character).unwrap().element.parts()[0].alpha_test,
                    None
                );
            }
        }
        for (tint, expected) in [
            (CatalogueStatusTint::Normal, [128, 128, 128, 192]),
            (CatalogueStatusTint::Linkshell, [128, 96, 96, 192]),
            (CatalogueStatusTint::UnityAbsent, [128, 48, 64, 192]),
            (CatalogueStatusTint::UnityDimmed, [64, 64, 64, 192]),
        ] {
            assert_eq!(
                crate::ui_element_atlas::tint_loaded_rgba([128, 128, 128, 192], tint.argb()),
                expected
            );
        }
    }

    #[test]
    fn contextual_caption_keys_are_separate_and_missing_art_stays_unavailable() {
        assert_eq!(
            CONTEXT_MAGIC_CAPTIONS.map(|caption| caption.binding().1),
            [8, 9, 14, 12, 11, 15, 496]
        );
        assert_eq!(
            CONTEXT_ABILITY_CAPTIONS.map(|caption| caption.binding().1),
            [161, 160, 162, 551, 163]
        );
        let mut keys = std::collections::BTreeSet::new();
        let missing = CatalogueArt::default();
        for caption in CONTEXT_MAGIC_CAPTIONS
            .into_iter()
            .chain(CONTEXT_ABILITY_CAPTIONS)
        {
            let key = CatalogueArtKey::ContextCaption(caption).binding();
            assert!(keys.insert(key));
            assert_ne!(key, PublicationKey::Frame(caption.binding()));
            assert_ne!(key, PublicationKey::QuickCaption(caption.binding()));
            assert!(matches!(
                missing.context_caption(caption),
                Err(CatalogueArtError::MissingSource)
            ));
        }
        assert!(keys.insert(CatalogueArtKey::ContextAbilityOverlay.binding()));
        assert_ne!(
            CatalogueArtKey::ContextAbilityOverlay.binding(),
            PublicationKey::Frame(("menu    comwin", 20))
        );
        assert!(matches!(
            missing.context_ability_overlay(),
            Err(CatalogueArtError::MissingSource)
        ));
        let fixture = Fixture::new();
        let mut images = Assets::<Image>::default();
        let image = images.add(Image::default());
        let ordinary = prepare_complete(vec![quad(image.clone(), 0.0)], &images).unwrap();
        let mut contextual = prepare_complete(vec![quad(image, 20.0)], &images).unwrap();
        contextual.parts[0].alpha_test = Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
        let mut art = CatalogueArt::default();
        let token = art.claim_provider::<()>().unwrap();
        art.publish(
            &token,
            CatalogueArtPublication::Ready {
                source: fixture.open(),
                theme: None,
                entries: vec![
                    (
                        CatalogueArtKey::Caption(CatalogueCaption::WhiteMagic),
                        Ok(ordinary),
                    ),
                    (
                        CatalogueArtKey::ContextCaption(CatalogueContextCaption::WhiteMagic),
                        Ok(contextual),
                    ),
                ],
                command_icons: None,
            },
        )
        .unwrap();
        assert_eq!(
            art.caption(CatalogueCaption::WhiteMagic)
                .unwrap()
                .bounds()
                .min
                .x,
            0.0
        );
        assert_eq!(
            art.caption(CatalogueCaption::WhiteMagic).unwrap().parts()[0].alpha_test,
            None
        );
        assert_eq!(
            art.context_caption(CatalogueContextCaption::WhiteMagic)
                .unwrap()
                .bounds()
                .min
                .x,
            20.0
        );
        assert_eq!(
            art.context_caption(CatalogueContextCaption::WhiteMagic)
                .unwrap()
                .parts()[0]
                .alpha_test,
            Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
        );
        assert!(matches!(
            art.context_ability_overlay(),
            Err(CatalogueArtError::MissingElement { .. })
        ));
    }

    #[test]
    fn chat_mode_keys_preserve_existing_namespaces_and_omit_unpublished_art() {
        assert_eq!(CatalogueBody::ChatModes.size(), Vec2::new(252.0, 120.0));
        assert_eq!(CatalogueBody::ChatModes.binding(), ("menu    frames", 195));
        assert_eq!(
            CHAT_CAPTIONS.map(|caption| caption.binding().1),
            [28, 31, 34, 331, 519, 521, 43]
        );
        let mut keys = std::collections::BTreeSet::new();
        for caption in CHAT_CAPTIONS {
            let key = CatalogueArtKey::ChatCaption(caption).binding();
            assert!(keys.insert(key));
            assert_ne!(key, PublicationKey::Frame(caption.binding()));
            assert_ne!(key, PublicationKey::QuickCaption(caption.binding()));
        }
        for status in CHAT_STATUSES {
            assert!(keys.insert(CatalogueArtKey::ChatStatus(status).binding()));
            for index in 0..status.glyphs().len() {
                assert_eq!(
                    status.blend(index),
                    if index == 2 {
                        ByteSpaceUiBlend::SourceAlphaAdditive
                    } else {
                        ByteSpaceUiBlend::SourceAlphaOver
                    }
                );
            }
        }
        assert!(keys.insert(CatalogueArtKey::ChatTellIndicator.binding()));
        let art = CatalogueArt::default();
        for caption in CHAT_CAPTIONS {
            assert!(art.chat_caption(caption).is_err());
        }
        for status in CHAT_STATUSES {
            assert!(art.chat_status(status).is_err());
        }
        assert!(art.chat_tell_indicator().is_err());
        assert!(art
            .body(
                CatalogueBody::ChatModes,
                None,
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .is_err());
    }

    fn assert_chat_projection(
        context: &str,
        element: &PreparedCatalogueElement,
        draws: &[serde_json::Value],
        origin: Vec2,
        tint: u32,
        images: &Assets<Image>,
    ) {
        assert_eq!(element.parts().len(), draws.len());
        assert_eq!(
            element.sampling(),
            PreparedUiSampling::RepeatNearestMagLinearMin
        );
        for (part_index, (part, draw)) in element.parts().iter().zip(draws).enumerate() {
            assert_eq!(
                part.alpha_test,
                Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
            );
            let state = draw["state"].as_str().unwrap();
            assert!(state.starts_with("1 func 5 ref 0 blend 1 "));
            assert!(state.contains("tss0 c5(2,1) a5(2,1)"));
            assert!(state.ends_with("filt 1/2"));
            let blend = if state.contains("5/6 op 1") {
                ByteSpaceUiBlend::SourceAlphaOver
            } else if state.contains("5/2 op 3") {
                ByteSpaceUiBlend::SourceAlphaReverseSubtract
            } else if state.contains("5/2 op 1") {
                ByteSpaceUiBlend::SourceAlphaAdditive
            } else {
                panic!("unqualified chat projection material: {state}");
            };
            assert_eq!(part.blend, blend, "{context}: part {part_index} material");
            let quad = &part.prepared;
            let image = images.get(&quad.image).unwrap();
            let bevy::image::ImageSampler::Descriptor(sampler) = &image.sampler else {
                panic!("explicit chat sampler required");
            };
            assert_eq!(
                sampler.address_mode_u,
                bevy::image::ImageAddressMode::Repeat
            );
            assert_eq!(
                sampler.address_mode_v,
                bevy::image::ImageAddressMode::Repeat
            );
            assert_eq!(sampler.mag_filter, bevy::image::ImageFilterMode::Nearest);
            assert_eq!(sampler.min_filter, bevy::image::ImageFilterMode::Linear);
            let corners = [
                quad.rect.min,
                Vec2::new(quad.rect.max.x, quad.rect.min.y),
                Vec2::new(quad.rect.min.x, quad.rect.max.y),
                quad.rect.max,
            ];
            for (index, corner) in corners.into_iter().enumerate() {
                let vertex = &draw["v"][index];
                let xy = Vec2::new(
                    vertex[0].as_f64().unwrap() as f32,
                    vertex[1].as_f64().unwrap() as f32,
                );
                assert_eq!(
                    quad.rect.center() + quad.rotation * (corner - quad.rect.center()) + origin,
                    xy,
                    "{context}: part {part_index}, corner {index} position"
                );
                let uv = Vec2::new(
                    vertex[2].as_f64().unwrap() as f32,
                    vertex[3].as_f64().unwrap() as f32,
                );
                assert_eq!(
                    quad.uvs[index] * image.size().as_vec2(),
                    uv,
                    "{context}: part {part_index}, corner {index} UV"
                );
                let color =
                    crate::ui_element_atlas::tint_loaded_rgba(quad.loaded_colors[index], tint);
                let packed = u32::from_be_bytes([color[3], color[0], color[1], color[2]]);
                assert_eq!(
                    packed,
                    u32::from_str_radix(vertex[4].as_str().unwrap(), 16).unwrap(),
                    "{context}: part {part_index}, corner {index} ARGB"
                );
            }
        }
    }

    fn assert_status_line(
        art: &CatalogueArt,
        images: &Assets<Image>,
        text: &str,
        draws: &[serde_json::Value],
        origin: Vec2,
        tint: CatalogueStatusTint,
    ) {
        assert_eq!(text.chars().count(), draws.len());
        let mut pen = origin;
        for (character, draw) in text.chars().zip(draws) {
            let glyph = art.status_glyph(character).unwrap();
            assert_chat_projection(
                text,
                glyph.element,
                std::slice::from_ref(draw),
                pen,
                tint.argb(),
                images,
            );
            pen.x += glyph.advance;
        }
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH and KULUU_QUICK32_EVIDENCE_ROOT with sealed status glyph projections"]
    fn canonical_status_glyphs_share_one_image_and_replay_empty_and_positive_labels() {
        let root = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let evidence = PathBuf::from(
            std::env::var_os("KULUU_QUICK32_EVIDENCE_ROOT")
                .expect("set KULUU_QUICK32_EVIDENCE_ROOT"),
        );
        let read_sealed = |path: &str, expected: &str| {
            let bytes = std::fs::read(evidence.join(path)).unwrap();
            assert_eq!(ffxi_dat::resource_sha256(&bytes), expected);
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
        };
        let source_projection = read_sealed(
            "artifacts/chat-status-art-32-15/projection.json",
            "3a618ff470a4352928c79718278da3847bda9353feba4ba3b516e38616675c67",
        );
        let empty_projection = read_sealed(
            "artifacts/quick-commands-32-chat-art/reference-self-cure/mode-projection.json",
            "a4044a5cfc8be58a4a143ff990069264cbe37b44284960ad09cf6441ba8ca1c3",
        );
        let positive_projection = read_sealed(
            "artifacts/quick-commands-32-positive-chat/positive-projection.json",
            "4eabb21483d60cfc35700ba30597bb34338d589803143c6976af09d7940edbe9",
        );
        let mut app = app(root.clone());
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        let images = app.world().resource::<Assets<Image>>();
        let dats = catalogue_ui_dats(&root);
        let mut handles = std::collections::HashSet::new();
        for character in STATUS_GLYPHS.chars() {
            let glyph = art.status_glyph(character).unwrap();
            let identity = CatalogueStatusGlyph::from_char(character).unwrap();
            let observed = &source_projection["glyph_projection"][character.to_string()];
            assert_eq!(
                observed["frame"].as_u64().unwrap() as usize,
                identity.frame()
            );
            assert_eq!(glyph.advance, observed["advance"].as_f64().unwrap() as f32);
            let bounds = observed["authored_bounds"].as_array().unwrap();
            assert_eq!(
                glyph.element.bounds(),
                Rect::new(
                    bounds[0].as_f64().unwrap() as f32,
                    bounds[1].as_f64().unwrap() as f32,
                    bounds[2].as_f64().unwrap() as f32,
                    bounds[3].as_f64().unwrap() as f32
                )
            );
            assert_component_sampling_full_sources_and_alpha(
                glyph.element,
                39542,
                identity.binding(),
                &dats,
                images,
                Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
            );
            assert_eq!(glyph.element.parts().len(), 1);
            let part = &glyph.element.parts()[0];
            assert_eq!(part.prepared.loaded_colors, [[128, 128, 128, 192]; 4]);
            assert_eq!(
                part.blend,
                if character == ' ' {
                    ByteSpaceUiBlend::SourceAlphaAdditive
                } else {
                    ByteSpaceUiBlend::SourceAlphaOver
                }
            );
            handles.insert(part.prepared.image.id());
            if CatalogueGlyph::from_char(character).is_ok() {
                let counter = art.glyph(character).unwrap();
                let old = &counter.element.parts()[0];
                assert_eq!(counter.advance, glyph.advance);
                assert_eq!(old.prepared.rect, part.prepared.rect);
                assert_eq!(old.prepared.uvs, part.prepared.uvs);
                assert_eq!(old.alpha_test, None);
                assert_eq!(
                    images.get(&old.prepared.image).unwrap().data,
                    images.get(&part.prepared.image).unwrap().data
                );
            }
        }
        assert_eq!(handles.len(), 1);
        let shared = &art.status_glyph(' ').unwrap().element.parts()[0]
            .prepared
            .image;
        assert_eq!(
            *shared,
            art.chat_status(CatalogueChatStatus::NoLinkshell1)
                .unwrap()
                .parts()[0]
                .prepared
                .image
        );
        let image = images.get(shared).unwrap();
        assert_eq!(image.size(), UVec2::splat(256));
        let bytes = image.data.as_ref().unwrap();
        for y in 0..8 {
            for x in 0..4 {
                assert_eq!(
                    &bytes[(y * 256 + x) * 4..(y * 256 + x + 1) * 4],
                    &[0, 0, 0, 0]
                );
            }
        }
        let mut empty_count = 0;
        for name in ["say", "tell", "party", "ls1", "ls2", "unity", "shout"] {
            let parts = empty_projection[name]["parts"].as_array().unwrap();
            let draws = &parts[parts.len() - 33..parts.len() - 1];
            for (text, range, origin, tint) in [
                (
                    "No Linkshell",
                    0..12,
                    Vec2::new(209.0, 518.0),
                    CatalogueStatusTint::Normal,
                ),
                (
                    "No Linkshell",
                    12..24,
                    Vec2::new(209.0, 534.0),
                    CatalogueStatusTint::Normal,
                ),
                (
                    "No Unity",
                    24..32,
                    Vec2::new(210.0, 550.0),
                    CatalogueStatusTint::UnityAbsent,
                ),
            ] {
                assert_status_line(art, images, text, &draws[range], origin, tint);
            }
            empty_count += draws.len();
        }
        assert_eq!(empty_count, 224);
        let mut positive_count = 0;
        for name in ["ls1", "ls2", "unity-off", "unity-on", "unity-off-repeat"] {
            let draws = positive_projection[name]["status_glyphs"]
                .as_array()
                .unwrap();
            assert_eq!(draws.len(), 25);
            assert_status_line(
                art,
                images,
                "DawnSurvey",
                &draws[..10],
                Vec2::new(225.0, 582.0),
                CatalogueStatusTint::Linkshell,
            );
            assert_status_line(
                art,
                images,
                "DuskSurvey",
                &draws[10..20],
                Vec2::new(225.0, 598.0),
                CatalogueStatusTint::Linkshell,
            );
            assert_status_line(
                art,
                images,
                "Ayame",
                &draws[20..],
                Vec2::new(210.0, 614.0),
                if name == "unity-off-repeat" {
                    CatalogueStatusTint::UnityDimmed
                } else {
                    CatalogueStatusTint::Normal
                },
            );
            positive_count += draws.len();
        }
        assert_eq!(positive_count, 125);
        let old_image = shared.clone();
        let generation = art.generation();
        app.world_mut()
            .resource_scope(|world, mut atlas: Mut<UiElementAtlas>| {
                let mut images = world.resource_mut::<Assets<Image>>();
                let original = images.get(&old_image).unwrap().data.as_ref().unwrap()[0];
                images.get_mut(&old_image).unwrap().data.as_mut().unwrap()[0] ^= 1;
                let source_bytes = dats
                    .iter()
                    .find(|(file, _)| *file == 39542)
                    .unwrap()
                    .1
                    .clone();
                let competing = vec![(13, source_bytes.clone()), (39542, source_bytes)];
                let mut competing_preparation = Preparation::new(&competing);
                competing_preparation.groups.insert(
                    (39542, "font    fontshp"),
                    Ok(find_ui_element_group(&competing[1].1, "font    fontshp").unwrap()),
                );
                assert!(matches!(
                    competing_preparation.status_glyph(
                        CatalogueStatusGlyph::from_char('A').unwrap(),
                        &mut atlas,
                        &UiElementDatRoot(Some(root.clone())),
                        &mut images
                    ),
                    Err(CatalogueArtError::UnqualifiedDependency(13))
                ));
                let mut preparation = Preparation::new(&dats);
                assert!(matches!(
                    preparation.status_glyph(
                        CatalogueStatusGlyph::from_char('A').unwrap(),
                        &mut atlas,
                        &UiElementDatRoot(Some(root.clone())),
                        &mut images
                    ),
                    Err(CatalogueArtError::PreparedTextureMismatch)
                ));
                images.get_mut(&old_image).unwrap().data.as_mut().unwrap()[0] = original;
            });
        app.world_mut().remove_resource::<CatalogueArtTheme>();
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert_eq!(art.generation(), generation + 1);
        assert_eq!(
            art.status_glyph('A').unwrap().element.parts()[0]
                .prepared
                .image,
            old_image
        );
        let replacement = Arc::new(
            DatRoot::open(root.root())
                .unwrap()
                .with_overlays(Vec::new()),
        );
        app.insert_resource(ItemDatRoot(Some(replacement.clone())));
        app.insert_resource(UiElementDatRoot(Some(replacement.clone())));
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert!(art.matches_sources(
            &ItemDatRoot(Some(replacement.clone())),
            &UiElementDatRoot(Some(replacement))
        ));
        assert!(!art.matches_sources(
            &ItemDatRoot(Some(root.clone())),
            &UiElementDatRoot(Some(root))
        ));
        assert_ne!(
            art.status_glyph('A').unwrap().element.parts()[0]
                .prepared
                .image,
            old_image
        );
        app.world_mut().remove_resource::<UiElementDatRoot>();
        app.update();
        assert!(matches!(
            app.world().resource::<CatalogueArt>().status_glyph('A'),
            Err(CatalogueArtError::MissingSource)
        ));
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH and KULUU_QUICK32_EVIDENCE_ROOT with sealed contextual category projections"]
    fn canonical_contextual_captions_and_overlay_match_four_focus_states() {
        let root = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let evidence = PathBuf::from(
            std::env::var_os("KULUU_QUICK32_EVIDENCE_ROOT")
                .expect("set KULUU_QUICK32_EVIDENCE_ROOT"),
        );
        let bytes =
            std::fs::read(evidence.join("artifacts/quick-commands-32-category-art/matched.json"))
                .unwrap();
        assert_eq!(
            ffxi_dat::resource_sha256(&bytes),
            "21d63feaddf9bb134d13a1e7f39023bc9ca5f99aa4c5db458100a56fe2d50a1d"
        );
        let projection: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let body_bytes = std::fs::read(
            evidence.join("artifacts/quick-commands-32-category-art/body-projection.json"),
        )
        .unwrap();
        assert_eq!(
            ffxi_dat::resource_sha256(&body_bytes),
            "ef081b48c6a32bcb37bc983e54226d99b342b3dbf3cf9c25b2b1fcff0c43f599"
        );
        let bodies: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
        let mut app = app(root.clone());
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        let images = app.world().resource::<Assets<Image>>();
        let dats = catalogue_ui_dats(&root);
        for (body, count, size) in [
            (
                CatalogueBody::ContextMagicCategories,
                23,
                Vec2::new(112.0, 120.0),
            ),
            (
                CatalogueBody::ContextAbilityCategories,
                19,
                Vec2::new(112.0, 90.0),
            ),
        ] {
            let element = art
                .body(
                    body,
                    Some(CatalogueBodyStyle::Highlighted),
                    Some(CatalogueBodyProfile::NormalFramed),
                )
                .unwrap();
            assert_eq!(element.parts().len(), count);
            assert_eq!(element.parts()[0].prepared.rect.size(), size);
            assert!(art
                .body(
                    body,
                    Some(CatalogueBodyStyle::Standard),
                    Some(CatalogueBodyProfile::NormalFramed)
                )
                .is_err());
        }
        let first = find_ui_element_group(
            &dats.iter().find(|(id, _)| *id == 1).unwrap().1,
            "menu    comwin",
        )
        .unwrap();
        let second = find_ui_element_group(
            &dats.iter().find(|(id, _)| *id == 39542).unwrap().1,
            "menu    comwin",
        )
        .unwrap();
        for (frame, count) in [(4, 11), (20, 12)] {
            let left = &first.elements[frame].components;
            let right = &second.elements[frame].components;
            assert_eq!(left.len(), count);
            assert_eq!(right.len(), count);
            for (left, right) in left.iter().zip(right) {
                assert_eq!(left.positions, right.positions);
                assert_eq!(left.uv_offset_x, right.uv_offset_x);
                assert_eq!(left.uv_offset_y, right.uv_offset_y);
                assert_eq!(left.uv_width, right.uv_width);
                assert_eq!(left.uv_height, right.uv_height);
                assert_eq!(left.flip_mode, right.flip_mode);
                assert_eq!(left.colors, right.colors);
                assert_eq!(left.texture_ref, right.texture_ref);
                assert_eq!(left.alpha_blend_enabled, right.alpha_blend_enabled);
                assert_eq!(left.source_blend_factor, right.source_blend_factor);
                assert_eq!(left.dest_blend_factor, right.dest_blend_factor);
                assert_eq!(left.blend_operation, right.blend_operation);
            }
        }
        for (captions, expected) in [
            (&CONTEXT_MAGIC_CAPTIONS[..], 132),
            (&CONTEXT_ABILITY_CAPTIONS[..], 96),
        ] {
            assert_eq!(
                captions
                    .iter()
                    .map(|caption| art.context_caption(*caption).unwrap().parts().len())
                    .sum::<usize>(),
                expected
            );
            for caption in captions {
                let context = art.context_caption(*caption).unwrap();
                assert_component_sampling_full_sources_and_alpha(
                    context,
                    39542,
                    caption.binding(),
                    &dats,
                    images,
                    Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
                );
                let ordinary = art.frame(PublicationKey::Frame(caption.binding())).unwrap();
                assert!(ordinary
                    .parts()
                    .iter()
                    .all(|part| part.alpha_test.is_none()));
            }
        }
        let overlay = art.context_ability_overlay().unwrap();
        assert!(std::ptr::eq(
            overlay,
            art.ability_category_header().unwrap()
        ));
        assert_eq!(overlay.parts().len(), 12);
        let skin_bytes = std::fs::read(root.resolve(14).unwrap().path_under(&root)).unwrap();
        let border_texture = find_texture(&skin_bytes, "menu    hfr1").unwrap();
        let label_texture = find_texture(
            &dats.iter().find(|(id, _)| *id == 39542).unwrap().1,
            "menu    menu2fon",
        )
        .unwrap();
        for (index, part) in overlay.parts().iter().enumerate() {
            let expected_texture = if index < 3 {
                &border_texture
            } else {
                &label_texture
            };
            let image = images.get(&part.prepared.image).unwrap();
            assert_eq!(
                image.size(),
                UVec2::new(expected_texture.width, expected_texture.height)
            );
            assert_eq!(image.data.as_ref().unwrap(), &expected_texture.rgba);
            assert_eq!(
                part.blend,
                if index < 3 {
                    ByteSpaceUiBlend::SourceAlphaReverseSubtract
                } else {
                    ByteSpaceUiBlend::SourceAlphaOver
                }
            );
        }
        for (name, selected, captions, origin, row_origin) in [
            (
                "magic1",
                0,
                &CONTEXT_MAGIC_CAPTIONS[..],
                Vec2::new(128.0, 512.0),
                Vec2::new(21.0, 5.0),
            ),
            (
                "magic2",
                1,
                &CONTEXT_MAGIC_CAPTIONS[..],
                Vec2::new(128.0, 512.0),
                Vec2::new(21.0, 5.0),
            ),
            (
                "abilities1",
                0,
                &CONTEXT_ABILITY_CAPTIONS[..],
                Vec2::new(16.0, 542.0),
                Vec2::new(16.0, 6.0),
            ),
            (
                "abilities2",
                1,
                &CONTEXT_ABILITY_CAPTIONS[..],
                Vec2::new(16.0, 542.0),
                Vec2::new(16.0, 6.0),
            ),
        ] {
            let body = if name.starts_with("magic") {
                CatalogueBody::ContextMagicCategories
            } else {
                CatalogueBody::ContextAbilityCategories
            };
            assert_eq!(bodies[name]["child"]["template"], 9);
            assert_chat_projection(
                name,
                art.body(
                    body,
                    Some(CatalogueBodyStyle::Highlighted),
                    Some(CatalogueBodyProfile::NormalFramed),
                )
                .unwrap(),
                bodies[name]["child"]["draws"].as_array().unwrap(),
                origin,
                0x80808080,
                images,
            );
            for (row, caption) in captions.iter().enumerate() {
                let key = format!("menu    keytops3:{}", caption.binding().1);
                let matches = projection[name][&key].as_array().unwrap();
                assert_eq!(matches.len(), 1);
                let expected_origin = origin + row_origin + Vec2::new(0.0, 16.0 * row as f32)
                    - if row == selected {
                        Vec2::ONE
                    } else {
                        Vec2::ZERO
                    };
                assert_eq!(
                    matches[0]["origin"],
                    serde_json::json!([expected_origin.x, expected_origin.y])
                );
                assert_chat_projection(
                    name,
                    art.context_caption(*caption).unwrap(),
                    matches[0]["draws"].as_array().unwrap(),
                    expected_origin,
                    if row == selected {
                        0x80805020
                    } else {
                        0x80808080
                    },
                    images,
                );
            }
            if name.starts_with("abilities") {
                let matched = &projection[name]["menu    comwin:20"][0];
                assert_chat_projection(
                    name,
                    overlay,
                    matched["draws"].as_array().unwrap(),
                    origin,
                    0x80808080,
                    images,
                );
            }
        }
        app.world_mut().remove_resource::<CatalogueArtTheme>();
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert!(matches!(
            art.context_ability_overlay(),
            Err(CatalogueArtError::UnknownTheme)
        ));
        for body in [
            CatalogueBody::ContextMagicCategories,
            CatalogueBody::ContextAbilityCategories,
        ] {
            assert!(matches!(
                art.body(
                    body,
                    Some(CatalogueBodyStyle::Highlighted),
                    Some(CatalogueBodyProfile::NormalFramed)
                ),
                Err(CatalogueArtError::UnknownTheme)
            ));
        }
        assert!(CONTEXT_MAGIC_CAPTIONS
            .into_iter()
            .chain(CONTEXT_ABILITY_CAPTIONS)
            .all(|caption| art.context_caption(caption).is_ok()));
        let generation = art.generation();
        let prior_image = art
            .context_caption(CatalogueContextCaption::WhiteMagic)
            .unwrap()
            .parts()[0]
            .prepared
            .image
            .clone();
        let replacement = Arc::new(
            DatRoot::open(root.root())
                .unwrap()
                .with_overlays(Vec::new()),
        );
        app.insert_resource(ItemDatRoot(Some(replacement.clone())));
        app.insert_resource(UiElementDatRoot(Some(replacement.clone())));
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert_eq!(art.generation(), generation + 1);
        assert!(art.matches_sources(
            &ItemDatRoot(Some(replacement.clone())),
            &UiElementDatRoot(Some(replacement))
        ));
        assert!(!art.matches_sources(
            &ItemDatRoot(Some(root.clone())),
            &UiElementDatRoot(Some(root))
        ));
        assert_ne!(
            art.context_caption(CatalogueContextCaption::WhiteMagic)
                .unwrap()
                .parts()[0]
                .prepared
                .image,
            prior_image
        );
        app.world_mut().remove_resource::<UiElementDatRoot>();
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert!(matches!(
            art.context_caption(CatalogueContextCaption::WhiteMagic),
            Err(CatalogueArtError::MissingSource)
        ));
        assert!(matches!(
            art.context_ability_overlay(),
            Err(CatalogueArtError::MissingSource)
        ));
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH and KULUU_QUICK32_EVIDENCE_ROOT with sealed chat-mode projections"]
    fn canonical_chat_mode_body_captions_indicator_and_status_match_all_seven_selections() {
        let root = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let evidence = PathBuf::from(
            std::env::var_os("KULUU_QUICK32_EVIDENCE_ROOT")
                .expect("set KULUU_QUICK32_EVIDENCE_ROOT"),
        );
        let bytes =
            std::fs::read(evidence.join(
                "artifacts/quick-commands-32-chat-art/reference-self-cure/mode-projection.json",
            ))
            .unwrap();
        assert_eq!(
            ffxi_dat::resource_sha256(&bytes),
            "a4044a5cfc8be58a4a143ff990069264cbe37b44284960ad09cf6441ba8ca1c3"
        );
        let projection: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let mut app = app(root.clone());
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        let images = app.world().resource::<Assets<Image>>();
        let dats = catalogue_ui_dats(&root);
        let font = find_texture(
            &dats.iter().find(|(file, _)| *file == 39542).unwrap().1,
            "font    font",
        )
        .unwrap();
        assert_eq!((font.width, font.height), (256, 256));
        let body = art
            .body(
                CatalogueBody::ChatModes,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed),
            )
            .unwrap();
        assert_eq!(body.parts().len(), 23);
        assert!(art
            .body(
                CatalogueBody::ChatModes,
                Some(CatalogueBodyStyle::Standard),
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .is_err());
        let mut count = 0;
        for (selected, name) in ["say", "tell", "party", "ls1", "ls2", "unity", "shout"]
            .into_iter()
            .enumerate()
        {
            let draws = projection[name]["parts"].as_array().unwrap();
            assert_eq!(draws.len(), 153);
            let origin = Vec2::new(130.0, 464.0);
            assert_chat_projection(
                &format!("{name} body"),
                body,
                &draws[..23],
                origin,
                0x80808080,
                images,
            );
            let mut cursor = 23;
            for (row, caption) in CHAT_CAPTIONS.into_iter().enumerate() {
                let element = art.chat_caption(caption).unwrap();
                let len = [8, 10, 12, 20, 22, 12, 12][row];
                assert_eq!(element.parts().len(), len);
                let mut placement =
                    Vec2::new(if row == 6 { 13.0 } else { 5.0 }, 5.0 + row as f32 * 16.0);
                if selected == row {
                    placement += if (3..=5).contains(&row) {
                        Vec2::ONE
                    } else {
                        -Vec2::ONE
                    };
                }
                assert_chat_projection(
                    &format!("{name} caption {row}"),
                    element,
                    &draws[cursor..cursor + len],
                    origin + placement,
                    if selected == row {
                        0x80805020
                    } else {
                        0x80808080
                    },
                    images,
                );
                cursor += len;
            }
            assert_eq!(cursor, 119);
            assert_chat_projection(
                &format!("{name} Tell indicator"),
                art.chat_tell_indicator().unwrap(),
                &draws[119..120],
                origin,
                0x80808080,
                images,
            );
            for (status, range) in CHAT_STATUSES
                .into_iter()
                .zip([120..132, 132..144, 144..152])
            {
                let element = art.chat_status(status).unwrap();
                assert_chat_projection(
                    &format!("{name} {status:?}"),
                    element,
                    &draws[range],
                    origin,
                    0x80808080,
                    images,
                );
                assert!(element
                    .parts()
                    .iter()
                    .all(|part| part.prepared.material.is_none()));
                for part in element.parts() {
                    let image = images.get(&part.prepared.image).unwrap();
                    assert_eq!(image.size(), UVec2::new(font.width, font.height));
                    assert_eq!(image.data.as_ref().unwrap(), &font.rgba);
                }
            }
            count += 152;
        }
        assert_eq!(count, 1064);
        let generation = art.generation();
        app.insert_resource(UiElementDatRoot(None));
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert!(art.generation() > generation);
        assert!(art.chat_tell_indicator().is_err());
        assert!(art.chat_caption(CatalogueChatCaption::Say).is_err());
        assert!(art.chat_status(CatalogueChatStatus::NoLinkshell1).is_err());
        app.insert_resource(UiElementDatRoot(Some(root)));
        app.update();
        assert!(app
            .world()
            .resource::<CatalogueArt>()
            .chat_status(CatalogueChatStatus::NoUnity)
            .is_ok());
    }

    #[test]
    fn quick_commands_keys_are_bounded_and_preserve_legacy_caption_identity() {
        assert_eq!(CatalogueBody::QuickCommands.size(), Vec2::new(112.0, 88.0));
        assert_eq!(
            CatalogueBody::QuickCommands.binding(),
            ("menu    frames", 166)
        );
        assert_eq!(
            QUICK_CAPTIONS.map(|caption| caption.binding().1),
            [1, 7, 4, 505, 10]
        );
        for caption in QUICK_CAPTIONS {
            assert_ne!(
                CatalogueArtKey::QuickCaption(caption).binding(),
                CatalogueArtKey::Caption(caption).binding()
            );
        }
        assert_ne!(
            CatalogueCaption::Abilities.binding(),
            CatalogueCaption::JobAbilities.binding()
        );
        let fixture = Fixture::new();
        let mut app = app(fixture.open());
        app.update();
        for caption in QUICK_CAPTIONS {
            assert!(app
                .world()
                .resource::<CatalogueArt>()
                .quick_caption(caption)
                .is_err());
        }
        assert!(app.get_sub_app(bevy::render::RenderApp).is_none());
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH and KULUU_QUICK32_EVIDENCE_ROOT with sealed Commands projections"]
    fn canonical_quick_commands_body_and_all_140_caption_parts_match_observations() {
        let root = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let evidence = PathBuf::from(
            std::env::var_os("KULUU_QUICK32_EVIDENCE_ROOT")
                .expect("set KULUU_QUICK32_EVIDENCE_ROOT"),
        );
        let bytes = std::fs::read(
            evidence.join("artifacts/quick-commands-32/reference-self-cure/art-projection.json"),
        )
        .unwrap();
        assert_eq!(
            ffxi_dat::resource_sha256(&bytes),
            "49e78040d20383ae0b478f2e7ac228d7b3d24dbb331e0ae9eab123dcd658ee24"
        );
        let projections: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let mut app = app(root.clone());
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        let body = art
            .body(
                CatalogueBody::QuickCommands,
                Some(CatalogueBodyStyle::Standard),
                Some(CatalogueBodyProfile::NormalFramed),
            )
            .unwrap();
        assert_eq!(body.parts().len(), 19);
        assert!(body
            .parts()
            .iter()
            .all(|part| part.alpha_test == Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)));
        assert_eq!(
            body.parts()[0].prepared.rect,
            Rect::from_corners(Vec2::ZERO, Vec2::new(112.0, 88.0))
        );
        for (index, part) in body.parts()[9..].iter().enumerate() {
            let row = index / 2;
            let (x, width) = if index % 2 == 0 {
                (23.0, 48.0)
            } else {
                (71.0, 40.0)
            };
            assert_eq!(
                part.prepared.rect,
                Rect::from_corners(
                    Vec2::new(x, 7.0 + row as f32 * 16.0),
                    Vec2::new(x + width, 22.0 + row as f32 * 16.0)
                )
            );
        }
        let dats = catalogue_ui_dats(&root);
        let wrong_source = &dats.iter().find(|(id, _)| *id == 13).unwrap().1;
        assert!(find_ui_element_group(wrong_source, "menu    frames").is_none());
        assert_eq!(qualify(1, &dats), Ok(()));
        let source = &dats.iter().find(|(id, _)| *id == 1).unwrap().1;
        let authored = find_ui_element_group(source, "menu    frames").unwrap();
        let original = &authored.elements[166];
        assert_eq!(original.components.len(), 21);
        for (part, component) in body.parts()[9..].iter().zip(&original.components[1..11]) {
            assert_eq!(
                part.prepared.loaded_colors,
                component
                    .colors
                    .map(crate::ui_element_atlas::load_corner_rgba)
            );
            assert_eq!(
                part.prepared.material,
                Some(PreparedUiMaterial {
                    alpha_blend_enabled: component.alpha_blend_enabled,
                    source_blend_factor: component.source_blend_factor,
                    dest_blend_factor: component.dest_blend_factor,
                    blend_operation: component.blend_operation,
                })
            );
        }
        assert!(art
            .body(
                CatalogueBody::QuickCommands,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .is_err());
        assert!(art
            .caption(CatalogueCaption::Trust)
            .unwrap()
            .parts()
            .iter()
            .all(|part| part.alpha_test.is_none()));
        let images = app.world().resource::<Assets<Image>>();
        let mut checked = 0;
        for projection in projections.as_array().unwrap() {
            let row = projection[1].as_u64().unwrap() as usize;
            let caption = QUICK_CAPTIONS[row];
            let element = art.quick_caption(caption).unwrap();
            assert_eq!(element.parts().len(), [12, 14, 20, 12, 12][row]);
            assert_eq!(
                element.sampling(),
                PreparedUiSampling::RepeatNearestMagLinearMin
            );
            let part = &element.parts()[projection[3].as_u64().unwrap() as usize];
            let selected = (projection[0].as_str().unwrap() == "chat" && row == 0)
                || (projection[0].as_str().unwrap() == "magic" && row == 1);
            let origin = Vec2::new(37.0, 597.0 + 16.0 * row as f32)
                - if selected { Vec2::ONE } else { Vec2::ZERO };
            let tint = if selected { 0x80805020 } else { 0x80808080 };
            assert_eq!(
                part.alpha_test,
                Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
            );
            assert_eq!(
                part.blend,
                if projection[6].as_str().unwrap().contains("op 3") {
                    ByteSpaceUiBlend::SourceAlphaReverseSubtract
                } else {
                    ByteSpaceUiBlend::SourceAlphaAdditive
                }
            );
            let quad = &part.prepared;
            let size = images.get(&quad.image).unwrap().size().as_vec2();
            let corners = [
                quad.rect.min,
                Vec2::new(quad.rect.max.x, quad.rect.min.y),
                Vec2::new(quad.rect.min.x, quad.rect.max.y),
                quad.rect.max,
            ];
            for (index, corner) in corners.into_iter().enumerate() {
                let vertex = &projection[8][index];
                let xy = Vec2::new(
                    vertex[0].as_str().unwrap().parse().unwrap(),
                    vertex[1].as_str().unwrap().parse().unwrap(),
                );
                let actual =
                    quad.rect.center() + quad.rotation * (corner - quad.rect.center()) + origin
                        - Vec2::splat(0.5);
                assert_eq!(actual, xy);
                let uv = Vec2::new(
                    vertex[2].as_str().unwrap().parse().unwrap(),
                    vertex[3].as_str().unwrap().parse().unwrap(),
                );
                assert_eq!((uv * size).round(), (quad.uvs[index] * size).round());
                let expected = u32::from_str_radix(vertex[4].as_str().unwrap(), 16).unwrap();
                let rgba =
                    crate::ui_element_atlas::tint_loaded_rgba(quad.loaded_colors[index], tint);
                assert_eq!(
                    u32::from_be_bytes([rgba[3], rgba[0], rgba[1], rgba[2]]),
                    expected
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 140);
        let generation = art.generation();
        app.insert_resource(UiElementDatRoot(None));
        app.update();
        assert!(app
            .world()
            .resource::<CatalogueArt>()
            .quick_caption(CatalogueCaption::Chat)
            .is_err());
        app.insert_resource(UiElementDatRoot(Some(root)));
        app.update();
        assert!(app.world().resource::<CatalogueArt>().generation() > generation);
        assert!(app
            .world()
            .resource::<CatalogueArt>()
            .quick_caption(CatalogueCaption::Chat)
            .is_ok());
        let image = app
            .world()
            .resource::<CatalogueArt>()
            .quick_caption(CatalogueCaption::Chat)
            .unwrap()
            .parts()[0]
            .prepared
            .image
            .clone();
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(image.id());
        app.insert_resource(UiElementDatRoot(None));
        app.update();
        let replacement = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").unwrap())
                .unwrap()
                .with_overlays(Vec::new()),
        );
        app.insert_resource(ItemDatRoot(Some(replacement.clone())))
            .insert_resource(UiElementDatRoot(Some(replacement)));
        app.update();
        let restored = app
            .world()
            .resource::<CatalogueArt>()
            .quick_caption(CatalogueCaption::Chat)
            .unwrap();
        let restored_image = restored.parts()[0].prepared.image.clone();
        assert_ne!(image, restored_image);
        assert!(app
            .world()
            .resource::<Assets<Image>>()
            .get(&restored_image)
            .is_some());
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October font"]
    fn canonical_ordinary_ascii_has_one_qualified_image_and_independent_face_lifetime() {
        let root = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let face = CatalogueOrdinaryFace::OctoberEnglish;
        let mut app = app(root.clone());
        app.update();
        assert_eq!(
            app.world()
                .resource::<CatalogueArt>()
                .ordinary_glyph(Some(face), 'A')
                .unwrap_err(),
            CatalogueArtError::UnknownOrdinaryFace
        );
        assert!(app
            .world()
            .resource::<CatalogueArt>()
            .caption(CatalogueCaption::WhiteMagic)
            .is_ok());
        app.insert_resource(CatalogueOrdinaryFaceSelection(Some(face)));
        app.update();
        let dats = read_ui_dats(&root);
        let bytes = &dats.iter().find(|(file, _)| *file == 39542).unwrap().1;
        let texture = find_texture(bytes, ORDINARY_TEXTURE).unwrap();
        let mut image_handle = None;
        for character in ' '..='~' {
            let glyph = app
                .world()
                .resource::<CatalogueArt>()
                .ordinary_glyph(Some(face), character)
                .unwrap();
            let identity = CatalogueOrdinaryGlyph::from_char(character).unwrap();
            assert_eq!(glyph.advance, identity.advance());
            assert_eq!(
                glyph.element.sampling(),
                PreparedUiSampling::ClampNearestMagLinearMin
            );
            assert_eq!(glyph.element.parts().len(), 1);
            let part = &glyph.element.parts()[0];
            assert_eq!(part.prepared.material, None);
            assert_eq!(part.prepared.loaded_colors, [[128; 4]; 4]);
            assert_eq!(part.prepared.rect, Rect::new(0.0, 0.0, 16.0, 16.0));
            assert_eq!(part.prepared.rotation, Rot2::IDENTITY);
            assert_eq!(part.blend, ByteSpaceUiBlend::Additive);
            assert_eq!(
                part.alpha_test,
                Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
            );
            let origin = Vec2::new(
                (identity.index() % 64) as f32 * 16.0,
                (identity.index() / 64) as f32 * 16.0,
            );
            assert_eq!(part.prepared.uvs[0] * Vec2::new(1024.0, 2048.0), origin);
            assert_eq!(
                part.prepared.uvs[3] * Vec2::new(1024.0, 2048.0),
                origin + Vec2::splat(16.0)
            );
            if let Some(previous) = &image_handle {
                assert_eq!(previous, &part.prepared.image);
            }
            image_handle = Some(part.prepared.image.clone());
            let image = app
                .world()
                .resource::<Assets<Image>>()
                .get(&part.prepared.image)
                .unwrap();
            assert_eq!(image.size(), UVec2::new(1024, 2048));
            assert_eq!(image.data.as_ref().unwrap(), &texture.rgba);
            let bevy::image::ImageSampler::Descriptor(sampler) = &image.sampler else {
                panic!("explicit sampler required");
            };
            assert_eq!(sampler.mag_filter, bevy::image::ImageFilterMode::Nearest);
            assert_eq!(sampler.min_filter, bevy::image::ImageFilterMode::Linear);
            assert_eq!(
                sampler.address_mode_u,
                bevy::image::ImageAddressMode::ClampToEdge
            );
            assert_eq!(
                sampler.address_mode_v,
                bevy::image::ImageAddressMode::ClampToEdge
            );
        }
        let initial_image = image_handle.unwrap();
        app.world_mut()
            .resource_scope(|world, mut atlas: Mut<UiElementAtlas>| {
                let mut images = world.resource_mut::<Assets<Image>>();
                images
                    .get_mut(&initial_image)
                    .unwrap()
                    .data
                    .as_mut()
                    .unwrap()[0] ^= 1;
                assert_eq!(
                    prepare_ordinary_texture(
                        &dats,
                        &mut atlas,
                        &UiElementDatRoot(Some(root.clone())),
                        &mut images
                    )
                    .unwrap_err(),
                    CatalogueArtError::PreparedTextureMismatch
                );
                images
                    .get_mut(&initial_image)
                    .unwrap()
                    .data
                    .as_mut()
                    .unwrap()[0] ^= 1;
            });
        app.world_mut().remove_resource::<CatalogueArtTheme>();
        app.update();
        assert!(app
            .world()
            .resource::<CatalogueArt>()
            .ordinary_glyph(Some(face), 'A')
            .is_ok());
        app.world_mut()
            .remove_resource::<CatalogueOrdinaryFaceSelection>();
        app.update();
        assert_eq!(
            app.world()
                .resource::<CatalogueArt>()
                .ordinary_glyph(Some(face), 'A')
                .unwrap_err(),
            CatalogueArtError::UnknownOrdinaryFace
        );
        assert!(app
            .world()
            .resource::<CatalogueArt>()
            .caption(CatalogueCaption::WhiteMagic)
            .is_ok());
        app.insert_resource(CatalogueOrdinaryFaceSelection(Some(face)));
        let replacement = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").unwrap())
                .unwrap()
                .with_overlays(Vec::new()),
        );
        app.insert_resource(ItemDatRoot(Some(replacement.clone())))
            .insert_resource(UiElementDatRoot(Some(replacement.clone())));
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert!(art.matches_sources(
            &ItemDatRoot(Some(replacement.clone())),
            &UiElementDatRoot(Some(replacement))
        ));
        assert!(!art.matches_sources(
            &ItemDatRoot(Some(root.clone())),
            &UiElementDatRoot(Some(root))
        ));
        assert_ne!(
            art.ordinary_glyph(Some(face), 'A').unwrap().element.parts()[0]
                .prepared
                .image,
            initial_image
        );
        app.world_mut().remove_resource::<UiElementDatRoot>();
        app.update();
        assert_eq!(
            app.world()
                .resource::<CatalogueArt>()
                .ordinary_glyph(Some(face), 'A')
                .unwrap_err(),
            CatalogueArtError::MissingSource
        );
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH and KULUU_FONT57_EVIDENCE_ROOT with sealed observation artifacts"]
    fn canonical_ordinary_cells_and_advances_replay_all_65_observed_projections() {
        let root = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let evidence = PathBuf::from(
            std::env::var_os("KULUU_FONT57_EVIDENCE_ROOT").expect("set KULUU_FONT57_EVIDENCE_ROOT"),
        );
        let spec: serde_json::Value = serde_json::from_str(include_str!(
            "../../docs/catalogue-ordinary-font-observations.json"
        ))
        .unwrap();
        let projection_bytes =
            std::fs::read(evidence.join("artifacts/catalogue-ordinary-font-57/projection.json"))
                .unwrap();
        assert_eq!(
            ffxi_dat::resource_sha256(&projection_bytes),
            spec["evidence"]["artifacts/catalogue-ordinary-font-57/projection.json"]
                .as_str()
                .unwrap()
        );
        let runs: serde_json::Value = serde_json::from_slice(&projection_bytes).unwrap();
        let mut app = app(root);
        app.insert_resource(CatalogueOrdinaryFaceSelection(Some(
            CatalogueOrdinaryFace::OctoberEnglish,
        )));
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        let mut checked = 0;
        for (run_index, run) in runs.as_array().unwrap().iter().enumerate() {
            let text = run["text"].as_str().unwrap();
            let first = run["range"][0].as_u64().unwrap() as usize;
            let last = run["range"][1].as_u64().unwrap() as usize;
            assert_eq!(last - first + 1, text.chars().count());
            let bytes = std::fs::read(evidence.join(run["frame"].as_str().unwrap())).unwrap();
            assert_eq!(
                ffxi_dat::resource_sha256(&bytes),
                run["sha256"].as_str().unwrap()
            );
            let log = std::str::from_utf8(&bytes).unwrap();
            let lines: Vec<_> = log.lines().collect();
            let mut pen = 0.0;
            let mut first_origin = Vec2::ZERO;
            for (index, character) in text.chars().enumerate() {
                let marker = format!("#{} ", first + index);
                let header = lines
                    .iter()
                    .position(|line| line.starts_with(&marker))
                    .unwrap();
                let vertices: Vec<_> = lines[header + 1..]
                    .iter()
                    .filter(|line| {
                        line.trim_start().starts_with('v')
                            && line
                                .trim_start()
                                .as_bytes()
                                .get(1)
                                .is_some_and(u8::is_ascii_digit)
                    })
                    .take(4)
                    .map(|line| line.split_whitespace().collect::<Vec<_>>())
                    .collect();
                assert_eq!(vertices.len(), 4);
                let origin = Vec2::new(
                    vertices[0][1].parse().unwrap(),
                    vertices[0][2].parse().unwrap(),
                );
                if index == 0 {
                    first_origin = origin;
                }
                let glyph = art
                    .ordinary_glyph(Some(CatalogueOrdinaryFace::OctoberEnglish), character)
                    .unwrap();
                let part = &glyph.element.parts()[0];
                let corners = [
                    Vec2::ZERO,
                    Vec2::new(16.0, 0.0),
                    Vec2::new(0.0, 16.0),
                    Vec2::splat(16.0),
                ];
                for (corner, vertex) in vertices.iter().enumerate() {
                    let xy = Vec2::new(vertex[1].parse().unwrap(), vertex[2].parse().unwrap());
                    assert_eq!(xy, first_origin + Vec2::new(pen, 0.0) + corners[corner]);
                    let uv = Vec2::new(vertex[5].parse().unwrap(), vertex[6].parse().unwrap());
                    let extent = Vec2::new(1024.0, 2048.0);
                    assert_eq!((uv * extent).round(), part.prepared.uvs[corner] * extent);
                    let tint = u32::from_str_radix(vertex[8], 16).unwrap();
                    assert_eq!(
                        tint,
                        match run_index {
                            0 | 2 => 0x80803040,
                            1 => 0x80404040,
                            3 => 0x80808080,
                            _ => panic!("unrecorded run"),
                        }
                    );
                }
                pen += glyph.advance;
                checked += 1;
            }
        }
        assert_eq!(checked, 65);
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified catalogue art and metadata"]
    fn canonical_catalogue_surfaces_and_known_icons_are_complete() {
        let root = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let mut app = app(root.clone());
        app.insert_resource(CatalogueArtTheme(Some(
            CatalogueTheme::from_file_id(14).unwrap(),
        )));
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert_eq!(art.selected_theme().unwrap().file_id(), 14);
        for body in [
            CatalogueBody::MagicCategories,
            CatalogueBody::AbilityCategories,
            CatalogueBody::MagicOptions,
            CatalogueBody::AbilityOptions,
        ] {
            assert_eq!(
                art.body(body, None, Some(CatalogueBodyProfile::NormalFramed))
                    .unwrap_err(),
                CatalogueArtError::UnknownBodyStyle
            );
            for (style, colors) in [
                (
                    CatalogueBodyStyle::Standard,
                    [
                        [65, 65, 65, 49],
                        [65, 65, 65, 49],
                        [128, 128, 128, 145],
                        [128, 128, 128, 145],
                    ],
                ),
                (
                    CatalogueBodyStyle::Highlighted,
                    [
                        [49, 49, 65, 97],
                        [49, 49, 65, 97],
                        [97, 97, 128, 192],
                        [97, 97, 128, 192],
                    ],
                ),
            ] {
                let prepared = art
                    .body(body, Some(style), Some(CatalogueBodyProfile::NormalFramed))
                    .unwrap();
                let background = &prepared.parts()[0];
                assert_eq!(background.prepared.loaded_colors, colors);
                assert_eq!(background.prepared.rect.size(), body.size());
                assert_eq!(
                    background.prepared.uvs,
                    [
                        Vec2::ZERO,
                        Vec2::new(112.0 / 128.0, 0.0),
                        Vec2::new(0.0, body.size().y / 128.0),
                        body.size() / 128.0
                    ]
                );
                assert_eq!(background.blend, ByteSpaceUiBlend::SourceAlphaOver);
                assert_eq!(
                    prepared.sampling(),
                    PreparedUiSampling::RepeatNearestMagLinearMin
                );
            }
            let standard = &art
                .body(
                    body,
                    Some(CatalogueBodyStyle::Standard),
                    Some(CatalogueBodyProfile::NormalFramed),
                )
                .unwrap()
                .parts()[0]
                .prepared
                .image;
            let highlighted = &art
                .body(
                    body,
                    Some(CatalogueBodyStyle::Highlighted),
                    Some(CatalogueBodyProfile::NormalFramed),
                )
                .unwrap()
                .parts()[0]
                .prepared
                .image;
            let images = app.world().resource::<Assets<Image>>();
            assert_eq!(
                images.get(standard).unwrap().data,
                images.get(highlighted).unwrap().data
            );
        }
        assert!(art
            .categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .is_ok());
        assert!(art
            .options(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Standard),
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .is_ok());

        for (body, count, height) in [
            (CatalogueBody::MagicCategories, 25, 138.0),
            (CatalogueBody::AbilityCategories, 21, 106.0),
            (CatalogueBody::MagicOptions, 29, 58.0),
            (CatalogueBody::AbilityOptions, 24, 42.0),
        ] {
            let body = art
                .body(
                    body,
                    Some(CatalogueBodyStyle::Highlighted),
                    Some(CatalogueBodyProfile::NormalFramed),
                )
                .unwrap();
            assert_eq!(body.parts().len(), count);
            assert_eq!(
                body.sampling(),
                PreparedUiSampling::RepeatNearestMagLinearMin
            );
            let background = &body.parts()[0].prepared;
            assert_eq!(background.uvs[3].y, height / 128.0);
            let image = app
                .world()
                .resource::<Assets<Image>>()
                .get(&background.image)
                .unwrap();
            assert_eq!(
                (
                    image.texture_descriptor.size.width,
                    image.texture_descriptor.size.height
                ),
                (128, 128)
            );
            let bevy::image::ImageSampler::Descriptor(sampler) = &image.sampler else {
                panic!("explicit sampler required");
            };
            assert_eq!(
                sampler.address_mode_u,
                bevy::image::ImageAddressMode::Repeat
            );
            assert_eq!(
                sampler.address_mode_v,
                bevy::image::ImageAddressMode::Repeat
            );
            assert_eq!(sampler.mag_filter, bevy::image::ImageFilterMode::Nearest);
            assert_eq!(sampler.min_filter, bevy::image::ImageFilterMode::Linear);
        }
        assert_eq!(
            art.body(
                CatalogueBody::MagicOptions,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .unwrap()
            .sampling(),
            PreparedUiSampling::RepeatNearestMagLinearMin
        );
        assert_eq!(
            art.caption(CatalogueCaption::WhiteMagic)
                .unwrap()
                .sampling(),
            PreparedUiSampling::RepeatNearestMagLinearMin
        );
        let dats = read_ui_dats(&root);
        for character in COUNTER_GLYPHS.chars() {
            let identity = CatalogueGlyph::from_char(character).unwrap();
            let glyph = art.glyph(character).unwrap();
            assert_eq!(glyph.element.parts().len(), 1);
            assert_component_sampling_and_full_sources(
                glyph.element,
                39542,
                identity.binding(),
                &dats,
                app.world().resource::<Assets<Image>>(),
            );
            let expected_rect = match character {
                ' ' => Rect::new(0.0, 0.0, 4.0, 8.0),
                ':' => Rect::new(0.0, 0.0, 5.0, 10.0),
                't' => Rect::new(0.0, 0.0, 6.0, 11.0),
                'x' => Rect::new(0.0, 2.0, 9.0, 11.0),
                _ => Rect::new(0.0, 0.0, 9.0, 11.0),
            };
            let part = &glyph.element.parts()[0];
            assert_eq!(part.prepared.rect, expected_rect);
            assert_eq!(part.prepared.rotation, Rot2::IDENTITY);
            assert_eq!(glyph.advance, expected_rect.width() - 1.0);
            assert_eq!(
                part.blend,
                if character == ' ' {
                    ByteSpaceUiBlend::SourceAlphaAdditive
                } else {
                    ByteSpaceUiBlend::SourceAlphaOver
                }
            );
            let source_rect = if character.is_ascii_digit() {
                Vec2::new(19.0, 23.0)
            } else if character == ':' {
                Vec2::new(5.0, 10.0)
            } else if character == ' ' {
                Vec2::new(4.0, 8.0)
            } else if character == 't' {
                Vec2::new(13.0, 23.0)
            } else if character == 'x' {
                Vec2::new(19.0, 19.0)
            } else {
                Vec2::new(19.0, 23.0)
            };
            assert_eq!(
                (part.prepared.uvs[3] - part.prepared.uvs[0]) * 256.0,
                source_rect
            );
            assert_eq!(
                app.world()
                    .resource::<Assets<Image>>()
                    .get(&part.prepared.image)
                    .unwrap()
                    .size(),
                UVec2::splat(256)
            );
        }

        let skin_bytes = std::fs::read(root.resolve(14).unwrap().path_under(&root)).unwrap();
        let templates = find_ui_element_group(&skin_bytes, "menu    win00").unwrap();
        let mut preparation = Preparation::with_theme(
            &dats,
            &root,
            Some(CatalogueTheme::from_file_id(14).unwrap()),
        );
        let mut atlas = UiElementAtlas::default();
        let mut expected_images = Assets::<Image>::default();
        let ui = UiElementDatRoot(Some(root.clone()));
        for (body, count, tail_count) in [
            (CatalogueBody::List, 9, 0),
            (CatalogueBody::Counter, 7, 0),
            (CatalogueBody::Confirmation, 11, 4),
        ] {
            for style in [
                CatalogueBodyStyle::Standard,
                CatalogueBodyStyle::Highlighted,
            ] {
                let complete = art
                    .body(body, Some(style), Some(CatalogueBodyProfile::NormalFramed))
                    .unwrap();
                assert_eq!(complete.parts().len(), count);
                assert_eq!(
                    complete.sampling(),
                    PreparedUiSampling::RepeatNearestMagLinearMin
                );
                let fill = &complete.parts()[0].prepared;
                let template = &templates.elements[style.template()].components[0];
                assert_eq!(fill.rect, Rect::from_corners(Vec2::ZERO, body.size()));
                assert_eq!(fill.uvs[3], body.size() / 128.0);
                assert_eq!(
                    fill.loaded_colors,
                    template
                        .colors
                        .map(crate::ui_element_atlas::load_corner_rgba)
                );
                assert_eq!(
                    complete.parts()[0].blend,
                    catalogue_blend(fill.material).unwrap()
                );
                let fill_texture = find_texture(&skin_bytes, &template.texture_ref).unwrap();
                let fill_image = app
                    .world()
                    .resource::<Assets<Image>>()
                    .get(&fill.image)
                    .unwrap();
                assert_eq!(fill_image.size(), UVec2::splat(128));
                assert_eq!(fill_image.data.as_ref().unwrap(), &fill_texture.rgba);
                assert_eq!(
                    fill.material,
                    Some(PreparedUiMaterial {
                        alpha_blend_enabled: template.alpha_blend_enabled,
                        source_blend_factor: template.source_blend_factor,
                        dest_blend_factor: template.dest_blend_factor,
                        blend_operation: template.blend_operation,
                    })
                );
                let borders = border_rects(body.size());
                for ((frame, rect), part) in borders.iter().zip(complete.parts().iter().skip(1)) {
                    let (template_quad, component) = preparation
                        .template_quad(
                            *frame,
                            &PreparedUiBindingsContext {
                                element_file_id: Some(14),
                                texture_sources: [
                                    "menu    newtex",
                                    "menu    hfr1",
                                    "menu    corner",
                                    "menu    vfr1",
                                ]
                                .map(|name| PreparedUiTextureSource {
                                    file_id: 14,
                                    name: name.into(),
                                })
                                .to_vec(),
                                sampling: PreparedUiSampling::RepeatNearestMagLinearMin,
                            },
                            &mut atlas,
                            &ui,
                            &mut expected_images,
                        )
                        .unwrap();
                    let expected = fit_template(
                        template_quad,
                        UVec2::new(
                            u32::from(component.uv_offset_x),
                            u32::from(component.uv_offset_y),
                        ),
                        component.flip_mode,
                        *rect,
                        UVec2::splat(32),
                    )
                    .unwrap();
                    assert_eq!(part.prepared.rect, expected.rect);
                    assert_eq!(part.prepared.rotation, expected.rotation);
                    assert_eq!(part.prepared.uvs, expected.uvs);
                    assert_eq!(part.prepared.loaded_colors, expected.loaded_colors);
                    assert_eq!(part.prepared.material, expected.material);
                    assert_eq!(part.blend, ByteSpaceUiBlend::SourceAlphaAdditive);
                    let actual_image = app
                        .world()
                        .resource::<Assets<Image>>()
                        .get(&part.prepared.image)
                        .unwrap();
                    let expected_image = expected_images.get(&expected.image).unwrap();
                    assert_eq!(actual_image.size(), UVec2::splat(32));
                    assert_eq!(actual_image.data, expected_image.data);
                }
                for part in &complete.parts()[..1 + borders.len()] {
                    let image = app
                        .world()
                        .resource::<Assets<Image>>()
                        .get(&part.prepared.image)
                        .unwrap();
                    assert!(matches!(
                        image.size(),
                        UVec2 { x: 32, y: 32 } | UVec2 { x: 128, y: 128 }
                    ));
                    let bevy::image::ImageSampler::Descriptor(sampler) = &image.sampler else {
                        panic!("explicit sampler required");
                    };
                    assert_eq!(
                        sampler.address_mode_u,
                        bevy::image::ImageAddressMode::Repeat
                    );
                    assert_eq!(
                        sampler.address_mode_v,
                        bevy::image::ImageAddressMode::Repeat
                    );
                    assert_eq!(sampler.mag_filter, bevy::image::ImageFilterMode::Nearest);
                    assert_eq!(sampler.min_filter, bevy::image::ImageFilterMode::Linear);
                }
                let tail = &complete.parts()[1 + borders.len()..];
                assert_eq!(tail.len(), tail_count);
                if tail_count != 0 {
                    let authored_context = PreparedUiBindingsContext {
                        element_file_id: Some(39542),
                        texture_sources: [
                            "menu    newtex",
                            "menu    hfr1",
                            "menu    corner",
                            "menu    vfr1",
                        ]
                        .map(|name| PreparedUiTextureSource {
                            file_id: 14,
                            name: name.into(),
                        })
                        .to_vec(),
                        sampling: PreparedUiSampling::RepeatNearestMagLinearMin,
                    };
                    let authored = preparation
                        .frame_with_bindings(
                            39542,
                            body.binding(),
                            &mut atlas,
                            &ui,
                            &mut expected_images,
                            Some(&authored_context),
                        )
                        .unwrap();
                    for (part, expected) in tail.iter().zip(authored.parts().iter().skip(1)) {
                        assert_eq!(part.prepared.rect, expected.prepared.rect);
                        assert_eq!(part.prepared.rotation, expected.prepared.rotation);
                        assert_eq!(part.prepared.uvs, expected.prepared.uvs);
                        assert_eq!(part.prepared.loaded_colors, expected.prepared.loaded_colors);
                        assert_eq!(part.prepared.material, expected.prepared.material);
                        assert_eq!(part.blend, expected.blend);
                        assert_eq!(
                            app.world()
                                .resource::<Assets<Image>>()
                                .get(&part.prepared.image)
                                .unwrap()
                                .data,
                            expected_images.get(&expected.prepared.image).unwrap().data
                        );
                    }
                }
            }
        }
        let mut caption_sources = dats.clone();
        caption_sources.insert(0, (14, skin_bytes.clone()));
        for (caption, count) in [
            (CatalogueCaption::Yes, 8),
            (CatalogueCaption::No, 6),
            (CatalogueCaption::Commands, 11),
        ] {
            let complete = art.caption(caption).unwrap();
            assert_eq!(complete.parts().len(), count);
            assert_component_sampling_and_full_sources(
                complete,
                39542,
                caption.binding(),
                &caption_sources,
                app.world().resource::<Assets<Image>>(),
            );
        }

        let mut collision = dats.clone();
        let body_bytes = dats.iter().find(|(id, _)| *id == 39542).unwrap().1.clone();
        collision.insert(0, (13, body_bytes));
        let mut preparation = Preparation::new(&collision);
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        assert_eq!(
            preparation
                .frame_with_bindings(
                    39542,
                    CatalogueBody::MagicCategories.binding(),
                    &mut atlas,
                    &UiElementDatRoot(Some(root.clone())),
                    &mut images,
                    None,
                )
                .unwrap_err(),
            CatalogueArtError::UnqualifiedDependency(13)
        );
        for kind in [CatalogueKind::Magic, CatalogueKind::Abilities] {
            let categories = art
                .categories(
                    kind,
                    Some(CatalogueBodyStyle::Highlighted),
                    Some(CatalogueBodyProfile::NormalFramed),
                )
                .unwrap();
            assert_eq!(
                categories.captions.len(),
                if kind == CatalogueKind::Magic { 8 } else { 6 }
            );
            let options = art
                .options(
                    kind,
                    Some(CatalogueBodyStyle::Highlighted),
                    Some(CatalogueBodyProfile::NormalFramed),
                )
                .unwrap();
            assert_eq!(
                options.captions.len(),
                if kind == CatalogueKind::Magic { 2 } else { 1 }
            );
        }
        let skin_bytes = std::fs::read(root.resolve(14).unwrap().path_under(&root)).unwrap();
        let templates = find_ui_element_group(&skin_bytes, "menu    win00").unwrap();
        for body in [
            CatalogueBody::MagicCategories,
            CatalogueBody::AbilityCategories,
            CatalogueBody::MagicOptions,
            CatalogueBody::AbilityOptions,
        ] {
            let key = body.binding();
            let raw =
                find_ui_element_group(&dats.iter().find(|(id, _)| *id == 39542).unwrap().1, key.0)
                    .unwrap();
            let borders = border_rects(body.size());
            for style in [
                CatalogueBodyStyle::Standard,
                CatalogueBodyStyle::Highlighted,
            ] {
                let prepared = art
                    .body(body, Some(style), Some(CatalogueBodyProfile::NormalFramed))
                    .unwrap();
                assert_eq!(
                    prepared.parts().len(),
                    raw.elements[key.1].components.len() + borders.len()
                );
                for ((frame, rect), part) in borders.iter().zip(prepared.parts().iter().skip(1)) {
                    let component = &templates.elements[*frame].components[0];
                    assert_eq!(part.prepared.rect, *rect);
                    assert_eq!(part.prepared.rotation, Rot2::IDENTITY);
                    assert_eq!(
                        part.prepared.loaded_colors,
                        component
                            .colors
                            .map(crate::ui_element_atlas::load_corner_rgba)
                    );
                    assert_eq!(
                        part.prepared.material,
                        Some(PreparedUiMaterial {
                            alpha_blend_enabled: component.alpha_blend_enabled,
                            source_blend_factor: component.source_blend_factor,
                            dest_blend_factor: component.dest_blend_factor,
                            blend_operation: component.blend_operation,
                        })
                    );
                    assert_eq!(part.blend, ByteSpaceUiBlend::SourceAlphaAdditive);
                }
                assert_eq!(
                    prepared.parts()[1].prepared.uvs,
                    [
                        Vec2::new(0.0, 1.0 / 32.0),
                        Vec2::new(2.0, 1.0 / 32.0),
                        Vec2::new(0.0, 6.0 / 32.0),
                        Vec2::new(2.0, 6.0 / 32.0)
                    ]
                );
                let tail = &prepared.parts()[1 + borders.len()..];
                assert_eq!(tail.len(), raw.elements[key.1].components.len() - 1);
                for (part, component) in tail
                    .iter()
                    .zip(raw.elements[key.1].components.iter().skip(1))
                {
                    assert_eq!(
                        part.prepared.loaded_colors,
                        component
                            .colors
                            .map(crate::ui_element_atlas::load_corner_rgba)
                    );
                    assert_eq!(
                        part.prepared.material,
                        Some(PreparedUiMaterial {
                            alpha_blend_enabled: component.alpha_blend_enabled,
                            source_blend_factor: component.source_blend_factor,
                            dest_blend_factor: component.dest_blend_factor,
                            blend_operation: component.blend_operation,
                        })
                    );
                    assert_eq!(part.blend, catalogue_blend(part.prepared.material).unwrap());
                }
                if matches!(
                    body,
                    CatalogueBody::MagicOptions | CatalogueBody::AbilityOptions
                ) {
                    let indices = raw.elements[key.1]
                        .components
                        .iter()
                        .enumerate()
                        .filter(|(_, component)| component.texture_ref == "menu    hfr1")
                        .map(|(index, _)| index)
                        .collect::<Vec<_>>();
                    assert_eq!(indices.len(), 3);
                    for index in indices {
                        assert_eq!(
                            prepared.parts()[borders.len() + index].blend,
                            ByteSpaceUiBlend::SourceAlphaReverseSubtract
                        );
                    }
                    let center = if body == CatalogueBody::MagicOptions {
                        11
                    } else {
                        9
                    };
                    let strip = &prepared.parts()[borders.len() + center].prepared;
                    let width = if body == CatalogueBody::MagicOptions {
                        45.0
                    } else {
                        40.0
                    };
                    assert_eq!(strip.uvs[1].x, width / 32.0);
                    assert_eq!(strip.uvs[3].y, 5.0 / 32.0);
                    assert_eq!(
                        app.world()
                            .resource::<Assets<Image>>()
                            .get(&strip.image)
                            .unwrap()
                            .size(),
                        UVec2::splat(32)
                    );
                }
            }
        }
        for (caption, count) in MAGIC
            .into_iter()
            .chain(ABILITIES)
            .zip([22, 22, 12, 18, 20, 20, 18, 12, 20, 18, 22, 22, 12, 22])
        {
            assert_eq!(art.caption(caption).unwrap().parts().len(), count);
            assert_component_sampling_and_full_sources(
                art.caption(caption).unwrap(),
                39542,
                caption.binding(),
                &dats,
                app.world().resource::<Assets<Image>>(),
            );
        }
        for (caption, count) in [(CatalogueCaption::Auto, 10), (CatalogueCaption::Manual, 14)] {
            let prepared = art.caption(caption).unwrap();
            assert_eq!(prepared.parts().len(), count);
            assert_component_sampling_and_full_sources(
                prepared,
                39542,
                caption.binding(),
                &dats,
                app.world().resource::<Assets<Image>>(),
            );
        }
        let spells = ffxi_dat::spell_catalog::OriginalSpellCatalog::open(&root).unwrap();
        let cure = art
            .icon(
                spells
                    .metadata(ffxi_dat::spell_catalog::SpellId(1))
                    .unwrap()
                    .icon_selectors(),
                Some(CatalogueIconOption::Alternate),
            )
            .unwrap();
        assert_eq!(cure.parts().len(), 2);
        let mighty = art
            .command_icon(CommandOrdinal(528), Some(CatalogueIconOption::Alternate))
            .unwrap();
        let wasp_sting = art
            .command_icon(CommandOrdinal(16), Some(CatalogueIconOption::Alternate))
            .unwrap();
        let trait_icon = art
            .command_icon(CommandOrdinal(1559), Some(CatalogueIconOption::Alternate))
            .unwrap();
        assert_eq!(mighty.parts().len(), 1);
        assert_eq!(
            mighty.parts()[0].prepared.loaded_colors,
            [[128, 128, 128, 192]; 4]
        );
        assert_eq!(wasp_sting.parts().len(), 2);
        assert_eq!(trait_icon.parts().len(), 1);
        for (frame, prepared) in [
            (86, cure),
            (66, mighty),
            (593, wasp_sting),
            (42, trait_icon),
        ] {
            assert_component_sampling_and_full_sources(
                prepared,
                39551,
                ("menu    magiconw", frame),
                &dats,
                app.world().resource::<Assets<Image>>(),
            );
        }
        let magico2w = |frame| {
            art.icon_binding(CatalogueIcon {
                family: CatalogueIconFamily::Magico2w,
                frame,
            })
        };
        assert!(!(0..89).any(|frame| matches!(
            magico2w(frame),
            Err(CatalogueArtError::UnsupportedMaterial(_))
        )));
        for paw in [86, 87] {
            let parts = magico2w(paw).unwrap().parts();
            assert_eq!(parts.len(), 1);
            assert_eq!(parts[0].blend, ByteSpaceUiBlend::SourceAlphaReplace);
            assert_eq!(
                parts[0].alpha_test,
                Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
            );
        }
        let generation = art.generation();
        let selectors = art.command_selectors(CommandOrdinal(16)).unwrap();
        let initial = &art
            .body(
                CatalogueBody::MagicCategories,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed),
            )
            .unwrap()
            .parts()[0]
            .prepared;
        let initial_image = initial.image.clone();
        let initial_uvs = initial.uvs;
        app.insert_resource(CatalogueArtTheme(Some(
            CatalogueTheme::from_file_id(15).unwrap(),
        )));
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert_eq!(art.generation(), generation + 1);
        assert_eq!(art.selected_theme().unwrap().file_id(), 15);
        for body in [
            CatalogueBody::MagicCategories,
            CatalogueBody::AbilityCategories,
            CatalogueBody::MagicOptions,
            CatalogueBody::AbilityOptions,
        ] {
            for (style, colors) in [
                (
                    CatalogueBodyStyle::Standard,
                    [
                        [81, 81, 89, 192],
                        [81, 89, 81, 192],
                        [53, 49, 49, 192],
                        [53, 49, 49, 192],
                    ],
                ),
                (
                    CatalogueBodyStyle::Highlighted,
                    [
                        [89, 89, 97, 192],
                        [89, 97, 89, 192],
                        [57, 53, 53, 192],
                        [57, 53, 53, 192],
                    ],
                ),
            ] {
                let background = &art
                    .body(body, Some(style), Some(CatalogueBodyProfile::NormalFramed))
                    .unwrap()
                    .parts()[0];
                assert_eq!(background.blend, ByteSpaceUiBlend::Opaque);
                assert_eq!(background.prepared.loaded_colors, colors);
            }
        }

        assert_eq!(
            art.command_selectors(CommandOrdinal(16)).unwrap(),
            selectors
        );
        let replacement = &art
            .body(
                CatalogueBody::MagicCategories,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed),
            )
            .unwrap()
            .parts()[0]
            .prepared;
        assert_ne!(replacement.image, initial_image);
        assert_eq!(replacement.uvs, initial_uvs);
        let location = root.resolve(15).unwrap();
        let bytes = std::fs::read(location.path_under(&root)).unwrap();
        let expected_texture = find_texture(&bytes, "menu    newtex").unwrap();
        assert_eq!(
            app.world()
                .resource::<Assets<Image>>()
                .get(&replacement.image)
                .unwrap()
                .data
                .as_ref()
                .unwrap(),
            &expected_texture.rgba
        );
        app.world_mut().remove_resource::<CatalogueArtTheme>();
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert_eq!(art.generation(), generation + 2);
        assert!(matches!(
            art.body(
                CatalogueBody::MagicCategories,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            ),
            Err(CatalogueArtError::UnknownTheme)
        ));
        assert!(art.caption(CatalogueCaption::WhiteMagic).is_ok());
        for character in COUNTER_GLYPHS.chars() {
            assert!(art.glyph(character).is_ok());
        }
        assert!(matches!(
            art.caption(CatalogueCaption::Commands),
            Err(CatalogueArtError::UnknownTheme)
        ));
        for body in [
            CatalogueBody::List,
            CatalogueBody::Counter,
            CatalogueBody::Confirmation,
        ] {
            assert!(matches!(
                art.body(
                    body,
                    Some(CatalogueBodyStyle::Standard),
                    Some(CatalogueBodyProfile::NormalFramed)
                ),
                Err(CatalogueArtError::UnknownTheme)
            ));
        }
        assert_eq!(
            art.command_selectors(CommandOrdinal(16)).unwrap(),
            selectors
        );
        app.insert_resource(CatalogueArtTheme(Some(
            CatalogueTheme::from_file_id(14).unwrap(),
        )));
        app.update();
        let art = app.world().resource::<CatalogueArt>();
        assert_eq!(art.generation(), generation + 3);
        assert_eq!(
            art.body(
                CatalogueBody::MagicCategories,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .unwrap()
            .parts()[0]
                .prepared
                .image,
            initial_image
        );
    }
}
