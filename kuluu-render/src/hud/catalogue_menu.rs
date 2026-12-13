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
            top: Val::Px(top),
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
            top: Val::Px(self_top - COUNTER_PANE_HEIGHT - style::space::GUTTER.pt()),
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
                left: Val::Px(left),
                top: Val::Px(top),
                ..default()
            },
            width: Val::Px(width),
            height: Val::Px(18.0),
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
                left: Val::Px(origin.x + rect.min.x),
                top: Val::Px(origin.y + rect.min.y),
                width: Val::Px(rect.width()),
                height: Val::Px(rect.height()),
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
                    left: Val::Px(origin.x),
                    top: Val::Px(origin.y),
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
pub(super) mod tests {
    use super::*;
    use crate::catalogue_art::CatalogueKind;
    pub(crate) fn synthetic_art(
        app: &mut App,
    ) -> (
        Arc<DatRoot>,
        crate::catalogue_art::CatalogueArtProviderToken,
    ) {
        synthetic_art_without(app, None)
    }
    fn synthetic_art_without(
        app: &mut App,
        omission: Option<crate::catalogue_art::CatalogueArtKey>,
    ) -> (
        Arc<DatRoot>,
        crate::catalogue_art::CatalogueArtProviderToken,
    ) {
        use crate::catalogue_art::{
            CatalogueArtKey, CatalogueArtPublication, CatalogueBody, CatalogueCaption,
        };
        use crate::ui_element_atlas::{PreparedUiMaterial, PreparedUiQuad};
        use ffxi_dat::ui_element::BlendFactor;
        app.insert_resource(super::super::HudCursorArt::ClientDat);
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "catalogue-consumer-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
        std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
        let root = Arc::new(DatRoot::open(&path).unwrap().with_overlays(Vec::new()));
        std::fs::remove_dir_all(path).unwrap();
        app.add_plugins(CatalogueAppearancePlugin::matched_october())
            .insert_resource(ItemDatRoot(Some(root.clone())))
            .insert_resource(UiElementDatRoot(Some(root.clone())))
            .insert_resource(ByteSpaceUiAvailable {
                core_2d: true,
                core_3d: false,
            })
            .insert_resource(CataloguePanelGateAvailable)
            .init_resource::<Assets<Image>>();
        let image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        let element = {
            let images = app.world().resource::<Assets<Image>>();
            PreparedCatalogueElement::try_from_quads(
                vec![PreparedUiQuad {
                    image,
                    rect: Rect::new(-1.0, 2.0, 7.0, 6.0),
                    rotation: Rot2::radians(0.25),
                    uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::new(1.0, 138.0 / 128.0)],
                    loaded_colors: [[91, 82, 73, 64]; 4],
                    material: Some(PreparedUiMaterial {
                        alpha_blend_enabled: true,
                        source_blend_factor: BlendFactor::from_raw(2).unwrap(),
                        dest_blend_factor: BlendFactor::from_raw(0).unwrap(),
                        blend_operation: BlendFactor::from_raw(1).unwrap(),
                    }),
                }],
                images,
            )
            .unwrap()
        };
        let mut entries = Vec::new();
        for body in [
            CatalogueBody::MagicCategories,
            CatalogueBody::AbilityCategories,
            CatalogueBody::MagicOptions,
            CatalogueBody::AbilityOptions,
            CatalogueBody::Counter,
            CatalogueBody::List,
            CatalogueBody::Confirmation,
        ] {
            for style in [
                CatalogueBodyStyle::Standard,
                CatalogueBodyStyle::Highlighted,
            ] {
                let mut quad = element.parts()[0].prepared.clone();
                quad.loaded_colors[0][0] = if style == CatalogueBodyStyle::Standard {
                    40
                } else {
                    90
                };
                let parts = match body {
                    CatalogueBody::List => 9,
                    CatalogueBody::Counter => 7,
                    CatalogueBody::Confirmation => 11,
                    _ => 1,
                };
                let styled = PreparedCatalogueElement::try_from_quads(
                    vec![quad; parts],
                    app.world().resource::<Assets<Image>>(),
                )
                .unwrap();
                entries.push((
                    CatalogueArtKey::Body(body, style, CatalogueBodyProfile::NormalFramed),
                    Ok(styled),
                ));
            }
        }
        for caption in [
            CatalogueCaption::WhiteMagic,
            CatalogueCaption::BlackMagic,
            CatalogueCaption::Songs,
            CatalogueCaption::Ninjutsu,
            CatalogueCaption::Summoning,
            CatalogueCaption::BlueMagic,
            CatalogueCaption::Geomancy,
            CatalogueCaption::Trust,
            CatalogueCaption::JobTraits,
            CatalogueCaption::JobAbilities,
            CatalogueCaption::WeaponSkills,
            CatalogueCaption::RangedAttack,
            CatalogueCaption::Mount,
            CatalogueCaption::PetCommand,
            CatalogueCaption::Auto,
            CatalogueCaption::Manual,
            CatalogueCaption::Yes,
            CatalogueCaption::No,
            CatalogueCaption::Commands,
        ] {
            let parts = match caption {
                CatalogueCaption::Yes => 8,
                CatalogueCaption::No => 6,
                CatalogueCaption::Commands => 11,
                _ => 1,
            };
            let caption_art = PreparedCatalogueElement::try_from_quads(
                vec![element.parts()[0].prepared.clone(); parts],
                app.world().resource::<Assets<Image>>(),
            )
            .unwrap();
            entries.push((CatalogueArtKey::Caption(caption), Ok(caption_art)));
        }
        let header_image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        let header_parts = (0..12)
            .map(|index| {
                let mut quad = element.parts()[0].prepared.clone();
                quad.image = header_image.clone();
                quad.rect = Rect::new(22.0 + index as f32, -3.0, 30.0 + index as f32, 6.0);
                quad.loaded_colors[0][0] = index as u8;
                if index >= 3 {
                    quad.material = Some(PreparedUiMaterial {
                        alpha_blend_enabled: true,
                        source_blend_factor: BlendFactor::from_raw(0).unwrap(),
                        dest_blend_factor: BlendFactor::from_raw(1).unwrap(),
                        blend_operation: BlendFactor::from_raw(1).unwrap(),
                    });
                }
                quad
            })
            .collect();
        entries.push((
            CatalogueArtKey::ContextAbilityOverlay,
            PreparedCatalogueElement::try_from_quads(
                header_parts,
                app.world().resource::<Assets<Image>>(),
            ),
        ));
        for frame in [1, 2] {
            entries.push((
                CatalogueArtKey::Icon(ffxi_dat::catalogue_icons::CatalogueIcon {
                    family: ffxi_dat::catalogue_icons::CatalogueIconFamily::Magiconw,
                    frame,
                }),
                Ok(element.clone()),
            ));
        }
        for ch in "0123456789:MP CostNex".chars() {
            let mut quad = element.parts()[0].prepared.clone();
            let frame = crate::catalogue_art::CatalogueGlyph::from_char(ch)
                .unwrap()
                .frame() as f32;
            quad.uvs[0].x = frame / 256.0;
            quad.rotation = Rot2::IDENTITY;
            quad.rect = match ch {
                ' ' => Rect::new(0.0, 0.0, 4.0, 8.0),
                ':' => Rect::new(0.0, 0.0, 5.0, 10.0),
                't' => Rect::new(0.0, 0.0, 6.0, 11.0),
                'x' => Rect::new(0.0, 2.0, 9.0, 11.0),
                _ => Rect::new(0.0, 0.0, 9.0, 11.0),
            };
            quad.loaded_colors = [[128, 128, 128, 192]; 4];
            quad.material.as_mut().unwrap().source_blend_factor =
                ffxi_dat::ui_element::BlendFactor::from_raw(0).unwrap();
            quad.material.as_mut().unwrap().dest_blend_factor =
                ffxi_dat::ui_element::BlendFactor::from_raw(if ch == ' ' { 2 } else { 1 }).unwrap();
            let glyph = PreparedCatalogueElement::try_from_quads(
                vec![quad],
                app.world().resource::<Assets<Image>>(),
            )
            .unwrap();
            entries.push((
                CatalogueArtKey::Glyph(
                    crate::catalogue_art::CatalogueGlyph::from_char(ch).unwrap(),
                ),
                Ok(glyph),
            ));
        }
        let ordinary_image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        for character in ' '..='~' {
            let glyph = crate::catalogue_art::CatalogueOrdinaryGlyph::from_char(character).unwrap();
            let origin = Vec2::new(
                (glyph.index() % 64) as f32 * 16.0,
                (glyph.index() / 64) as f32 * 16.0,
            );
            let low = origin / Vec2::new(1024.0, 2048.0);
            let high = (origin + Vec2::splat(16.0)) / Vec2::new(1024.0, 2048.0);
            let mut quad = element.parts()[0].prepared.clone();
            quad.image = ordinary_image.clone();
            quad.rect = Rect::new(0.0, 0.0, 16.0, 16.0);
            quad.rotation = Rot2::IDENTITY;
            quad.uvs = [
                low,
                Vec2::new(high.x, low.y),
                Vec2::new(low.x, high.y),
                high,
            ];
            quad.loaded_colors = [[128; 4]; 4];
            quad.material = None;
            let direct = PreparedCatalogueElement::try_from_direct_quad(
                quad,
                crate::ui_element_atlas::PreparedUiSampling::ClampNearestMagLinearMin,
                crate::byte_space_ui::ByteSpaceUiBlend::Additive,
                Some(crate::byte_space_ui::ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
                app.world().resource::<Assets<Image>>(),
            )
            .unwrap();
            entries.push((
                CatalogueArtKey::OrdinaryGlyph(CatalogueOrdinaryFace::OctoberEnglish, glyph),
                Ok(direct),
            ));
        }
        entries.retain(|(key, _)| Some(*key) != omission);
        let mut art = CatalogueArt::default();
        let token = art.claim_provider::<SyntheticProvider>().unwrap();
        art.publish(
            &token,
            CatalogueArtPublication::Ready {
                source: root.clone(),
                theme: Some(CatalogueTheme::from_file_id(14).unwrap()),
                entries,
                command_icons: None,
            },
        )
        .unwrap();
        app.insert_resource(art);
        (root, token)
    }
    fn synthetic_cursor(app: &mut App) {
        let mut frames = Vec::new();
        for _ in 0..2 {
            let image = app
                .world_mut()
                .resource_mut::<Assets<Image>>()
                .add(Image::default());
            frames.push(vec![UiElementQuad {
                image,
                rect: Rect::new(3.0, -2.0, 35.0, 18.0),
                color: Color::WHITE,
                additive: false,
                rotation: Rot2::radians(0.2),
            }]);
        }
        let mut art = app.world_mut().resource_mut::<CursorArt>();
        art.provider = super::super::HudCursorArt::ClientDat;
        art.frames = Some(frames);
    }
    struct SyntheticProvider;
    #[derive(Resource, Default)]
    struct ArtProbe {
        identity: Option<CatalogueArtIdentity>,
        categories: bool,
        browse: bool,
        focused: bool,
    }
    fn probe_art(art: CatalogueArtAccess, mut probe: ResMut<ArtProbe>) {
        probe.identity = art.identity();
        probe.categories = art.page_ready(
            MenuRoute::Magic,
            &CataloguePage::new(CataloguePhase::Categories),
            &[],
        );
        let mut model = CataloguePage::new(CataloguePhase::Browse);
        model.options = CatalogueOptions::AutoManual;
        model.icons = Some(BTreeMap::new());
        model.authored_options = true;
        probe.browse = art.page_ready(MenuRoute::Magic, &model, &[]);
        model.phase = CataloguePhase::SortOptions;
        probe.focused = art.page_ready(MenuRoute::Magic, &model, &[]);
    }
    #[test]
    fn ordinary_profile_is_optional_and_supported_missing_glyphs_never_fall_back() {
        let mut app = App::new();
        let (root, _) = synthetic_art(&mut app);
        let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
        assert!(matches!(
            params
                .get(app.world())
                .unwrap()
                .ordinary_line("Cure", 146.0),
            Some(OrdinaryLineArt::Compatibility)
        ));
        app.add_plugins(CatalogueOrdinaryTypographyPlugin);
        let art = params.get(app.world()).unwrap();
        let Some(OrdinaryLineArt::Glyphs(glyphs)) = art.ordinary_line("Cure II", 146.0) else {
            panic!("glyphs unavailable")
        };
        assert_eq!(
            glyphs
                .iter()
                .map(|glyph| glyph.origin.x)
                .collect::<Vec<_>>(),
            [0.0, 10.0, 19.0, 25.0, 34.0, 41.0, 47.0]
        );
        assert!(matches!(
            art.ordinary_line("é", 146.0),
            Some(OrdinaryLineArt::Compatibility)
        ));
        assert!(matches!(
            art.ordinary_line(&"W".repeat(30), 146.0),
            Some(OrdinaryLineArt::Compatibility)
        ));
        let image = glyphs[0].element.parts()[0].prepared.image.clone();
        let saved = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(image.id())
            .unwrap();
        assert!(params
            .get(app.world())
            .unwrap()
            .ordinary_line("Cure", 146.0)
            .is_none());
        assert!(params
            .get(app.world())
            .unwrap()
            .ordinary_line(&"W".repeat(30), 146.0)
            .is_none());
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(image.id(), saved)
            .unwrap();
        assert!(matches!(
            params
                .get(app.world())
                .unwrap()
                .ordinary_line("Cure", 146.0),
            Some(OrdinaryLineArt::Glyphs(_))
        ));
        app.world_mut().remove_resource::<UiElementDatRoot>();
        assert!(params
            .get(app.world())
            .unwrap()
            .ordinary_line("Cure", 146.0)
            .is_none());
        app.insert_resource(UiElementDatRoot(Some(root)));
        assert!(matches!(
            params
                .get(app.world())
                .unwrap()
                .ordinary_line("Cure", 146.0),
            Some(OrdinaryLineArt::Glyphs(_))
        ));
        app.world_mut()
            .remove_resource::<CatalogueOrdinaryFaceSelection>();
        assert!(matches!(
            params
                .get(app.world())
                .unwrap()
                .ordinary_line("Cure", 146.0),
            Some(OrdinaryLineArt::Compatibility)
        ));
    }

