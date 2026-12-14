//! Concrete root Magic and Abilities surfaces. Shared navigation owns their input.

mod categories;
mod controls;
pub use controls::SET_SPELLS_LABEL;

use super::catalogue_layout::{
    CatalogueChatAnchor, CatalogueLayoutPlugin, CataloguePanel, CATALOGUE_HEIGHT, CATALOGUE_WIDTH,
};
use super::item_dat_root::ItemDatRoot;
use super::layout::{HudPlace, HudRegion};
use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_list::{MenuList, MenuListRow, MenuListSet};
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProjectionKey, MenuProviderHovered, MenuRoute, MenuRowId,
    MenuRowSelection,
};
use super::{chrome, list_view, menu_list, style};
use crate::byte_space_ui::{ByteSpaceUiAvailable, ByteSpaceUiQuad};
use crate::catalogue_art::{
    CatalogueArt, CatalogueArtTheme, CatalogueBody, CatalogueBodyProfile, CatalogueBodyStyle,
    CatalogueOrdinaryFace, CatalogueOrdinaryFaceSelection, CatalogueTheme,
    PreparedCatalogueElement,
};
use crate::catalogue_panel_gate::{
    CataloguePanelGateAvailable, CataloguePanelImageDependencies, CataloguePanelRequest,
};
use crate::hud::style::pt;
use crate::ui_element_atlas::{
    spawn_element_quads, UiElementAtlas, UiElementDatRoot, UiElementQuad,
};
use crate::{InputMode, MenuKind};
use bevy::ecs::change_detection::Tick;
use bevy::ecs::system::{SystemChangeTick, SystemParam};
use bevy::picking::{events::PointerPress, hover::Hovered};
use bevy::prelude::*;
use bevy::ui_widgets::Button;
use ffxi_dat::catalogue_icons::{CatalogueIconOption, CatalogueIconSelectors};
use ffxi_dat::command_text::CommandOrdinal;
use ffxi_dat::DatRoot;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Selected native appearance. Missing choices keep the owned catalogue unavailable.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CatalogueAppearance {
    pub body_profile: Option<CatalogueBodyProfile>,
    pub icon_option: Option<CatalogueIconOption>,
}

/// Select this plugin explicitly; the fixture choice does not describe retail factory defaults.
pub struct CatalogueAppearancePlugin {
    pub theme: CatalogueArtTheme,
    pub appearance: CatalogueAppearance,
}
impl CatalogueAppearancePlugin {
    pub fn matched_october() -> Self {
        Self {
            theme: CatalogueArtTheme(Some(
                CatalogueTheme::from_file_id(14).expect("qualified theme"),
            )),
            appearance: CatalogueAppearance {
                body_profile: Some(CatalogueBodyProfile::NormalFramed),
                icon_option: Some(CatalogueIconOption::Alternate),
            },
        }
    }
}
impl Plugin for CatalogueAppearancePlugin {
    fn build(&self, app: &mut App) {
        assert!(
            !app.world().contains_resource::<CatalogueAppearance>(),
            "catalogue appearance already owned"
        );
        assert!(
            !app.world().contains_resource::<CatalogueArtTheme>(),
            "catalogue theme already owned"
        );
        app.insert_resource(self.appearance)
            .insert_resource(self.theme);
    }
}

/// Selects the observed English face. Omission retains native text compatibility.
pub struct CatalogueOrdinaryTypographyPlugin;
impl Plugin for CatalogueOrdinaryTypographyPlugin {
    fn build(&self, app: &mut App) {
        assert!(
            !app.world()
                .contains_resource::<CatalogueOrdinaryFaceSelection>(),
            "catalogue ordinary face already selected"
        );
        app.insert_resource(CatalogueOrdinaryFaceSelection(Some(
            CatalogueOrdinaryFace::OctoberEnglish,
        )));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CatalogueArtIdentity {
    pub generation: u64,
    pub appearance: CatalogueAppearance,
    pub ordinary_face: Option<CatalogueOrdinaryFace>,
}

/// Full command metadata row, distinct from English text and outgoing action identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogueCommandMetadataId(pub u16);

/// Shared art/source qualification for publication and painting. This is not per-view GPU readiness.
#[derive(SystemParam)]
pub struct CatalogueArtAccess<'w, 's> {
    pub(super) art: Option<Res<'w, CatalogueArt>>,
    ordinary_face: Option<Res<'w, CatalogueOrdinaryFaceSelection>>,
    anchor: Option<Res<'w, CatalogueChatAnchor>>,
    appearance: Option<Res<'w, CatalogueAppearance>>,
    theme: Option<Res<'w, CatalogueArtTheme>>,
    item: Option<Res<'w, ItemDatRoot>>,
    ui: Option<Res<'w, UiElementDatRoot>>,
    body_art: Option<Res<'w, super::HudCursorArt>>,
    lettering: Option<Res<'w, super::HudLettering>>,
    runner: Option<Res<'w, ByteSpaceUiAvailable>>,
    gate: Option<Res<'w, CataloguePanelGateAvailable>>,
    pub(super) images: Option<Res<'w, Assets<Image>>>,
    image_presence: Option<Res<'w, crate::catalogue_art::ImagePresenceRevision>>,
    ticks: SystemChangeTick,
    glyph_memo: Local<'s, OrdinaryGlyphMemo>,
}

/// Ordinary glyph readiness for one system run.
/// Art and images cannot change while the run holds them, so the run tick is the whole key.
#[derive(Default)]
pub struct OrdinaryGlyphMemo(Mutex<Option<OrdinaryGlyphReadiness>>);
struct OrdinaryGlyphReadiness {
    run: Tick,
    face: CatalogueOrdinaryFace,
    ready: [bool; ORDINARY_GLYPH_COUNT],
}
const ORDINARY_GLYPH_COUNT: usize = (b'~' - b' ' + 1) as usize;
fn ordinary_text(text: &str) -> bool {
    text.chars()
        .all(|character| (' '..='~').contains(&character))
}

/// Page art found by reference. Readiness checks stop here; only painting clones it.
struct QualifiedArt<'a> {
    art: &'a CatalogueArt,
    images: &'a Assets<Image>,
    list: Option<&'a PreparedCatalogueElement>,
    counter: Option<&'a PreparedCatalogueElement>,
    icons: Vec<(MenuRowId, &'a PreparedCatalogueElement)>,
}

/// Every art and image fact that page readiness reads. Equal keys give equal
/// [`CatalogueArtAccess::page_ready`] results for equal pages, so a publisher
/// may skip a frame whose own inputs and this key are unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogueArtPublicationKey {
    identity: Option<CatalogueArtIdentity>,
    compatibility_viewport: bool,
    art_changed: Option<Tick>,
    images: Option<ImagePresenceKey>,
}

/// Which images exist. Readiness only asks `Assets::contains`, so content writes
/// must not invalidate it. The length catches same-frame inserts and removals
/// before their asset events are counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImagePresenceKey {
    Counted {
        len: usize,
        revision: u64,
    },
    /// Without the counter, any change to `Assets<Image>` invalidates.
    Changed(Tick),
}

