//! Storage presentation consumes explicit native policy and never submits game commands.

mod captions;
mod pointer;

pub use pointer::{StoragePointerClock, StoragePointerStep, StoragePointerTimingPlugin};

use bevy::ecs::schedule::InternedScheduleLabel;
use bevy::picking::{events::PointerPress, hover::Hovered, Pickable};
use bevy::prelude::*;
use bevy::text::LineHeight;
use bevy::ui_widgets::Button;
use kuluu_snapshot::{InventoryItem, SceneSnapshot};

use super::catalogue_layout::{CatalogueChatAnchor, CatalogueLayoutPlugin};
use super::chrome::menu_frame;
use super::detail_badges::DetailBadges;
use super::item_dat_root::{ItemDatRoot, ItemIconCache};
use super::item_ui::{self, text_font, theme};
use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProjection, MenuProviderHovered, MenuRoute,
    MenuRowSelection, MenuSurface,
};
use super::{item_meta, list_view};
use crate::input_mode::{InputMode, MenuKind};
use crate::snapshot::SceneState;

const LIST_WIDTH: f32 = 182.0;
const DETAIL_WIDTH: f32 = 366.0;
const CONTAINER_ROWS: usize = 15;
const DETAIL_LINES: usize = 12;
const CONTAINER_TEXT_WIDTH: f32 = 104.0;
const OPTION_HEADER_TOP: f32 = 0.5;
const OPTION_HEADER_ROW_HEIGHT: f32 = 9.0;
const OPTION_HEADER_WIDTH: f32 = 104.0;

fn option_label_node(index: usize) -> Node {
    if index < 2 {
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(3.0),
            top: Val::Px(OPTION_HEADER_TOP + index as f32 * OPTION_HEADER_ROW_HEIGHT),
            width: Val::Px(OPTION_HEADER_WIDTH),
            height: Val::Px(OPTION_HEADER_ROW_HEIGHT),
            overflow: Overflow::clip(),
            ..default()
        }
    } else {
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(14.5),
            top: Val::Px(20.5 + (index - 2) as f32 * 16.0),
            width: Val::Px(88.0),
            height: Val::Px(16.0),
            ..default()
        }
    }
}

fn option_label_font(index: usize, label: &str) -> f32 {
    if index >= 2 {
        return 13.0;
    }
    // Fit two header lines above fixed button art, including its selected upward shift.
    let vertical_limit = OPTION_HEADER_ROW_HEIGHT / crate::ui_font::line_height_px(1.0);
    crate::ui_font::fit_mono_font_size(label, vertical_limit.min(10.0), 1.0, OPTION_HEADER_WIDTH)
}

#[derive(Resource, Default)]
pub struct ViewHousePresentationAvailable;