    #[test]
    fn ordinary_line_readiness_matches_prepared_lines_and_refreshes_each_run() {
        let mut app = App::new();
        let (root, _) = synthetic_art(&mut app);
        app.add_plugins(CatalogueOrdinaryTypographyPlugin);
        let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
        let texts = [
            "Cure",
            "Cure II",
            "é",
            "",
            "W W W W W W W W W W W W W W W W W W",
        ];
        let agree = |app: &App, params: &mut bevy::ecs::system::SystemState<CatalogueArtAccess>| {
            let art = params.get(app.world()).unwrap();
            for text in texts {
                assert_eq!(
                    art.ordinary_line_ready(text),
                    art.ordinary_line(text, 146.0).is_some(),
                    "{text:?}"
                );
            }
            art.ordinary_line_ready("Cure")
        };
        assert!(agree(&app, &mut params));
        let Some(OrdinaryLineArt::Glyphs(glyphs)) =
            params.get(app.world()).unwrap().ordinary_line("C", 146.0)
        else {
            panic!("glyphs unavailable")
        };
        let image = glyphs[0].element.parts()[0].prepared.image.clone();
        let saved = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(image.id())
            .unwrap();
        // The memo from the previous run must not hide the lost glyph image.
        assert!(!agree(&app, &mut params));
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(image.id(), saved)
            .unwrap();
        assert!(agree(&app, &mut params));
        app.world_mut().remove_resource::<UiElementDatRoot>();
        assert!(!agree(&app, &mut params));
        app.insert_resource(UiElementDatRoot(Some(root)));
        assert!(agree(&app, &mut params));
    }

    #[test]
    fn ordinary_rows_replace_only_their_text_and_share_the_existing_surface_gate() {
        use super::super::menu_navigation::{
            MenuNavigationPlugin, MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction,
            MenuRowId, MenuVerticalPolicy,
        };
        let mut app = App::new();
        app.add_plugins(MenuNavigationPlugin)
            .init_resource::<CatalogueModels>()
            .init_resource::<CursorArt>()
            .insert_resource(CatalogueCursorReady(true))
            .insert_resource(super::super::menu_navigation::ProviderMenuInputAvailable)
            .insert_resource(CatalogueChatAnchor {
                revision: 1,
                geometry: Some(super::super::catalogue_layout::CatalogueChatGeometry {
                    viewport: Vec2::new(1280.0, 720.0),
                    exposed_top: None,
                    collapsed_bottom: 704.0,
                }),
            })
            .insert_resource(InputMode::Menu(crate::MenuStack::direct(
                MenuKind::Provided {
                    route: MenuRoute::Magic,
                    page: MagicCategory::White.page(),
                },
            )))
            .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
        synthetic_art(&mut app);
        synthetic_cursor(&mut app);
        app.add_plugins(CatalogueOrdinaryTypographyPlugin);
        let rows: Vec<_> = ["Cure", "Cure II"]
            .into_iter()
            .enumerate()
            .map(|(index, label)| MenuProviderRow {
                id: MenuRowId(index as u64 + 1),
                label: label.into(),
                help: "Restores HP.".into(),
                enabled: true,
                action: MenuRowAction::ReadOnly,
            })
            .collect();
        let mut model = CataloguePage::new(CataloguePhase::Browse);
        model.icons = Some(
            rows.iter()
                .map(|row| {
                    (
                        row.id,
                        CatalogueIconSelectors {
                            primary: row.id.0 as u16,
                            alternate: row.id.0 as u16,
                        },
                    )
                })
                .collect(),
        );
        model.dim = vec![false, true];
        app.world_mut()
            .resource_mut::<CatalogueModels>()
            .magic
            .insert(MagicCategory::White.page(), model);
        {
            let mut providers = app.world_mut().resource_mut::<MenuProviders>();
            let owner = MenuProviderId("ordinary-row-fixture");
            providers.register(MenuRoute::Magic, owner).unwrap();
            providers
                .publish(
                    MenuRoute::Magic,
                    owner,
                    MagicCategory::White.page(),
                    MenuVerticalPolicy::Wrap,
                    "Magic List".into(),
                    rows,
                )
                .unwrap();
        }
        app.update();
        let world = app.world_mut();
        let request = world
            .query::<&CataloguePanelRequest>()
            .single(world)
            .unwrap();
        assert_eq!(request.required_quads.len(), 9 + 2 + 4 + 7);
        let glyphs = request
            .required_quads
            .iter()
            .filter(|entity| {
                world
                    .get::<crate::byte_space_ui::ByteSpaceUiAlphaTest>(**entity)
                    .is_some()
            })
            .copied()
            .collect::<Vec<_>>();
        assert_eq!(glyphs.len(), 11);
        for (index, entity) in glyphs.iter().enumerate() {
            let quad = world.get::<ByteSpaceUiQuad>(*entity).unwrap();
            assert_eq!(
                quad.tint_argb,
                if index < 4 { 0x80803040 } else { 0x80404040 }
            );
            let node = world.get::<Node>(*entity).unwrap();
            if index == 0 {
                assert_eq!((node.left, node.top), (Val::Px(33.0), Val::Px(-1.0)));
            }
            if index == 4 {
                assert_eq!((node.left, node.top), (Val::Px(34.0), Val::Px(0.0)));
            }
        }
        assert_eq!(world.query::<&Text>().iter(world).count(), 0);
        app.world_mut()
            .remove_resource::<CatalogueOrdinaryFaceSelection>();
        app.update();
        assert_eq!(
            app.world_mut().query::<&Text>().iter(app.world()).count(),
            2
        );
    }

