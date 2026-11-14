//! Concrete root Magic and Abilities surfaces. Shared navigation owns their input.

use super::catalogue_layout::{
    CatalogueChatAnchor, CatalogueLayoutPlugin, CataloguePanel, CATALOGUE_HEIGHT, CATALOGUE_WIDTH,
};
use super::item_dat_root::ItemDatRoot;
use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProjectionKey, MenuProviderHovered, MenuRoute,
    MenuRowSelection,
};
use super::{chrome, list_view, style};
use crate::byte_space_ui::{ByteSpaceUiAvailable, ByteSpaceUiQuad};
use crate::catalogue_art::{
    CatalogueArt, CatalogueArtTheme, CatalogueBody, CatalogueBodyProfile, CatalogueBodyStyle,
    CatalogueCaption, CatalogueKind, CatalogueOrdinaryFace, CatalogueOrdinaryFaceSelection,
    CatalogueTheme, PreparedCatalogueElement, PreparedCatalogueSurface,
};
use crate::catalogue_panel_gate::{
    CataloguePanelGateAvailable, CataloguePanelImageDependencies, CataloguePanelRequest,
};
use crate::ui_element_atlas::{
    spawn_element_quads, UiElementAtlas, UiElementDatRoot, UiElementQuad,
};
use crate::{InputMode, MenuKind};
use bevy::ecs::system::SystemParam;
use bevy::picking::{events::PointerPress, hover::Hovered};
use bevy::prelude::*;
use bevy::ui_widgets::Button;
use ffxi_dat::catalogue_icons::{CatalogueIconOption, CatalogueIconSelectors};
use ffxi_dat::command_text::CommandOrdinal;
use ffxi_dat::DatRoot;
use std::collections::BTreeMap;
use std::sync::Arc;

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
pub struct CatalogueArtAccess<'w> {
    pub(super) art: Option<Res<'w, CatalogueArt>>,
    ordinary_face: Option<Res<'w, CatalogueOrdinaryFaceSelection>>,
    anchor: Option<Res<'w, CatalogueChatAnchor>>,
    appearance: Option<Res<'w, CatalogueAppearance>>,
    theme: Option<Res<'w, CatalogueArtTheme>>,
    item: Option<Res<'w, ItemDatRoot>>,
    ui: Option<Res<'w, UiElementDatRoot>>,
    runner: Option<Res<'w, ByteSpaceUiAvailable>>,
    gate: Option<Res<'w, CataloguePanelGateAvailable>>,
    pub(super) images: Option<Res<'w, Assets<Image>>>,
}
impl CatalogueArtAccess<'_> {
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
    pub(super) fn ordinary_face(&self) -> Option<CatalogueOrdinaryFace> {
        self.ordinary_face.as_deref().and_then(|face| face.0)
    }
    pub(super) fn ordinary_line(&self, text: &str, width: f32) -> Option<OrdinaryLineArt> {
        let Some(face) = self.ordinary_face() else {
            return Some(OrdinaryLineArt::Compatibility);
        };
        self.identity()?;
        if self
            .anchor
            .as_deref()
            .and_then(|anchor| anchor.geometry)
            .is_some_and(|geometry| geometry.viewport != Vec2::new(1280.0, 720.0))
        {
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
    pub fn help_ready(&self, title: &str, hints: &[&str]) -> bool {
        self.ordinary_line(title, 104.0).is_some()
            && hints
                .iter()
                .all(|hint| self.ordinary_line(hint, 1008.0).is_some())
    }
    pub fn page_ready_with_title(
        &self,
        route: MenuRoute,
        model: &CataloguePage,
        title: &str,
        rows: &[super::menu_navigation::MenuProviderRow],
    ) -> bool {
        self.ordinary_line(title, 104.0).is_some() && self.page_ready(route, model, rows)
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
        self.resolve(route, model, rows).is_some()
    }
    fn resolve(
        &self,
        route: MenuRoute,
        model: &CataloguePage,
        rows: &[super::menu_navigation::MenuProviderRow],
    ) -> Option<ResolvedArt> {
        if matches!(
            model.context,
            CataloguePageContext::WorldMagicCategories
                | CataloguePageContext::WorldAbilityCategories
        ) {
            return None;
        }
        let identity = self.identity()?;
        let art = self.art.as_deref()?;
        let kind = match route {
            MenuRoute::Magic => CatalogueKind::Magic,
            MenuRoute::Abilities => CatalogueKind::Abilities,
            _ => return None,
        };
        let profile = identity.appearance.body_profile;
        let categories = if model.phase == CataloguePhase::Categories || model.retain_categories {
            let style = if model.phase == CataloguePhase::Categories {
                CatalogueBodyStyle::Highlighted
            } else {
                CatalogueBodyStyle::Standard
            };
            Some(OwnedArtSurface::from(
                art.categories(kind, Some(style), profile).ok()?,
            ))
        } else {
            None
        };
        let category_header = if categories.is_some() && route == MenuRoute::Abilities {
            Some(art.ability_category_header().ok()?.clone())
        } else {
            None
        };
        let options = if model.phase != CataloguePhase::Categories
            && model.options != CatalogueOptions::None
            && model.authored_options
        {
            let style = if model.phase == CataloguePhase::SortOptions {
                CatalogueBodyStyle::Highlighted
            } else {
                CatalogueBodyStyle::Standard
            };
            Some(OwnedArtSurface::from(
                art.options(kind, Some(style), profile).ok()?,
            ))
        } else {
            None
        };
        let list = if model.phase != CataloguePhase::Categories {
            let style = match model.phase {
                CataloguePhase::Browse
                | CataloguePhase::ManualSource
                | CataloguePhase::ManualDestination => CatalogueBodyStyle::Highlighted,
                CataloguePhase::SortOptions | CataloguePhase::SortConfirmation => {
                    CatalogueBodyStyle::Standard
                }
                CataloguePhase::Categories => unreachable!(),
            };
            Some(
                art.body(CatalogueBody::List, Some(style), profile)
                    .ok()?
                    .clone(),
            )
        } else {
            None
        };
        let confirmation = if model.phase == CataloguePhase::SortConfirmation {
            Some(OwnedArtSurface {
                body: art
                    .body(
                        CatalogueBody::Confirmation,
                        Some(CatalogueBodyStyle::Highlighted),
                        profile,
                    )
                    .ok()?
                    .clone(),
                captions: vec![
                    (
                        Vec2::new(15.0, 6.0),
                        art.caption(CatalogueCaption::Yes).ok()?.clone(),
                    ),
                    (
                        Vec2::new(15.0, 22.0),
                        art.caption(CatalogueCaption::No).ok()?.clone(),
                    ),
                    (
                        Vec2::ZERO,
                        art.caption(CatalogueCaption::Commands).ok()?.clone(),
                    ),
                ],
            })
        } else {
            None
        };
        let counter = if !counter_lines(model).is_empty() {
            Some(
                art.body(
                    CatalogueBody::Counter,
                    Some(CatalogueBodyStyle::Standard),
                    profile,
                )
                .ok()?
                .clone(),
            )
        } else {
            None
        };
        let images = self.images.as_deref()?;
        for element in [&counter, &list, &category_header].into_iter().flatten() {
            if !element_present(element, images) {
                return None;
            }
        }
        for surface in [&categories, &options, &confirmation].into_iter().flatten() {
            if !element_present(&surface.body, images)
                || surface
                    .captions
                    .iter()
                    .any(|(_, caption)| !element_present(caption, images))
            {
                return None;
            }
        }
        let mut icons = BTreeMap::new();
        if model.phase != CataloguePhase::Categories {
            let selectors = model.icons.as_ref()?;
            let rows = model
                .sort
                .as_ref()
                .map_or(rows, |sort| sort.list_rows.as_slice());
            for row in rows {
                let icon =
                    match art.icon(*selectors.get(&row.id)?, identity.appearance.icon_option) {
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
                icons.insert(row.id, icon.clone());
            }
        }
        let mut ordinary_rows = BTreeMap::new();
        for row in rows {
            self.ordinary_line(&row.help, 1008.0)?;
        }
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
            .map(|(index, line)| prepare_counter_line(art, images, line, index))
            .collect::<Option<Vec<_>>>()?;
        Some(ResolvedArt {
            categories,
            category_header,
            options,
            icons,
            counter,
            list,
            confirmation,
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
struct OwnedArtSurface {
    body: PreparedCatalogueElement,
    captions: Vec<(Vec2, PreparedCatalogueElement)>,
}
impl From<PreparedCatalogueSurface<'_>> for OwnedArtSurface {
    fn from(surface: PreparedCatalogueSurface<'_>) -> Self {
        Self {
            body: surface.body.clone(),
            captions: surface
                .captions
                .into_iter()
                .map(|caption| (caption.resting_origin, caption.element.clone()))
                .collect(),
        }
    }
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
) -> Option<CounterLineArt> {
    if !line.glyph_qualified {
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
    categories: Option<OwnedArtSurface>,
    category_header: Option<PreparedCatalogueElement>,
    options: Option<OwnedArtSurface>,
    icons: BTreeMap<super::menu_navigation::MenuRowId, PreparedCatalogueElement>,
    counter: Option<PreparedCatalogueElement>,
    list: Option<PreparedCatalogueElement>,
    confirmation: Option<OwnedArtSurface>,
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
    Manual,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogueCounter {
    Magic {
        cost: Option<u16>,
        next: Option<u16>,
    },
    Next(u32),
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
                    .before(chrome::apply_panel_chrome),
            );
    }
}
fn load_cursor(
    root: Option<Res<UiElementDatRoot>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    images: Option<ResMut<Assets<Image>>>,
    mut art: ResMut<CursorArt>,
    mut ready: ResMut<CatalogueCursorReady>,
) {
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

#[derive(Component)]
struct Surface {
    key: MenuProjectionKey,
    cursor: usize,
    anchor: u64,
    art: u64,
    prepared_art: CatalogueArtIdentity,
    page: CataloguePage,
    self_top: Option<f32>,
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
    parent.spawn((
        Text::new(label),
        style::text_font(14.0),
        style::text_outline(),
        TextColor(color),
        TextLayout {
            linebreak: bevy::text::LineBreak::NoWrap,
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(left),
            top: Val::Px(top),
            width: Val::Px(width),
            height: Val::Px(18.0),
            overflow: Overflow::clip(),
            ..default()
        },
    ));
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

// Disabled styling follows native capability status; it does not establish original admission policy.
pub(super) fn caption_status(selected: bool, enabled: bool) -> (Vec2, u32) {
    match (selected, enabled) {
        (true, true) => (Vec2::splat(-1.0), 0x80805020),
        (true, false) => (Vec2::ONE, 0x40402810),
        (false, false) => (Vec2::ZERO, 0x40404040),
        (false, true) => (Vec2::ZERO, 0x80808080),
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
    frames: &[Vec<UiElementQuad>],
    target_first_corner: Vec2,
    subtrees: &mut Vec<Entity>,
) {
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
        position_type: PositionType::Absolute,
        left: Val::Px(0.0),
        top: Val::Px(0.0),
        width: Val::Px(180.0),
        height: Val::Px(16.0),
        ..default()
    }
}

const COUNTER_PANE_WIDTH: f32 = 112.0;
const COUNTER_CONTENT_WIDTH: f32 = 100.0;
const COUNTER_PANE_HEIGHT: f32 = 42.0;
const COUNTER_CELL_GAP: f32 = 6.0;
const COUNTER_FONT_SIZE: f32 = 11.0;

#[derive(Debug, Clone, Copy)]
struct CounterCells {
    label_width: f32,
    value_left: f32,
    value_width: f32,
    font_size: f32,
}
fn counter_cells(label: &str, value: &str) -> CounterCells {
    let label_width = crate::ui_font::text_width_px(label, COUNTER_FONT_SIZE);
    let value_left = label_width + COUNTER_CELL_GAP;
    let value_width = COUNTER_CONTENT_WIDTH - value_left;
    let font_size = crate::ui_font::fit_mono_font_size(value, COUNTER_FONT_SIZE, 1.0, value_width);
    CounterCells {
        label_width,
        value_left,
        value_width,
        font_size,
    }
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
            CatalogueCounter::Tp(value) => vec![CounterLine {
                label: "TP",
                value: value.to_string(),
                glyph_qualified: false,
            }],
        })
        .collect()
}
// Unsupported roles, unavailable values and oversized layouts retain the native text-fit compatibility path.
fn counter_row(parent: &mut ChildSpawnerCommands, index: usize, label: &str, value: &str) {
    let cells = counter_cells(label, value);
    parent
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(5.0),
            top: Val::Px(8.0 + index as f32 * 18.0),
            width: Val::Px(COUNTER_CONTENT_WIDTH),
            height: Val::Px(14.0),
            ..default()
        })
        .with_children(|row| {
            for (is_value, content, left, width, justify) in [
                (false, label, 0.0, cells.label_width, Justify::Left),
                (
                    true,
                    value,
                    cells.value_left,
                    cells.value_width,
                    Justify::Right,
                ),
            ] {
                let mut cell = row.spawn((
                    super::typography::CatalogueItalic,
                    Text::new(content),
                    style::text_font(cells.font_size),
                    style::text_outline(),
                    TextColor(Color::WHITE),
                    TextLayout {
                        justify,
                        linebreak: bevy::text::LineBreak::NoWrap,
                    },
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(left),
                        top: Val::Px(0.0),
                        width: Val::Px(width),
                        height: Val::Px(14.0),
                        ..default()
                    },
                ));
                if is_value {
                    cell.insert(CounterValue);
                } else {
                    cell.insert(CounterLabel);
                }
            }
        });
}
fn section_heading(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    left: f32,
    top: f32,
    width: f32,
) {
    parent.spawn((
        super::typography::CatalogueItalic,
        Text::new(label),
        style::text_font(10.0),
        style::text_outline(),
        TextColor(Color::WHITE),
        TextLayout {
            linebreak: bevy::text::LineBreak::NoWrap,
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(left),
            top: Val::Px(top),
            width: Val::Px(width),
            height: Val::Px(12.0),
            ..default()
        },
    ));
}

fn compatibility_options(
    parent: &mut ChildSpawnerCommands,
    route: MenuRoute,
    key: MenuProjectionKey,
    model: &CataloguePage,
    frames: &[Vec<UiElementQuad>],
    cursor_subtrees: &mut Vec<Entity>,
) {
    parent
        .spawn((
            CataloguePanel,
            // The reference draws this box with the menu window body.
            crate::hud::chrome::PanelChrome::MENU,
            BackgroundColor(style::theme::FRAME_BG),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(16.0),
                top: Val::Px(48.0),
                width: Val::Px(112.0),
                flex_direction: FlexDirection::Column,
                // Room for the heading on the top rule.
                padding: UiRect::top(Val::Px(9.0)),
                // The hint row and one row for each control.
                height: Val::Px(if model.options == CatalogueOptions::AutoManual {
                    58.0
                } else {
                    42.0
                }),
                ..default()
            },
        ))
        .with_children(|panel| {
            // The reference titles the box Option in the ability lists
            // (docs/mighty-strikes-menu-observations.json). The Magic box
            // title was not compared.
            let title = if route == MenuRoute::Abilities {
                "Option"
            } else {
                "Options"
            };
            section_heading(panel, title, 20.0, -5.0, 92.0);
            let mut hint = panel.spawn(Node {
                height: Val::Px(16.0),
                ..default()
            });
            if route == MenuRoute::Magic && model.sort.is_none() {
                hint.insert((
                    Button,
                    Row {
                        sort: true,
                        inactive: false,
                        slot: 0,
                        selection: MenuRowSelection {
                            projection: key,
                            row: super::menu_navigation::MenuRowId(0),
                        },
                    },
                ));
            }
            hint.with_children(|hint| {
                text(
                    hint,
                    model.sort_hint.as_deref().unwrap_or("Sort"),
                    4.0,
                    0.0,
                    108.0,
                    Color::WHITE,
                )
            });
            let controls = model.sort.as_ref().filter(|sort| !sort.confirmation);
            let labels: &[&str] = if model.options == CatalogueOptions::AutoManual {
                &["Auto", "Manual"]
            } else {
                &["Manual"]
            };
            for (index, label) in labels.iter().enumerate() {
                // The reference draws each control on a pill.
                let mut button = panel.spawn(Node {
                    height: Val::Px(16.0),
                    align_items: AlignItems::Center,
                    padding: UiRect::new(Val::Px(14.0), Val::Px(4.0), Val::ZERO, Val::ZERO),
                    ..default()
                });
                if let Some(row) = controls.and_then(|sort| sort.controls.get(index)) {
                    button.insert((
                        Button,
                        Row {
                            sort: false,
                            inactive: false,
                            slot: index,
                            selection: MenuRowSelection {
                                projection: key,
                                row: row.id,
                            },
                        },
                    ));
                }
                let focused = controls.is_some_and(|sort| sort.control_cursor == index);
                button.with_children(|button| {
                    button
                        .spawn(super::menu_list::pill_cell(true, focused))
                        .with_child((
                            Text::new(*label),
                            style::text_font(super::menu_list::LABEL_SIZE),
                            style::text_outline(),
                            TextColor(if focused { selected_color() } else { Color::WHITE }),
                            TextLayout {
                                linebreak: bevy::text::LineBreak::NoWrap,
                                ..default()
                            },
                        ));
                });
            }
            if let Some(sort) = controls {
                spawn_cursor_frames(
                    panel,
                    frames,
                    Vec2::new(-16.0, 20.0 + 16.0 * sort.control_cursor as f32),
                    cursor_subtrees,
                );
            }
        });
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
        if candidates.next().is_some() {
            None
        } else {
            first
        }
    };
    let unchanged = surfaces.iter().any(|(_, s)| {
        s.key == projection.key
            && s.cursor == cursor
            && s.anchor == anchor.revision
            && s.art == art.epoch
            && s.prepared_art == prepared_identity
            && s.page == model
            && s.self_top == self_top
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
        },
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        GlobalZIndex(style::WINDOW_Z),
    ));
    surface_entity.with_children(|surface| {
        if let Some(categories) = &resolved.categories {
            surface
                .spawn((
                    CataloguePanel,
                    Node {
                        position_type: PositionType::Absolute,
                        right: Val::Px(16.0),
                        top: Val::Px(48.0),
                        width: Val::Px(112.0),
                        height: Val::Px(if route == MenuRoute::Magic {
                            138.0
                        } else {
                            106.0
                        }),
                        ..default()
                    },
                ))
                .with_children(|panel| {
                    spawn_prepared(
                        panel,
                        &categories.body,
                        Vec2::ZERO,
                        0x80808080,
                        &mut required,
                    );
                    for (index, (origin, caption)) in categories.captions.iter().enumerate() {
                        let selected = if page == MenuPageId::ROOT {
                            cursor
                        } else {
                            root_cursor
                        } == index;
                        let row = projection
                            .rows
                            .get(index)
                            .filter(|_| page == MenuPageId::ROOT);
                        let (offset, tint) =
                            caption_status(selected, row.is_none_or(|row| row.enabled));
                        spawn_prepared(panel, caption, *origin + offset, tint, &mut required);
                        let mut hit = panel.spawn(Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(2.0),
                            top: Val::Px(4.0 + index as f32 * 16.0),
                            width: Val::Px(108.0),
                            height: Val::Px(16.0),
                            ..default()
                        });
                        if let Some(row) = row {
                            hit.insert((
                                Button,
                                Row {
                                    sort: false,
                                    inactive: false,
                                    slot: index,
                                    selection: MenuRowSelection {
                                        projection: key,
                                        row: row.id,
                                    },
                                },
                            ));
                        }
                        if selected && page == MenuPageId::ROOT {
                            hit.with_children(|r| {
                                spawn_cursor_frames(
                                    r,
                                    art.frames.as_ref().expect("ready cursor"),
                                    Vec2::new(-18.0, 0.0),
                                    &mut cursor_subtrees,
                                )
                            });
                        }
                    }
                    if let Some(header) = &resolved.category_header {
                        spawn_prepared(panel, header, Vec2::ZERO, 0x80808080, &mut required);
                    }
                });
        }
        if page != MenuPageId::ROOT {
            let node = Node {
                position_type: PositionType::Absolute,
                left: Val::Px(16.0),
                top: Val::Px(geometry.top()),
                width: Val::Px(CATALOGUE_WIDTH),
                height: Val::Px(CATALOGUE_HEIGHT),
                ..default()
            };
            surface
                .spawn((CataloguePanel, node))
                .with_children(|panel| {
                    spawn_prepared(
                        panel,
                        resolved.list.as_ref().expect("qualified list body"),
                        Vec2::ZERO,
                        0x80808080,
                        &mut required,
                    );
                    if projection.rows.is_empty() {
                        panel.spawn((
                            Text::new(model.empty.clone()),
                            style::text_font(13.0),
                            style::text_outline(),
                            TextColor(Color::WHITE),
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(33.0),
                                top: Val::Px(4.0),
                                width: Val::Px(146.0),
                                height: Val::Px(68.0),
                                ..default()
                            },
                        ));
                    } else {
                        let start = cursor.saturating_sub(10);
                        let row_pitch = 16.0;
                        for (slot, row) in projection.rows.iter().enumerate().skip(start).take(11) {
                            let top = 4.0 + (slot - start) as f32 * row_pitch;
                            panel
                                .spawn((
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
                                        position_type: PositionType::Absolute,
                                        left: Val::Px(0.0),
                                        top: Val::Px(top),
                                        width: Val::Px(180.0),
                                        height: Val::Px(row_pitch),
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
                                            art.frames.as_ref().expect("ready cursor"),
                                            Vec2::new(-16.0, -2.0),
                                            &mut cursor_subtrees,
                                        );
                                    }
                                });
                        }
                    }
                });
            if model.options != CatalogueOptions::None && !model.authored_options {
                compatibility_options(
                    surface,
                    route,
                    key,
                    &model,
                    art.frames.as_ref().expect("ready cursor"),
                    &mut cursor_subtrees,
                );
            }
            if let Some(options) = &resolved.options {
                surface
                    .spawn((
                        CataloguePanel,
                        Node {
                            position_type: PositionType::Absolute,
                            right: Val::Px(16.0),
                            top: Val::Px(48.0),
                            width: Val::Px(112.0),
                            height: Val::Px(if route == MenuRoute::Magic {
                                58.0
                            } else {
                                42.0
                            }),
                            ..default()
                        },
                    ))
                    .with_children(|panel| {
                        spawn_prepared(panel, &options.body, Vec2::ZERO, 0x80808080, &mut required);
                        if route == MenuRoute::Magic && model.sort.is_none() {
                            panel.spawn((
                                Button,
                                Row {
                                    sort: true,
                                    inactive: false,
                                    slot: 0,
                                    selection: MenuRowSelection {
                                        projection: key,
                                        row: super::menu_navigation::MenuRowId(0),
                                    },
                                },
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Px(0.0),
                                    top: Val::Px(9.0),
                                    width: Val::Px(112.0),
                                    height: Val::Px(16.0),
                                    ..default()
                                },
                            ));
                        }
                        let controls = model.sort.as_ref().filter(|s| !s.confirmation);
                        for (index, (origin, caption)) in options.captions.iter().enumerate() {
                            let selected = controls.is_some_and(|s| s.control_cursor == index);
                            let (offset, tint) = caption_status(selected, true);
                            spawn_prepared(panel, caption, *origin + offset, tint, &mut required);
                            if let Some(row) = controls.and_then(|s| s.controls.get(index)) {
                                panel.spawn((
                                    Button,
                                    Row {
                                        sort: false,
                                        inactive: false,
                                        slot: index,
                                        selection: MenuRowSelection {
                                            projection: key,
                                            row: row.id,
                                        },
                                    },
                                    Node {
                                        position_type: PositionType::Absolute,
                                        left: Val::Px(0.0),
                                        top: Val::Px(25.0 + index as f32 * 16.0),
                                        width: Val::Px(112.0),
                                        height: Val::Px(16.0),
                                        ..default()
                                    },
                                ));
                            }
                        }
                        if let Some(sort) = controls {
                            spawn_cursor_frames(
                                panel,
                                art.frames.as_ref().expect("ready cursor"),
                                Vec2::new(-16.0, 20.0 + 16.0 * sort.control_cursor as f32),
                                &mut cursor_subtrees,
                            );
                        }
                    });
            }
            if let Some(sort) = model.sort.as_ref().filter(|sort| sort.confirmation) {
                let confirmation = resolved
                    .confirmation
                    .as_ref()
                    .expect("qualified confirmation art");
                surface
                    .spawn((
                        CataloguePanel,
                        Node {
                            position_type: PositionType::Absolute,
                            right: Val::Px(16.0),
                            top: Val::Px(124.0),
                            width: Val::Px(112.0),
                            height: Val::Px(42.0),
                            ..default()
                        },
                    ))
                    .with_children(|panel| {
                        spawn_prepared(
                            panel,
                            &confirmation.body,
                            Vec2::ZERO,
                            0x80808080,
                            &mut required,
                        );
                        for (index, (origin, caption)) in confirmation.captions.iter().enumerate() {
                            let selected = index < 2 && sort.control_cursor == index;
                            let (offset, tint) = caption_status(selected, true);
                            spawn_prepared(panel, caption, *origin + offset, tint, &mut required);
                        }
                        for (index, row) in sort.controls.iter().enumerate() {
                            panel.spawn((
                                Button,
                                Row {
                                    sort: false,
                                    inactive: false,
                                    slot: index,
                                    selection: MenuRowSelection {
                                        projection: key,
                                        row: row.id,
                                    },
                                },
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Px(0.0),
                                    top: Val::Px(6.0 + 16.0 * index as f32),
                                    width: Val::Px(112.0),
                                    height: Val::Px(16.0),
                                    ..default()
                                },
                            ));
                        }
                        spawn_cursor_frames(
                            panel,
                            art.frames.as_ref().expect("ready cursor"),
                            Vec2::new(-17.0, 4.0 + 16.0 * sort.control_cursor as f32),
                            &mut cursor_subtrees,
                        );
                    });
            }
            if let Some(self_top) = self_top {
                let lines = &resolved.counter_lines;
                if !lines.is_empty() {
                    let node = Node {
                        position_type: PositionType::Absolute,
                        right: Val::Px(16.0),
                        top: Val::Px(self_top - COUNTER_PANE_HEIGHT - 2.0),
                        width: Val::Px(COUNTER_PANE_WIDTH),
                        height: Val::Px(COUNTER_PANE_HEIGHT),
                        ..default()
                    };
                    surface
                        .spawn((CataloguePanel, node))
                        .with_children(|panel| {
                            spawn_prepared(
                                panel,
                                resolved.counter.as_ref().expect("qualified counter body"),
                                Vec2::ZERO,
                                0x80808080,
                                &mut required,
                            );
                            for (index, line) in lines.iter().enumerate() {
                                match line {
                                    CounterLineArt::Glyphs(glyphs) => {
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
                                    CounterLineArt::Compatibility { label, value } => {
                                        counter_row(panel, index, label, value)
                                    }
                                }
                            }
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
        app.world_mut().resource_mut::<CursorArt>().frames = Some(frames);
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
                1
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
                    prepare_counter_line(art, images, line, index),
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
            1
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
                1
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
    fn canonical_cursor_completed_ui_vertices_match_category_and_list_anchors() {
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
            for (categories, selected) in [(true, 0), (false, 0), (false, 1), (false, 10)] {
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
    fn ability_heading_is_required_only_when_its_category_pane_is_present() {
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
            assert_eq!(
                art.page_ready(MenuRoute::Abilities, &categories, &[]),
                !missing
            );
            let mut retained = CataloguePage::new(CataloguePhase::Browse);
            retained.icons = Some(BTreeMap::new());
            retained.retain_categories = true;
            assert_eq!(
                art.page_ready(MenuRoute::Abilities, &retained, &[]),
                !missing
            );
            retained.retain_categories = false;
            assert!(art.page_ready(MenuRoute::Abilities, &retained, &[]));
        }
    }

    #[test]
    fn secondary_chrome_requires_each_body_and_complete_confirmation_captions() {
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
            CatalogueArtKey::Body(
                CatalogueBody::Confirmation,
                CatalogueBodyStyle::Highlighted,
                CatalogueBodyProfile::NormalFramed,
            ),
            CatalogueArtKey::Caption(CatalogueCaption::Yes),
            CatalogueArtKey::Caption(CatalogueCaption::No),
            CatalogueArtKey::Caption(CatalogueCaption::Commands),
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
    fn full_confirmation_preserves_part_order_anchors_and_one_focused_cursor_candidate() {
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
                    page: MenuPageId(257),
                },
            )))
            .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
        let (source, token) = synthetic_art(&mut app);
        synthetic_cursor(&mut app);
        app.world_mut().spawn((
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
        ));
        let row = |id, label: &str| MenuProviderRow {
            id: MenuRowId(id),
            label: label.into(),
            help: String::new(),
            enabled: true,
            action: MenuRowAction::ReadOnly,
        };
        let list = vec![row(77, "Spell")];
        for (phase, page, selected, labels, target, count) in [
            (
                CataloguePhase::SortOptions,
                MenuPageId(257),
                0,
                ["Auto", "Manual"],
                Vec2::new(-16.0, 20.0),
                36,
            ),
            (
                CataloguePhase::SortConfirmation,
                MenuPageId(513),
                1,
                ["Yes", "No"],
                Vec2::new(-17.0, 20.0),
                72,
            ),
        ] {
            let rows = vec![row(1, labels[0]), row(2, labels[1])];
            let mut model = CataloguePage::new(phase);
            model.authored_options = true;
            model.options = CatalogueOptions::AutoManual;
            model.icons = Some(
                [(
                    MenuRowId(77),
                    CatalogueIconSelectors {
                        primary: 1,
                        alternate: 1,
                    },
                )]
                .into_iter()
                .collect(),
            );
            model.counters = vec![CatalogueCounter::Magic {
                cost: Some(8),
                next: Some(5),
            }];
            model.sort = Some(CatalogueSortView {
                list_rows: list.clone(),
                list_cursor: 0,
                controls: rows.clone(),
                control_cursor: selected,
                confirmation: phase == CataloguePhase::SortConfirmation,
            });
            app.world_mut()
                .resource_mut::<CatalogueModels>()
                .magic
                .insert(page, model);
            {
                let mut providers = app.world_mut().resource_mut::<MenuProviders>();
                if providers.owner(MenuRoute::Magic).is_none() {
                    providers
                        .register(MenuRoute::Magic, MenuProviderId("secondary-test"))
                        .unwrap();
                }
                providers
                    .publish(
                        MenuRoute::Magic,
                        MenuProviderId("secondary-test"),
                        page,
                        MenuVerticalPolicy::Wrap,
                        "".into(),
                        rows,
                    )
                    .unwrap();
            }
            {
                let mut mode = app.world_mut().resource_mut::<InputMode>();
                let InputMode::Menu(stack) = &mut *mode else {
                    panic!("catalogue")
                };
                let level = stack.current_mut().unwrap();
                level.kind = MenuKind::Provided {
                    route: MenuRoute::Magic,
                    page,
                };
                level.cursor = selected;
            }
            app.update();
            let world = app.world_mut();
            let mut roots =
                world.query::<(&CataloguePanelRequest, &CataloguePanelImageDependencies)>();
            let (required, subtrees) = {
                let (request, images) = roots.single(world).unwrap();
                (request.required_quads.clone(), images.subtrees.clone())
            };
            assert_eq!(required.len(), count);
            assert_eq!(subtrees.len(), 2);
            for entity in required.iter().take(9) {
                assert_eq!(
                    world
                        .get::<ByteSpaceUiQuad>(*entity)
                        .unwrap()
                        .prepared
                        .loaded_colors[0][0],
                    40
                );
            }
            let frame = subtrees
                .iter()
                .find(|entity| world.get::<CursorFrame>(**entity).unwrap().0 == 0)
                .unwrap();
            let node = world.get::<Node>(*frame).unwrap();
            let (Val::Px(x), Val::Px(y)) = (node.left, node.top) else {
                panic!("absolute cursor")
            };
            let corner =
                pointer_first_corner(&world.resource::<CursorArt>().frames.as_ref().unwrap()[0])
                    .unwrap();
            assert!((Vec2::new(x, y) + corner - target).abs().max_element() < 0.00001);
            let pane = world.get::<ChildOf>(*frame).unwrap().parent();
            assert_eq!(
                world.get::<Node>(pane).unwrap().top,
                Val::Px(if phase == CataloguePhase::SortOptions {
                    48.0
                } else {
                    124.0
                })
            );
            let mut visible = world.query::<(&CursorFrame, &Visibility)>();
            assert_eq!(
                visible
                    .iter(world)
                    .filter(|(_, v)| **v == Visibility::Inherited)
                    .count(),
                1
            );
            if phase == CataloguePhase::SortConfirmation {
                let confirm = &required[13..49];
                assert_eq!(confirm.len(), 36);
                for (index, entity) in confirm.iter().enumerate() {
                    let quad = world.get::<ByteSpaceUiQuad>(*entity).unwrap();
                    assert_eq!(
                        quad.tint_argb,
                        if (19..25).contains(&index) {
                            0x80805020
                        } else {
                            0x80808080
                        }
                    );
                    if index == 11 {
                        let node = world.get::<Node>(*entity).unwrap();
                        assert_eq!((node.left, node.top), (Val::Px(14.0), Val::Px(8.0)));
                    }
                    if index == 19 {
                        let node = world.get::<Node>(*entity).unwrap();
                        assert_eq!((node.left, node.top), (Val::Px(13.0), Val::Px(23.0)));
                    }
                }
                assert_eq!(
                    world
                        .query::<&Text>()
                        .iter(world)
                        .filter(
                            |text| ["Commands", "Yes", "No", "Options", "Auto", "Manual"]
                                .contains(&text.0.as_str())
                        )
                        .count(),
                    0
                );
            }
            let mut labels = world.query_filtered::<&Node, With<CounterLabel>>();
            assert_eq!(labels.iter(world).count(), 0);
            for entity in required.iter().rev().take(16) {
                let glyph = world.get::<ByteSpaceUiQuad>(*entity).unwrap();
                assert_eq!(glyph.tint_argb, 0x80808080);
                assert_eq!(glyph.prepared.loaded_colors, [[128, 128, 128, 192]; 4]);
            }
        }
        app.world_mut()
            .resource_mut::<CatalogueArt>()
            .publish(
                &token,
                crate::catalogue_art::CatalogueArtPublication::Unavailable {
                    error: crate::catalogue_art::CatalogueArtError::MissingSource,
                    command_icons: None,
                },
            )
            .unwrap();
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&Surface>().iter(world).count(), 0);
        assert_eq!(
            world
                .query::<&CataloguePanelImageDependencies>()
                .iter(world)
                .count(),
            0
        );
        assert!(Arc::ptr_eq(
            world.resource::<ItemDatRoot>().0.as_ref().unwrap(),
            &source
        ));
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
                    world.get::<Node>(glyph).unwrap().left,
                    Val::Px(34.0 + offset.x)
                );
                assert_eq!(
                    world.get::<TextColor>(glyph).unwrap().0,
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
            assert_eq!(row_node.top, Val::Px(4.0 + 16.0 * selected as f32));
            assert_eq!(row_node.height, Val::Px(16.0));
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
        assert_eq!((plane.left, plane.top), (Val::Px(0.0), Val::Px(0.0)));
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
        assert!(!app.world().resource::<ArtProbe>().categories);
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
        assert!(!app.world().resource::<ArtProbe>().categories);
        assert!(!app.world().resource::<ArtProbe>().browse);
        assert!(!app.world().resource::<ArtProbe>().focused);
    }
    #[test]
    fn phase_selects_qualified_body_without_inferring_style_from_row_color_or_options_focus() {
        let mut app = App::new();
        synthetic_art(&mut app);
        let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
        let art = params
            .get(app.world())
            .expect("synthetic art fixture provides valid system resources");
        for (phase, expected) in [
            (CataloguePhase::Browse, 40),
            (CataloguePhase::SortOptions, 90),
            (CataloguePhase::SortConfirmation, 40),
            (CataloguePhase::ManualSource, 40),
            (CataloguePhase::ManualDestination, 40),
        ] {
            let mut model = CataloguePage::new(phase);
            model.options = CatalogueOptions::AutoManual;
            model.icons = Some(BTreeMap::new());
            model.authored_options = true;
            model.manual_picked = Some(super::super::menu_navigation::MenuRowId(1));
            let resolved = art.resolve(MenuRoute::Magic, &model, &[]).unwrap();
            assert_eq!(
                resolved.options.unwrap().body.parts()[0]
                    .prepared
                    .loaded_colors[0][0],
                expected
            );
        }
        let mut retained = CataloguePage::new(CataloguePhase::Browse);
        retained.retain_categories = true;
        retained.icons = Some(BTreeMap::new());
        let resolved = art.resolve(MenuRoute::Abilities, &retained, &[]).unwrap();
        assert_eq!(
            resolved.categories.unwrap().body.parts()[0]
                .prepared
                .loaded_colors[0][0],
            40
        );
        assert_eq!(caption_status(true, true), (Vec2::splat(-1.0), 0x80805020));
        retained.phase = CataloguePhase::Categories;
        let resolved = art.resolve(MenuRoute::Abilities, &retained, &[]).unwrap();
        assert_eq!(
            resolved.categories.unwrap().body.parts()[0]
                .prepared
                .loaded_colors[0][0],
            90
        );
    }
    #[test]
    fn retained_traits_keeps_orange_category_but_only_focused_pane_owns_the_pointer() {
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
                    route: MenuRoute::Abilities,
                    page: MenuPageId::ROOT,
                },
            )))
            .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
        synthetic_art(&mut app);
        synthetic_cursor(&mut app);
        let owner = MenuProviderId("retained-traits-test");
        {
            let mut providers = app.world_mut().resource_mut::<MenuProviders>();
            providers.register(MenuRoute::Abilities, owner).unwrap();
            providers
                .publish(
                    MenuRoute::Abilities,
                    owner,
                    MenuPageId::ROOT,
                    MenuVerticalPolicy::Wrap,
                    "Abilities".into(),
                    AbilityCategory::ALL
                        .iter()
                        .enumerate()
                        .map(|(index, category)| MenuProviderRow {
                            id: MenuRowId(index as u64),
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
                    vec![MenuProviderRow {
                        id: MenuRowId(1559),
                        label: "Trait".into(),
                        help: String::new(),
                        enabled: true,
                        action: MenuRowAction::ReadOnly,
                    }],
                )
                .unwrap();
        }
        let mut trait_page = CataloguePage::new(CataloguePhase::Browse);
        trait_page.retain_categories = true;
        trait_page.icons = Some(
            [(
                MenuRowId(1559),
                CatalogueIconSelectors {
                    primary: 1,
                    alternate: 1,
                },
            )]
            .into_iter()
            .collect(),
        );
        {
            let mut models = app.world_mut().resource_mut::<CatalogueModels>();
            models.abilities.insert(
                MenuPageId::ROOT,
                CataloguePage::new(CataloguePhase::Categories),
            );
            models
                .abilities
                .insert(AbilityCategory::Traits.page(), trait_page);
        }
        for page in [
            MenuPageId::ROOT,
            AbilityCategory::Traits.page(),
            MenuPageId::ROOT,
        ] {
            {
                let mut mode = app.world_mut().resource_mut::<InputMode>();
                let InputMode::Menu(stack) = &mut *mode else {
                    panic!("catalogue")
                };
                if page == AbilityCategory::Traits.page() {
                    stack.push(MenuKind::Provided {
                        route: MenuRoute::Abilities,
                        page,
                    });
                } else if stack.current().unwrap().kind
                    != (MenuKind::Provided {
                        route: MenuRoute::Abilities,
                        page,
                    })
                {
                    assert!(stack.pop());
                }
                assert_eq!(stack.levels[0].cursor, 0);
            }
            app.update();
            let world = app.world_mut();
            let mut panels =
                world.query::<(&CataloguePanelRequest, &CataloguePanelImageDependencies)>();
            let (request, images) = panels.single(world).unwrap();
            let orange = request.required_quads[1];
            assert_eq!(
                world.get::<ByteSpaceUiQuad>(orange).unwrap().tint_argb,
                0x80805020
            );
            let subtrees = images.subtrees.clone();
            assert_eq!(subtrees.len(), 2);
            for frame in subtrees {
                let row = world.get::<ChildOf>(frame).unwrap().parent();
                assert_eq!(
                    world.get::<Row>(row).unwrap().selection.projection.page,
                    page
                );
            }
            let mut pointers = world.query::<(&CursorFrame, &Visibility)>();
            assert_eq!(pointers.iter(world).count(), 2);
            assert_eq!(
                pointers
                    .iter(world)
                    .filter(|(_, visible)| **visible == Visibility::Inherited)
                    .count(),
                1
            );
        }
    }
    #[test]
    fn prepared_category_draws_preserve_parts_and_are_all_members_of_one_surface_request() {
        use super::super::menu_navigation::{
            MenuNavigationPlugin, MenuProviderId, MenuProviders, MenuVerticalPolicy,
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
                    page: MenuPageId::ROOT,
                },
            )))
            .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
        synthetic_art(&mut app);
        synthetic_cursor(&mut app);
        let model = CataloguePage::new(CataloguePhase::Categories);
        app.world_mut()
            .resource_mut::<CatalogueModels>()
            .magic
            .insert(MenuPageId::ROOT, model);
        let rows = MagicCategory::ALL
            .iter()
            .enumerate()
            .map(|(i, c)| super::super::menu_navigation::MenuProviderRow {
                id: super::super::menu_navigation::MenuRowId(i as u64),
                label: c.label().into(),
                help: String::new(),
                enabled: i != 0,
                action: super::super::menu_navigation::MenuRowAction::OpenPage(c.page()),
            })
            .collect();
        let mut providers = app.world_mut().resource_mut::<MenuProviders>();
        let owner = MenuProviderId("prepared-surface");
        providers.register(MenuRoute::Magic, owner).unwrap();
        providers
            .publish(
                MenuRoute::Magic,
                owner,
                MenuPageId::ROOT,
                MenuVerticalPolicy::Clamp,
                "Magic List".into(),
                rows,
            )
            .unwrap();
        app.update();
        let world = app.world_mut();
        let mut roots = world.query::<(Entity, &CataloguePanelRequest, &Visibility)>();
        let (root, request, visibility) = roots.single(world).unwrap();
        assert_eq!(*visibility, Visibility::Hidden);
        assert_eq!(request.required_quads.len(), 9);
        for (index, entity) in request.required_quads.iter().enumerate() {
            let quad = world.get::<ByteSpaceUiQuad>(*entity).unwrap();
            let mut expected = [[91, 82, 73, 64]; 4];
            if index == 0 {
                expected[0][0] = 90;
            }
            assert_eq!(quad.prepared.loaded_colors, expected);
            assert_eq!(quad.prepared.uvs[3], Vec2::new(1.0, 138.0 / 128.0));
            assert_eq!(quad.prepared.rotation, Rot2::radians(0.25));
            let node = world.get::<Node>(*entity).unwrap();
            assert_eq!(node.width, Val::Px(8.0));
            assert_eq!(node.height, Val::Px(4.0));
            assert_eq!(
                world.get::<UiTransform>(*entity).unwrap().rotation,
                quad.prepared.rotation
            );
            if index == 0 {
                assert_eq!((node.left, node.top), (Val::Px(-1.0), Val::Px(2.0)));
            } else if index == 1 {
                assert_eq!((node.left, node.top), (Val::Px(16.0), Val::Px(9.0)));
            }
            assert_eq!(
                quad.blend,
                crate::byte_space_ui::ByteSpaceUiBlend::SourceAlphaReverseSubtract
            );
            assert_eq!(
                quad.tint_argb,
                if index == 1 { 0x40402810 } else { 0x80808080 }
            );
            assert_eq!(
                world.get::<Visibility>(*entity),
                Some(&Visibility::Inherited)
            );
            assert!(world.get::<ChildOf>(*entity).is_some());
        }
        assert!(world.get::<Surface>(root).is_some());
        assert_eq!(world.query::<&Text>().iter(world).count(), 0);
        assert_eq!(world.query::<&Row>().iter(world).count(), 8);
        world.remove_resource::<CatalogueAppearance>();
        app.update();
        let world = app.world_mut();
        let mut surfaces = world.query::<&Surface>();
        assert_eq!(surfaces.iter(world).count(), 0);
    }
    #[test]
    fn ability_heading_preserves_twelve_layers_and_surface_lifetime_in_both_category_states() {
        use super::super::menu_navigation::{
            MenuNavigationPlugin, MenuProviderId, MenuProviders, MenuVerticalPolicy,
        };
        for (retained, source_loss) in [(false, false), (true, false), (false, true), (true, true)]
        {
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
                        route: MenuRoute::Abilities,
                        page: MenuPageId::ROOT,
                    },
                )))
                .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
            synthetic_art(&mut app);
            synthetic_cursor(&mut app);
            let model = CataloguePage::new(CataloguePhase::Categories);
            app.world_mut()
                .resource_mut::<CatalogueModels>()
                .abilities
                .insert(MenuPageId::ROOT, model);
            let rows = AbilityCategory::ALL
                .iter()
                .enumerate()
                .map(|(i, c)| super::super::menu_navigation::MenuProviderRow {
                    id: super::super::menu_navigation::MenuRowId(i as u64),
                    label: c.label().into(),
                    help: String::new(),
                    enabled: i != 0,
                    action: super::super::menu_navigation::MenuRowAction::OpenPage(c.page()),
                })
                .collect();
            let mut providers = app.world_mut().resource_mut::<MenuProviders>();
            let owner = MenuProviderId("prepared-surface");
            providers.register(MenuRoute::Abilities, owner).unwrap();
            providers
                .publish(
                    MenuRoute::Abilities,
                    owner,
                    MenuPageId::ROOT,
                    MenuVerticalPolicy::Clamp,
                    "Abilities".into(),
                    rows,
                )
                .unwrap();
            drop(providers);
            if retained {
                let mut page = CataloguePage::new(CataloguePhase::Browse);
                page.retain_categories = true;
                page.icons = Some(BTreeMap::new());
                app.world_mut()
                    .resource_mut::<CatalogueModels>()
                    .abilities
                    .insert(AbilityCategory::Traits.page(), page);
                app.world_mut()
                    .resource_mut::<MenuProviders>()
                    .publish(
                        MenuRoute::Abilities,
                        owner,
                        AbilityCategory::Traits.page(),
                        MenuVerticalPolicy::Clamp,
                        "Abilities".into(),
                        vec![],
                    )
                    .unwrap();
                let mut mode = app.world_mut().resource_mut::<InputMode>();
                let InputMode::Menu(stack) = &mut *mode else {
                    panic!()
                };
                stack.push(MenuKind::Provided {
                    route: MenuRoute::Abilities,
                    page: AbilityCategory::Traits.page(),
                });
            }
            app.update();
            let header = app
                .world()
                .resource::<CatalogueArt>()
                .ability_category_header()
                .unwrap()
                .clone();
            let image = header.parts()[0].prepared.image.id();
            let world = app.world_mut();
            let request = world
                .query::<&CataloguePanelRequest>()
                .single(world)
                .unwrap();
            let emitted: Vec<_> = request
                .required_quads
                .iter()
                .filter_map(|entity| {
                    let quad = world.get::<ByteSpaceUiQuad>(*entity).unwrap();
                    (quad.prepared.image.id() == image).then_some((*entity, quad.clone()))
                })
                .collect();
            assert_eq!(emitted.len(), 12);
            for (index, (entity, quad)) in emitted.iter().enumerate() {
                let expected = &header.parts()[index];
                assert_eq!(quad.prepared.loaded_colors, expected.prepared.loaded_colors);
                assert_eq!(quad.prepared.uvs, expected.prepared.uvs);
                assert_eq!(quad.prepared.rotation, expected.prepared.rotation);
                assert_eq!(quad.blend, expected.blend);
                assert_eq!(quad.tint_argb, 0x80808080);
                assert_eq!(world.get::<Node>(*entity).unwrap().top, Val::Px(-3.0));
                assert_eq!(
                    world.get::<Node>(*entity).unwrap().left,
                    Val::Px(22.0 + index as f32)
                );
                assert_eq!(
                    world.get::<Visibility>(*entity),
                    Some(&Visibility::Inherited)
                );
            }
            if source_loss {
                app.world_mut().resource_mut::<UiElementDatRoot>().0 = None;
            } else {
                app.world_mut()
                    .resource_mut::<Assets<Image>>()
                    .remove(image);
            }
            app.update();
            let world = app.world_mut();
            assert_eq!(world.query::<&Surface>().iter(world).count(), 0);
            assert!(emitted
                .iter()
                .all(|(entity, _)| world.get_entity(*entity).is_err()));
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
            assert_eq!(surface.self_top, Some(672.0 - style::space::TITLE_PROTRUSION.pt()));
            entity
        };
        {
            let world = app.world_mut();
            let mut q = world.query_filtered::<(
                &Node,
                Option<&super::super::layout::HudPlace>,
                Option<&super::super::menu::MainMenu>,
            ), With<CataloguePanel>>();
            assert!(q
                .iter(world)
                .any(|(node, column, menu)| node.height == Val::Px(200.0)
                    && node.top == Val::Px(504.0)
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
            assert_eq!(surface.self_top, Some(664.0 - style::space::TITLE_PROTRUSION.pt()));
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
                    node.height == Val::Px(COUNTER_PANE_HEIGHT)
                        && node.width == Val::Px(COUNTER_PANE_WIDTH)
                })
                .collect::<Vec<_>>();
            assert_eq!(matches.len(), usize::from(top.is_some()));
            if top.is_some() {
                assert_eq!(matches[0].top, Val::Px(pane_top));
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
            let cells = counter_cells(label, value);
            assert_eq!(COUNTER_PANE_WIDTH, 112.0);
            assert!(cells.label_width + COUNTER_CELL_GAP <= cells.value_left);
            assert!((cells.value_left + cells.value_width - COUNTER_CONTENT_WIDTH).abs() < 0.001);
            assert!(
                crate::ui_font::text_width_px(label, cells.font_size) <= cells.label_width + 0.001
            );
            assert!(
                crate::ui_font::text_width_px(value, cells.font_size) <= cells.value_width + 0.001
            );
            assert!(cells.font_size >= 10.0);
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
                .with_children(|panel| counter_row(panel, 0, "Next", "71582788:15"));
        });
        app.update();
        let world = app.world_mut();
        let mut labels=world.query_filtered::<(&Text,&Node,Has<super::super::typography::CatalogueItalic>),With<CounterLabel>>();
        let (label, node, italic) = labels.single(world).unwrap();
        assert_eq!(label.0, "Next");
        assert_eq!(node.left, Val::Px(0.0));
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
        let cells = counter_cells("Next", "71582788:15");
        assert_eq!(node.left, Val::Px(cells.value_left));
        assert_eq!(node.width, Val::Px(cells.value_width));
        assert_eq!(node.overflow, Overflow::default());
    }
}
