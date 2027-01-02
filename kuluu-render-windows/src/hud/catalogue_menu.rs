//! Concrete root Magic and Abilities surfaces. Shared navigation owns their input.

mod art;
mod categories;
mod controls;
pub use controls::SET_SPELLS_LABEL;

use super::catalogue_layout::{
    CatalogueChatAnchor, CatalogueLayoutPlugin, CataloguePanel, CATALOGUE_HEIGHT, CATALOGUE_WIDTH,
};
use super::item_dat_root::ItemDatRoot;
use super::layout::{HudPlace, HudRegion};
use super::list_view::{ScrollGripDrag, ScrollGripKey};
use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_list::{MenuList, MenuListRow, MenuListSet};
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProjectionKey, MenuProviderHovered, MenuRoute, MenuRowId,
    MenuRowSelection,
};
use super::{chrome, list_view, menu_list, style};
use crate::hud::list_hover::ListHover;
use crate::hud::style::pt;
use crate::hud::window_effect::WindowIdentity;
use crate::hud::window_pane::mark_waiting;
use bevy::ecs::change_detection::Tick;
use bevy::ecs::system::{SystemChangeTick, SystemParam};
use bevy::picking::{events::PointerRelease, hover::Hovered};
use bevy::prelude::*;
use bevy::ui_widgets::Button;
use ffxi_dat::catalogue_icons::{CatalogueIconOption, CatalogueIconSelectors};
use ffxi_dat::command_text::CommandOrdinal;
use ffxi_dat::DatRoot;
use kuluu_render_ui::byte_space_ui::{ByteSpaceUiAvailable, ByteSpaceUiQuad};
use kuluu_render_ui::catalogue_art::{
    CatalogueArt, CatalogueArtTheme, CatalogueBody, CatalogueBodyProfile, CatalogueBodyStyle,
    CatalogueOrdinaryFace, CatalogueOrdinaryFaceSelection, CatalogueTheme,
    PreparedCatalogueElement,
};
use kuluu_render_ui::catalogue_panel_gate::{
    CataloguePanelGateAvailable, CataloguePanelImageDependencies, CataloguePanelRequest,
};
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::ui_element_atlas::{
    spawn_element_quads, UiElementAtlas, UiElementDatRoot, UiElementQuad,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

pub use art::*;
pub use kuluu_render_ui::menu_nav::AbilityCategory;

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
    /// A monipulator's TP over the TP the highlighted monster skill takes.
    TpOfCost {
        tp: u32,
        cost: u32,
    },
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
    /// Qualified binding uses the authored +:Sort hint; other bindings retain native text compatibility.
    pub authored_options: bool,
    pub empty: String,
    pub dim: Vec<bool>,
    /// None leaves icon mapping unknown. Present entries use stable underlying list rows during sorting.
    pub icons: Option<BTreeMap<super::menu_navigation::MenuRowId, CatalogueIconSelectors>>,
    pub options: CatalogueOptions,
    /// Options drawn when the world-command category page opened this list.
    /// None draws `options` on both paths.
    pub world_options: Option<CatalogueOptions>,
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
            authored_options: false,
            empty: String::new(),
            dim: Vec::new(),
            icons: None,
            options: CatalogueOptions::None,
            world_options: None,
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
    /// The window key asked, and not the cancel key or the pointer.
    pub window: bool,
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
        list_view::add_scroll_grip(app);
        app.init_resource::<CatalogueModels>()
            .init_resource::<CatalogueWindow>()
            .add_message::<CataloguePageStep>()
            .add_systems(
                Update,
                page_window
                    .after(MenuNavigationSet::Input)
                    .before(MenuNavigationSet::Presentation),
            )
            .add_systems(
                Update,
                drag_grip
                    .run_if(resource_exists::<InputMode>)
                    .before(MenuNavigationSet::Presentation),
            )
            .init_resource::<CataloguePresentationAvailable>()
            .init_resource::<CursorArt>()
            .init_resource::<CatalogueCursorReady>()
            .add_message::<PointerRelease>()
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
                        pointer_first_corner(quads).is_some() && quads.iter().all(|q| !q.additive())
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
    start: usize,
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
                left: Length::points(target_first_corner.x).val(),
                top: Length::points(target_first_corner.y).val(),
                width: Length::points(super::menu_cell_art::OWNED_POINTER_SIZE.x).val(),
                height: Length::points(super::menu_cell_art::OWNED_POINTER_SIZE.y).val(),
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
pub const LIST_PAGE_ROWS: usize = 12;

fn counter_font_size(label: &str, value: &str) -> f32 {
    let label_width = kuluu_render_ui::ui_font::text_width_px(label, COUNTER_FONT_SIZE);
    let value_width = COUNTER_CONTENT_WIDTH - label_width - COUNTER_CELL_GAP;
    kuluu_render_ui::ui_font::fit_mono_font_size(value, COUNTER_FONT_SIZE, 1.0, value_width)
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
            CatalogueCounter::TpOfCost { tp, cost } => vec![CounterLine {
                label: "TP",
                value: format!("{tp} / {cost}"),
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
                ..MenuListRow::pill(&row.label)
            })
            .collect(),
        cursor: (!rows.is_empty()).then_some(cursor),
        focused,
        ..default()
    }
}