/// The reference list body style a phase draws: highlighted while the list has focus.
fn list_body_style(phase: CataloguePhase) -> CatalogueBodyStyle {
    match phase {
        CataloguePhase::Browse
        | CataloguePhase::ManualSource
        | CataloguePhase::ManualDestination => CatalogueBodyStyle::Highlighted,
        CataloguePhase::SortOptions | CataloguePhase::SortConfirmation => {
            CatalogueBodyStyle::Standard
        }
        CataloguePhase::Categories => unreachable!(),
    }
}

impl CatalogueArtAccess<'_, '_> {
    /// True when list and counter bodies come from owned panel chrome, so no body sprite loads.
    fn owned_bodies(&self) -> bool {
        self.body_art.as_deref().copied().unwrap_or_default() == super::HudCursorArt::Owned
    }
    pub fn publication_key(&self) -> CatalogueArtPublicationKey {
        CatalogueArtPublicationKey {
            identity: self.identity(),
            compatibility_viewport: self.compatibility_viewport(),
            art_changed: self.art.as_ref().map(|art| art.last_changed()),
            images: self
                .images
                .as_ref()
                .map(|images| match self.image_presence.as_deref() {
                    Some(revision) => ImagePresenceKey::Counted {
                        len: images.len(),
                        revision: revision.0,
                    },
                    None => ImagePresenceKey::Changed(images.last_changed()),
                }),
        }
    }
    pub fn identity(&self) -> Option<CatalogueArtIdentity> {
        let art = self.art.as_deref()?;
        let appearance = *self.appearance.as_deref()?;
        appearance.body_profile?;
        appearance.icon_option?;
        let theme = self.theme.as_deref()?.0?;
        let runner = self.runner.as_deref()?;
        self.gate.as_deref()?;
        self.images.as_deref()?;
        if !(runner.core_2d || runner.core_3d)
            || art.selected_theme() != Some(theme)
            || !art.matches_sources(self.item.as_deref()?, self.ui.as_deref()?)
        {
            return None;
        }
        Some(CatalogueArtIdentity {
            generation: art.generation(),
            appearance,
            ordinary_face: self.ordinary_face(),
        })
    }
    fn owned_lettering(&self) -> bool {
        self.lettering
            .as_deref()
            .is_some_and(|l| *l == super::HudLettering::Owned)
    }
    /// None under owned lettering: no glyph art is published, so rows draw as text.
    pub(super) fn ordinary_face(&self) -> Option<CatalogueOrdinaryFace> {
        if self
            .lettering
            .as_deref()
            .is_some_and(|l| *l == super::HudLettering::Owned)
        {
            return None;
        }
        self.ordinary_face.as_deref().and_then(|face| face.0)
    }
    pub(super) fn ordinary_line(&self, text: &str, width: f32) -> Option<OrdinaryLineArt> {
        let Some(face) = self.ordinary_face() else {
            return Some(OrdinaryLineArt::Compatibility);
        };
        self.identity()?;
        if self.compatibility_viewport() {
            return Some(OrdinaryLineArt::Compatibility);
        }
        prepare_ordinary_line(
            self.art.as_deref()?,
            self.images.as_deref()?,
            face,
            text,
            width,
        )
    }
    fn compatibility_viewport(&self) -> bool {
        self.anchor
            .as_deref()
            .and_then(|anchor| anchor.geometry)
            .is_some_and(|geometry| geometry.viewport != Vec2::new(1280.0, 720.0))
    }
    /// Equals `ordinary_line(text, width).is_some()` for every width, without preparing draw parts.
    /// Publishers check every row each frame, so this path must not clone art.
    pub(super) fn ordinary_line_ready(&self, text: &str) -> bool {
        let Some(face) = self.ordinary_face() else {
            return true;
        };
        if self.identity().is_none() {
            return false;
        }
        if self.compatibility_viewport() || !ordinary_text(text) {
            return true;
        }
        let (Some(art), Some(images)) = (self.art.as_deref(), self.images.as_deref()) else {
            return false;
        };
        let run = self.ticks.this_run();
        let mut memo = self
            .glyph_memo
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let table = match &mut *memo {
            Some(table) if table.run == run && table.face == face => table,
            slot => slot.insert(OrdinaryGlyphReadiness {
                run,
                face,
                ready: std::array::from_fn(|index| {
                    let character = char::from(b' ' + index as u8);
                    art.ordinary_glyph(Some(face), character)
                        .is_ok_and(|glyph| element_present(glyph.element, images))
                }),
            }),
        };
        text.bytes()
            .all(|byte| table.ready[usize::from(byte - b' ')])
    }
    pub fn help_ready(&self, title: &str, hints: &[&str]) -> bool {
        self.ordinary_line_ready(title) && hints.iter().all(|hint| self.ordinary_line_ready(hint))
    }
    pub fn page_ready_with_title(
        &self,
        route: MenuRoute,
        model: &CataloguePage,
        title: &str,
        rows: &[super::menu_navigation::MenuProviderRow],
    ) -> bool {
        self.ordinary_line_ready(title) && self.page_ready(route, model, rows)
    }
    /// The record's command kind and the kind it groups under itself.
    pub fn command_kinds(&self, id: CatalogueCommandMetadataId) -> Option<(u8, Option<u8>)> {
        self.identity()?;
        self.art.as_deref()?.command_kinds(CommandOrdinal(id.0))
    }
    pub fn command_selectors(
        &self,
        id: CatalogueCommandMetadataId,
    ) -> Option<CatalogueIconSelectors> {
        self.identity()?;
        self.art
            .as_deref()?
            .command_selectors(CommandOrdinal(id.0))
            .ok()
    }
    pub fn page_ready(
        &self,
        route: MenuRoute,
        model: &CataloguePage,
        rows: &[super::menu_navigation::MenuProviderRow],
    ) -> bool {
        self.qualify(route, model, rows).is_some()
    }
    /// Checks every page requirement by reference. Publishers call this for every page each frame.
    fn qualify(
        &self,
        route: MenuRoute,
        model: &CataloguePage,
        rows: &[super::menu_navigation::MenuProviderRow],
    ) -> Option<QualifiedArt<'_>> {
        if matches!(
            model.context,
            CataloguePageContext::WorldMagicCategories
                | CataloguePageContext::WorldAbilityCategories
        ) {
            return None;
        }
        let identity = self.identity()?;
        let art = self.art.as_deref()?;
        if !matches!(route, MenuRoute::Magic | MenuRoute::Abilities) {
            return None;
        }
        let profile = identity.appearance.body_profile;
        let owned = self.owned_bodies();
        let list = if model.phase != CataloguePhase::Categories && !owned {
            let style = list_body_style(model.phase);
            Some(art.body(CatalogueBody::List, Some(style), profile).ok()?)
        } else {
            None
        };
        let counter_lines = counter_lines(model);
        let owned_lettering = self.owned_lettering();
        let counter = if !counter_lines.is_empty() && !owned {
            Some(
                art.body(
                    CatalogueBody::Counter,
                    Some(CatalogueBodyStyle::Standard),
                    profile,
                )
                .ok()?,
            )
        } else {
            None
        };
        let images = self.images.as_deref()?;
        for element in [counter, list].into_iter().flatten() {
            if !element_present(element, images) {
                return None;
            }
        }
        let list_rows = model
            .sort
            .as_ref()
            .map_or(rows, |sort| sort.list_rows.as_slice());
        let mut icons = Vec::new();
        if model.phase != CataloguePhase::Categories {
            let selectors = model.icons.as_ref()?;
            for row in list_rows {
                let icon = match art.icon(*selectors.get(&row.id)?, identity.appearance.icon_option)
                {
                    Ok(icon) => icon,
                    // An icon in a material this client cannot draw leaves
                    // its row without an icon. The row and its page stay
                    // usable: Asylum has such an icon.
                    Err(crate::catalogue_art::CatalogueArtError::UnsupportedMaterial(_)) => {
                        continue
                    }
                    Err(_) => return None,
                };
                if !element_present(icon, images) {
                    return None;
                }
                icons.push((row.id, icon));
            }
        }
        if !rows.iter().all(|row| self.ordinary_line_ready(&row.help)) {
            return None;
        }
        if model.phase != CataloguePhase::Categories
            && !list_rows
                .iter()
                .all(|row| self.ordinary_line_ready(&row.label))
        {
            return None;
        }
        if !counter_lines.into_iter().enumerate().all(|(index, line)| {
            prepare_counter_line(art, images, line, index, owned_lettering).is_some()
        }) {
            return None;
        }
        Some(QualifiedArt {
            art,
            images,
            list,
            counter,
            icons,
        })
    }
    /// Prepares owned draw parts for the one projected page being painted.
    fn resolve(
        &self,
        route: MenuRoute,
        model: &CataloguePage,
        rows: &[super::menu_navigation::MenuProviderRow],
    ) -> Option<ResolvedArt> {
        let qualified = self.qualify(route, model, rows)?;
        let mut ordinary_rows = BTreeMap::new();
        if model.phase != CataloguePhase::Categories {
            for row in model
                .sort
                .as_ref()
                .map_or(rows, |sort| sort.list_rows.as_slice())
            {
                ordinary_rows.insert(row.id, self.ordinary_line(&row.label, 146.0)?);
            }
        }
        let counter_lines = counter_lines(model)
            .into_iter()
            .enumerate()
            .map(|(index, line)| {
                prepare_counter_line(
                    qualified.art,
                    qualified.images,
                    line,
                    index,
                    self.owned_lettering(),
                )
            })
            .collect::<Option<Vec<_>>>()?;
        Some(ResolvedArt {
            icons: qualified
                .icons
                .into_iter()
                .map(|(id, icon)| (id, icon.clone()))
                .collect(),
            counter: qualified.counter.cloned(),
            list: qualified.list.cloned(),
            list_style: (model.phase != CataloguePhase::Categories)
                .then(|| list_body_style(model.phase)),
            counter_lines,
            ordinary_rows,
        })
    }
}
fn element_present(element: &PreparedCatalogueElement, images: &Assets<Image>) -> bool {
    !element.parts().is_empty()
        && element
            .parts()
            .iter()
            .all(|part| images.contains(part.prepared.image.id()))
}
struct CounterLine {
    label: &'static str,
    value: String,
    glyph_qualified: bool,
}
pub(super) struct PositionedGlyph {
    pub(super) origin: Vec2,
    pub(super) element: PreparedCatalogueElement,
}
pub(super) enum OrdinaryLineArt {
    Glyphs(Vec<PositionedGlyph>),
    Compatibility,
}