/// Native owns revisions, policy, item order, focus, and viewport offsets.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct ViewHouseScreen {
    pub revision: u64,
    pub active: Option<StorageView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageComposition {
    ReadOnly,
    Bank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoragePane {
    Storage,
    Inventory,
}

/// How the storage window was reached. A typed container command opens the
/// window alone: no container list beside it, and cancel returns to the world
/// (docs/storage-command-observations.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StorageOrigin {
    #[default]
    Selector,
    Command,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageView {
    pub container: u8,
    pub caption: String,
    pub origin: StorageOrigin,
    pub composition: StorageComposition,
    pub focused: StoragePane,
    pub storage: Vec<InventoryItem>,
    pub storage_capacity: u16,
    pub inventory: Vec<InventoryItem>,
    pub inventory_capacity: u16,
    pub storage_cursor: usize,
    pub inventory_cursor: usize,
    pub storage_start: usize,
    pub inventory_start: usize,
}

impl StorageView {
    /// Whether an inventory item can move into this container. The reference
    /// greys every inventory name for a container of capacity 0 and for the
    /// Recycling Bin (docs/storage-command-observations.json). A full
    /// container of nonzero capacity was not observed.
    fn accepts_items(&self) -> bool {
        self.storage_capacity != 0
            && self.container != ffxi_proto::map::container::LOC_RECYCLEBIN
    }

    fn rows(&self, pane: StoragePane) -> (&[InventoryItem], usize, usize) {
        match pane {
            StoragePane::Storage => (&self.storage, self.storage_cursor, self.storage_start),
            StoragePane::Inventory => {
                (&self.inventory, self.inventory_cursor, self.inventory_start)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewHouseItemIdentity {
    pub container: u8,
    pub index: u8,
    pub item_no: u16,
}

impl From<&InventoryItem> for ViewHouseItemIdentity {
    fn from(item: &InventoryItem) -> Self {
        Self {
            container: item.container,
            index: item.index,
            item_no: item.item_no,
        }
    }
}

/// Consumers must revalidate revision, active pane, and instance before changing selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewHouseRowSelection {
    pub revision: u64,
    pub pane: StoragePane,
    pub row: usize,
    pub item: Option<ViewHouseItemIdentity>,
}

#[derive(Message, Debug, Clone, Copy)]
pub struct ViewHouseRowHovered(pub ViewHouseRowSelection);

#[derive(Message, Debug, Clone, Copy)]
pub struct ViewHouseRowPressed(pub ViewHouseRowSelection);

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ViewHousePresentationSet;

pub struct ViewHousePresentationPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl ViewHousePresentationPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for ViewHousePresentationPlugin {
    fn build(&self, app: &mut App) {
        captions::install(app);
        pointer::install(app);
        if !app.is_plugin_added::<CatalogueLayoutPlugin>() {
            app.add_plugins(CatalogueLayoutPlugin);
        }
        app.insert_resource(ViewHousePresentationAvailable)
            .init_resource::<ViewHouseScreen>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .add_message::<ViewHouseRowHovered>()
            .add_message::<ViewHouseRowPressed>()
            .add_message::<PointerPress>()
            .add_message::<MenuProviderHovered>()
            .add_message::<MenuRowActivated>()
            .configure_sets(
                Update,
                ViewHousePresentationSet.after(MenuNavigationSet::Presentation),
            )
            .add_systems(self.spawn_schedule, spawn_surface)
            .add_systems(Update, pointer_intents.in_set(MenuNavigationSet::Pointer))
            .add_systems(
                Update,
                (update_surface, update_rows, update_detail).in_set(ViewHousePresentationSet),
            );
    }
}

#[derive(Component)]
enum Surface {
    Storage,
    Inventory,
    Containers,
    Options,
    Detail,
}

#[derive(Component)]
struct ContainerRow {
    slot: usize,
    selection: Option<MenuRowSelection>,
}

#[derive(Component)]
struct ContainerLabel(usize);

#[derive(Component)]
struct OptionLabel(usize);

#[derive(Component)]
struct StorageRow {
    pane: StoragePane,
    slot: usize,
    selection: Option<ViewHouseRowSelection>,
}

#[derive(Component)]
struct RowLabel {
    pane: StoragePane,
    slot: usize,
}

#[derive(Component)]
struct RowIcon {
    pane: StoragePane,
    slot: usize,
}

#[derive(Component)]
struct RowBar {
    pane: StoragePane,
    slot: usize,
}

#[derive(Component)]
struct RowCount {
    pane: StoragePane,
    slot: usize,
}

#[derive(Component)]
struct DetailText(usize);

#[derive(Component)]
struct DetailIcon;

#[derive(Component)]
struct ViewHouseBadges;

fn frame_at(left: Option<f32>, right: Option<f32>, top: f32, width: f32) -> Node {
    let mut node = menu_frame().0;
    node.position_type = PositionType::Absolute;
    node.left = left.map_or(Val::Auto, Val::Px);
    node.right = right.map_or(Val::Auto, Val::Px);
    node.top = Val::Px(top);
    node.width = Val::Px(width);
    node.display = Display::None;
    node
}

fn spawn_surface(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = item_ui::transparent_placeholder(&mut images);
    for (surface, pane, left) in [
        (Surface::Storage, StoragePane::Storage, 16.0),
        (Surface::Inventory, StoragePane::Inventory, 200.0),
    ] {
        let (_, bg, border) = menu_frame();
        let mut node = frame_at(Some(left), None, 48.0, LIST_WIDTH);
        node.padding = UiRect {
            left: Val::Px(2.0),
            right: Val::Px(2.0),
            top: Val::Px(3.0),
            bottom: Val::Px(5.0),
        };
        node.row_gap = Val::Px(0.0);
        commands
            .spawn((
                crate::components::InGameEntity,
                surface,
                node,
                bg,
                border,
                ZIndex(item_ui::WINDOW_Z),
            ))
            .with_children(|list| {
                for slot in 0..list_view::LIST_ROWS {
                    list_view::spawn_compact_item_row(
                        list,
                        placeholder.clone(),
                        StorageRow {
                            pane,
                            slot,
                            selection: None,
                        },
                        RowBar { pane, slot },
                        RowIcon { pane, slot },
                        RowCount { pane, slot },
                        RowLabel { pane, slot },
                    );
                }
            });
    }
    let (_, bg, border) = menu_frame();
    let mut containers = frame_at(None, Some(16.0), 48.0, 112.0);
    containers.padding = UiRect {
        left: Val::Px(3.0),
        right: Val::Px(3.0),
        top: Val::Px(4.5),
        bottom: Val::Px(2.0),
    };
    containers.row_gap = Val::Px(0.0);
    commands
        .spawn((
            crate::components::InGameEntity,
            Surface::Containers,
            containers,
            bg,
            border,
            ZIndex(item_ui::WINDOW_Z),
        ))
        .with_children(|list| {
            for slot in 0..CONTAINER_ROWS {
                list.spawn((
                    ContainerRow {
                        slot,
                        selection: None,
                    },
                    Button,
                    Hovered::default(),
                    Node {
                        width: Val::Percent(100.0),
                        min_width: Val::Px(0.0),
                        height: Val::Px(16.0),
                        overflow: Overflow::visible(),
                        ..default()
                    },
                ))
                .with_children(|row| {
                    row.spawn((
                        ContainerLabel(slot),
                        Text::new(""),
                        text_font(13.0),
                        LineHeight::Px(16.0),
                        TextLayout::no_wrap(),
                        TextColor(theme::TEXT),
                        Node {
                            width: Val::Px(CONTAINER_TEXT_WIDTH),
                            height: Val::Px(16.0),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                    ));
                });
            }
        });
    let (_, bg, border) = menu_frame();
    let mut options = frame_at(None, Some(16.0), 48.0, 112.0);
    options.row_gap = Val::Px(0.0);
    options.padding = UiRect::axes(Val::Px(3.0), Val::Px(1.0));
    options.height = Val::Px(76.0);
    commands
        .spawn((
            crate::components::InGameEntity,
            Surface::Options,
            options,
            bg,
            border,
            ZIndex(item_ui::WINDOW_Z),
            Pickable::IGNORE,
        ))
        .with_children(|list| {
            for (index, label) in ["Options", "+ : Sort", "Auto", "Manual", "Switch"]
                .into_iter()
                .enumerate()
            {
                list.spawn((
                    OptionLabel(index),
                    Text::new(label),
                    text_font(option_label_font(index, label)),
                    LineHeight::Px(if index < 2 {
                        OPTION_HEADER_ROW_HEIGHT
                    } else {
                        16.0
                    }),
                    TextColor(theme::TEXT),
                    TextLayout::no_wrap(),
                    option_label_node(index),
                ));
            }
        });
    let (_, bg, border) = menu_frame();
    let mut detail = frame_at(Some(16.0), None, 240.0, DETAIL_WIDTH);
    detail.min_height = Val::Px(56.0);
    detail.padding = UiRect::axes(Val::Px(7.0), Val::Px(3.0));
    detail.flex_direction = FlexDirection::Row;
    detail.column_gap = Val::Px(11.0);
    commands
        .spawn((
            crate::components::InGameEntity,
            Surface::Detail,
            detail,
            bg,
            border,
            ZIndex(item_ui::WINDOW_Z),
            Pickable::IGNORE,
        ))
        .with_children(|card| {
            card.spawn((ViewHouseBadges, DetailBadges::node()));
            let (plate, mut node, fill, border) = list_view::slot_plate();
            node.width = Val::Px(32.0);
            node.height = Val::Px(32.0);
            node.margin = UiRect::top(Val::Px(8.0));
            card.spawn((plate, node, fill, border))
                .with_children(|plate| {
                    plate.spawn((
                        DetailIcon,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(-1.0),
                            top: Val::Px(-2.0),
                            width: Val::Px(32.0),
                            height: Val::Px(32.0),
                            ..default()
                        },
                        ImageNode::new(placeholder),
                    ));
                });
            card.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                min_width: Val::Px(0.0),
                ..default()
            })
            .with_children(|text| {
                for line in 0..DETAIL_LINES {
                    text.spawn((
                        DetailText(line),
                        Text::new(""),
                        text_font(13.0),
                        LineHeight::Px(16.0),
                        TextColor(theme::TEXT),
                        Node {
                            min_width: Val::Px(0.0),
                            display: Display::None,
                            ..default()
                        },
                    ));
                }
            });
        });
}

fn owned_projection<'a>(
    mode: Option<&InputMode>,
    dynamic: Option<&'a DynamicMenu>,
) -> Option<(&'a MenuProjection, usize)> {
    let InputMode::Menu(stack) = mode? else {
        return None;
    };
    let level = stack.current()?;
    if level.kind
        != (MenuKind::Provided {
            route: MenuRoute::ViewHouse,
            page: MenuPageId::ROOT,
        })
    {
        return None;
    }
    let projection = dynamic?.provider_projection(level.kind)?;
    (projection.presentation.surface == MenuSurface::FeatureOwned)
        .then_some((projection, level.cursor))
}

/// Where the read-only window's detail strip rests: on the chat log while
/// the log shows, else at the screen's lower margin. The reference draws it
/// in both places (docs/storage-command-observations.json).
fn read_only_detail_bottom(anchor: &CatalogueChatAnchor) -> f32 {
    anchor
        .geometry
        .and_then(|chat| Some(chat.viewport.y - chat.exposed_top? + 2.0))
        .unwrap_or(16.0)
}

fn update_surface(
    screen: Res<ViewHouseScreen>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    chat: Res<CatalogueChatAnchor>,
    mut surfaces: Query<(&Surface, &mut Node), Without<ContainerRow>>,
    mut rows: Query<(&mut ContainerRow, &mut Node), Without<Surface>>,
    mut labels: Query<(&ContainerLabel, &mut Text, &mut TextColor, &mut TextFont)>,
) {
    let level = owned_projection(mode.as_deref(), dynamic.as_deref());
    let projection = level.map(|(projection, _)| projection);
    let view = projection.and(screen.active.as_ref());
    for (surface, mut node) in &mut surfaces {
        let show = match surface {
            Surface::Storage | Surface::Detail => view.is_some(),
            Surface::Inventory | Surface::Options => {
                view.is_some_and(|v| v.composition == StorageComposition::Bank)
            }
            Surface::Containers => {
                projection.is_some()
                    && view.is_none_or(|v| {
                        v.composition == StorageComposition::ReadOnly
                            && v.origin == StorageOrigin::Selector
                    })
            }
        };
        node.display = if show { Display::Flex } else { Display::None };
        if matches!(surface, Surface::Detail) {
            let bank = view.is_some_and(|v| v.composition == StorageComposition::Bank);
            node.top = if bank { Val::Px(240.0) } else { Val::Auto };
            node.bottom = if bank {
                Val::Auto
            } else {
                Val::Px(read_only_detail_bottom(&chat))
            };
        }
    }
    for (mut row, mut node) in &mut rows {
        row.selection = None;
        let entry = projection.and_then(|p| p.rows.get(row.slot));
        node.display = if entry.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if let (Some(projection), Some(entry)) = (projection, entry) {
            if view.is_none() {
                row.selection = Some(MenuRowSelection {
                    projection: projection.key,
                    row: entry.id,
                });
            }
        }
    }
    for (tag, mut text, mut color, mut font) in &mut labels {
        let entry = projection.and_then(|p| p.rows.get(tag.0));
        if let Some(entry) = entry {
            let selected = level.is_some_and(|(_, cursor)| cursor == tag.0);
            let label = format!("  {}", entry.label);
            font.font_size =
                crate::ui_font::fit_mono_font_size(&label, 13.0, 10.0, CONTAINER_TEXT_WIDTH).into();
            **text = label;
            color.0 = if !entry.enabled {
                theme::MUTED
            } else if selected {
                theme::CURSOR
            } else {
                theme::TEXT
            };
        } else {
            text.0.clear();
        }
    }
}

fn live_item<'a>(item: &InventoryItem, snapshot: &'a SceneSnapshot) -> Option<&'a InventoryItem> {
    item_meta::find_slot(snapshot, item.container, item.index)
        .filter(|live| live.item_no == item.item_no)
}