fn row_color(selected: bool, dim: bool) -> Color {
    if selected {
        style::theme::CURSOR_ROW_TEXT
    } else if dim {
        style::theme::DISABLED_LIST_TEXT
    } else {
        style::theme::LIST_TEXT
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

/// Whether the world-command category page, not the Commands menu, opened
/// the current list.
fn opened_from_world_categories(
    stack: &kuluu_render_ui::input_mode::MenuStack,
    route: MenuRoute,
) -> bool {
    let page = match route {
        MenuRoute::Abilities => super::world_commands::ABILITY_CATEGORIES,
        _ => super::world_commands::MAGIC_CATEGORIES,
    };
    stack
        .levels
        .iter()
        .any(|level| level.kind == MenuKind::Provided { route, page })
}

fn spawn_list_body(
    panel: &mut ChildSpawnerCommands,
    resolved: &ResolvedArt,
    projection: &super::menu_navigation::MenuProjection,
    model: &CataloguePage,
    cursor: usize,
    start: usize,
    art: &CursorArt,
    required: &mut Vec<Entity>,
    cursor_subtrees: &mut Vec<Entity>,
) {
    let key = projection.key;
    if let Some(list) = &resolved.list {
        spawn_prepared(panel, list, Vec2::ZERO, 0x80808080, required);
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
        if projection.rows.len() > LIST_PAGE_ROWS {
            list_view::spawn_docked_page_scrollbar(
                panel,
                GRIP,
                start,
                projection.rows.len(),
                LIST_PAGE_ROWS,
            );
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
                                            model.dim.get(slot).copied().unwrap_or(false),
                                            model.manual_picked == Some(row.id),
                                        );
                                        for glyph in glyphs {
                                            spawn_prepared(
                                                content,
                                                &glyph.element,
                                                Vec2::new(34.0, 0.0) + offset + glyph.origin,
                                                tint,
                                                required,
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
                                            model.dim.get(slot).copied().unwrap_or(false),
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
                                        required,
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
                            spawn_cursor_frames(r, art, Vec2::new(-16.0, -2.0), cursor_subtrees);
                        }
                    });
                }
            });
    }
}