fn prepare_ordinary_line(
    art: &CatalogueArt,
    images: &Assets<Image>,
    face: CatalogueOrdinaryFace,
    text: &str,
    width: f32,
) -> Option<OrdinaryLineArt> {
    // Unsupported alphabets retain native typography; missing supported glyphs do not trigger fallback.
    if !text
        .chars()
        .all(|character| (' '..='~').contains(&character))
    {
        return Some(OrdinaryLineArt::Compatibility);
    }
    let mut pen = 0.0;
    let mut glyphs = Vec::new();
    for character in text.chars() {
        let glyph = art.ordinary_glyph(Some(face), character).ok()?;
        if !element_present(glyph.element, images) {
            return None;
        }
        glyphs.push(PositionedGlyph {
            origin: Vec2::new(pen, 0.0),
            element: glyph.element.clone(),
        });
        pen += glyph.advance;
    }
    if !glyphs.is_empty() && glyph_bounds(&glyphs).max.x > width {
        return Some(OrdinaryLineArt::Compatibility);
    }
    Some(OrdinaryLineArt::Glyphs(glyphs))
}

enum CounterLineArt {
    Glyphs(Vec<PositionedGlyph>),
    Compatibility { label: &'static str, value: String },
}
fn glyph_bounds(draws: &[PositionedGlyph]) -> Rect {
    let mut bounds = Rect {
        min: Vec2::splat(f32::INFINITY),
        max: Vec2::splat(f32::NEG_INFINITY),
    };
    for draw in draws {
        bounds.min = bounds.min.min(draw.element.bounds().min + draw.origin);
        bounds.max = bounds.max.max(draw.element.bounds().max + draw.origin);
    }
    bounds
}
fn prepare_counter_line(
    art: &CatalogueArt,
    images: &Assets<Image>,
    line: CounterLine,
    index: usize,
    owned_lettering: bool,
) -> Option<CounterLineArt> {
    if !line.glyph_qualified || owned_lettering {
        return Some(CounterLineArt::Compatibility {
            label: line.label,
            value: line.value,
        });
    }
    let y = 8.0 + 18.0 * index as f32;
    let mut pen = 105.0;
    let mut values = Vec::new();
    for ch in line.value.chars().rev() {
        let glyph = art.glyph(ch).ok()?;
        if !element_present(glyph.element, images) {
            return None;
        }
        pen -= glyph.advance;
        values.push(PositionedGlyph {
            origin: Vec2::new(pen, y),
            element: glyph.element.clone(),
        });
    }
    pen = 5.0;
    let mut labels = Vec::new();
    for ch in line.label.chars() {
        let glyph = art.glyph(ch).ok()?;
        if !element_present(glyph.element, images) {
            return None;
        }
        labels.push(PositionedGlyph {
            origin: Vec2::new(pen, y),
            element: glyph.element.clone(),
        });
        pen += glyph.advance;
    }
    let value_bounds = glyph_bounds(&values);
    let label_bounds = glyph_bounds(&labels);
    let fits = value_bounds.min.cmpge(Vec2::ZERO).all()
        && value_bounds
            .max
            .cmple(Vec2::new(COUNTER_PANE_WIDTH, COUNTER_PANE_HEIGHT))
            .all()
        && label_bounds.min.cmpge(Vec2::ZERO).all()
        && label_bounds
            .max
            .cmple(Vec2::new(COUNTER_PANE_WIDTH, COUNTER_PANE_HEIGHT))
            .all()
        && label_bounds.max.x <= value_bounds.min.x;
    if !fits {
        return Some(CounterLineArt::Compatibility {
            label: line.label,
            value: line.value,
        });
    }
    values.extend(labels);
    Some(CounterLineArt::Glyphs(values))
}

struct ResolvedArt {
    icons: BTreeMap<super::menu_navigation::MenuRowId, PreparedCatalogueElement>,
    counter: Option<PreparedCatalogueElement>,
    list: Option<PreparedCatalogueElement>,
    /// Focus style of the list body; used when the owned chrome draws it.
    list_style: Option<CatalogueBodyStyle>,
    counter_lines: Vec<CounterLineArt>,
    ordinary_rows: BTreeMap<super::menu_navigation::MenuRowId, OrdinaryLineArt>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MagicCategory {
    White,
    Black,
    Songs,
    Ninjutsu,
    Summoning,
    Blue,
    Geomancy,
    Trust,
}
impl MagicCategory {
    pub const ALL: [Self; 8] = [
        Self::White,
        Self::Black,
        Self::Songs,
        Self::Ninjutsu,
        Self::Summoning,
        Self::Blue,
        Self::Geomancy,
        Self::Trust,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::White => "White Magic",
            Self::Black => "Black Magic",
            Self::Songs => "Songs",
            Self::Ninjutsu => "Ninjutsu",
            Self::Summoning => "Summoning",
            Self::Blue => "Blue Magic",
            Self::Geomancy => "Geomancy",
            Self::Trust => "Trust",
        }
    }
    pub fn discriminator(self) -> u8 {
        match self {
            Self::White => 1,
            Self::Black => 2,
            Self::Songs => 5,
            Self::Ninjutsu => 4,
            Self::Summoning => 3,
            Self::Blue => 6,
            Self::Geomancy => 7,
            Self::Trust => 8,
        }
    }
    pub fn page(self) -> MenuPageId {
        MenuPageId(u64::from(self.discriminator()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilityCategory {
    Traits,
    Job,
    Weapon,
    Ranged,
    Mount,
    Pet,
}
impl AbilityCategory {
    pub const ALL: [Self; 6] = [
        Self::Traits,
        Self::Job,
        Self::Weapon,
        Self::Ranged,
        Self::Mount,
        Self::Pet,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Traits => "Job Traits",
            Self::Job => "Job Abil.",
            Self::Weapon => "Weapon Skl.",
            Self::Ranged => "Ranged Atk.",
            Self::Mount => "Mount",
            Self::Pet => "Pet Command",
        }
    }
    pub fn page(self) -> MenuPageId {
        MenuPageId(self as u64 + 1)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// Options surfaces. Shared navigation owns focus and input dispatch.
pub enum CatalogueOptions {
    #[default]
    None,
    AutoManual,
    /// Blue Magic: Auto, Manual and the Set Spells editor.
    AutoManualSetSpells,
    Manual,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogueCounter {
    Magic {
        cost: Option<u16>,
        next: Option<u16>,
    },
    Next(u32),
    /// Charges ready, drawn above the Next row of a charge ability.
    Charge(u8),
    Tp(u32),
}
/// Native interaction phase. The presenter applies qualified style mappings without inferring permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CataloguePhase {
    Categories,
    Browse,
    SortOptions,
    SortConfirmation,
    ManualSource,
    ManualDestination,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CataloguePageContext {
    #[default]
    Ordinary,
    WorldMagicCategories,
    WorldAbilityCategories,
    WorldMagicList,
    WorldTrustList,
}

impl CataloguePageContext {
    pub fn category_rect(
        self,
        chat: super::catalogue_layout::CatalogueChatGeometry,
    ) -> Option<Rect> {
        if !chat.viewport.is_finite()
            || !chat.viewport.cmpgt(Vec2::ZERO).all()
            || !chat.collapsed_bottom.is_finite()
            || chat.exposed_top.is_some_and(|top| !top.is_finite())
        {
            return None;
        }
        let (x, height) = match self {
            Self::WorldMagicCategories => (128.0, 120.0),
            Self::WorldAbilityCategories => (16.0, 90.0),
            _ => return None,
        };
        let bottom = chat.exposed_top.unwrap_or(chat.collapsed_bottom);
        Some(Rect::from_corners(
            Vec2::new(x, bottom - height),
            Vec2::new(x + 112.0, bottom),
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CataloguePage {
    pub context: CataloguePageContext,
    pub phase: CataloguePhase,
    pub sort: Option<CatalogueSortView>,
    pub manual_picked: Option<super::menu_navigation::MenuRowId>,
    pub sort_hint: Option<String>,
    /// Qualified binding uses the authored +:Sort hint; other bindings retain native text compatibility.
    pub authored_options: bool,
    pub empty: String,
    pub dim: Vec<bool>,
    /// None leaves icon mapping unknown. Present entries use stable underlying list rows during sorting.
    pub icons: Option<BTreeMap<super::menu_navigation::MenuRowId, CatalogueIconSelectors>>,
    pub options: CatalogueOptions,
    pub counters: Vec<CatalogueCounter>,
    pub retain_categories: bool,
}

impl CataloguePage {
    pub fn new(phase: CataloguePhase) -> Self {
        Self {
            context: CataloguePageContext::Ordinary,
            phase,
            sort: None,
            manual_picked: None,
            sort_hint: None,
            authored_options: false,
            empty: String::new(),
            dim: Vec::new(),
            icons: None,
            options: CatalogueOptions::None,
            counters: Vec::new(),
            retain_categories: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogueSortView {
    pub list_rows: Vec<super::menu_navigation::MenuProviderRow>,
    pub list_cursor: usize,
    pub controls: Vec<super::menu_navigation::MenuProviderRow>,
    pub control_cursor: usize,
    pub confirmation: bool,
}
#[derive(Message, Clone, Copy, Debug)]
pub struct CatalogueSortRequested {
    pub projection: super::menu_navigation::MenuProjectionKey,
    pub cancel: bool,
}
/// Feature projections and painting data share their source lifetime; existing asset providers retain ownership.
#[derive(Resource, Default)]
pub struct CatalogueModels {
    pub magic: BTreeMap<MenuPageId, CataloguePage>,
    pub abilities: BTreeMap<MenuPageId, CataloguePage>,
}
impl CatalogueModels {
    pub fn page(&self, route: MenuRoute, page: MenuPageId) -> Option<&CataloguePage> {
        match route {
            MenuRoute::Magic => self.magic.get(&page),
            MenuRoute::Abilities => self.abilities.get(&page),
            _ => None,
        }
    }
}
#[derive(Resource, Default)]
pub struct CataloguePresentationAvailable {
    pub magic: bool,
    pub abilities: bool,
}
/// Host cursor frames are complete. The panel gate separately validates declared stock-image GPU dependencies.
#[derive(Resource, Default)]
pub struct CatalogueCursorReady(pub bool);
#[derive(Resource, Default)]
pub(super) struct CursorArt {
    /// `Owned` draws the vector hand and loads no installed frames.
    pub(super) provider: super::HudCursorArt,
    source: Option<Arc<DatRoot>>,
    pub(super) epoch: u64,
    pub(super) frames: Option<Vec<Vec<UiElementQuad>>>,
}

pub struct MagicMenuPresentationPlugin;
pub struct AbilityMenuPresentationPlugin;
struct CataloguePresentationCorePlugin;
pub(super) fn install_core(app: &mut App) {
    if !app.is_plugin_added::<CataloguePresentationCorePlugin>() {
        app.add_plugins(CataloguePresentationCorePlugin);
    }
}
impl Plugin for MagicMenuPresentationPlugin {
    fn build(&self, app: &mut App) {
        install_core(app);
        app.world_mut()
            .resource_mut::<CataloguePresentationAvailable>()
            .magic = true;
    }
}
impl Plugin for AbilityMenuPresentationPlugin {
    fn build(&self, app: &mut App) {
        install_core(app);
        app.world_mut()
            .resource_mut::<CataloguePresentationAvailable>()
            .abilities = true;
    }
}
impl Plugin for CataloguePresentationCorePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<CatalogueLayoutPlugin>() {
            app.add_plugins(CatalogueLayoutPlugin);
        }
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.init_resource::<CatalogueModels>()
            .init_resource::<CataloguePresentationAvailable>()
            .init_resource::<CursorArt>()
            .init_resource::<CatalogueCursorReady>()
            .add_message::<PointerPress>()
            .add_message::<MenuProviderHovered>()
            .add_message::<MenuRowActivated>()
            .add_message::<CatalogueSortRequested>()
            .add_systems(Update, load_cursor.before(MenuNavigationSet::Providers))
            .add_systems(Update, pointer_intents.in_set(MenuNavigationSet::Pointer))
            .add_systems(
                Update,
                paint
                    .after(MenuNavigationSet::Presentation)
                    .before(MenuListSet)
                    .before(chrome::apply_panel_chrome),
            );
    }
}
fn load_cursor(
    selection: Option<Res<super::HudCursorArt>>,
    root: Option<Res<UiElementDatRoot>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    images: Option<ResMut<Assets<Image>>>,
    mut art: ResMut<CursorArt>,
    mut ready: ResMut<CatalogueCursorReady>,
) {
    let selection = selection.as_deref().copied().unwrap_or_default();
    if art.provider != selection {
        art.provider = selection;
        art.source = None;
        art.frames = None;
        art.epoch = art
            .epoch
            .checked_add(1)
            .expect("catalogue cursor epoch exhausted");
    }
    if selection == super::HudCursorArt::Owned {
        // The vector hand needs no installed art, so readiness ignores the DAT source.
        ready.0 = true;
        return;
    }
    let source = root.as_ref().and_then(|root| root.0.as_ref());
    let same = match (&art.source, source) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    };
    if !same {
        art.source = source.cloned();
        art.frames = None;
        art.epoch = art
            .epoch
            .checked_add(1)
            .expect("catalogue cursor epoch exhausted");
    }
    let providers_present = atlas.is_some() && images.is_some() && source.is_some();
    let mut images = images;
    if art.frames.is_none() {
        if let (Some(mut atlas), Some(root), Some(images)) =
            (atlas, root.as_deref(), images.as_deref_mut())
        {
            art.frames = (0..list_view::POINTER_FRAMES)
                .map(|i| atlas.ensure_element(list_view::POINTER_SIDE, i, root, images))
                .collect::<Option<Vec<_>>>()
                .filter(|frames| {
                    frames.iter().all(|quads| {
                        pointer_first_corner(quads).is_some() && quads.iter().all(|q| !q.additive)
                    })
                });
        }
    }
    ready.0 = providers_present
        && art.frames.as_ref().is_some_and(|frames| {
            images.as_deref().is_some_and(|images| {
                frames
                    .iter()
                    .flatten()
                    .all(|q| images.contains(q.image.id()))
            })
        });
}

fn catalogue_surface_node() -> Node {
    Node {
        display: Display::Grid,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        grid_template_columns: vec![GridTrack::flex(1.0)],
        grid_template_rows: vec![GridTrack::flex(1.0)],
        ..default()
    }
}

fn right_menu_column() -> Node {
    Node {
        grid_row: GridPlacement::start(1),
        grid_column: GridPlacement::start(1),
        align_self: AlignSelf::Start,
        justify_self: JustifySelf::End,
        width: style::space::PANEL_WIDTH.val(),
        flex_direction: FlexDirection::Column,
        margin: UiRect {
            right: style::space::PANEL_COLUMN_RIGHT.val(),
            top: style::space::BELOW_TOP_ROW.val(),
            ..default()
        },
        ..default()
    }
}

fn content_panel_node(top: f32) -> Node {
    Node {
        grid_row: GridPlacement::start(1),
        grid_column: GridPlacement::start(1),
        align_self: AlignSelf::Start,
        justify_self: JustifySelf::Start,
        margin: UiRect {
            left: style::space::MARGIN.val(),
            top: pt(top),
            ..default()
        },
        width: style::Length::points(CATALOGUE_WIDTH).val(),
        height: style::Length::points(CATALOGUE_HEIGHT).val(),
        ..default()
    }
}

/// The owned panel body for the list and counter windows: the shared menu
/// chrome, focused while the list has focus. The panel keeps its own layout node.
fn owned_body_chrome(focused: bool) -> impl Bundle {
    let (_, fill, border) = if focused {
        chrome::menu_frame()
    } else {
        chrome::unfocused_menu_frame()
    };
    (fill, border)
}

fn counter_panel_node(self_top: f32) -> Node {
    Node {
        grid_row: GridPlacement::start(1),
        grid_column: GridPlacement::start(1),
        align_self: AlignSelf::Start,
        justify_self: JustifySelf::End,
        margin: UiRect {
            right: style::space::PANEL_COLUMN_RIGHT.val(),
            top: pt(self_top - COUNTER_PANE_HEIGHT - style::space::GUTTER.pt()),
            ..default()
        },
        width: style::Length::points(COUNTER_PANE_WIDTH).val(),
        height: style::Length::points(COUNTER_PANE_HEIGHT).val(),
        ..default()
    }
}

#[derive(Component)]
struct Surface {
    key: MenuProjectionKey,
    cursor: usize,
    anchor: u64,
    art: u64,
    prepared_art: CatalogueArtIdentity,
    page: CataloguePage,
    self_top: Option<f32>,
    category: Option<(MenuProjectionKey, MenuList)>,
}
#[derive(Component)]
#[require(Hovered)]
pub(super) struct Row {
    pub(super) sort: bool,
    pub(super) inactive: bool,
    pub(super) slot: usize,
    pub(super) selection: MenuRowSelection,
}
#[derive(Component)]
pub(super) struct CursorFrame(pub(super) usize);
fn text(
    parent: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    left: f32,
    top: f32,
    width: f32,
    color: Color,
) {
    parent
        .spawn(Node {
            margin: UiRect {
                left: pt(left),
                top: pt(top),
                ..default()
            },
            width: pt(width),
            height: pt(18.0),
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Text::new(label),
                style::text_font(14.0),
                style::text_outline(),
                TextColor(color),
                TextLayout {
                    linebreak: bevy::text::LineBreak::NoWrap,
                    ..default()
                },
            ));
        });
}

pub(super) fn spawn_prepared(
    parent: &mut ChildSpawnerCommands,
    element: &PreparedCatalogueElement,
    origin: Vec2,
    tint: u32,
    required: &mut Vec<Entity>,
) {
    for part in element.parts() {
        let rect = part.prepared.rect;
        let mut entity = parent.spawn((
            Pickable::IGNORE,
            Visibility::Inherited,
            Node {
                position_type: PositionType::Absolute,
                left: pt(origin.x + rect.min.x),
                top: pt(origin.y + rect.min.y),
                width: pt(rect.width()),
                height: pt(rect.height()),
                ..default()
            },
            UiTransform {
                rotation: part.prepared.rotation,
                ..default()
            },
            ByteSpaceUiQuad {
                prepared: part.prepared.clone(),
                tint_argb: tint,
                blend: part.blend,
            },
        ));
        if let Some(test) = part.alpha_test {
            entity.insert(test);
        }
        required.push(entity.id());
    }
}

pub(super) fn pointer_first_corner(quads: &[UiElementQuad]) -> Option<Vec2> {
    let quad = quads.first()?;
    let center = quad.rect.center();
    let corner = center + quad.rotation * (quad.rect.min - center);
    corner.is_finite().then_some(corner)
}
pub(super) fn spawn_cursor_frames(
    parent: &mut ChildSpawnerCommands,
    art: &CursorArt,
    target_first_corner: Vec2,
    subtrees: &mut Vec<Entity>,
) {
    if art.provider == super::HudCursorArt::Owned {
        // The installed hand spans 32 points left of its tip; the owned hand ends just short of it.
        use style::Length;
        parent
            .spawn(Node {
                position_type: PositionType::Absolute,
                left: Length::points(target_first_corner.x + 6.0).val(),
                top: Length::points(target_first_corner.y + 2.0).val(),
                width: Length::points(24.0).val(),
                height: Length::points(14.0).val(),
                ..default()
            })
            .with_children(super::menu_cell_art::spawn_owned_pointer_graphic);
        return;
    }
    let frames = art.frames.as_ref().expect("ready cursor");
    for (index, quads) in frames.iter().enumerate() {
        // Cursor assets have negative local offsets. Callers supply the final first corner under the layout parent.
        let origin =
            target_first_corner - pointer_first_corner(quads).expect("qualified cursor geometry");
        let frame = parent
            .spawn((
                CursorFrame(index),
                if index == 0 {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                Node {
                    position_type: PositionType::Absolute,
                    left: pt(origin.x),
                    top: pt(origin.y),
                    ..default()
                },
            ))
            .with_children(|frame| spawn_element_quads(frame, quads.clone(), None))
            .id();
        subtrees.push(frame);
    }
}

const CATALOGUE_ICON_TINT: u32 = 0x80808080;
fn active_row_offset(phase: CataloguePhase, selected: bool) -> Vec2 {
    if selected
        && matches!(
            phase,
            CataloguePhase::Browse
                | CataloguePhase::ManualSource
                | CataloguePhase::ManualDestination
        )
    {
        Vec2::splat(-1.0)
    } else {
        Vec2::ZERO
    }
}
fn row_content_plane() -> Node {
    Node {
        width: Val::Percent(100.0),
        height: menu_list::ROW_HEIGHT.val(),
        ..default()
    }
}

const COUNTER_PANE_WIDTH: f32 = 112.0;
const COUNTER_CONTENT_WIDTH: f32 = 100.0;
const COUNTER_PANE_HEIGHT: f32 = 42.0;
const COUNTER_CELL_GAP: f32 = 6.0;
const COUNTER_FONT_SIZE: f32 = 11.0;
/// Rows of a catalogue list in one view; the reference spell lists show 12.
const LIST_PAGE_ROWS: usize = 12;

fn counter_font_size(label: &str, value: &str) -> f32 {
    let label_width = crate::ui_font::text_width_px(label, COUNTER_FONT_SIZE);
    let value_width = COUNTER_CONTENT_WIDTH - label_width - COUNTER_CELL_GAP;
    crate::ui_font::fit_mono_font_size(value, COUNTER_FONT_SIZE, 1.0, value_width)
}
#[derive(Component)]
struct CounterLabel;
#[derive(Component)]
struct CounterValue;
fn counter_lines(model: &CataloguePage) -> Vec<CounterLine> {
    model
        .counters
        .iter()
        .flat_map(|counter| match counter {
            CatalogueCounter::Magic { cost, next } => vec![
                CounterLine {
                    label: "MP Cost",
                    value: cost.map_or("--".into(), |value| value.to_string()),
                    glyph_qualified: cost.is_some(),
                },
                CounterLine {
                    label: "Next",
                    value: next.map_or("--:--".into(), |value| {
                        format!("{}:{:02}", value / 60, value % 60)
                    }),
                    glyph_qualified: next.is_some(),
                },
            ],
            CatalogueCounter::Next(value) => vec![CounterLine {
                label: "Next",
                value: format!("{}:{:02}", value / 60, value % 60),
                glyph_qualified: true,
            }],
            CatalogueCounter::Charge(value) => vec![CounterLine {
                label: "Charge",
                value: value.to_string(),
                glyph_qualified: false,
            }],
            CatalogueCounter::Tp(value) => vec![CounterLine {
                label: "TP",
                value: value.to_string(),
                glyph_qualified: false,
            }],
        })
        .collect()
}
// Unsupported roles, unavailable values and oversized layouts retain the native text-fit compatibility path.
fn counter_row(parent: &mut ChildSpawnerCommands, label: &str, value: &str) {
    let font_size = counter_font_size(label, value);
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            height: menu_list::ROW_HEIGHT.val(),
            flex_shrink: 0.0,
            column_gap: menu_list::ROW_END.val(),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                CounterLabel,
                super::typography::CatalogueItalic,
                Text::new(label),
                style::text_font(font_size),
                style::text_outline(),
                TextColor(Color::WHITE),
                TextLayout {
                    justify: Justify::Left,
                    linebreak: bevy::text::LineBreak::NoWrap,
                },
            ));
            row.spawn(Node {
                flex_grow: 1.0,
                justify_content: JustifyContent::FlexEnd,
                ..default()
            })
            .with_children(|cell| {
                cell.spawn((
                    CounterValue,
                    super::typography::CatalogueItalic,
                    Text::new(value),
                    style::text_font(font_size),
                    style::text_outline(),
                    TextColor(Color::WHITE),
                    TextLayout {
                        justify: Justify::Right,
                        linebreak: bevy::text::LineBreak::NoWrap,
                    },
                ));
            });
        });
}
fn category_list(
    rows: &[super::menu_navigation::MenuProviderRow],
    cursor: usize,
    focused: bool,
) -> MenuList {
    MenuList {
        rows: rows
            .iter()
            .map(|row| MenuListRow {
                enabled: row.enabled,
                ..MenuListRow::new(&row.label)
            })
            .collect(),
        cursor: (!rows.is_empty()).then_some(cursor),
        focused,
        ..default()
    }
}

fn selected_color() -> Color {
    Color::srgb_u8(255, 96, 128)
}
fn row_color(selected: bool, dim: bool) -> Color {
    if selected {
        selected_color()
    } else if dim {
        Color::srgb_u8(128, 128, 128)
    } else {
        Color::WHITE
    }
}

pub const MANUAL_MOVING_TEXT_ARGB: u32 = 0x80804020;
fn ordinary_row_tint(selected: bool, dim: bool, moving: bool) -> u32 {
    if moving {
        MANUAL_MOVING_TEXT_ARGB
    } else if selected {
        0x80803040
    } else if dim {
        0x80404040
    } else {
        0x80808080
    }
}
fn spell_row_color(selected: bool, dim: bool, manual_moving: bool) -> Color {
    let status = row_color(selected, dim);
    if manual_moving {
        let channel = |shift: u32| (((MANUAL_MOVING_TEXT_ARGB >> shift) & 255) * 2).min(255) as u8;
        Color::srgb_u8(channel(16), channel(8), channel(0))
    } else {
        status
    }
}

// Party A owns the local actor's window. Geometry is completed physical layout.
// The result is the top of the title, which stands above the frame.
fn self_window_top(
    node: &Node,
    computed: &ComputedNode,
    transform: &UiGlobalTransform,
    visibility: &Visibility,
    inherited: &InheritedVisibility,
) -> Option<f32> {
    if node.display == Display::None || *visibility == Visibility::Hidden || !inherited.get() {
        return None;
    }
    let scale = computed.inverse_scale_factor();
    let size = computed.size();
    let center = transform.translation;
    if !scale.is_finite()
        || scale <= 0.0
        || !size.is_finite()
        || !size.cmpgt(Vec2::ZERO).all()
        || !center.is_finite()
    {
        return None;
    }
    let top = (center.y - size.y * 0.5) * scale - style::space::TITLE_PROTRUSION.pt();
    top.is_finite().then_some(top)
}

#[allow(clippy::too_many_arguments)]
fn paint(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    models: Res<CatalogueModels>,
    providers: Option<Res<super::menu_navigation::MenuProviders>>,
    anchor: Res<CatalogueChatAnchor>,
    ready: Res<CatalogueCursorReady>,
    art: Res<CursorArt>,
    prepared_art: CatalogueArtAccess,
    time: Option<Res<Time>>,
    surfaces: Query<(Entity, &Surface)>,
    mut frames: Query<(&CursorFrame, &mut Visibility)>,
    self_panels: Query<
        (
            &super::party_frame::PartyFrameRoot,
            &Node,
            &ComputedNode,
            &UiGlobalTransform,
            &Visibility,
            &InheritedVisibility,
        ),
        (Without<CataloguePanel>, Without<CursorFrame>),
    >,
    target_panels: Query<
        (
            &Node,
            &ComputedNode,
            &UiGlobalTransform,
            &Visibility,
            &InheritedVisibility,
        ),
        (
            With<super::target_panel::TargetPanel>,
            Without<CataloguePanel>,
            Without<CursorFrame>,
        ),
    >,
) {
    let active = mode.as_deref().and_then(|mode| {
        let InputMode::Menu(stack) = mode else {
            return None;
        };
        let level = stack.current()?;
        let MenuKind::Provided { route, page } = level.kind else {
            return None;
        };
        if !matches!(route, MenuRoute::Magic | MenuRoute::Abilities) {
            return None;
        }
        let projection = dynamic.as_ref()?.provider_projection(level.kind)?;
        let model = models.page(route, page)?.clone();
        Some((stack, route, page, level.cursor, projection, model))
    });
    let Some((stack, route, page, cursor, projection, model)) =
        active.filter(|_| ready.0 && anchor.geometry.is_some())
    else {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let mut projection = projection.clone();
    let mut cursor = cursor;
    if let Some(sort) = &model.sort {
        projection.rows = sort.list_rows.clone();
        cursor = sort.list_cursor;
    }
    let Some(resolved) = prepared_art.resolve(route, &model, &projection.rows) else {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let prepared_identity = prepared_art.identity().expect("resolved art");
    let geometry = anchor.geometry.expect("qualified anchor");
    let self_top = if model.counters.is_empty() {
        None
    } else {
        let mut candidates = self_panels.iter().filter_map(
            |(root, node, computed, transform, visibility, inherited)| {
                if root.party_no != 0 {
                    return None;
                }
                self_window_top(node, computed, transform, visibility, inherited)
            },
        );
        let first = candidates.next();
        let own = if candidates.next().is_some() {
            None
        } else {
            first
        };
        // The counters stack above the Target window while one is shown.
        let target = target_panels
            .iter()
            .filter_map(|(node, computed, transform, visibility, inherited)| {
                self_window_top(node, computed, transform, visibility, inherited)
            })
            .reduce(f32::min);
        match (own, target) {
            (Some(own), Some(target)) => Some(own.min(target)),
            (own, _) => own,
        }
    };
    let root_cursor = stack
        .levels
        .iter()
        .find(|l| {
            l.kind
                == MenuKind::Provided {
                    route,
                    page: MenuPageId::ROOT,
                }
        })
        .map_or(0, |l| l.cursor);
    let category = (model.phase == CataloguePhase::Categories || model.retain_categories)
        .then(|| providers.as_ref()?.projection(route, MenuPageId::ROOT))
        .flatten()
        .map(|root| {
            (
                root.key,
                category_list(
                    &root.rows,
                    if page == MenuPageId::ROOT {
                        cursor
                    } else {
                        root_cursor
                    },
                    page == MenuPageId::ROOT,
                ),
            )
        });
    let unchanged = surfaces.iter().any(|(_, s)| {
        s.key == projection.key
            && s.cursor == cursor
            && s.anchor == anchor.revision
            && s.art == art.epoch
            && s.prepared_art == prepared_identity
            && s.page == model
            && s.self_top == self_top
            && s.category == category
    });
    if unchanged {
        let index = time.map_or(0, |t| {
            (t.elapsed_secs() / list_view::POINTER_FRAME_SECS) as usize % list_view::POINTER_FRAMES
        });
        for (frame, mut visibility) in &mut frames {
            *visibility = if frame.0 == index {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    let key = projection.key;
    let mut required = Vec::new();
    let mut cursor_subtrees = Vec::new();
    let mut surface_entity = commands.spawn((
        crate::components::InGameEntity,
        Pickable::IGNORE,
        Surface {
            key,
            cursor,
            anchor: anchor.revision,
            art: art.epoch,
            prepared_art: prepared_identity,
            page: model.clone(),
            self_top,
            category: category.clone(),
        },
        HudPlace::at(HudRegion::Window),
        catalogue_surface_node(),
        GlobalZIndex(style::WINDOW_Z),
    ));
    surface_entity.with_children(|surface| {
        if let Some(root) = providers
            .as_ref()
            .and_then(|p| p.projection(route, MenuPageId::ROOT))
            .filter(|_| model.phase == CataloguePhase::Categories || model.retain_categories)
        {
            let focused = page == MenuPageId::ROOT;
            categories::spawn(
                surface,
                route,
                root,
                if focused { cursor } else { root_cursor },
                focused,
            );
        }
        if page != MenuPageId::ROOT {
            let mut node = content_panel_node(geometry.top());
            if resolved.list.is_none() {
                node.border = UiRect::all(style::space::PANEL_COLUMN_GAP.val());
            }
            let mut panel = surface.spawn((CataloguePanel, node));
            if resolved.list.is_none() {
                panel.insert(owned_body_chrome(
                    resolved.list_style == Some(CatalogueBodyStyle::Highlighted),
                ));
            }
            panel.with_children(|panel| {
                if let Some(list) = &resolved.list {
                    spawn_prepared(panel, list, Vec2::ZERO, 0x80808080, &mut required);
                }
                if projection.rows.is_empty() {
                    panel.spawn((
                        Text::new(model.empty.clone()),
                        style::text_font(13.0),
                        style::text_outline(),
                        TextColor(Color::WHITE),
                        Node {
                            margin: UiRect {
                                left: menu_list::FRAME_PADDING.times(2.0).val(),
                                right: menu_list::FRAME_PADDING.times(2.0).val(),
                                top: menu_list::ROW_HEIGHT.val(),
                                ..default()
                            },
                            ..default()
                        },
                    ));
                } else {
                    let start = cursor.saturating_sub(LIST_PAGE_ROWS - 1);
                    if let Some((top, height)) = super::list_view::thumb_geometry_for(
                        start,
                        projection.rows.len(),
                        LIST_PAGE_ROWS,
                    ) {
                        panel
                            .spawn(super::list_view::scrollbar_dock())
                            .with_children(|dock| {
                                dock.spawn((
                                    Pickable::IGNORE,
                                    Node {
                                        width: super::list_view::scrollbar_track_width(),
                                        align_self: AlignSelf::Stretch,
                                        ..default()
                                    },
                                    BackgroundColor(crate::hud::item_ui::theme::CELL_BG),
                                ))
                                .with_children(|track| {
                                    track.spawn((
                                        Pickable::IGNORE,
                                        Node {
                                            position_type: PositionType::Absolute,
                                            left: Val::ZERO,
                                            width: Val::Percent(100.0),
                                            top: Val::Percent(top * 100.0),
                                            height: Val::Percent(height * 100.0),
                                            ..default()
                                        },
                                        BackgroundColor(crate::hud::item_ui::theme::FRAME_EDGE),
                                    ));
                                });
                            });
                    }
                    panel
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::top(menu_list::FRAME_PADDING.val()),
                            ..default()
                        })
                        .with_children(|rows| {
                            for (slot, row) in projection
                                .rows
                                .iter()
                                .enumerate()
                                .skip(start)
                                .take(LIST_PAGE_ROWS)
                            {
                                rows.spawn((
                                    Button,
                                    Row {
                                        sort: false,
                                        inactive: model.sort.is_some(),
                                        slot,
                                        selection: MenuRowSelection {
                                            projection: key,
                                            row: row.id,
                                        },
                                    },
                                    Node {
                                        width: Val::Percent(100.0),
                                        height: menu_list::ROW_HEIGHT.val(),
                                        flex_shrink: 0.0,
                                        ..default()
                                    },
                                ))
                                .with_children(|r| {
                                    let offset = active_row_offset(model.phase, slot == cursor);
                                    r.spawn((Pickable::IGNORE, row_content_plane()))
                                        .with_children(|content| {
                                            match resolved.ordinary_rows.get(&row.id) {
                                                Some(OrdinaryLineArt::Glyphs(glyphs)) => {
                                                    let tint = ordinary_row_tint(
                                                        slot == cursor,
                                                        model
                                                            .dim
                                                            .get(slot)
                                                            .copied()
                                                            .unwrap_or(false),
                                                        model.manual_picked == Some(row.id),
                                                    );
                                                    for glyph in glyphs {
                                                        spawn_prepared(
                                                            content,
                                                            &glyph.element,
                                                            Vec2::new(34.0, 0.0)
                                                                + offset
                                                                + glyph.origin,
                                                            tint,
                                                            &mut required,
                                                        );
                                                    }
                                                }
                                                _ => text(
                                                    content,
                                                    row.label.clone(),
                                                    34.0 + offset.x,
                                                    offset.y,
                                                    146.0,
                                                    spell_row_color(
                                                        slot == cursor,
                                                        model
                                                            .dim
                                                            .get(slot)
                                                            .copied()
                                                            .unwrap_or(false),
                                                        model.manual_picked == Some(row.id),
                                                    ),
                                                ),
                                            }
                                            if let Some(icon) = resolved.icons.get(&row.id) {
                                                spawn_prepared(
                                                    content,
                                                    icon,
                                                    Vec2::new(16.0, 0.0) + offset,
                                                    CATALOGUE_ICON_TINT,
                                                    &mut required,
                                                );
                                            }
                                        });
                                    if slot == cursor
                                        && matches!(
                                            model.phase,
                                            CataloguePhase::Browse
                                                | CataloguePhase::ManualSource
                                                | CataloguePhase::ManualDestination
                                        )
                                    {
                                        spawn_cursor_frames(
                                            r,
                                            &art,
                                            Vec2::new(-16.0, -2.0),
                                            &mut cursor_subtrees,
                                        );
                                    }
                                });
                            }
                        });
                }
            });
            controls::spawn_controls(surface, route, key, &model);
            if let Some(self_top) = self_top {
                let lines = &resolved.counter_lines;
                if !lines.is_empty() {
                    let mut node = counter_panel_node(self_top);
                    if resolved.counter.is_none() {
                        node.border = UiRect::all(style::space::PANEL_COLUMN_GAP.val());
                    }
                    let mut panel = surface.spawn((CataloguePanel, node));
                    if resolved.counter.is_none() {
                        panel.insert(owned_body_chrome(false));
                    }
                    panel.with_children(|panel| {
                        if let Some(counter) = &resolved.counter {
                            spawn_prepared(panel, counter, Vec2::ZERO, 0x80808080, &mut required);
                        }
                        for line in lines {
                            if let CounterLineArt::Glyphs(glyphs) = line {
                                for glyph in glyphs {
                                    spawn_prepared(
                                        panel,
                                        &glyph.element,
                                        glyph.origin,
                                        0x80808080,
                                        &mut required,
                                    );
                                }
                            }
                        }
                        panel
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: style::space::GUTTER.val(),
                                padding: UiRect {
                                    left: menu_list::FRAME_PADDING.val(),
                                    right: menu_list::FRAME_PADDING.val(),
                                    top: menu_list::FRAME_PADDING.times(2.0).val(),
                                    ..default()
                                },
                                ..default()
                            })
                            .with_children(|rows| {
                                for line in lines {
                                    match line {
                                        CounterLineArt::Glyphs(_) => {
                                            rows.spawn(Node {
                                                height: menu_list::ROW_HEIGHT.val(),
                                                flex_shrink: 0.0,
                                                ..default()
                                            });
                                        }
                                        CounterLineArt::Compatibility { label, value } => {
                                            counter_row(rows, label, value);
                                        }
                                    }
                                }
                            });
                    });
                }
            }
        }
    });
    surface_entity.insert(CataloguePanelRequest {
        required_quads: required,
    });
    if !cursor_subtrees.is_empty() {
        surface_entity.insert(CataloguePanelImageDependencies {
            subtrees: cursor_subtrees,
        });
    }
}
fn pointer_intents(
    mut presses: MessageReader<PointerPress>,
    mode: Option<Res<InputMode>>,
    rows: Query<&Row>,
    hovered: Query<(&Row, &Hovered), Changed<Hovered>>,
    parents: Query<&ChildOf>,
    mut hover: MessageWriter<MenuProviderHovered>,
    mut activate: MessageWriter<MenuRowActivated>,
    mut sort: MessageWriter<CatalogueSortRequested>,
) {
    let active = mode.as_deref().and_then(|mode| {
        if let InputMode::Menu(stack) = mode {
            stack.current().map(|l| l.kind)
        } else {
            None
        }
    });
    let valid = |row: &Row| {
        !row.inactive
            && active
                == Some(MenuKind::Provided {
                    route: row.selection.projection.route,
                    page: row.selection.projection.page,
                })
    };
    for (row, state) in &hovered {
        if state.0 && !row.sort && valid(row) {
            hover.write(MenuProviderHovered(row.selection));
        }
    }
    for row in super::primary_pressed_rows(&mut presses, &rows, &parents) {
        if valid(row) {
            if row.sort {
                sort.write(CatalogueSortRequested {
                    projection: row.selection.projection,
                    cancel: false,
                });
                continue;
            }
            activate.write(MenuRowActivated {
                slot: row.slot,
                provider: Some(row.selection),
            });
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