fn selected_row(
    screen: &ViewHouseScreen,
    pane: StoragePane,
    slot: usize,
    snapshot: &SceneSnapshot,
) -> Option<ViewHouseRowSelection> {
    let view = screen.active.as_ref()?;
    if pane != view.focused
        || (pane == StoragePane::Inventory && view.composition != StorageComposition::Bank)
    {
        return None;
    }
    let (rows, _, start) = view.rows(pane);
    let row = start.checked_add(slot)?;
    let item = match rows.get(row) {
        Some(item) => Some(ViewHouseItemIdentity::from(live_item(item, snapshot)?)),
        None if row == 0 && rows.is_empty() => None,
        None => return None,
    };
    Some(ViewHouseRowSelection {
        revision: screen.revision,
        pane,
        row,
        item,
    })
}

#[allow(clippy::too_many_arguments)]
fn update_rows(
    screen: Res<ViewHouseScreen>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    scene: Option<Res<SceneState>>,
    root: Res<ItemDatRoot>,
    mut cache: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut rows: Query<&mut StorageRow>,
    mut labels: Query<(&RowLabel, &mut Text, &mut TextColor), Without<RowCount>>,
    mut icons: Query<(&RowIcon, &mut ImageNode)>,
    mut bars: Query<(&RowBar, &mut Visibility)>,
    mut counts: Query<(&RowCount, &mut Text, &mut Node), Without<RowLabel>>,
) {
    let active = owned_projection(mode.as_deref(), dynamic.as_deref()).and(screen.active.as_ref());
    for mut row in &mut rows {
        row.selection = scene
            .as_ref()
            .filter(|_| active.is_some())
            .and_then(|s| selected_row(&screen, row.pane, row.slot, &s.snapshot));
    }
    for (tag, mut text, mut color) in &mut labels {
        let item = active
            .and_then(|v| {
                let (rows, _, start) = v.rows(tag.pane);
                rows.get(start.saturating_add(tag.slot))
            })
            .and_then(|item| live_item(item, &scene.as_ref()?.snapshot));
        **text = item
            .map(|item| {
                cache
                    .table(&root)
                    .and_then(|t| t.lookup(item.item_no))
                    .map(|s| s.name)
                    .filter(|name| !name.is_empty())
                    .or_else(|| ffxi_vocab::item_names::lookup(item.item_no).map(str::to_string))
                    .unwrap_or_else(|| format!("Item #{}", item.item_no))
            })
            .unwrap_or_default();
        let blocked = tag.pane == StoragePane::Inventory
            && active.is_some_and(|view| !view.accepts_items());
        color.0 = if item.is_some_and(|item| {
            blocked
                || item.unselectable
                || (tag.pane == StoragePane::Inventory
                    && scene
                        .as_ref()
                        .is_some_and(|s| item_ui::is_equipped(item, &s.snapshot)))
        }) {
            theme::MUTED
        } else {
            theme::TEXT
        };
    }
    for (tag, mut image) in &mut icons {
        let item = active
            .and_then(|v| {
                let (rows, _, start) = v.rows(tag.pane);
                rows.get(start.saturating_add(tag.slot))
            })
            .and_then(|item| live_item(item, &scene.as_ref()?.snapshot));
        let handle = item.and_then(|item| cache.ensure(item.item_no, &root, &mut images));
        item_ui::set_icon(&mut image, handle);
    }
    for (tag, mut text, mut node) in &mut counts {
        let item = active
            .and_then(|v| {
                let (rows, _, start) = v.rows(tag.pane);
                rows.get(start.saturating_add(tag.slot))
            })
            .and_then(|item| live_item(item, &scene.as_ref()?.snapshot));
        let count = item.filter(|item| {
            item.quantity > 1 || ffxi_vocab::item_flags::stack_size(item.item_no) > 1
        });
        **text = count
            .map(|item| item.quantity.to_string())
            .unwrap_or_default();
        node.display = if count.is_some() {
            Display::Flex
        } else {
            Display::None
        };
    }
    for (tag, mut visible) in &mut bars {
        let focused = active.is_some_and(|v| {
            let (rows, cursor, start) = v.rows(tag.pane);
            v.focused == tag.pane
                && start.saturating_add(tag.slot) == cursor
                && (cursor < rows.len() || (rows.is_empty() && cursor == 0))
        });
        *visible = if focused {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

#[allow(clippy::too_many_arguments)]
fn update_detail(
    screen: Res<ViewHouseScreen>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    scene: Option<Res<SceneState>>,
    root: Res<ItemDatRoot>,
    mut cache: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut texts: Query<(&DetailText, &mut Text, &mut Node, &mut TextFont)>,
    mut icon: Query<&mut ImageNode, With<DetailIcon>>,
    mut badges: Query<&mut DetailBadges, With<ViewHouseBadges>>,
) {
    let item = owned_projection(mode.as_deref(), dynamic.as_deref())
        .and(screen.active.as_ref())
        .and_then(|v| {
            if v.composition == StorageComposition::ReadOnly && v.focused == StoragePane::Inventory
            {
                return None;
            }
            let (rows, cursor, _) = v.rows(v.focused);
            rows.get(cursor)
        })
        .and_then(|item| live_item(item, &scene.as_ref()?.snapshot));
    let (name, lines) = if let (Some(item), Some(scene)) = (item, scene.as_ref()) {
        item_ui::focus_detail(
            Some(item.item_no),
            Some((item.container, item.index)),
            &scene.snapshot,
            &root,
            &mut cache,
        )
    } else {
        (String::new(), Vec::new())
    };
    let flags = item_ui::focus_flags(item.map(|item| item.item_no), &root, &mut cache);
    for mut badges in &mut badges {
        badges.flags = flags;
    }
    let badge_count = super::detail_badges::badges(flags).len();
    let title_width = 306.0 - badge_count as f32 * 16.0 - if badge_count == 0 { 0.0 } else { 36.0 };
    for (tag, mut text, mut node, mut font) in &mut texts {
        let value = if tag.0 == 0 {
            Some(name.as_str()).filter(|s| !s.is_empty())
        } else {
            lines.get(tag.0 - 1).map(String::as_str)
        };
        **text = value.unwrap_or_default().to_string();
        if tag.0 == 0 {
            node.width = Val::Px(title_width);
            node.overflow = Overflow::clip();
            font.font_size =
                crate::ui_font::fit_mono_font_size(&name, 13.0, 10.0, title_width).into();
        }
        node.display = if value.is_some() {
            Display::Flex
        } else {
            Display::None
        };
    }
    let handle = item.and_then(|item| cache.ensure(item.item_no, &root, &mut images));
    for mut image in &mut icon {
        item_ui::set_icon(&mut image, handle.clone());
    }
}

#[allow(clippy::too_many_arguments)]
fn pointer_intents(
    screen: Res<ViewHouseScreen>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    scene: Option<Res<SceneState>>,
    containers: Query<&ContainerRow>,
    storage: Query<&StorageRow>,
    hovered_containers: Query<(&ContainerRow, &Hovered), Changed<Hovered>>,
    hovered_storage: Query<(&StorageRow, &Hovered), Changed<Hovered>>,
    mut presses: MessageReader<PointerPress>,
    parents: Query<&ChildOf>,
    mut container_hover: MessageWriter<MenuProviderHovered>,
    mut container_press: MessageWriter<MenuRowActivated>,
    mut row_hover: MessageWriter<ViewHouseRowHovered>,
    mut row_press: MessageWriter<ViewHouseRowPressed>,
) {
    // Drain every frame so a modal transition cannot replay an earlier press.
    let pressed: Vec<_> = presses.read().cloned().collect();
    if owned_projection(mode.as_deref(), dynamic.as_deref()).is_none() {
        return;
    }
    if screen.active.is_none() {
        for (row, hover) in &hovered_containers {
            if hover.0 {
                if let Some(selection) = row.selection {
                    container_hover.write(MenuProviderHovered(selection));
                }
            }
        }
    } else if let Some(scene) = &scene {
        for (row, hover) in &hovered_storage {
            if hover.0
                && row.selection == selected_row(&screen, row.pane, row.slot, &scene.snapshot)
            {
                if let Some(selection) = row.selection {
                    row_hover.write(ViewHouseRowHovered(selection));
                }
            }
        }
    }
    let mut seen = bevy::platform::collections::HashSet::<Entity>::default();
    for press in pressed {
        if press.button != bevy::picking::pointer::PointerButton::Primary {
            continue;
        }
        let mut entity = press.entity;
        loop {
            if screen.active.is_none() {
                if let Ok(row) = containers.get(entity) {
                    if !seen.insert(entity) {
                        break;
                    }
                    if let Some(provider) = row.selection {
                        container_press.write(MenuRowActivated {
                            slot: row.slot,
                            provider: Some(provider),
                        });
                    }
                    break;
                }
            } else if let (Ok(row), Some(scene)) = (storage.get(entity), scene.as_ref()) {
                if !seen.insert(entity) {
                    break;
                }
                if row.selection == selected_row(&screen, row.pane, row.slot, &scene.snapshot) {
                    if let Some(selection) = row.selection {
                        row_press.write(ViewHouseRowPressed(selection));
                    }
                }
                break;
            }
            let Ok(parent) = parents.get(entity) else {
                break;
            };
            entity = parent.parent();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_header_fits_above_unchanged_authored_and_fallback_button_bounds() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_surface);
        app.update();
        let world = app.world_mut();
        let mut labels = world.query::<(&OptionLabel, &Node, &Text, &TextFont, &LineHeight)>();
        let mut rows: Vec<_> = labels.iter(world).collect();
        rows.sort_by_key(|(tag, _, _, _, _)| tag.0);
        assert_eq!(rows.len(), 5);
        let px = |value: Val| match value {
            Val::Px(px) => px,
            _ => panic!("expected bounded pixel geometry"),
        };
        for (index, ((tag, node, text, font, line), label)) in rows
            .iter()
            .zip(["Options", "+ : Sort", "Auto", "Manual", "Switch"])
            .enumerate()
        {
            assert_eq!(tag.0, index);
            assert_eq!(text.0, label);
            assert_eq!(node.position_type, PositionType::Absolute);
            assert_eq!(font.font_size, option_label_font(index, label).into());
            if index < 2 {
                assert_eq!(px(node.height), 9.0);
                assert_eq!(node.overflow, Overflow::clip());
                assert!(matches!(line, LineHeight::Px(height) if *height == 9.0));
                let size = option_label_font(index, label);
                for scale in [1.0, 1.5] {
                    assert!(
                        crate::ui_font::line_height_px(size) * scale
                            <= px(node.height) * scale + 0.001
                    );
                    assert!(
                        crate::ui_font::text_width_px(label, size) * scale
                            <= px(node.width) * scale + 0.001
                    );
                    let header_bottom = (px(node.top) + px(node.height)) * scale;
                    let selected_auto_top = (px(rows[2].1.top) - 1.0) * scale;
                    assert!(header_bottom + scale <= selected_auto_top + 0.001);
                }
            } else {
                assert_eq!(node.left, Val::Px(14.5));
                assert_eq!(node.top, Val::Px(20.5 + (index - 2) as f32 * 16.0));
                assert_eq!(node.width, Val::Px(88.0));
                assert_eq!(node.height, Val::Px(16.0));
                assert!(matches!(line, LineHeight::Px(height) if *height == 16.0));
            }
        }
        assert!(px(rows[0].1.top) + px(rows[0].1.height) <= px(rows[1].1.top));
    }

    fn item() -> InventoryItem {
        InventoryItem {
            container: 1,
            index: 1,
            item_no: 536,
            quantity: 1,
            locked: false,
            unselectable: false,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
        }
    }

    fn screen() -> ViewHouseScreen {
        ViewHouseScreen {
            revision: 7,
            active: Some(StorageView {
                container: 1,
                caption: "Mog Safe".into(),
                origin: StorageOrigin::Selector,
                composition: StorageComposition::ReadOnly,
                focused: StoragePane::Storage,
                storage: vec![item()],
                storage_capacity: 50,
                inventory: Vec::new(),
                inventory_capacity: 30,
                storage_cursor: 0,
                inventory_cursor: 0,
                storage_start: 0,
                inventory_start: 0,
            }),
        }
    }

    #[test]
    fn exact_instance_and_active_pane_qualify_drawn_row_identity() {
        let mut snapshot = SceneSnapshot::default();
        snapshot.containers.push(kuluu_snapshot::ContainerView {
            id: 1,
            capacity: 50,
            items: vec![item()],
        });
        let screen = screen();
        assert_eq!(
            selected_row(&screen, StoragePane::Storage, 0, &snapshot),
            Some(ViewHouseRowSelection {
                revision: 7,
                pane: StoragePane::Storage,
                row: 0,
                item: Some(ViewHouseItemIdentity::from(&item())),
            })
        );
        assert!(selected_row(&screen, StoragePane::Inventory, 0, &snapshot).is_none());
        snapshot.containers[0].items[0].item_no = 537;
        assert!(selected_row(&screen, StoragePane::Storage, 0, &snapshot).is_none());
        assert!(live_item(&item(), &snapshot).is_none());
    }

    #[test]
    fn longest_container_label_fits_selected_and_unselected_width() {
        for selected in [false, true] {
            let label = format!("{}Mog Wardrobe 8", item_ui::cursor_prefix(selected));
            let size = crate::ui_font::fit_mono_font_size(&label, 13.0, 10.0, CONTAINER_TEXT_WIDTH);
            assert!((10.0..=13.0).contains(&size));
            assert!(crate::ui_font::text_width_px(&label, size) <= CONTAINER_TEXT_WIDTH + 0.001);
            assert!(label.ends_with("Mog Wardrobe 8"));
        }
    }

    pub(super) fn presented_app(active: bool) -> App {
        use super::super::menu_navigation::{
            MenuPageContent, MenuPresentation, MenuProviderId, MenuProviderRow, MenuProviders,
            MenuRowAction, MenuRowId, MenuVerticalPolicy,
        };
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("view-house-presentation-test");
        providers.register(MenuRoute::ViewHouse, owner).unwrap();
        providers
            .publish_presented(
                MenuRoute::ViewHouse,
                owner,
                MenuPageId::ROOT,
                MenuPageContent {
                    title: "View House".into(),
                    vertical: MenuVerticalPolicy::Clamp,
                    rows: vec![MenuProviderRow {
                        id: MenuRowId(1),
                        label: "Mog Safe".into(),
                        help: String::new(),
                        enabled: true,
                        action: MenuRowAction::ReadOnly,
                    }],
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        retain_root_backdrop: false,
                        counter: None,
                    },
                },
            )
            .unwrap();
        let dynamic = DynamicMenu {
            provider: providers
                .projection(MenuRoute::ViewHouse, MenuPageId::ROOT)
                .cloned(),
            ..default()
        };
        let mut stack = crate::input_mode::MenuStack::root();
        stack.push(MenuKind::Provided {
            route: MenuRoute::ViewHouse,
            page: MenuPageId::ROOT,
        });
        let mut scene = SceneState::default();
        scene
            .snapshot
            .containers
            .push(kuluu_snapshot::ContainerView {
                id: 1,
                capacity: 50,
                items: vec![item()],
            });
        let mut model = screen();
        if !active {
            model.active = None;
        }
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .insert_resource(dynamic)
            .insert_resource(scene)
            .insert_resource(model)
            .insert_resource(InputMode::Menu(stack))
            .add_plugins(ViewHousePresentationPlugin::new(Startup))
            .configure_sets(
                Update,
                MenuNavigationSet::Pointer.before(ViewHousePresentationSet),
            );
        app.update();
        app
    }

    fn press(entity: Entity) -> PointerPress {
        use bevy::camera::NormalizedRenderTarget;
        use bevy::picking::backend::HitData;
        use bevy::picking::events::Pointer;
        use bevy::picking::pointer::{Location, PointerButton, PointerId};
        PointerPress {
            entity,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: NormalizedRenderTarget::None {
                        width: 1,
                        height: 1,
                    },
                    position: Vec2::ZERO,
                },
            ),
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            count: 1,
        }
    }

    #[test]
    fn custom_surface_requires_matching_feature_owned_projection_for_draw_and_input() {
        for active in [false, true] {
            for invalidation in 0..4 {
                let mut app = presented_app(active);
                {
                    let world = app.world_mut();
                    let mut surfaces = world.query::<(&Surface, &Node)>();
                    assert!(surfaces.iter(world).any(|(surface, node)| matches!(
                        surface,
                        Surface::Containers
                    ) && node.display
                        == Display::Flex));
                }
                let entity = if active {
                    let world = app.world_mut();
                    let mut rows = world.query::<(Entity, &StorageRow)>();
                    rows.iter(world)
                        .find(|(_, row)| row.pane == StoragePane::Storage && row.slot == 0)
                        .unwrap()
                        .0
                } else {
                    let world = app.world_mut();
                    let mut rows = world.query::<(Entity, &ContainerRow)>();
                    rows.iter(world).find(|(_, row)| row.slot == 0).unwrap().0
                };
                if active {
                    assert!(app
                        .world()
                        .get::<StorageRow>(entity)
                        .unwrap()
                        .selection
                        .is_some());
                } else {
                    assert!(app
                        .world()
                        .get::<ContainerRow>(entity)
                        .unwrap()
                        .selection
                        .is_some());
                }
                match invalidation {
                    0 => {
                        app.world_mut()
                            .resource_mut::<DynamicMenu>()
                            .provider
                            .as_mut()
                            .unwrap()
                            .presentation
                            .surface = MenuSurface::Generic
                    }
                    1 => {
                        let mut mode = app.world_mut().resource_mut::<InputMode>();
                        let InputMode::Menu(stack) = &mut *mode else {
                            unreachable!()
                        };
                        stack.current_mut().unwrap().kind = MenuKind::Provided {
                            route: MenuRoute::ViewHouse,
                            page: MenuPageId(9),
                        };
                    }
                    2 => app.world_mut().resource_mut::<DynamicMenu>().provider = None,
                    _ => {
                        app.world_mut().remove_resource::<DynamicMenu>();
                    }
                }
                app.world_mut().entity_mut(entity).insert(Hovered(true));
                app.world_mut().write_message(press(entity));
                app.update();
                let world = app.world_mut();
                assert!(world.resource::<Messages<MenuRowActivated>>().is_empty());
                assert!(world.resource::<Messages<MenuProviderHovered>>().is_empty());
                assert!(world.resource::<Messages<ViewHouseRowPressed>>().is_empty());
                assert!(world.resource::<Messages<ViewHouseRowHovered>>().is_empty());
                let mut surfaces = world.query_filtered::<&Node, With<Surface>>();
                assert!(surfaces
                    .iter(world)
                    .all(|node| node.display == Display::None));
                let mut containers = world.query::<&ContainerRow>();
                assert!(containers.iter(world).all(|row| row.selection.is_none()));
                let mut storage = world.query::<&StorageRow>();
                assert!(storage.iter(world).all(|row| row.selection.is_none()));
                let mut details = world.query_filtered::<&Text, With<DetailText>>();
                assert!(details.iter(world).all(|text| text.0.is_empty()));
            }
        }
    }

    /// A read-only window keeps the container list beside it only when the
    /// list opened it.
    #[test]
    fn a_command_opened_window_draws_no_container_list() {
        let mut app = presented_app(true);
        let containers_shown = |app: &mut App| {
            let world = app.world_mut();
            let mut surfaces = world.query::<(&Surface, &Node)>();
            surfaces.iter(world).any(|(surface, node)| {
                matches!(surface, Surface::Containers) && node.display == Display::Flex
            })
        };
        assert!(containers_shown(&mut app));
        {
            let mut screen = app.world_mut().resource_mut::<ViewHouseScreen>();
            screen.active.as_mut().unwrap().origin = StorageOrigin::Command;
            screen.revision += 1;
        }
        app.update();
        assert!(!containers_shown(&mut app));
    }

    #[test]
    fn the_read_only_detail_strip_rests_on_an_exposed_chat_log() {
        use super::super::catalogue_layout::CatalogueChatGeometry;
        let mut anchor = CatalogueChatAnchor::default();
        assert_eq!(read_only_detail_bottom(&anchor), 16.0);
        anchor.geometry = Some(CatalogueChatGeometry {
            viewport: Vec2::new(1280.0, 720.0),
            exposed_top: None,
            collapsed_bottom: 704.0,
        });
        assert_eq!(read_only_detail_bottom(&anchor), 16.0);
        anchor.geometry.as_mut().unwrap().exposed_top = Some(540.0);
        assert_eq!(read_only_detail_bottom(&anchor), 182.0);
    }

    /// An inventory name is grey when the open container cannot take it.
    #[test]
    fn inventory_names_are_grey_for_a_container_that_takes_no_item() {
        for (container, capacity, grey) in [
            (6, 0, true),
            (7, 80, false),
            (ffxi_proto::map::container::LOC_RECYCLEBIN, 10, true),
        ] {
            let mut app = presented_app(true);
            let carried = InventoryItem {
                container: 0,
                ..item()
            };
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .containers
                .push(kuluu_snapshot::ContainerView {
                    id: 0,
                    capacity: 30,
                    items: vec![carried.clone()],
                });
            {
                let mut screen = app.world_mut().resource_mut::<ViewHouseScreen>();
                let view = screen.active.as_mut().unwrap();
                view.container = container;
                view.composition = StorageComposition::Bank;
                view.storage = Vec::new();
                view.storage_capacity = capacity;
                view.inventory = vec![carried];
                screen.revision += 1;
            }
            app.update();
            let world = app.world_mut();
            let mut labels = world.query::<(&RowLabel, &TextColor)>();
            let (_, color) = labels
                .iter(world)
                .find(|(tag, _)| tag.pane == StoragePane::Inventory && tag.slot == 0)
                .unwrap();
            assert_eq!(
                color.0,
                if grey { theme::MUTED } else { theme::TEXT },
                "container {container}"
            );
        }
    }

    #[test]
    fn omitted_mode_draws_no_surface_or_empty_item_prompt() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_plugins(ViewHousePresentationPlugin::new(Startup));
        app.update();
        let world = app.world_mut();
        let mut surfaces = world.query_filtered::<&Node, With<Surface>>();
        assert_eq!(surfaces.iter(world).count(), 5);
        assert!(surfaces
            .iter(world)
            .all(|node| node.display == Display::None));
        let mut texts = world.query_filtered::<&Text, With<DetailText>>();
        assert!(texts.iter(world).all(|text| text.0.is_empty()));
        let mut rows = world.query_filtered::<&Node, With<ContainerRow>>();
        assert!(rows
            .iter(world)
            .all(|node| node.height == Val::Px(16.0) && node.overflow == Overflow::visible()));
        let mut labels = world.query_filtered::<&Node, With<ContainerLabel>>();
        assert_eq!(labels.iter(world).count(), CONTAINER_ROWS);
        assert!(labels
            .iter(world)
            .all(|node| node.overflow == Overflow::clip()));
    }
}