fn spawn_counter_panel(
    surface: &mut ChildSpawnerCommands,
    route: MenuRoute,
    resolved: &ResolvedArt,
    self_top: f32,
    required: &mut Vec<Entity>,
) {
    let lines = &resolved.counter_lines;
    if !lines.is_empty() {
        let mut node = counter_panel_node(self_top);
        if resolved.counter.is_none() {
            node.border = UiRect::all(style::space::PANEL_COLUMN_GAP.val());
        }
        let identity = WindowIdentity::page("catalogue-counter", route, 0);
        let mut panel = surface.spawn((CataloguePanel, identity, node));
        if resolved.counter.is_none() {
            panel.insert(owned_body_chrome(false));
        }
        panel.with_children(|panel| {
            if let Some(counter) = &resolved.counter {
                spawn_prepared(panel, counter, Vec2::ZERO, 0x80808080, required);
            }
            for line in lines {
                if let CounterLineArt::Glyphs(glyphs) = line {
                    for glyph in glyphs {
                        spawn_prepared(panel, &glyph.element, glyph.origin, 0x80808080, required);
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

#[allow(clippy::too_many_arguments)]
const GRIP: ScrollGripKey = ScrollGripKey("catalogue");

/// A Left or Right page step on a list. The window of rows moves with the cursor,
/// as it did in the reference (docs/event-menu-paging-observations-20261223.json,
/// docs/blue-magic-learning-paired-observations-implement-0e8f-w46-20261224.json).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CataloguePageStep {
    pub route: MenuRoute,
    pub page: MenuPageId,
    pub forward: bool,
}

fn page_window(mut steps: MessageReader<CataloguePageStep>, mut window: ResMut<CatalogueWindow>) {
    for step in steps.read() {
        window.page(*step);
    }
}

/// The first row the open list shows. The window keeps its place while the cursor stays
/// inside it, as the reference lists do.
#[derive(Resource, Default)]
struct CatalogueWindow {
    list: Option<(MenuRoute, MenuPageId)>,
    start: usize,
}

impl CatalogueWindow {
    /// Moves the window one page; [`Self::follow`] then holds it inside the list.
    fn page(&mut self, step: CataloguePageStep) {
        if self.list == Some((step.route, step.page)) {
            self.start = if step.forward {
                self.start + LIST_PAGE_ROWS
            } else {
                self.start.saturating_sub(LIST_PAGE_ROWS)
            };
        }
    }

    fn follow(&mut self, route: MenuRoute, page: MenuPageId, cursor: usize, total: usize) -> usize {
        if self.list != Some((route, page)) {
            self.list = Some((route, page));
            self.start = 0;
        }
        self.start = self
            .start
            .clamp(cursor.saturating_sub(LIST_PAGE_ROWS - 1), cursor)
            .min(total.saturating_sub(LIST_PAGE_ROWS));
        self.start
    }
}

/// Pages the list while its scroll grip is held; the cursor keeps its drawn row. The Manual
/// sort list has its own cursor and is not paged.
fn drag_grip(
    mut mode: ResMut<InputMode>,
    mut drag: ResMut<ScrollGripDrag>,
    mut window: ResMut<CatalogueWindow>,
    dynamic: Option<Res<DynamicMenu>>,
    models: Res<CatalogueModels>,
) {
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let Some(level) = stack.current_mut() else {
        return;
    };
    let MenuKind::Provided { route, page } = level.kind else {
        return;
    };
    if window.list != Some((route, page))
        || models
            .page(route, page)
            .is_none_or(|model| model.sort.is_some())
    {
        return;
    }
    let Some(projection) = dynamic
        .as_deref()
        .and_then(|dynamic| dynamic.provider_projection(level.kind))
    else {
        return;
    };
    if let Some((start, cursor)) = drag.page_for(
        GRIP,
        window.start,
        level.cursor,
        projection.rows.len(),
        LIST_PAGE_ROWS,
    ) {
        window.start = start;
        level.cursor = cursor;
        mode.set_changed();
    }
}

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
    mut window: ResMut<CatalogueWindow>,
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
    let parked = mode.as_deref().and_then(InputMode::ability_target_parent);
    let active = mode.as_deref().and_then(|mode| {
        let stack = match mode {
            InputMode::Menu(stack) => stack,
            _ => parked.as_ref()?,
        };
        let level = stack.current()?;
        let MenuKind::Provided { route, page } = level.kind else {
            return None;
        };
        if !matches!(route, MenuRoute::Magic | MenuRoute::Abilities) {
            return None;
        }
        let projection = dynamic.as_ref()?.provider_projection(level.kind)?;
        let mut model = models.page(route, page)?.clone();
        if let Some(options) = model
            .world_options
            .filter(|_| opened_from_world_categories(stack, route))
        {
            model.options = options;
        }
        Some((stack, route, page, level.cursor, projection, model))
    });
    let Some((stack, route, page, cursor, projection, model)) =
        active.filter(|_| ready.0 && anchor.geometry.is_some())
    else {
        window.list = None;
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
    let start = window.follow(route, page, cursor, projection.rows.len());
    let unchanged = surfaces.iter().any(|(_, s)| {
        s.key == projection.key
            && s.cursor == cursor
            && s.start == start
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
        kuluu_render_core::components::InGameEntity,
        Pickable::IGNORE,
        Surface {
            key,
            cursor,
            start,
            anchor: anchor.revision,
            art: art.epoch,
            prepared_art: prepared_identity,
            page: model.clone(),
            self_top,
            category: category.clone(),
        },
        HudPlace::at(HudRegion::Window),
        catalogue_surface_node(),
        style::command_menu_layer(),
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
            let identity = WindowIdentity::page("catalogue-list", route, page.0);
            let mut panel = surface.spawn((CataloguePanel, identity, node));
            mark_waiting(&mut panel, model.phase == CataloguePhase::SortOptions);
            if resolved.list.is_none() {
                panel.insert(owned_body_chrome(
                    resolved.list_style == Some(CatalogueBodyStyle::Highlighted),
                ));
            }
            panel.with_children(|panel| {
                spawn_list_body(
                    panel,
                    &resolved,
                    &projection,
                    &model,
                    cursor,
                    start,
                    &art,
                    &mut required,
                    &mut cursor_subtrees,
                );
            });
            controls::spawn_controls(surface, route, key, &model);
            if let Some(self_top) = self_top {
                spawn_counter_panel(surface, route, &resolved, self_top, &mut required);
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
    mut releases: MessageReader<PointerRelease>,
    mode: Option<Res<InputMode>>,
    rows: Query<&Row>,
    mut pointing: ListHover,
    hovered: Query<(Entity, &Row, &Hovered)>,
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
    let pointed = pointing.take(hovered.iter().map(|(row, _, over)| (row, over.0)));
    if let Some((_, row, _)) = pointed.and_then(|row| hovered.get(row).ok()) {
        if !row.sort && valid(row) {
            hover.write(MenuProviderHovered(row.selection));
        }
    }
    for row in super::primary_released_rows(&mut releases, &rows, &parents) {
        if valid(row) {
            if row.sort {
                sort.write(CatalogueSortRequested {
                    projection: row.selection.projection,
                    cancel: false,
                    window: false,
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