    #[test]
    fn ordinary_quad_spawn_keeps_alpha_test_tint_and_logical_origin_once() {
        let mut app = App::new();
        synthetic_art(&mut app);
        let line = prepare_ordinary_line(
            app.world().resource::<CatalogueArt>(),
            app.world().resource::<Assets<Image>>(),
            CatalogueOrdinaryFace::OctoberEnglish,
            "Cure",
            146.0,
        )
        .unwrap();
        let OrdinaryLineArt::Glyphs(glyphs) = line else {
            panic!("unexpected fallback")
        };
        let mut required = Vec::new();
        let mut commands = app.world_mut().commands();
        commands.spawn(Node::default()).with_children(|parent| {
            for glyph in glyphs {
                spawn_prepared(
                    parent,
                    &glyph.element,
                    Vec2::new(49.0, 435.0) + glyph.origin,
                    0x80803040,
                    &mut required,
                );
            }
        });
        app.world_mut().flush();
        for (index, entity) in required.iter().enumerate() {
            let world = app.world();
            let node = world.get::<Node>(*entity).unwrap();
            assert_eq!(
                (node.left, node.top),
                (Val::Px([49.0, 59.0, 68.0, 74.0][index]), Val::Px(435.0))
            );
            let quad = world.get::<ByteSpaceUiQuad>(*entity).unwrap();
            assert_eq!(quad.tint_argb, 0x80803040);
            assert!(quad.prepared.material.is_none());
            assert_eq!(
                world.get::<crate::byte_space_ui::ByteSpaceUiAlphaTest>(*entity),
                Some(&crate::byte_space_ui::ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
            );
            assert!(world
                .get::<bevy::ui::LayoutConfig>(*entity)
                .is_some_and(|layout| !layout.use_rounding));
        }
        assert_eq!(ordinary_row_tint(true, true, false), 0x80803040);
        assert_eq!(ordinary_row_tint(false, true, false), 0x80404040);
        assert_eq!(ordinary_row_tint(false, false, false), 0x80808080);
        assert_eq!(ordinary_row_tint(true, true, true), 0x80804020);
    }
    #[test]
    fn counter_glyphs_use_units_first_then_labels_with_exact_advances_and_loaded_offsets() {
        let mut app = App::new();
        synthetic_art(&mut app);
        let art = app.world().resource::<CatalogueArt>();
        let images = app.world().resource::<Assets<Image>>();
        let CounterLineArt::Glyphs(cost) = prepare_counter_line(
            art,
            images,
            CounterLine {
                label: "MP Cost",
                value: "8".into(),
                glyph_qualified: true,
            },
            0,
            false,
        )
        .unwrap() else {
            panic!("qualified cost")
        };
        let expected = [
            ('8', 97.0),
            ('M', 5.0),
            ('P', 13.0),
            (' ', 21.0),
            ('C', 24.0),
            ('o', 32.0),
            ('s', 40.0),
            ('t', 48.0),
        ];
        assert_eq!(cost.len(), expected.len());
        for (draw, (ch, x)) in cost.iter().zip(expected) {
            assert_eq!(draw.origin, Vec2::new(x, 8.0));
            let part = &draw.element.parts()[0];
            assert_eq!(
                part.prepared.uvs[0].x,
                crate::catalogue_art::CatalogueGlyph::from_char(ch)
                    .unwrap()
                    .frame() as f32
                    / 256.0
            );
            assert_eq!(part.prepared.loaded_colors, [[128, 128, 128, 192]; 4]);
            assert_eq!(
                part.blend,
                if ch == ' ' {
                    crate::byte_space_ui::ByteSpaceUiBlend::SourceAlphaAdditive
                } else {
                    crate::byte_space_ui::ByteSpaceUiBlend::SourceAlphaOver
                }
            );
        }
        let CounterLineArt::Glyphs(next) = prepare_counter_line(
            art,
            images,
            CounterLine {
                label: "Next",
                value: "0:05".into(),
                glyph_qualified: true,
            },
            1,
            false,
        )
        .unwrap() else {
            panic!("qualified next")
        };
        assert_eq!(next.len(), 8);
        for (draw, (ch, x)) in next.iter().zip([
            ('5', 97.0),
            ('0', 89.0),
            (':', 85.0),
            ('0', 77.0),
            ('N', 5.0),
            ('e', 13.0),
            ('x', 21.0),
            ('t', 29.0),
        ]) {
            assert_eq!(draw.origin, Vec2::new(x, 26.0));
            assert_eq!(
                draw.element.parts()[0].prepared.uvs[0].x,
                crate::catalogue_art::CatalogueGlyph::from_char(ch)
                    .unwrap()
                    .frame() as f32
                    / 256.0
            );
        }
        assert_eq!(
            next[6].origin.y + next[6].element.parts()[0].prepared.rect.min.y,
            28.0
        );
        assert!(matches!(
            prepare_counter_line(
                art,
                images,
                CounterLine {
                    label: "Next",
                    value: "71582788:15".into(),
                    glyph_qualified: true
                },
                1,
                false
            ),
            Some(CounterLineArt::Compatibility { .. })
        ));
        for counter in [
            CatalogueCounter::Tp(0),
            CatalogueCounter::Magic {
                cost: None,
                next: None,
            },
        ] {
            let mut page = CataloguePage::new(CataloguePhase::Browse);
            page.counters = vec![counter];
            for (index, line) in counter_lines(&page).into_iter().enumerate() {
                assert!(matches!(
                    prepare_counter_line(art, images, line, index, false),
                    Some(CounterLineArt::Compatibility { .. })
                ));
            }
        }
    }
    #[test]
    fn missing_qualified_glyph_never_uses_the_oversize_or_unknown_value_compatibility_branch() {
        let mut app = App::new();
        synthetic_art_without(
            &mut app,
            Some(crate::catalogue_art::CatalogueArtKey::Glyph(
                crate::catalogue_art::CatalogueGlyph::from_char('7').unwrap(),
            )),
        );
        let art = app.world().resource::<CatalogueArt>();
        let images = app.world().resource::<Assets<Image>>();
        assert!(prepare_counter_line(
            art,
            images,
            CounterLine {
                label: "Next",
                value: "71582788:15".into(),
                glyph_qualified: true
            },
            1,
            false
        )
        .is_none());
        assert!(matches!(
            prepare_counter_line(
                art,
                images,
                CounterLine {
                    label: "Next",
                    value: "--:--".into(),
                    glyph_qualified: false
                },
                1,
                false
            ),
            Some(CounterLineArt::Compatibility { .. })
        ));
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October UI assets"]
    fn canonical_cursor_asset_corners_place_the_two_stable_focused_pointers() {
        let root = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<UiElementAtlas>()
            .init_resource::<CursorArt>()
            .init_resource::<CatalogueCursorReady>()
            .insert_resource(ItemDatRoot(Some(root.clone())))
            .insert_resource(UiElementDatRoot(Some(root)))
            .add_plugins((
                CatalogueAppearancePlugin::matched_october(),
                crate::catalogue_art::CatalogueArtPlugin,
            ))
            .add_systems(Update, load_cursor.before(MenuNavigationSet::Providers));
        app.update();
        assert!(app
            .world()
            .resource::<CatalogueArt>()
            .categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed)
            )
            .is_ok());
        assert!(app.world().resource::<CatalogueCursorReady>().0);
        let frames = app.world().resource::<CursorArt>().frames.as_ref().unwrap();
        assert_eq!(frames.len(), list_view::POINTER_FRAMES);
        for frame in frames {
            assert_eq!(frame.len(), 1);
            assert_eq!(frame[0].rect.size(), Vec2::new(32.0, 20.0));
            assert_eq!(frame[0].rect, Rect::new(-32.0, -2.0, 0.0, 18.0));
            assert_eq!(frame[0].rotation, Rot2::IDENTITY);
            let corner = pointer_first_corner(frame).unwrap();
            for target in [Vec2::new(-16.0, 20.0), Vec2::new(-17.0, 20.0)] {
                let origin = target - corner;
                assert!((origin + corner - target).abs().max_element() < 0.00001);
            }
        }
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October UI assets; CPU layout only"]
    fn canonical_cursor_completed_ui_vertices_match_list_anchors() {
        use super::super::menu_navigation::{
            MenuNavigationPlugin, MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction,
            MenuRowId, MenuVerticalPolicy,
        };
        use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
        let root = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        // Scale two checks native layout; the source witnesses use the matched logical viewport.
        for scale in [1.0, 2.0] {
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                bevy::asset::AssetPlugin::default(),
                bevy::image::ImagePlugin::default(),
                bevy::image::TextureAtlasPlugin,
                bevy::text::TextPlugin,
                bevy::ui::UiPlugin,
            ))
            .add_plugins((
                MenuNavigationPlugin,
                CatalogueAppearancePlugin::matched_october(),
                crate::catalogue_art::CatalogueArtPlugin,
            ))
            .init_resource::<UiElementAtlas>()
            .init_resource::<CatalogueModels>()
            .init_resource::<CursorArt>()
            .init_resource::<CatalogueCursorReady>()
            .insert_resource(ItemDatRoot(Some(root.clone())))
            .insert_resource(UiElementDatRoot(Some(root.clone())))
            .insert_resource(ByteSpaceUiAvailable {
                core_2d: true,
                core_3d: false,
            })
            .insert_resource(CataloguePanelGateAvailable)
            .insert_resource(super::super::menu_navigation::ProviderMenuInputAvailable)
            .insert_resource(CatalogueChatAnchor {
                revision: 1,
                geometry: Some(super::super::catalogue_layout::CatalogueChatGeometry {
                    viewport: Vec2::new(1280.0, 720.0),
                    exposed_top: None,
                    collapsed_bottom: 704.0,
                }),
            })
            .add_systems(
                Update,
                (
                    load_cursor.before(MenuNavigationSet::Providers),
                    paint.after(MenuNavigationSet::Presentation),
                ),
            );
            let physical = UVec2::new((1280.0 * scale) as u32, (720.0 * scale) as u32);
            app.world_mut().spawn((
                Camera2d,
                Camera {
                    computed: ComputedCameraValues {
                        target_info: Some(RenderTargetInfo {
                            physical_size: physical,
                            scale_factor: scale,
                        }),
                        ..default()
                    },
                    viewport: Some(Viewport {
                        physical_size: physical,
                        ..default()
                    }),
                    ..default()
                },
                bevy::ui::IsDefaultUiCamera,
            ));
            app.finish();
            app.cleanup();
            assert!(app.get_sub_app(bevy::render::RenderApp).is_none());
            app.world_mut().run_schedule(Update);
            let selectors = app
                .world()
                .resource::<CatalogueArt>()
                .command_selectors(CommandOrdinal(1559))
                .unwrap();
            let owner = MenuProviderId("completed-ui-cursor");
            let trait_rows: Vec<_> = (0..11)
                .map(|index| MenuProviderRow {
                    id: MenuRowId(1559 + index),
                    label: format!("Trait {index}"),
                    help: String::new(),
                    enabled: true,
                    action: MenuRowAction::ReadOnly,
                })
                .collect();
            {
                let mut providers = app.world_mut().resource_mut::<MenuProviders>();
                for route in [MenuRoute::Magic, MenuRoute::Abilities] {
                    providers.register(route, owner).unwrap();
                }
                providers
                    .publish(
                        MenuRoute::Magic,
                        owner,
                        MenuPageId::ROOT,
                        MenuVerticalPolicy::Wrap,
                        "Magic List".into(),
                        MagicCategory::ALL
                            .iter()
                            .map(|category| MenuProviderRow {
                                id: MenuRowId(category.page().0),
                                label: category.label().into(),
                                help: String::new(),
                                enabled: true,
                                action: MenuRowAction::OpenPage(category.page()),
                            })
                            .collect(),
                    )
                    .unwrap();
                providers
                    .publish(
                        MenuRoute::Abilities,
                        owner,
                        MenuPageId::ROOT,
                        MenuVerticalPolicy::Wrap,
                        "Abilities".into(),
                        AbilityCategory::ALL
                            .iter()
                            .map(|category| MenuProviderRow {
                                id: MenuRowId(category.page().0),
                                label: category.label().into(),
                                help: String::new(),
                                enabled: true,
                                action: MenuRowAction::OpenPage(category.page()),
                            })
                            .collect(),
                    )
                    .unwrap();
                providers
                    .publish(
                        MenuRoute::Abilities,
                        owner,
                        AbilityCategory::Traits.page(),
                        MenuVerticalPolicy::Wrap,
                        "Abilities".into(),
                        trait_rows.clone(),
                    )
                    .unwrap();
            }
            {
                let mut models = app.world_mut().resource_mut::<CatalogueModels>();
                models.magic.insert(
                    MenuPageId::ROOT,
                    CataloguePage::new(CataloguePhase::Categories),
                );
                models.abilities.insert(
                    MenuPageId::ROOT,
                    CataloguePage::new(CataloguePhase::Categories),
                );
                let mut page = CataloguePage::new(CataloguePhase::Browse);
                page.retain_categories = true;
                page.icons = Some(trait_rows.iter().map(|row| (row.id, selectors)).collect());
                models
                    .abilities
                    .insert(AbilityCategory::Traits.page(), page);
            }
            for (categories, selected) in [(false, 0), (false, 1), (false, 10)] {
                let mut stack = crate::MenuStack::direct(MenuKind::Provided {
                    route: if categories {
                        MenuRoute::Magic
                    } else {
                        MenuRoute::Abilities
                    },
                    page: MenuPageId::ROOT,
                });
                if !categories {
                    stack.push(MenuKind::Provided {
                        route: MenuRoute::Abilities,
                        page: AbilityCategory::Traits.page(),
                    });
                }
                stack.current_mut().unwrap().cursor = selected;
                app.insert_resource(InputMode::Menu(stack));
                app.world_mut().run_schedule(Update);
                app.world_mut().run_schedule(PostUpdate);
                let world = app.world_mut();
                let mut frames = world.query::<(Entity, &CursorFrame)>();
                let frames = frames
                    .iter(world)
                    .map(|(entity, frame)| (entity, frame.0))
                    .collect::<Vec<_>>();
                assert_eq!(frames.len(), list_view::POINTER_FRAMES);
                for (entity, _) in frames {
                    let children = world.get::<Children>(entity).unwrap();
                    assert_eq!(children.len(), 1);
                    let image = children[0];
                    let computed = world.get::<ComputedNode>(image).unwrap();
                    let transform = world.get::<UiGlobalTransform>(image).unwrap();
                    let first = bevy::math::Affine2::from(*transform)
                        .transform_point2(-computed.size() * 0.5)
                        * computed.inverse_scale_factor();
                    let expected = if categories {
                        Vec2::new(1136.0, 52.0)
                    } else {
                        Vec2::new(0.0, 506.0 + 16.0 * selected as f32)
                    };
                    assert!((first-expected).abs().max_element()<0.001,"scale={scale} categories={categories} selected={selected} first={first:?} expected={expected:?}");
                    assert_eq!(
                        computed.size() * computed.inverse_scale_factor(),
                        Vec2::new(32.0, 20.0)
                    );
                }
            }
        }
    }
    #[test]
    fn owned_categories_do_not_require_bitmap_heading_art() {
        use crate::catalogue_art::CatalogueArtKey;
        for missing in [false, true] {
            let mut app = App::new();
            synthetic_art_without(
                &mut app,
                missing.then_some(CatalogueArtKey::ContextAbilityOverlay),
            );
            let mut params =
                bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
            let art = params.get(app.world()).unwrap();
            let categories = CataloguePage::new(CataloguePhase::Categories);
            assert!(art.page_ready(MenuRoute::Magic, &categories, &[]));
            assert!(art.page_ready(MenuRoute::Abilities, &categories, &[]));
            let mut retained = CataloguePage::new(CataloguePhase::Browse);
            retained.icons = Some(BTreeMap::new());
            retained.retain_categories = true;
            assert!(art.page_ready(MenuRoute::Abilities, &retained, &[]));
            retained.retain_categories = false;
            assert!(art.page_ready(MenuRoute::Abilities, &retained, &[]));
        }
    }

    #[test]
    fn content_chrome_requires_each_body_and_counter_glyph() {
        use crate::catalogue_art::CatalogueArtKey;
        for missing in [
            CatalogueArtKey::Body(
                CatalogueBody::List,
                CatalogueBodyStyle::Standard,
                CatalogueBodyProfile::NormalFramed,
            ),
            CatalogueArtKey::Body(
                CatalogueBody::Counter,
                CatalogueBodyStyle::Standard,
                CatalogueBodyProfile::NormalFramed,
            ),
            CatalogueArtKey::Glyph(crate::catalogue_art::CatalogueGlyph::from_char('x').unwrap()),
        ] {
            let mut app = App::new();
            synthetic_art_without(&mut app, Some(missing));
            let mut params =
                bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
            let art = params
                .get(app.world())
                .expect("synthetic art fixture provides valid resources");
            let mut model = CataloguePage::new(CataloguePhase::SortConfirmation);
            model.icons = Some(BTreeMap::new());
            model.options = CatalogueOptions::AutoManual;
            model.authored_options = true;
            model.counters = vec![CatalogueCounter::Magic {
                cost: Some(8),
                next: Some(5),
            }];
            model.sort = Some(CatalogueSortView {
                list_rows: vec![],
                list_cursor: 0,
                controls: vec![],
                control_cursor: 1,
                confirmation: true,
            });
            assert!(
                !art.page_ready(MenuRoute::Magic, &model, &[]),
                "{missing:?}"
            );
            assert!(art.page_ready(
                MenuRoute::Magic,
                &CataloguePage::new(CataloguePhase::Categories),
                &[]
            ));
            model.phase = CataloguePhase::Browse;
            model.sort = None;
            model.counters.clear();
            assert!(art.page_ready(MenuRoute::Magic, &model, &[]));
        }
    }

    #[test]
    fn row_art_requires_complete_stable_identity_and_isolates_missing_icon_frames() {
        use super::super::menu_navigation::{MenuProviderRow, MenuRowAction, MenuRowId};
        let mut app = App::new();
        synthetic_art(&mut app);
        let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
        let art = params
            .get(app.world())
            .expect("synthetic art fixture provides valid system resources");
        let rows = vec![MenuProviderRow {
            id: MenuRowId(77),
            label: "row".into(),
            help: String::new(),
            enabled: true,
            action: MenuRowAction::ReadOnly,
        }];
        let mut page = CataloguePage::new(CataloguePhase::Browse);
        assert!(!art.page_ready(MenuRoute::Magic, &page, &rows));
        page.icons = Some(BTreeMap::new());
        assert!(!art.page_ready(MenuRoute::Magic, &page, &rows));
        assert!(art.page_ready(MenuRoute::Magic, &page, &[]));
        page.icons.as_mut().unwrap().insert(
            MenuRowId(77),
            CatalogueIconSelectors {
                primary: 1,
                alternate: 1,
            },
        );
        assert!(art.page_ready(MenuRoute::Magic, &page, &rows));
        page.icons
            .as_mut()
            .unwrap()
            .get_mut(&MenuRowId(77))
            .unwrap()
            .alternate = 999;
        assert!(!art.page_ready(MenuRoute::Magic, &page, &rows));
        assert!(art.page_ready(
            MenuRoute::Magic,
            &CataloguePage::new(CataloguePhase::Categories),
            &[]
        ));
    }
    #[test]
    fn rendered_row_icons_are_neutral_ordered_gated_and_separate_from_text_status() {
        use super::super::menu_navigation::{
            MenuNavigationPlugin, MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction,
            MenuRowId, MenuVerticalPolicy,
        };
        let mut app = App::new();
        app.add_plugins(MenuNavigationPlugin)
            .init_resource::<CatalogueModels>()
            .init_resource::<CursorArt>()
            .insert_resource(CatalogueCursorReady(true))
            .insert_resource(super::super::menu_navigation::ProviderMenuInputAvailable)
            .insert_resource(CatalogueChatAnchor {
                revision: 1,
                geometry: Some(super::super::catalogue_layout::CatalogueChatGeometry {
                    viewport: Vec2::new(1280.0, 720.0),
                    exposed_top: None,
                    collapsed_bottom: 704.0,
                }),
            })
            .insert_resource(InputMode::Menu(crate::MenuStack::direct(
                MenuKind::Provided {
                    route: MenuRoute::Magic,
                    page: MagicCategory::White.page(),
                },
            )))
            .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
        synthetic_art(&mut app);
        synthetic_cursor(&mut app);
        let rows: Vec<_> = (1..=2)
            .map(|id| MenuProviderRow {
                id: MenuRowId(id),
                label: format!("row{id}"),
                help: String::new(),
                enabled: true,
                action: MenuRowAction::ReadOnly,
            })
            .collect();
        let mut model = CataloguePage::new(CataloguePhase::Browse);
        model.icons = Some(
            rows.iter()
                .map(|row| {
                    (
                        row.id,
                        CatalogueIconSelectors {
                            primary: row.id.0 as u16,
                            alternate: row.id.0 as u16,
                        },
                    )
                })
                .collect(),
        );
        model.dim = vec![true, true];
        model.manual_picked = Some(MenuRowId(2));
        app.world_mut()
            .resource_mut::<CatalogueModels>()
            .magic
            .insert(MagicCategory::White.page(), model.clone());
        {
            let mut providers = app.world_mut().resource_mut::<MenuProviders>();
            let owner = MenuProviderId("row-art-test");
            providers.register(MenuRoute::Magic, owner).unwrap();
            providers
                .publish(
                    MenuRoute::Magic,
                    owner,
                    MagicCategory::White.page(),
                    MenuVerticalPolicy::Wrap,
                    "Magic List".into(),
                    rows.clone(),
                )
                .unwrap();
        }
        for phase in [
            CataloguePhase::Browse,
            CataloguePhase::SortOptions,
            CataloguePhase::ManualDestination,
        ] {
            model.phase = phase;
            model.sort = if phase == CataloguePhase::SortOptions {
                Some(CatalogueSortView {
                    list_rows: rows.clone(),
                    list_cursor: 0,
                    controls: vec![],
                    control_cursor: 0,
                    confirmation: false,
                })
            } else {
                None
            };
            app.world_mut()
                .resource_mut::<CatalogueModels>()
                .magic
                .insert(MagicCategory::White.page(), model.clone());
            app.update();
            let world = app.world_mut();
            let mut roots = world.query::<&CataloguePanelRequest>();
            let request = roots.single(world).unwrap();
            assert_eq!(request.required_quads.len(), 11);
            for (index, entity) in request.required_quads.iter().skip(9).enumerate() {
                let quad = world.get::<ByteSpaceUiQuad>(*entity).unwrap();
                assert_eq!(quad.tint_argb, CATALOGUE_ICON_TINT);
                assert_eq!(quad.prepared.loaded_colors, [[91, 82, 73, 64]; 4]);
                let node = world.get::<Node>(*entity).unwrap();
                let offset = if index == 0 && phase != CataloguePhase::SortOptions {
                    Vec2::splat(-1.0)
                } else {
                    Vec2::ZERO
                };
                assert_eq!(
                    node.left,
                    Val::Px(16.0 + offset.x + quad.prepared.rect.min.x)
                );
                assert_eq!(node.top, Val::Px(offset.y + quad.prepared.rect.min.y));
                let plane = world.get::<ChildOf>(*entity).unwrap().parent();
                let children = world.get::<Children>(plane).unwrap();
                assert_eq!(children.iter().position(|child| child == *entity), Some(1));
                let glyph = children[0];
                assert_eq!(
                    world.get::<Node>(glyph).unwrap().margin.left,
                    Val::Px(34.0 + offset.x)
                );
                let text = world.get::<Children>(glyph).unwrap()[0];
                assert_eq!(
                    world.get::<TextColor>(text).unwrap().0,
                    if index == 0 {
                        selected_color()
                    } else {
                        spell_row_color(false, true, true)
                    }
                );
            }
        }
        let rows: Vec<_> = (1..=11)
            .map(|id| MenuProviderRow {
                id: MenuRowId(id),
                label: format!("row{id}"),
                help: String::new(),
                enabled: true,
                action: MenuRowAction::ReadOnly,
            })
            .collect();
        model.phase = CataloguePhase::Browse;
        model.sort = None;
        model.manual_picked = None;
        model.icons = Some(
            rows.iter()
                .map(|row| {
                    (
                        row.id,
                        CatalogueIconSelectors {
                            primary: 1,
                            alternate: 1,
                        },
                    )
                })
                .collect(),
        );
        app.world_mut()
            .resource_mut::<CatalogueModels>()
            .magic
            .insert(MagicCategory::White.page(), model);
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .publish(
                MenuRoute::Magic,
                MenuProviderId("row-art-test"),
                MagicCategory::White.page(),
                MenuVerticalPolicy::Wrap,
                "Magic List".into(),
                rows,
            )
            .unwrap();
        for selected in [0, 1, 10] {
            {
                let mut mode = app.world_mut().resource_mut::<InputMode>();
                let InputMode::Menu(stack) = &mut *mode else {
                    panic!("catalogue menu")
                };
                stack.current_mut().unwrap().cursor = selected;
            }
            app.update();
            let world = app.world_mut();
            let mut frames = world.query::<(&CursorFrame, &Node, &ChildOf)>();
            let (frame, node, parent) = frames
                .iter(world)
                .find(|(frame, _, _)| frame.0 == 0)
                .unwrap();
            assert_eq!(frame.0, 0);
            let (Val::Px(x), Val::Px(y)) = (node.left, node.top) else {
                panic!("absolute cursor")
            };
            let corner =
                pointer_first_corner(&world.resource::<CursorArt>().frames.as_ref().unwrap()[0])
                    .unwrap();
            assert!(
                (Vec2::new(x, y) + corner - Vec2::new(-16.0, -2.0))
                    .abs()
                    .max_element()
                    < 0.00001
            );
            let row = world.get::<Row>(parent.parent()).unwrap();
            assert_eq!(row.slot, selected);
            let row_node = world.get::<Node>(parent.parent()).unwrap();
            assert_eq!(row_node.position_type, PositionType::Relative);
            assert_eq!(row_node.height, menu_list::ROW_HEIGHT.val());
            let group = world.get::<ChildOf>(parent.parent()).unwrap().parent();
            let row_slots: Vec<usize> = world
                .get::<Children>(group)
                .unwrap()
                .iter()
                .filter_map(|entity| world.get::<Row>(entity).map(|row| row.slot))
                .collect();
            assert_eq!(row_slots, (0..11).collect::<Vec<_>>());
        }
        let world = app.world_mut();
        let mut dependencies = world.query::<&CataloguePanelImageDependencies>();
        let dependencies = dependencies.single(world).unwrap();
        assert_eq!(dependencies.subtrees.len(), 2);
        for subtree in &dependencies.subtrees {
            let children = world.get::<Children>(*subtree).unwrap();
            assert_eq!(children.len(), 1);
            assert!(world.get::<ImageNode>(children[0]).is_some());
        }
        let plane = row_content_plane();
        assert_eq!(plane.position_type, PositionType::Relative);
        assert_eq!(plane.width, Val::Percent(100.0));
        assert_eq!(plane.height, menu_list::ROW_HEIGHT.val());
    }
    #[test]
    #[should_panic(expected = "catalogue appearance already owned")]
    fn appearance_selection_rejects_an_existing_writer() {
        let mut app = App::new();
        app.insert_resource(CatalogueAppearance::default())
            .add_plugins(CatalogueAppearancePlugin::matched_october());
    }
    #[test]
    fn qualified_appearance_requires_shared_source_gate_runner_and_explicit_choices() {
        let mut app = App::new();
        app.init_resource::<ArtProbe>()
            .add_systems(Update, probe_art);
        app.update();
        assert!(app.world().resource::<ArtProbe>().identity.is_none());
        let (source, token) = synthetic_art(&mut app);
        app.update();
        let initial = app.world().resource::<ArtProbe>().identity.unwrap();
        assert!(app.world().resource::<ArtProbe>().categories);
        assert!(app.world().resource::<ArtProbe>().browse);
        assert!(app.world().resource::<ArtProbe>().focused);
        assert!(app
            .world_mut()
            .resource_mut::<CatalogueArt>()
            .claim_provider::<()>()
            .is_err());
        app.world_mut()
            .resource_mut::<CatalogueAppearance>()
            .icon_option = None;
        app.update();
        assert!(app.world().resource::<ArtProbe>().identity.is_none());
        app.world_mut()
            .resource_mut::<CatalogueAppearance>()
            .icon_option = Some(CatalogueIconOption::Alternate);
        app.world_mut()
            .remove_resource::<CataloguePanelGateAvailable>();
        app.update();
        assert!(app.world().resource::<ArtProbe>().identity.is_none());
        app.insert_resource(CataloguePanelGateAvailable);
        app.world_mut().resource_mut::<UiElementDatRoot>().0 = None;
        app.update();
        assert!(app.world().resource::<ArtProbe>().identity.is_none());
        app.world_mut().resource_mut::<UiElementDatRoot>().0 = Some(source.clone());
        let image = app
            .world()
            .resource::<CatalogueArt>()
            .categories(
                CatalogueKind::Magic,
                Some(CatalogueBodyStyle::Highlighted),
                Some(CatalogueBodyProfile::NormalFramed),
            )
            .unwrap()
            .body
            .parts()[0]
            .prepared
            .image
            .clone();
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(image.id());
        app.update();
        assert!(app.world().resource::<ArtProbe>().categories);
        assert!(!app.world().resource::<ArtProbe>().browse);
        app.world_mut()
            .resource_mut::<CatalogueArt>()
            .publish(
                &token,
                crate::catalogue_art::CatalogueArtPublication::Ready {
                    source,
                    theme: Some(CatalogueTheme::from_file_id(14).unwrap()),
                    entries: vec![],
                    command_icons: None,
                },
            )
            .unwrap();
        app.update();
        assert_ne!(
            initial,
            app.world().resource::<ArtProbe>().identity.unwrap()
        );
        assert!(app.world().resource::<ArtProbe>().categories);
        assert!(!app.world().resource::<ArtProbe>().browse);
        assert!(!app.world().resource::<ArtProbe>().focused);
    }
    #[test]
    fn content_phase_selects_body_style_independently_of_owned_controls() {
        let mut app = App::new();
        synthetic_art(&mut app);
        let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
        let art = params.get(app.world()).unwrap();
        for (phase, expected) in [
            (CataloguePhase::Browse, 90),
            (CataloguePhase::SortOptions, 40),
            (CataloguePhase::SortConfirmation, 40),
            (CataloguePhase::ManualSource, 90),
            (CataloguePhase::ManualDestination, 90),
        ] {
            let mut page = CataloguePage::new(phase);
            page.icons = Some(BTreeMap::new());
            let resolved = art.resolve(MenuRoute::Magic, &page, &[]).unwrap();
            assert_eq!(
                resolved.list.unwrap().parts()[0].prepared.loaded_colors[0][0],
                expected
            );
        }
    }

    #[test]
    fn owned_lettering_drops_the_ordinary_face_so_rows_stay_ready_without_glyph_art() {
        let mut app = App::new();
        synthetic_art(&mut app);
        let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
        app.insert_resource(CatalogueOrdinaryFaceSelection(Some(
            CatalogueOrdinaryFace::OctoberEnglish,
        )));
        app.insert_resource(super::super::HudLettering::ClientDat);
        assert!(params.get(app.world()).unwrap().ordinary_face().is_some());
        app.insert_resource(super::super::HudLettering::Owned);
        let art = params.get(app.world()).unwrap();
        assert!(art.ordinary_face().is_none());
        assert!(art.ordinary_line_ready("Magic List"));
        assert!(matches!(
            prepare_counter_line(
                art.art.as_deref().unwrap(),
                art.images.as_deref().unwrap(),
                CounterLine {
                    label: "MP Cost",
                    value: "8".into(),
                    glyph_qualified: true,
                },
                0,
                true,
            ),
            Some(CounterLineArt::Compatibility { .. })
        ));
    }

    #[test]
    fn owned_selection_draws_list_and_counter_bodies_without_sprites_and_follows_focus() {
        let mut app = App::new();
        synthetic_art(&mut app);
        let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
        let page_for = |phase| {
            let mut page = CataloguePage::new(phase);
            page.icons = Some(BTreeMap::new());
            page.counters = vec![CatalogueCounter::Magic {
                cost: Some(10),
                next: Some(5),
            }];
            page
        };
        app.insert_resource(super::super::HudCursorArt::Owned);
        let art = params.get(app.world()).unwrap();
        for (phase, style) in [
            (CataloguePhase::Browse, CatalogueBodyStyle::Highlighted),
            (
                CataloguePhase::ManualSource,
                CatalogueBodyStyle::Highlighted,
            ),
            (
                CataloguePhase::ManualDestination,
                CatalogueBodyStyle::Highlighted,
            ),
            (CataloguePhase::SortOptions, CatalogueBodyStyle::Standard),
            (
                CataloguePhase::SortConfirmation,
                CatalogueBodyStyle::Standard,
            ),
        ] {
            let resolved = art
                .resolve(MenuRoute::Magic, &page_for(phase), &[])
                .unwrap();
            assert!(resolved.list.is_none(), "owned list loads no body sprite");
            assert!(resolved.counter.is_none());
            assert_eq!(resolved.list_style, Some(style));
        }
        let mut categories = CataloguePage::new(CataloguePhase::Categories);
        categories.icons = Some(BTreeMap::new());
        let resolved = art.resolve(MenuRoute::Magic, &categories, &[]).unwrap();
        assert_eq!(resolved.list_style, None);
        app.insert_resource(super::super::HudCursorArt::ClientDat);
        let art = params.get(app.world()).unwrap();
        let resolved = art
            .resolve(MenuRoute::Magic, &page_for(CataloguePhase::Browse), &[])
            .unwrap();
        assert!(
            resolved.list.is_some(),
            "ClientDat restores the sprite body"
        );
    }

    #[test]
    fn category_rows_keep_provider_identity_focus_and_source_lifetime() {
        use super::super::menu_navigation::{
            MenuNavigationPlugin, MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction,
            MenuRowId, MenuVerticalPolicy,
        };
        for route in [MenuRoute::Magic, MenuRoute::Abilities] {
            let mut app = App::new();
            app.add_plugins(MenuNavigationPlugin)
                .init_resource::<CatalogueModels>()
                .init_resource::<CursorArt>()
                .insert_resource(CatalogueCursorReady(true))
                .insert_resource(super::super::menu_navigation::ProviderMenuInputAvailable)
                .insert_resource(CatalogueChatAnchor {
                    revision: 1,
                    geometry: Some(super::super::catalogue_layout::CatalogueChatGeometry {
                        viewport: Vec2::new(1280.0, 720.0),
                        exposed_top: None,
                        collapsed_bottom: 704.0,
                    }),
                })
                .insert_resource(InputMode::Menu(crate::MenuStack::direct(
                    MenuKind::Provided {
                        route,
                        page: MenuPageId::ROOT,
                    },
                )))
                .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
            synthetic_art(&mut app);
            synthetic_cursor(&mut app);
            let labels: Vec<_> = match route {
                MenuRoute::Magic => MagicCategory::ALL.iter().map(|c| c.label()).collect(),
                _ => AbilityCategory::ALL.iter().map(|c| c.label()).collect(),
            };
            let rows: Vec<_> = labels
                .iter()
                .enumerate()
                .map(|(i, label)| MenuProviderRow {
                    id: MenuRowId(100 + i as u64),
                    label: (*label).into(),
                    help: String::new(),
                    enabled: i != 1,
                    action: MenuRowAction::OpenPage(MenuPageId(1)),
                })
                .collect();
            let owner = MenuProviderId("shared-categories");
            {
                let mut providers = app.world_mut().resource_mut::<MenuProviders>();
                providers.register(route, owner).unwrap();
                providers
                    .publish(
                        route,
                        owner,
                        MenuPageId::ROOT,
                        MenuVerticalPolicy::Wrap,
                        "Categories".into(),
                        rows.clone(),
                    )
                    .unwrap();
                providers
                    .publish(
                        route,
                        owner,
                        MenuPageId(1),
                        MenuVerticalPolicy::Wrap,
                        "Content".into(),
                        vec![],
                    )
                    .unwrap();
            }
            {
                let mut models = app.world_mut().resource_mut::<CatalogueModels>();
                let pages = match route {
                    MenuRoute::Magic => &mut models.magic,
                    _ => &mut models.abilities,
                };
                pages.insert(
                    MenuPageId::ROOT,
                    CataloguePage::new(CataloguePhase::Categories),
                );
                let mut retained = CataloguePage::new(CataloguePhase::Browse);
                retained.retain_categories = true;
                retained.icons = Some(BTreeMap::new());
                pages.insert(MenuPageId(1), retained);
            }
            for retained in [false, true, false] {
                {
                    let mut mode = app.world_mut().resource_mut::<InputMode>();
                    let InputMode::Menu(stack) = &mut *mode else {
                        panic!("menu")
                    };
                    if retained {
                        stack.push(MenuKind::Provided {
                            route,
                            page: MenuPageId(1),
                        });
                    } else if stack.levels.len() > 1 {
                        assert!(stack.pop());
                    }
                    stack.levels[0].cursor = 2;
                }
                app.update();
                let world = app.world_mut();
                let list = world.query::<&MenuList>().single(world).unwrap();
                assert_eq!(
                    list.rows
                        .iter()
                        .map(|r| r.label.as_str())
                        .collect::<Vec<_>>(),
                    labels
                );
                assert_eq!(list.cursor, Some(2));
                assert_eq!(list.focused, !retained);
                assert!(!list.rows[1].enabled);
                let hits: Vec<_> = world.query::<&Row>().iter(world).collect();
                assert_eq!(hits.len(), rows.len());
                for hit in hits {
                    assert_eq!(hit.selection.projection.route, route);
                    assert_eq!(hit.selection.projection.page, MenuPageId::ROOT);
                    assert_eq!(hit.selection.row, rows[hit.slot].id);
                    assert_eq!(hit.inactive, retained);
                }
                assert!(world.query::<&Text>().iter(world).any(|t| t.0
                    == if route == MenuRoute::Magic {
                        "Magic Spells"
                    } else {
                        "Abilities"
                    }));
                if !retained {
                    assert!(world
                        .query::<&CataloguePanelRequest>()
                        .single(world)
                        .unwrap()
                        .required_quads
                        .is_empty());
                }
            }
            app.world_mut().resource_mut::<UiElementDatRoot>().0 = None;
            app.update();
            let world = app.world_mut();
            assert_eq!(world.query::<&Surface>().iter(world).count(), 0);
            assert_eq!(world.query::<&MenuList>().iter(world).count(), 0);
            assert_eq!(world.query::<&Row>().iter(world).count(), 0);
        }
    }

    #[test]
    fn manual_pick_color_overrides_selected_and_dim_without_changing_ordinary_status_colors() {
        assert_eq!(MANUAL_MOVING_TEXT_ARGB, 0x80804020);
        for selected in [false, true] {
            for dim in [false, true] {
                assert_eq!(
                    spell_row_color(selected, dim, true),
                    Color::srgb_u8(255, 128, 64)
                );
                assert_eq!(
                    spell_row_color(selected, dim, false),
                    row_color(selected, dim)
                );
            }
        }
    }
    #[test]
    fn prepared_rows_track_real_hover_updates_without_activation_and_keep_selection_validation() {
        use super::super::menu_navigation::{
            MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction, MenuRowId,
            MenuSelectionError, MenuVerticalPolicy,
        };
        use bevy::picking::backend::HitData;
        use bevy::picking::hover::{update_is_hovered, HoverMap};
        use bevy::picking::pointer::PointerId;
        let route = MenuRoute::Magic;
        let page = MagicCategory::White.page();
        let owner = MenuProviderId("prepared-hover-test");
        let mut providers = MenuProviders::default();
        providers.register(route, owner).unwrap();
        let content = || {
            vec![
                MenuProviderRow {
                    id: MenuRowId(10),
                    label: "First".into(),
                    help: String::new(),
                    enabled: true,
                    action: MenuRowAction::ReadOnly,
                },
                MenuProviderRow {
                    id: MenuRowId(20),
                    label: "Unavailable".into(),
                    help: String::new(),
                    enabled: false,
                    action: MenuRowAction::ReadOnly,
                },
                MenuProviderRow {
                    id: MenuRowId(30),
                    label: "Last".into(),
                    help: String::new(),
                    enabled: true,
                    action: MenuRowAction::ReadOnly,
                },
            ]
        };
        let key = providers
            .publish(
                route,
                owner,
                page,
                MenuVerticalPolicy::Wrap,
                "Magic List".into(),
                content(),
            )
            .unwrap();
        let mut app = App::new();
        app.insert_resource(providers)
            .insert_resource(InputMode::Menu(crate::MenuStack::direct(
                MenuKind::Provided { route, page },
            )))
            .init_resource::<HoverMap>()
            .add_message::<PointerPress>()
            .add_message::<MenuProviderHovered>()
            .add_message::<MenuRowActivated>()
            .add_message::<CatalogueSortRequested>()
            .add_systems(Update, (update_is_hovered, pointer_intents).chain());
        let spawn = |app: &mut App, slot, row, inactive| {
            app.world_mut()
                .spawn((
                    Button,
                    Row {
                        sort: false,
                        inactive,
                        slot,
                        selection: MenuRowSelection {
                            projection: key,
                            row: MenuRowId(row),
                        },
                    },
                ))
                .id()
        };
        let first = spawn(&mut app, 0, 10, false);
        let disabled = spawn(&mut app, 1, 20, false);
        let last = spawn(&mut app, 2, 30, false);
        let inactive = spawn(&mut app, 0, 10, true);
        let descendant = app.world_mut().spawn(ChildOf(last)).id();
        let hover = |app: &mut App, target: Entity| {
            let mut hits = bevy::ecs::entity::EntityHashMap::default();
            hits.insert(target, HitData::new(Entity::PLACEHOLDER, 0.0, None, None));
            app.world_mut()
                .resource_mut::<HoverMap>()
                .insert(PointerId::Mouse, hits);
            app.update();
            app.world_mut()
                .resource_mut::<Messages<MenuProviderHovered>>()
                .drain()
                .map(|event| event.0)
                .collect::<Vec<_>>()
        };
        let events = hover(&mut app, descendant);
        assert_eq!(
            events,
            [MenuRowSelection {
                projection: key,
                row: MenuRowId(30)
            }]
        );
        assert_eq!(app.world().get::<Hovered>(last), Some(&Hovered(true)));
        assert_eq!(
            app.world()
                .resource::<MenuProviders>()
                .resolve(events[0])
                .unwrap()
                .id,
            MenuRowId(30)
        );
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu owner");
        };
        assert_eq!(
            stack.current().unwrap().cursor,
            0,
            "only the provider input owner writes the cursor"
        );
        assert!(
            hover(&mut app, descendant).is_empty(),
            "unchanged hover does not repeat the intent"
        );
        let events = hover(&mut app, disabled);
        assert_eq!(
            events,
            [MenuRowSelection {
                projection: key,
                row: MenuRowId(20)
            }]
        );
        assert_eq!(
            app.world().resource::<MenuProviders>().resolve(events[0]),
            Err(MenuSelectionError::DisabledRow)
        );
        assert!(hover(&mut app, inactive).is_empty());
        let events = hover(&mut app, first);
        assert_eq!(
            events,
            [MenuRowSelection {
                projection: key,
                row: MenuRowId(10)
            }]
        );
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .clear_page(route, page);
        let replacement = app
            .world_mut()
            .resource_mut::<MenuProviders>()
            .publish(
                route,
                owner,
                page,
                MenuVerticalPolicy::Wrap,
                "Magic List".into(),
                content(),
            )
            .unwrap();
        assert_ne!(key, replacement);
        let events = hover(&mut app, descendant);
        assert_eq!(
            events,
            [MenuRowSelection {
                projection: key,
                row: MenuRowId(30)
            }]
        );
        assert_eq!(
            app.world().resource::<MenuProviders>().resolve(events[0]),
            Err(MenuSelectionError::StaleProjection)
        );
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        assert!(hover(&mut app, first).is_empty());
        app.world_mut().entity_mut(first).despawn();
        app.world_mut().entity_mut(last).despawn();
        assert!(hover(&mut app, disabled).is_empty());
        assert!(app
            .world()
            .resource::<Messages<MenuRowActivated>>()
            .is_empty());
        assert!(app
            .world()
            .resource::<Messages<CatalogueSortRequested>>()
            .is_empty());
    }

    #[test]
    fn options_press_emits_one_qualified_request_and_inactive_list_press_is_inert() {
        use super::super::menu_navigation::{
            MenuProviderId, MenuProviders, MenuRowId, MenuVerticalPolicy,
        };
        use bevy::camera::NormalizedRenderTarget;
        use bevy::picking::backend::HitData;
        use bevy::picking::events::Pointer;
        use bevy::picking::pointer::{Location, PointerButton, PointerId};
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("catalogue-pointer-test");
        providers.register(MenuRoute::Magic, owner).unwrap();
        let key = providers
            .publish(
                MenuRoute::Magic,
                owner,
                MagicCategory::White.page(),
                MenuVerticalPolicy::Wrap,
                "Magic List".into(),
                vec![],
            )
            .unwrap();
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(crate::MenuStack::direct(
            MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page(),
            },
        )))
        .add_message::<PointerPress>()
        .add_message::<MenuProviderHovered>()
        .add_message::<MenuRowActivated>()
        .add_message::<CatalogueSortRequested>()
        .add_systems(Update, pointer_intents);
        let selection = MenuRowSelection {
            projection: key,
            row: MenuRowId(0),
        };
        let active = app
            .world_mut()
            .spawn(Row {
                sort: true,
                inactive: false,
                slot: 0,
                selection,
            })
            .id();
        let inactive = app
            .world_mut()
            .spawn(Row {
                sort: false,
                inactive: true,
                slot: 0,
                selection,
            })
            .id();
        let press = |entity| PointerPress {
            entity,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: NormalizedRenderTarget::None {
                        width: 1280,
                        height: 720,
                    },
                    position: Vec2::ZERO,
                },
            ),
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            count: 1,
        };
        app.world_mut()
            .resource_mut::<Messages<PointerPress>>()
            .write(press(active));
        app.world_mut()
            .resource_mut::<Messages<PointerPress>>()
            .write(press(inactive));
        app.world_mut().run_schedule(Update);
        assert_eq!(
            app.world()
                .resource::<Messages<CatalogueSortRequested>>()
                .len(),
            1
        );
        assert!(app
            .world()
            .resource::<Messages<MenuRowActivated>>()
            .is_empty());
        app.world_mut().run_schedule(Update);
        assert_eq!(
            app.world()
                .resource::<Messages<CatalogueSortRequested>>()
                .len(),
            1
        );
        let requests = app.world().resource::<Messages<CatalogueSortRequested>>();
        let mut cursor = bevy::ecs::message::MessageCursor::default();
        let event = cursor.read(requests).next().unwrap();
        assert_eq!(event.projection, key);
        assert!(!event.cancel);
    }
    #[test]
    fn root_categories_are_complete_and_not_numeric_metadata_order() {
        assert_eq!(
            MagicCategory::ALL.map(MagicCategory::discriminator),
            [1, 2, 5, 4, 3, 6, 7, 8]
        );
        assert_eq!(
            AbilityCategory::ALL.map(AbilityCategory::label),
            [
                "Job Traits",
                "Job Abil.",
                "Weapon Skl.",
                "Ranged Atk.",
                "Mount",
                "Pet Command"
            ]
        );
        assert_eq!(row_color(true, true), selected_color());
        assert_ne!(row_color(false, true), row_color(false, false));
    }
    #[test]
    fn selectable_presenters_do_not_imply_cursor_or_chat_readiness() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .insert_resource(super::super::HudCursorArt::ClientDat);
        app.add_plugins(MagicMenuPresentationPlugin);
        app.update();
        let available = app.world().resource::<CataloguePresentationAvailable>();
        assert!(available.magic && !available.abilities);
        assert!(!app.world().resource::<CatalogueCursorReady>().0);
        assert!(app
            .world()
            .resource::<CatalogueChatAnchor>()
            .geometry
            .is_none());
    }
    #[test]
    fn empty_surface_tracks_completed_anchor_and_self_panel_without_reserving_chat() {
        use super::super::menu_navigation::{
            MenuNavigationPlugin, MenuProviderId, MenuProviders, MenuVerticalPolicy,
            ProviderMenuInputAvailable,
        };
        let mut app = App::new();
        synthetic_art(&mut app);
        app.add_systems(Startup, super::super::party_frame::spawn_party_frames);
        app.add_plugins(MenuNavigationPlugin)
            .init_resource::<CatalogueModels>()
            .init_resource::<CursorArt>()
            .insert_resource(CatalogueCursorReady(true))
            .insert_resource(ProviderMenuInputAvailable)
            .insert_resource(CatalogueChatAnchor {
                revision: 1,
                geometry: Some(super::super::catalogue_layout::CatalogueChatGeometry {
                    viewport: Vec2::new(1280.0, 720.0),
                    exposed_top: None,
                    collapsed_bottom: 704.0,
                }),
            })
            .insert_resource(InputMode::Menu(crate::MenuStack::direct(
                MenuKind::Provided {
                    route: MenuRoute::Magic,
                    page: MagicCategory::White.page(),
                },
            )))
            .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
        {
            let mut providers = app.world_mut().resource_mut::<MenuProviders>();
            let owner = MenuProviderId("surface-test");
            providers.register(MenuRoute::Magic, owner).unwrap();
            providers
                .publish(
                    MenuRoute::Magic,
                    owner,
                    MagicCategory::White.page(),
                    MenuVerticalPolicy::Wrap,
                    "Magic List".into(),
                    vec![],
                )
                .unwrap();
        }
        app.world_mut()
            .resource_mut::<CatalogueModels>()
            .magic
            .insert(
                MagicCategory::White.page(),
                CataloguePage {
                    empty: "No spells learned.".into(),
                    icons: Some(BTreeMap::new()),
                    counters: vec![CatalogueCounter::Magic {
                        cost: Some(0),
                        next: Some(0),
                    }],
                    ..CataloguePage::new(CataloguePhase::Browse)
                },
            );
        app.update();
        let solo = {
            let world = app.world_mut();
            let mut roots = world.query::<(Entity, &super::super::party_frame::PartyFrameRoot)>();
            roots
                .iter(world)
                .find(|(_, root)| root.party_no == 0)
                .unwrap()
                .0
        };
        app.world_mut().entity_mut(solo).insert((
            ComputedNode {
                size: Vec2::new(112.0, 32.0),
                ..default()
            },
            UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
                1208.0, 688.0,
            ))),
            InheritedVisibility::VISIBLE,
        ));
        app.update();
        let first = {
            let world = app.world_mut();
            let mut q = world.query::<(Entity, &Surface)>();
            let (entity, surface) = q.single(world).unwrap();
            assert_eq!(
                surface.self_top,
                Some(672.0 - style::space::TITLE_PROTRUSION.pt())
            );
            entity
        };
        {
            let world = app.world_mut();
            let mut q = world.query_filtered::<(
                &Node,
                Option<&super::super::layout::HudPlace>,
                Option<&super::super::menu::MainMenu>,
            ), With<CataloguePanel>>();
            assert!(q.iter(world).any(|(node, column, menu)| node.height
                == style::Length::points(CATALOGUE_HEIGHT).val()
                && node.margin.top == Val::Px(504.0)
                && column.is_none()
                && menu.is_none()));
        }
        app.world_mut()
            .get_mut::<ComputedNode>(solo)
            .unwrap()
            .size
            .y = 48.0;
        app.update();
        {
            let world = app.world_mut();
            let mut q = world.query::<(Entity, &Surface)>();
            let (entity, surface) = q.single(world).unwrap();
            assert_ne!(entity, first);
            assert_eq!(
                surface.self_top,
                Some(664.0 - style::space::TITLE_PROTRUSION.pt())
            );
        }
        let expected = 664.0 - style::space::TITLE_PROTRUSION.pt();
        let pane_top = expected - COUNTER_PANE_HEIGHT - 2.0;
        let assert_counter = |app: &mut App, top: Option<f32>| {
            let world = app.world_mut();
            let mut surfaces = world.query::<&Surface>();
            assert_eq!(surfaces.single(world).unwrap().self_top, top);
            let mut counters = world.query_filtered::<&Node, With<CataloguePanel>>();
            let matches = counters
                .iter(world)
                .filter(|node| {
                    node.height == style::Length::points(COUNTER_PANE_HEIGHT).val()
                        && node.width == style::Length::points(COUNTER_PANE_WIDTH).val()
                })
                .collect::<Vec<_>>();
            assert_eq!(matches.len(), usize::from(top.is_some()));
            if top.is_some() {
                assert_eq!(matches[0].margin.top, Val::Px(pane_top));
            }
        };
        app.world_mut().entity_mut(solo).insert((
            ComputedNode {
                size: Vec2::new(224.0, 96.0),
                inverse_scale_factor: 0.5,
                ..default()
            },
            UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
                2416.0, 1376.0,
            ))),
        ));
        app.update();
        assert_counter(&mut app, Some(expected));
        let others = {
            let world = app.world_mut();
            let mut roots = world.query::<(Entity, &super::super::party_frame::PartyFrameRoot)>();
            roots
                .iter(world)
                .filter_map(|(entity, root)| (root.party_no != 0).then_some(entity))
                .collect::<Vec<_>>()
        };
        for entity in &others {
            app.world_mut().entity_mut(*entity).insert((
                Node::default(),
                ComputedNode {
                    size: Vec2::new(112.0, 32.0),
                    ..default()
                },
                UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
                    1208.0, 400.0,
                ))),
                Visibility::Inherited,
                InheritedVisibility::VISIBLE,
            ));
        }
        app.world_mut().entity_mut(solo).insert(Visibility::Hidden);
        app.update();
        assert_counter(&mut app, None);
        app.world_mut()
            .entity_mut(solo)
            .insert((Visibility::Inherited, InheritedVisibility::default()));
        app.update();
        assert_counter(&mut app, None);
        app.world_mut()
            .entity_mut(solo)
            .insert(InheritedVisibility::VISIBLE);
        app.update();
        assert_counter(&mut app, Some(expected));
        let duplicate = app
            .world_mut()
            .spawn((
                super::super::party_frame::PartyFrameRoot { party_no: 0 },
                Node::default(),
                ComputedNode {
                    size: Vec2::new(112.0, 32.0),
                    ..default()
                },
                UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
                    1208.0, 688.0,
                ))),
                Visibility::Inherited,
                InheritedVisibility::VISIBLE,
            ))
            .id();
        app.update();
        assert_counter(&mut app, None);
        app.world_mut().entity_mut(duplicate).despawn();
        app.world_mut()
            .entity_mut(solo)
            .remove::<super::super::party_frame::PartyFrameRoot>();
        app.update();
        assert_counter(&mut app, None);
        app.world_mut()
            .entity_mut(solo)
            .insert(super::super::party_frame::PartyFrameRoot { party_no: 0 });
        app.update();
        assert_counter(&mut app, Some(expected));
        app.world_mut().get_mut::<Node>(solo).unwrap().display = Display::None;
        app.update();
        assert_counter(&mut app, None);
        app.world_mut().get_mut::<Node>(solo).unwrap().display = Display::Flex;
        app.update();
        assert_counter(&mut app, Some(expected));
        for entity in others {
            assert!(app.world().get_entity(entity).is_ok());
            assert_eq!(
                app.world().get::<ComputedNode>(entity).unwrap().size(),
                Vec2::new(112.0, 32.0)
            );
            assert_eq!(
                app.world()
                    .get::<UiGlobalTransform>(entity)
                    .unwrap()
                    .translation
                    .y,
                400.0
            );
            assert_eq!(
                app.world().get::<Visibility>(entity),
                Some(&Visibility::Inherited)
            );
        }
        app.world_mut()
            .resource_mut::<CatalogueChatAnchor>()
            .geometry = None;
        app.update();
        {
            let world = app.world_mut();
            let mut query = world.query::<&Surface>();
            assert_eq!(query.iter(world).count(), 0);
        }
        assert!(app.world().get_entity(solo).is_ok());
    }
    #[test]
    fn self_window_anchor_rejects_unsettled_or_nonfinite_completed_geometry() {
        let node = Node::default();
        let transform = UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
            2416.0, 1376.0,
        )));
        for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let computed = ComputedNode {
                size: Vec2::new(224.0, 64.0),
                inverse_scale_factor: scale,
                ..default()
            };
            assert!(self_window_top(
                &node,
                &computed,
                &transform,
                &Visibility::Inherited,
                &InheritedVisibility::VISIBLE
            )
            .is_none());
        }
        for height in [0.0, f32::NAN, f32::INFINITY] {
            let computed = ComputedNode {
                size: Vec2::new(224.0, height),
                inverse_scale_factor: 0.5,
                ..default()
            };
            assert!(self_window_top(
                &node,
                &computed,
                &transform,
                &Visibility::Inherited,
                &InheritedVisibility::VISIBLE
            )
            .is_none());
        }
    }
    #[test]
    fn counter_cells_fit_full_values_without_padding_or_overlapping_the_label() {
        for (label, value) in [
            ("MP Cost", "0"),
            ("MP Cost", "65535"),
            ("MP Cost", "--"),
            ("Next", "0:00"),
            ("Next", "1092:15"),
            ("Next", "71582788:15"),
            ("Next", "--:--"),
            ("TP", "4294967295"),
        ] {
            let font_size = counter_font_size(label, value);
            let label_width = crate::ui_font::text_width_px(label, COUNTER_FONT_SIZE);
            let value_width = COUNTER_CONTENT_WIDTH - label_width - COUNTER_CELL_GAP;
            assert!(crate::ui_font::text_width_px(label, font_size) <= label_width + 0.001);
            assert!(crate::ui_font::text_width_px(value, font_size) <= value_width + 0.001);
            assert!(font_size >= 10.0);
            assert!(!label.ends_with(' ') && !value.starts_with(' '));
        }
    }
    #[test]
    fn counter_row_spawns_distinct_oblique_cells_with_a_right_aligned_value() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(Node {
                    width: Val::Px(COUNTER_PANE_WIDTH),
                    ..default()
                })
                .with_children(|panel| counter_row(panel, "Next", "71582788:15"));
        });
        app.update();
        let world = app.world_mut();
        let mut labels=world.query_filtered::<(&Text,&Node,Has<super::super::typography::CatalogueItalic>),With<CounterLabel>>();
        let (label, node, italic) = labels.single(world).unwrap();
        assert_eq!(label.0, "Next");
        assert_eq!(node.position_type, PositionType::Relative);
        assert!(italic);
        let mut values = world.query_filtered::<(
            &Text,
            &Node,
            &TextLayout,
            Has<super::super::typography::CatalogueItalic>,
            Has<super::super::menu_help_bar::MenuHelpCounter>,
        ), With<CounterValue>>();
        let (value, node, layout, italic, help_writer) = values.single(world).unwrap();
        assert_eq!(value.0, "71582788:15");
        assert_eq!(layout.justify, Justify::Right);
        assert!(italic && !help_writer);
        assert_eq!(node.position_type, PositionType::Relative);
        assert_eq!(node.overflow, Overflow::default());
        let value_entity = {
            let mut entities = world.query_filtered::<Entity, With<CounterValue>>();
            entities.single(world).unwrap()
        };
        let parent = world.get::<ChildOf>(value_entity).unwrap().parent();
        let container = world.get::<Node>(parent).unwrap();
        assert_eq!(container.flex_grow, 1.0);
        assert_eq!(container.justify_content, JustifyContent::FlexEnd);
    }

    #[test]
    fn owned_cursor_is_ready_without_installed_art_and_swaps_with_the_selection() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<super::super::HudCursorArt>();
        app.add_plugins(MagicMenuPresentationPlugin);
        app.update();
        assert!(app.world().resource::<CatalogueCursorReady>().0);
        let art = app.world().resource::<CursorArt>();
        assert!(art.frames.is_none(), "owned loads no retail frames");
        let epoch = art.epoch;
        *app.world_mut().resource_mut::<super::super::HudCursorArt>() =
            super::super::HudCursorArt::ClientDat;
        app.update();
        assert!(!app.world().resource::<CatalogueCursorReady>().0);
        assert!(app.world().resource::<CursorArt>().epoch > epoch);
    }
}
