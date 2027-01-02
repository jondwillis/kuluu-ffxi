//! Storage presentation consumes explicit native policy and never submits game commands.

use crate::hud::list_hover::ListHover;
use crate::hud::style::pt;
use crate::hud::window_pane::WindowPane;
use bevy::ecs::schedule::InternedScheduleLabel;
use bevy::picking::{events::PointerRelease, hover::Hovered, Pickable};
use bevy::prelude::*;
use kuluu_snapshot::{InventoryItem, SceneSnapshot};

use super::catalogue_layout::{CatalogueChatAnchor, CatalogueLayoutPlugin};
use super::chrome::menu_frame;
use super::detail_badges::{spawn_title_row, DetailBadges, TitleInset};
use super::detail_line_fit::{FitDetailLines, FitDetailTitle};
use super::item_dat_root::{ItemDatRoot, ItemIconCache};
use super::item_screen::{
    detail_card_text, detail_columns_frame, spawn_detail_columns, CONFIRM_ROWS, CONFIRM_TITLE,
    PICKED,
};
use super::item_ui::{self, theme};
use super::layout::{HudPlace, HudRegion};
use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProjection, MenuProviderHovered, MenuRoute,
    MenuRowSelection, MenuSurface,
};
use super::stack_count::{self, StackCount, StackCountPart};
use super::tinted_text::{add_tinted_text, TintedText};
use super::{item_meta, list_view, style};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_hints::HintText;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::list_cursor::ListViewport;
use kuluu_render_ui::row_budget::{BudgetCard, RowBudget};

const LIST_WIDTH: f32 = 182.0;
/// The count control's box, which the detail card yields room to.
const QUANTITY_WIDTH: f32 = 112.0;
/// Room between the count box and the detail card beside it.
const DETAIL_STRIP_GAP: style::Length = style::Length::points(5.0);
const CONTAINER_ROWS: usize = 15;
const DETAIL_LINES: usize = 12;
/// The Options box's header lines.
const OPTION_TITLE: &str = "Options";
const OPTION_HINT: HintText = HintText::Window("Sort");
/// The Options box's buttons, in [`StorageOptionsFocus::Options`] row order.
pub const OPTION_BUTTONS: [&str; 3] = ["Auto", "Manual", "Switch"];
/// The Options row that opens the Switch list.
pub const SWITCH_OPTION: usize = 2;
/// The Switch list's rows: Inventory, then the fifteen storage rows.
const SWITCH_ROWS: usize = CONTAINER_ROWS + 1;

#[derive(Resource, Default)]
pub struct ViewHousePresentationAvailable;

/// Native owns revisions, policy, item order, focus, and viewport offsets.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct ViewHouseScreen {
    pub revision: u64,
    pub active: Option<StorageView>,
    pub selector: StorageSelector,
}

/// Which list presents the container rows. The Commands menu's View House
/// list stands at the upper right. The Moogle's Storage list stands on the
/// chat log in the Mog Menu's column (docs/moogle-storage-observations.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StorageSelector {
    #[default]
    ViewHouse,
    Moogle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageComposition {
    ReadOnly,
    Bank,
}

/// The left and right lists of a storage window. The names are the containers
/// the two show as a window opens; [`StorageView::container_of`] gives the
/// current ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoragePane {
    Storage,
    Inventory,
}

impl StoragePane {
    pub fn other(self) -> Self {
        match self {
            Self::Storage => Self::Inventory,
            Self::Inventory => Self::Storage,
        }
    }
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
    /// The container of the right pane ([`StoragePane::Inventory`]), which the
    /// `inventory*` fields show. A window opens with the inventory there.
    pub right_container: u8,
    pub inventory: Vec<InventoryItem>,
    pub inventory_capacity: u16,
    pub storage_cursor: usize,
    pub inventory_cursor: usize,
    pub storage_start: usize,
    pub inventory_start: usize,
    /// Set while the Options box or its Switch list holds the input instead
    /// of the window's panes.
    pub options: Option<StorageOptionsFocus>,
    /// The Switch list's rows, which native policy enables.
    pub switch_rows: Vec<StorageSwitchRow>,
    /// Some while the count control (No. of Items) has the input for the
    /// stack under the focused pane's cursor (kuluu-next-f6s0.24.1.4).
    pub quantity: Option<StackCount>,
    /// Some while Manual Sort's move mode owns the focused pane's cursor.
    pub manual: Option<StorageMove>,
}

/// Manual Sort's move mode in a storage window
/// (docs/storage-dim-refine-observations-implement-084c-w484-20261225.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StorageMove {
    /// The focused pane's slot Enter picked. The next Enter inserts it at the
    /// cursor row.
    pub picked: Option<u8>,
}

/// Which list beside a storage window holds the input
/// (docs/moogle-storage-observations.md). Numpad+ focuses the Options box.
/// Its Switch row opens the Switch list in the box's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageOptionsFocus {
    /// The Options box, on a row of [`OPTION_BUTTONS`].
    Options(usize),
    /// The Switch list, on a row of [`StorageView::switch_rows`].
    Switch(usize),
    /// Auto's "Sort items?" prompt; `yes` is the Commands cursor.
    SortConfirm { yes: bool },
}

/// One row of the Switch list. Container 0 is the Inventory row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageSwitchRow {
    pub container: u8,
    pub label: String,
    pub enabled: bool,
}

impl StorageView {
    /// Whether an item of `from` can move into the other pane's container. The
    /// reference greys every inventory name for a container of capacity 0 and
    /// for the Recycling Bin (docs/storage-command-observations.json). A full
    /// container of nonzero capacity was not observed.
    fn accepts_items(&self, from: StoragePane) -> bool {
        let to = from.other();
        self.capacity_of(to) != 0
            && self.container_of(to) != ffxi_proto::map::container::LOC_RECYCLEBIN
    }

    /// Whether an item of `from` with this DAT equipment slot mask can move
    /// into the other pane's container. A Mog Wardrobe takes only equipment: the reference
    /// dimmed every item without an equipment slot, Linkpearl and Pickaxe
    /// included, and kept ammunition and fishing rods bright. Unknown item
    /// data does not dim the row.
    fn accepts(&self, from: StoragePane, slot_mask: Option<u16>) -> bool {
        self.accepts_items(from)
            && (!is_wardrobe(self.container_of(from.other()))
                || slot_mask.is_none_or(|mask| mask != 0))
    }

    pub fn container_of(&self, pane: StoragePane) -> u8 {
        match pane {
            StoragePane::Storage => self.container,
            StoragePane::Inventory => self.right_container,
        }
    }

    pub fn capacity_of(&self, pane: StoragePane) -> u16 {
        match pane {
            StoragePane::Storage => self.storage_capacity,
            StoragePane::Inventory => self.inventory_capacity,
        }
    }

    pub fn rows(&self, pane: StoragePane) -> (&[InventoryItem], usize, usize) {
        match pane {
            StoragePane::Storage => (&self.storage, self.storage_cursor, self.storage_start),
            StoragePane::Inventory => {
                (&self.inventory, self.inventory_cursor, self.inventory_start)
            }
        }
    }
}

fn is_wardrobe(container: u8) -> bool {
    use ffxi_proto::map::container::{LOC_WARDROBE, LOC_WARDROBE2, LOC_WARDROBE8};
    container == LOC_WARDROBE || (LOC_WARDROBE2..=LOC_WARDROBE8).contains(&container)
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
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        if !app.is_plugin_added::<CatalogueLayoutPlugin>() {
            app.add_plugins(CatalogueLayoutPlugin);
        }
        add_tinted_text(app);
        crate::hud::item_screen::add_detail_icon_plates(app);
        list_view::add_scroll_grip(app);
        app.insert_resource(ViewHousePresentationAvailable)
            .init_resource::<ViewHouseScreen>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .add_message::<ViewHouseRowHovered>()
            .add_message::<ViewHouseRowPressed>()
            .add_message::<PointerRelease>()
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
                (
                    update_surface.before(MenuListSet),
                    drag_pane_grip
                        .after(fit_storage_rows)
                        .before(update_rows)
                        .before(update_scrollbars)
                        .before(update_detail),
                    fit_storage_rows
                        .before(update_rows)
                        .before(update_scrollbars)
                        .before(update_detail),
                    update_rows,
                    update_scrollbars,
                    update_detail,
                    update_quantity,
                )
                    .in_set(ViewHousePresentationSet),
            );
    }
}

#[derive(Component)]
enum Surface {
    Storage,
    Inventory,
    Containers,
    MoogleContainers,
    Options,
    /// The Commands box of Auto's prompt, under the Options rows.
    Confirm,
    Switch,
    Detail,
    Quantity,
}

/// One part of the count control's box under the panes.
#[derive(Component)]
struct StorageCount(StackCountPart);

/// The title and help bar text while the count control has the input.
pub const QUANTITY_TITLE: &str = "No. of Items";
pub const QUANTITY_HELP: &str = "Set the number of items.";

#[derive(Component)]
struct ContainerRow {
    slot: usize,
    selection: Option<MenuRowSelection>,
}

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

/// A pane's scrollbar track and thumb (`list_view::spawn_scrollbar`).
#[derive(Component)]
struct PaneScrollTrack(StoragePane);

#[derive(Component)]
struct PaneScrollThumb(StoragePane);

#[derive(Component)]
struct DetailText(usize);

#[derive(Component)]
struct DetailIcon;

#[derive(Component)]
struct ViewHouseBadges;

/// The two panes with the detail strip under them.
#[derive(Component)]
struct StorageColumn;

/// The count box and the detail card side by side. It ends the storage
/// column beside a bank, and stands on the chat log for a read-only window.
#[derive(Component)]
struct DetailStrip;

/// The Options box and the Switch list stand in the right menu column.
fn place_right(node: &mut Node) {
    node.width = style::space::PANEL_WIDTH.val();
    node.margin = UiRect::top(style::space::WINDOW_TOP_INSET.val());
}

/// The container list covers the Commands box, which stays behind it in the
/// right menu column, so it takes no place in that column.
fn cover_commands_box(node: &mut Node) {
    node.position_type = PositionType::Absolute;
    node.right = style::space::PANEL_COLUMN_RIGHT.val();
    node.top = style::space::BELOW_TOP_ROW
        .plus(style::space::WINDOW_TOP_INSET)
        .val();
    node.width = style::space::PANEL_WIDTH.val();
}

pub(crate) fn spawn_surface(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = item_ui::transparent_placeholder(&mut images);
    let column = commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            StorageColumn,
            HudPlace::at(HudRegion::LeftStack),
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: style::space::GUTTER.val(),
                margin: UiRect::top(style::space::WINDOW_TOP_INSET.val()),
                display: Display::None,
                ..default()
            },
            GlobalZIndex(item_ui::WINDOW_Z),
            Pickable::IGNORE,
        ))
        .id();
    let panes = commands
        .spawn((
            ChildOf(column),
            Node {
                column_gap: style::space::GUTTER.val(),
                align_items: AlignItems::FlexStart,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .id();
    for (surface, pane) in [
        (Surface::Storage, StoragePane::Storage),
        (Surface::Inventory, StoragePane::Inventory),
    ] {
        let (mut node, bg, border) = menu_frame();
        node.width = pt(LIST_WIDTH);
        node.display = Display::None;
        node.padding = UiRect {
            left: pt(2.0),
            right: pt(2.0),
            top: pt(3.0),
            bottom: pt(5.0),
        };
        node.row_gap = pt(0.0);
        commands
            .spawn((
                ChildOf(panes),
                surface,
                WindowPane::StorageList,
                RowBudget::new(list_view::LIST_ROWS, list_view::ROW_HEIGHT_PX),
                node,
                bg,
                border,
                GlobalZIndex(item_ui::WINDOW_Z),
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
                list.spawn(list_view::scrollbar_dock())
                    .with_children(|dock| {
                        list_view::spawn_scrollbar(
                            dock,
                            PaneScrollTrack(pane),
                            PaneScrollThumb(pane),
                        );
                    });
            });
    }
    let (list, mut containers, bg, border) = menu_list::frame();
    cover_commands_box(&mut containers);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            Surface::Containers,
            list,
            containers,
            bg,
            border,
            GlobalZIndex(item_ui::WINDOW_Z),
        ))
        .with_children(|list| {
            menu_list::spawn_slots(list, CONTAINER_ROWS, |row, slot| {
                row.insert(ContainerRow {
                    slot,
                    selection: None,
                });
            });
        });
    // The Moogle's list follows the chat log's top edge, as the Mog Menu does.
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            Surface::MoogleContainers,
            HudPlace::at(HudRegion::AboveChat),
            menu_list::frame(),
            GlobalZIndex(item_ui::WINDOW_Z),
        ))
        .with_children(|list| {
            menu_list::spawn_slots(list, CONTAINER_ROWS, |row, slot| {
                row.insert(ContainerRow {
                    slot,
                    selection: None,
                });
            });
        });
    // The Options box is a menu list under its header lines, so its buttons
    // take the shared pill and focus treatment.
    let (list, mut options, bg, border) = menu_list::frame();
    place_right(&mut options);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            Surface::Options,
            WindowPane::StorageOptions,
            HudPlace::at(HudRegion::RightMenus),
            list,
            options,
            bg,
            border,
            GlobalZIndex(item_ui::WINDOW_Z),
            Pickable::IGNORE,
        ))
        .with_children(|list| {
            let indent = || Node {
                margin: UiRect::left(menu_list::FRAME_PADDING.times(2.0).val()),
                ..default()
            };
            let (size, color) = (style::text_size::TITLE, theme::MUTED);
            style::spawn_outlined(list, indent(), (), OPTION_TITLE, size, color);
            let hint = OPTION_HINT.fixed();
            style::spawn_outlined(list, indent(), OPTION_HINT, &hint, size, color);
            menu_list::spawn_slots(list, OPTION_BUTTONS.len(), |_, _| {});
            list.spawn((
                Surface::Confirm,
                MenuList::default(),
                Node {
                    flex_direction: FlexDirection::Column,
                    display: Display::None,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|confirm| {
                style::spawn_outlined(
                    confirm,
                    Node {
                        margin: UiRect::left(menu_list::FRAME_PADDING.times(2.0).val()),
                        ..default()
                    },
                    (),
                    CONFIRM_TITLE,
                    style::text_size::TITLE,
                    theme::MUTED,
                );
                menu_list::spawn_slots(confirm, CONFIRM_ROWS.len(), |_, _| {});
            });
        });
    // The Switch list takes the Options box's place in the same corner.
    let (list, mut switch, bg, border) = menu_list::frame();
    place_right(&mut switch);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            Surface::Switch,
            HudPlace::at(HudRegion::RightMenus),
            list,
            switch,
            bg,
            border,
            GlobalZIndex(item_ui::WINDOW_Z),
            Pickable::IGNORE,
        ))
        .with_children(|list| {
            menu_list::spawn_slots(list, SWITCH_ROWS, |_, _| {});
        });
    let (mut quantity, bg, border) = menu_frame();
    quantity.width = pt(QUANTITY_WIDTH);
    quantity.min_height = pt(56.0);
    quantity.display = Display::None;
    quantity.align_items = AlignItems::Center;
    quantity.justify_content = JustifyContent::Center;
    quantity.padding = UiRect::axes(pt(14.0), pt(8.0));
    let strip = commands
        .spawn((
            ChildOf(column),
            kuluu_render_core::components::InGameEntity,
            DetailStrip,
            // Stands under the panes in either composition.
            BudgetCard,
            HudPlace::at(HudRegion::AboveChat),
            Node {
                align_items: AlignItems::FlexStart,
                column_gap: DETAIL_STRIP_GAP.val(),
                margin: UiRect::bottom(style::space::GUTTER.val()),
                ..default()
            },
            GlobalZIndex(item_ui::WINDOW_Z),
            Pickable::IGNORE,
        ))
        .id();
    commands
        .spawn((
            ChildOf(strip),
            Surface::Quantity,
            quantity,
            bg,
            border,
            GlobalZIndex(item_ui::WINDOW_Z),
            Pickable::IGNORE,
        ))
        .with_children(|boxed| stack_count::spawn(boxed, StorageCount));
    let (detail, bg, border) = detail_columns_frame();
    commands
        .spawn((
            ChildOf(strip),
            Surface::Detail,
            // Shown with every storage window, which the reference draws
            // without the compass and clock.
            super::item_screen::CoversCompassClock,
            detail,
            bg,
            border,
            GlobalZIndex(item_ui::WINDOW_Z),
            Pickable::IGNORE,
        ))
        .with_children(|card| {
            spawn_detail_columns(card, (DetailIcon, ImageNode::new(placeholder)), |text| {
                let row = || {
                    (
                        TintedText::default(),
                        TextLayout::default(),
                        Node {
                            width: Val::Percent(100.0),
                            min_width: pt(0.0),
                            display: Display::None,
                            ..default()
                        },
                    )
                };
                // Line 0 is the item name, which fits the room its title row leaves.
                spawn_title_row(text, TitleInset::CARD, ViewHouseBadges, |title| {
                    title.spawn((detail_card_text(DetailText(0)), row(), FitDetailTitle));
                });
                for line in 1..DETAIL_LINES {
                    text.spawn((detail_card_text(DetailText(line)), row(), FitDetailLines));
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

/// The Options box or the Switch list beside a bank window. The reference
/// draws both as pill buttons and marks no Options row until Numpad+ focuses
/// the box.
fn options_list(surface: &Surface, view: &StorageView) -> MenuList {
    if matches!(surface, Surface::Switch) {
        let cursor = match view.options {
            Some(StorageOptionsFocus::Switch(row)) => Some(row),
            _ => None,
        };
        return MenuList {
            question: None,
            rows: view
                .switch_rows
                .iter()
                .take(SWITCH_ROWS)
                .map(|row| MenuListRow {
                    enabled: row.enabled,
                    ..MenuListRow::pill(row.label.as_str())
                })
                .collect(),
            cursor,
            focused: cursor.is_some(),
        };
    }
    if matches!(surface, Surface::Confirm) {
        let cursor = match view.options {
            Some(StorageOptionsFocus::SortConfirm { yes }) => Some(usize::from(!yes)),
            _ => None,
        };
        return MenuList {
            question: None,
            rows: CONFIRM_ROWS.into_iter().map(MenuListRow::pill).collect(),
            cursor,
            focused: cursor.is_some(),
        };
    }
    let cursor = match view.options {
        Some(StorageOptionsFocus::Options(row)) => Some(row),
        _ => None,
    };
    MenuList {
        question: None,
        rows: OPTION_BUTTONS.into_iter().map(MenuListRow::pill).collect(),
        cursor,
        focused: cursor.is_some(),
    }
}

#[allow(clippy::too_many_arguments)]
fn update_surface(
    mut commands: Commands,
    screen: Res<ViewHouseScreen>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    chat: Res<CatalogueChatAnchor>,
    mut surfaces: Query<(&Surface, &mut Node, Option<&mut MenuList>), Without<ContainerRow>>,
    mut rows: Query<&mut ContainerRow>,
    mut columns: Query<(Entity, &mut Node), (With<StorageColumn>, Without<Surface>)>,
    strips: Query<(Entity, Option<&ChildOf>, &HudPlace), With<DetailStrip>>,
) {
    let level = owned_projection(mode.as_deref(), dynamic.as_deref());
    let projection = level.map(|(projection, _)| projection);
    let view = projection.and(screen.active.as_ref());
    let read_only = view.is_some_and(|v| v.composition == StorageComposition::ReadOnly);
    for (column, mut node) in &mut columns {
        let display = if view.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        for (strip, parent, place) in &strips {
            let in_column = parent.is_some_and(|parent| parent.parent() == column);
            if !read_only {
                if !in_column {
                    commands.entity(strip).insert(ChildOf(column));
                }
                continue;
            }
            // The layout places a surface that has no parent.
            if in_column {
                commands.entity(strip).remove::<ChildOf>();
            }
            let region = chat.foot_region();
            if in_column || place.region != region {
                commands.entity(strip).insert(HudPlace::at(region));
            }
        }
    }
    for (surface, mut node, mut list) in &mut surfaces {
        let switch = view.and_then(|v| match v.options {
            Some(StorageOptionsFocus::Switch(row)) => Some(row),
            _ => None,
        });
        let show = match surface {
            Surface::Storage | Surface::Detail => view.is_some(),
            Surface::Quantity => view.is_some_and(|v| v.quantity.is_some()),
            Surface::Inventory => view.is_some_and(|v| v.composition == StorageComposition::Bank),
            Surface::Options => {
                view.is_some_and(|v| v.composition == StorageComposition::Bank) && switch.is_none()
            }
            Surface::Switch => switch.is_some(),
            Surface::Confirm => view.is_some_and(|v| {
                matches!(v.options, Some(StorageOptionsFocus::SortConfirm { .. }))
            }),
            Surface::Containers => {
                projection.is_some()
                    && screen.selector == StorageSelector::ViewHouse
                    && view.is_none_or(|v| {
                        v.composition == StorageComposition::ReadOnly
                            && v.origin == StorageOrigin::Selector
                    })
            }
            // The reference hid the Moogle's list behind every window it
            // opened, the read-only Mog Locker included.
            Surface::MoogleContainers => {
                projection.is_some() && screen.selector == StorageSelector::Moogle && view.is_none()
            }
        };
        if let (Some(list), Some(view)) = (
            list.as_mut().filter(|_| {
                matches!(
                    surface,
                    Surface::Options | Surface::Switch | Surface::Confirm
                )
            }),
            view,
        ) {
            let want = show.then(|| options_list(surface, view));
            menu_list::present(&mut node, list, want);
            continue;
        }
        if let Some(mut list) = list {
            let want = level.filter(|_| show).map(|(projection, cursor)| MenuList {
                question: None,
                rows: projection
                    .rows
                    .iter()
                    .take(CONTAINER_ROWS)
                    .map(|entry| MenuListRow {
                        enabled: entry.enabled,
                        // The reference draws both container selectors as pill
                        // buttons (storage-f2c3 selector.png).
                        pill: true,
                        ..MenuListRow::new(entry.label.as_str())
                    })
                    .collect(),
                cursor: Some(cursor),
                // The list yields input to the storage window it opened.
                focused: view.is_none(),
            });
            menu_list::present(&mut node, &mut list, want);
            continue;
        }
        let mut want = node.clone();
        want.display = if show { Display::Flex } else { Display::None };
        node.set_if_neq(want);
    }
    for mut row in &mut rows {
        let selection = projection
            .filter(|_| view.is_none())
            .and_then(|projection| {
                let entry = projection.rows.get(row.slot)?;
                Some(MenuRowSelection {
                    projection: projection.key,
                    row: entry.id,
                })
            });
        if row.selection != selection {
            row.selection = selection;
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
        || view.options.is_some()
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
    // This runs every frame, so each write below skips equal values and leaves
    // change ticks, and therefore UI layout, alone.
    for mut row in &mut rows {
        let selection = scene
            .as_ref()
            .filter(|_| active.is_some())
            .and_then(|s| selected_row(&screen, row.pane, row.slot, &s.snapshot));
        if row.selection != selection {
            row.selection = selection;
        }
    }
    for (tag, mut text, mut color) in &mut labels {
        let item = active
            .and_then(|v| {
                let (rows, _, start) = v.rows(tag.pane);
                rows.get(start.saturating_add(tag.slot))
            })
            .and_then(|item| live_item(item, &scene.as_ref()?.snapshot));
        let metadata =
            item.and_then(|item| cache.table(&root).and_then(|t| t.lookup(item.item_no)));
        text.set_if_neq(Text(
            item.map(|item| {
                metadata
                    .as_ref()
                    .map(|s| s.name.clone())
                    .filter(|name| !name.is_empty())
                    .or_else(|| ffxi_vocab::item_names::lookup(item.item_no).map(str::to_string))
                    .unwrap_or_else(|| format!("Item #{}", item.item_no))
            })
            .unwrap_or_default(),
        ));
        let blocked = active
            .is_some_and(|view| !view.accepts(tag.pane, metadata.as_ref().map(|s| s.slot_mask)));
        let counting = active.is_some_and(|v| {
            let (_, cursor, start) = v.rows(tag.pane);
            v.quantity.is_some()
                && v.focused == tag.pane
                && start.saturating_add(tag.slot) == cursor
        });
        let row = active.map(|v| v.rows(tag.pane).2.saturating_add(tag.slot));
        let picked = item.is_some_and(|item| {
            active.is_some_and(|v| {
                v.focused == tag.pane && v.manual.and_then(|m| m.picked) == Some(item.index)
            })
        });
        let whole_row_dim = active.zip(row).is_some_and(|(v, row)| {
            dim_whole_row(
                v,
                tag.pane,
                row,
                scene
                    .as_ref()
                    .is_some_and(|s| s.snapshot.self_in_mog_house()),
            )
        });
        color.set_if_neq(TextColor(if counting && item.is_some() {
            item_ui::PENDING_EQUIPMENT
        } else if picked {
            PICKED
        } else if !whole_row_dim
            && item
                .zip(scene.as_ref())
                .is_some_and(|(item, scene)| on_other_floor(item, &scene.snapshot))
        {
            theme::OTHER_FLOOR_TEXT
        } else if item.is_some_and(|item| {
            blocked
                || whole_row_dim
                || item.unselectable
                || dim_locked_safe_furnishing(
                    item,
                    metadata.as_ref().is_some_and(|s| s.furnishing.is_some()),
                    scene
                        .as_ref()
                        .is_some_and(|s| s.snapshot.self_in_mog_house()),
                )
                || ((tag.pane == StoragePane::Inventory
                    || item.container == ffxi_proto::map::container::LOC_INVENTORY)
                    && scene.as_ref().is_some_and(|s| {
                        item_ui::is_equipped(item, &s.snapshot)
                            || item_ui::is_equipped_linkshell(item, &s.snapshot)
                    }))
        }) {
            theme::MUTED
        } else {
            theme::LIST_TEXT
        }));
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
        text.set_if_neq(Text(
            count
                .map(|item| item.quantity.to_string())
                .unwrap_or_default(),
        ));
        let display = if count.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (tag, mut visible) in &mut bars {
        let focused = active.is_some_and(|v| {
            let (rows, cursor, start) = v.rows(tag.pane);
            // The reference drew no pane cursor while Options held the input.
            v.focused == tag.pane
                && v.options.is_none()
                && v.quantity.is_none()
                && start.saturating_add(tag.slot) == cursor
                && (cursor < rows.len() || (rows.is_empty() && cursor == 0))
        });
        visible.set_if_neq(if focused {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// The rows each pane draws, which its row budget sets.
fn pane_rows(budgets: &Query<&RowBudget, With<Surface>>) -> usize {
    budgets
        .iter()
        .map(RowBudget::visible)
        .min()
        .unwrap_or(list_view::LIST_ROWS)
}

/// Hides the rows past the budget and keeps each pane's offset on the page it
/// draws, after a shorter page as after a longer one.
fn fit_storage_rows(
    mut screen: ResMut<ViewHouseScreen>,
    budgets: Query<&RowBudget, With<Surface>>,
    mut rows: Query<(&StorageRow, &mut Node)>,
) {
    let visible = pane_rows(&budgets);
    for (row, mut node) in &mut rows {
        let display = if row.slot < visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    let Some(view) = screen.active.as_ref() else {
        return;
    };
    let follow = |pane| {
        let (items, cursor, start) = view.rows(pane);
        let mut viewport = ListViewport { start };
        viewport.follow_rows(cursor, items.len(), visible);
        viewport.start
    };
    let (storage, inventory) = (follow(StoragePane::Storage), follow(StoragePane::Inventory));
    if (storage, inventory) == (view.storage_start, view.inventory_start) {
        return;
    }
    if let Some(view) = screen.active.as_mut() {
        view.storage_start = storage;
        view.inventory_start = inventory;
    }
}

/// Scrolls the pane that has the keys by the pointer.
fn drag_pane_grip(
    mut screen: ResMut<ViewHouseScreen>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    thumbs: Query<(Entity, &PaneScrollThumb)>,
    budgets: Query<&RowBudget, With<Surface>>,
) {
    if owned_projection(mode.as_deref(), dynamic.as_deref()).is_none() {
        return;
    }
    let Some(view) = screen.active.as_ref().filter(|view| view.options.is_none()) else {
        return;
    };
    let pane = view.focused;
    let Some((thumb, _)) = thumbs.iter().find(|(_, thumb)| thumb.0 == pane) else {
        return;
    };
    let (rows, cursor, start) = view.rows(pane);
    let total = rows.len();
    let Some((start, cursor)) =
        drag.page_for_own_cursor(thumb, start, cursor, total, pane_rows(&budgets))
    else {
        return;
    };
    let Some(view) = screen.active.as_mut() else {
        return;
    };
    match pane {
        StoragePane::Storage => (view.storage_start, view.storage_cursor) = (start, cursor),
        StoragePane::Inventory => (view.inventory_start, view.inventory_cursor) = (start, cursor),
    }
}

/// Each pane's scrollbar reports its page; a pane that fits draws none.
fn update_scrollbars(
    screen: Res<ViewHouseScreen>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    mut tracks: Query<(&PaneScrollTrack, &mut Node), Without<PaneScrollThumb>>,
    mut thumbs: Query<(&PaneScrollThumb, &mut Node), Without<PaneScrollTrack>>,
    budgets: Query<&RowBudget, With<Surface>>,
) {
    let active = owned_projection(mode.as_deref(), dynamic.as_deref()).and(screen.active.as_ref());
    for (track, mut track_node) in &mut tracks {
        let Some((_, mut thumb_node)) = thumbs.iter_mut().find(|(thumb, _)| thumb.0 == track.0)
        else {
            continue;
        };
        let (total, start) = active.map_or((0, 0), |view| {
            let (rows, _, start) = view.rows(track.0);
            (rows.len(), start)
        });
        list_view::apply_scrollbar_page(
            &mut track_node,
            &mut thumb_node,
            start,
            total,
            pane_rows(&budgets),
        );
    }
}

/// Storage rows the reference dims as a group
/// (docs/storage-dim-refine-observations-implement-084c-w484-20261225.json):
/// every storage name while the inventory is full, and every row but the
/// cursor row in the view-only View House window outside the Mog House.
fn dim_whole_row(view: &StorageView, pane: StoragePane, row: usize, in_mog_house: bool) -> bool {
    match view.composition {
        // The right pane dims only toward the inventory: a right pane that
        // shows it was not observed to dim for a full container.
        StorageComposition::Bank => {
            let to = pane.other();
            (pane == StoragePane::Storage
                || view.container_of(to) == ffxi_proto::map::container::LOC_INVENTORY)
                && view.rows(to).0.len() >= usize::from(view.capacity_of(to))
        }
        StorageComposition::ReadOnly => {
            view.origin == StorageOrigin::Selector && !in_mog_house && row != view.storage_cursor
        }
    }
}

/// Whether `item` of a safe is a furnishing that stands on the other floor of
/// the Mog House. The reference draws its row dim red, and Enter prints a line
/// (docs/charts/chat-client-side-lines.md#refusals-of-other-menus).
pub fn on_other_floor(item: &InventoryItem, snapshot: &SceneSnapshot) -> bool {
    let Some(room) = snapshot.myroom else {
        return false;
    };
    let floor = u8::from(room.sub_map == ffxi_proto::decode::ServerLoginMyroom::SUB_MAP_2F);
    snapshot.furnishings.iter().any(|placed| {
        (placed.container, placed.slot, placed.item) == (item.container, item.index, item.item_no)
            && placed.floor != floor
    })
}

fn dim_locked_safe_furnishing(
    item: &InventoryItem,
    is_furnishing: bool,
    in_mog_house: bool,
) -> bool {
    in_mog_house
        && item.container == ffxi_proto::map::container::LOC_MOGSAFE
        && item.locked
        && is_furnishing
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
    mut texts: Query<(&DetailText, &mut TintedText, &mut Node, &mut TextLayout)>,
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
    let (name, lines, footer) = if let (Some(item), Some(scene)) = (item, scene.as_ref()) {
        item_ui::focus_detail_with_footer(
            Some(item.item_no),
            item_ui::ItemInstance::Slot {
                container: item.container,
                index: item.index,
            },
            &scene.snapshot,
            &root,
            &mut cache,
        )
    } else {
        (String::new(), Vec::new(), None)
    };
    let badge_input = match (item, scene.as_ref()) {
        (Some(item), Some(scene)) => item_ui::with_slot(
            item_ui::badge_input(Some(item.item_no), &root, &mut cache),
            Some((item.container, item.index)),
            &scene.snapshot,
        ),
        _ => Default::default(),
    };
    for mut badges in &mut badges {
        if badges.input != badge_input {
            badges.input = badge_input;
        }
    }
    for (tag, mut text, mut node, mut layout) in &mut texts {
        let value = if tag.0 == 0 {
            Some(name.as_str()).filter(|s| !s.is_empty())
        } else {
            lines.get(tag.0 - 1).map(String::as_str)
        };
        text.set_if_neq(TintedText(value.unwrap_or_default().to_string()));
        let justify = if tag.0 > 0 && footer == Some(tag.0 - 1) {
            Justify::Right
        } else {
            Justify::Left
        };
        if layout.justify != justify {
            layout.justify = justify;
        }
        let mut want = node.clone();
        if tag.0 == 0 {
            want.overflow = Overflow::clip();
        }
        want.display = if value.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        node.set_if_neq(want);
    }
    let handle = item.and_then(|item| cache.ensure(item.item_no, &root, &mut images));
    for mut image in &mut icon {
        item_ui::set_icon(&mut image, handle.clone());
    }
}

fn update_quantity(
    screen: Res<ViewHouseScreen>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    mut parts: Query<(
        &StorageCount,
        &mut Text,
        &mut TextColor,
        &mut BackgroundColor,
    )>,
) {
    let count = owned_projection(mode.as_deref(), dynamic.as_deref())
        .and(screen.active.as_ref())
        .and_then(|view| view.quantity);
    for (part, mut text, mut color, mut fill) in &mut parts {
        let (label, tint, background) = stack_count::part_style(count.as_ref(), part.0);
        if text.0 != label {
            text.0 = label;
        }
        if color.0 != tint {
            color.0 = tint;
        }
        if fill.0 != background {
            fill.0 = background;
        }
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
    mut pointing: ListHover,
    hovered_containers: Query<(Entity, &ContainerRow, &Hovered)>,
    hovered_storage: Query<(Entity, &StorageRow, &Hovered)>,
    mut releases: MessageReader<PointerRelease>,
    parents: Query<&ChildOf>,
    mut container_hover: MessageWriter<MenuProviderHovered>,
    mut container_press: MessageWriter<MenuRowActivated>,
    mut row_hover: MessageWriter<ViewHouseRowHovered>,
    mut row_press: MessageWriter<ViewHouseRowPressed>,
) {
    // Drain every frame so a modal transition cannot replay an earlier press.
    let pressed: Vec<_> = releases.read().cloned().collect();
    // While the box beside the lists has the keys no row takes the pointer, so the row under it
    // still answers when the keys come back.
    let beside = screen
        .active
        .as_ref()
        .is_some_and(|view| view.options.is_some());
    let pointed = pointing.take(
        hovered_containers
            .iter()
            .map(|(row, _, over)| (row, over.0))
            .chain(
                hovered_storage
                    .iter()
                    .map(|(row, _, over)| (row, over.0 && !beside)),
            ),
    );
    if owned_projection(mode.as_deref(), dynamic.as_deref()).is_none() {
        return;
    }
    if screen.active.is_none() {
        if let Some((_, row, _)) = pointed.and_then(|row| hovered_containers.get(row).ok()) {
            if let Some(selection) = row.selection {
                container_hover.write(MenuProviderHovered(selection));
            }
        }
    } else if let Some(scene) = &scene {
        if let Some((_, row, _)) = pointed.and_then(|row| hovered_storage.get(row).ok()) {
            if row.selection == selected_row(&screen, row.pane, row.slot, &scene.snapshot) {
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

    fn options_lists(app: &mut App) -> (Option<MenuList>, Option<MenuList>) {
        let world = app.world_mut();
        let mut lists = world.query::<(&Surface, &Node, &MenuList)>();
        let mut options = None;
        let mut switch = None;
        for (surface, node, list) in lists.iter(world) {
            let shown = (node.display != Display::None).then(|| list.clone());
            match surface {
                Surface::Options => options = shown,
                Surface::Switch => switch = shown,
                _ => {}
            }
        }
        (options, switch)
    }

    fn bank_view(inventory: usize) -> StorageView {
        let mut view = screen().active.unwrap();
        view.composition = StorageComposition::Bank;
        view.inventory = vec![item(); inventory];
        view
    }

    #[test]
    fn a_full_inventory_dims_every_storage_row_and_leaves_the_inventory_pane() {
        let full = bank_view(30);
        for row in 0..3 {
            assert!(dim_whole_row(&full, StoragePane::Storage, row, true));
            assert!(!dim_whole_row(&full, StoragePane::Inventory, row, true));
        }
        let room = bank_view(29);
        assert!(!dim_whole_row(&room, StoragePane::Storage, 0, true));
        assert!(!dim_whole_row(&room, StoragePane::Storage, 1, true));
        let mut swapped = bank_view(0);
        (swapped.container, swapped.right_container) = (0, 1);
        swapped.storage = vec![item(); 30];
        (swapped.storage_capacity, swapped.inventory_capacity) = (30, 50);
        assert!(dim_whole_row(&swapped, StoragePane::Inventory, 0, true));
        assert!(!dim_whole_row(&swapped, StoragePane::Storage, 0, true));
    }

    #[test]
    fn view_house_outside_the_mog_house_dims_all_rows_but_the_cursor_row() {
        let mut view = screen().active.unwrap();
        view.storage_cursor = 1;
        let dim = |view: &StorageView, inside| {
            (0..3)
                .map(|row| dim_whole_row(view, StoragePane::Storage, row, inside))
                .collect::<Vec<_>>()
        };
        assert_eq!(dim(&view, false), [true, false, true]);
        assert_eq!(dim(&view, true), [false; 3], "inside a Mog House");
        view.origin = StorageOrigin::Command;
        assert_eq!(dim(&view, false), [false; 3], "a typed command");
    }

    /// Auto's prompt shows Yes and No pills under the Options rows with the
    /// pointer on No.
    #[test]
    fn the_sort_prompt_shows_the_commands_rows_under_the_options_box() {
        let mut app = presented_app(true);
        let confirm = |app: &mut App| {
            let world = app.world_mut();
            let mut lists = world.query::<(&Surface, &Node, &MenuList)>();
            lists
                .iter(world)
                .find(|(surface, ..)| matches!(surface, Surface::Confirm))
                .and_then(|(_, node, list)| (node.display != Display::None).then(|| list.clone()))
        };
        set_options(&mut app, Some(StorageOptionsFocus::Options(0)));
        assert!(confirm(&mut app).is_none());
        set_options(
            &mut app,
            Some(StorageOptionsFocus::SortConfirm { yes: false }),
        );
        let list = confirm(&mut app).expect("the Commands box");
        assert_eq!(list.rows, CONFIRM_ROWS.map(MenuListRow::pill).to_vec());
        assert_eq!((list.cursor, list.focused), (Some(1), true));
        let options = options_lists(&mut app).0.expect("Options stays up");
        assert_eq!((options.cursor, options.focused), (None, false));
    }

    fn set_options(app: &mut App, options: Option<StorageOptionsFocus>) {
        let mut screen = app.world_mut().resource_mut::<ViewHouseScreen>();
        let view = screen.active.as_mut().unwrap();
        view.composition = StorageComposition::Bank;
        view.switch_rows = vec![
            StorageSwitchRow {
                container: 0,
                label: "Inventory".into(),
                enabled: true,
            },
            StorageSwitchRow {
                container: 1,
                label: "Mog Safe".into(),
                enabled: false,
            },
        ];
        view.options = options;
        app.update();
    }

    /// The Options box shows its header and three pill buttons, unmarked
    /// until it takes the input. The Switch list replaces it in its corner.
    #[test]
    fn the_options_box_marks_its_focus_and_gives_way_to_the_switch_list() {
        let mut app = presented_app(true);
        {
            let world = app.world_mut();
            let mut texts = world.query::<&Text>();
            for line in [OPTION_TITLE.to_owned(), OPTION_HINT.fixed()] {
                assert!(texts.iter(world).any(|text| text.0 == line));
            }
        }
        set_options(&mut app, None);
        let (options, switch) = options_lists(&mut app);
        let options = options.unwrap();
        assert_eq!(
            options.rows,
            OPTION_BUTTONS.map(MenuListRow::pill).to_vec(),
            "pill buttons in order"
        );
        assert_eq!((options.cursor, options.focused), (None, false));
        assert!(switch.is_none());

        set_options(&mut app, Some(StorageOptionsFocus::Options(1)));
        let options = options_lists(&mut app).0.unwrap();
        assert_eq!((options.cursor, options.focused), (Some(1), true));

        set_options(&mut app, Some(StorageOptionsFocus::Switch(1)));
        let (options, switch) = options_lists(&mut app);
        assert!(options.is_none());
        let switch = switch.unwrap();
        assert_eq!(
            switch.rows,
            vec![
                MenuListRow::pill("Inventory"),
                MenuListRow {
                    enabled: false,
                    ..MenuListRow::pill("Mog Safe")
                },
            ]
        );
        assert_eq!((switch.cursor, switch.focused), (Some(1), true));
    }

    /// The window's panes draw no cursor bar while Options holds the input.
    #[test]
    fn the_pane_cursor_hides_while_options_has_focus() {
        let bar_shown = |app: &mut App| {
            let world = app.world_mut();
            let mut bars = world.query::<(&RowBar, &Visibility)>();
            bars.iter(world).any(|(bar, visibility)| {
                bar.pane == StoragePane::Storage
                    && bar.slot == 0
                    && *visibility == Visibility::Inherited
            })
        };
        let mut app = presented_app(true);
        set_options(&mut app, None);
        assert!(bar_shown(&mut app));
        set_options(&mut app, Some(StorageOptionsFocus::Options(0)));
        assert!(!bar_shown(&mut app));
    }

    /// The count step hides the pane cursor and colours the picked row.
    #[test]
    fn the_quantity_step_hides_the_cursor_and_colours_the_row() {
        let mut app = presented_app(true);
        set_options(&mut app, None);
        let state = |app: &mut App| {
            app.update();
            let world = app.world_mut();
            let mut bars = world.query::<(&RowBar, &Visibility)>();
            let bar = bars.iter(world).any(|(bar, v)| {
                bar.pane == StoragePane::Storage && bar.slot == 0 && *v == Visibility::Inherited
            });
            let mut labels = world.query::<(&RowLabel, &TextColor)>();
            let color = labels
                .iter(world)
                .find(|(tag, _)| tag.pane == StoragePane::Storage && tag.slot == 0)
                .map(|(_, color)| color.0);
            (bar, color)
        };
        let (bar, plain) = state(&mut app);
        assert!(bar);
        let mut screen = app.world_mut().resource_mut::<ViewHouseScreen>();
        screen.active.as_mut().unwrap().quantity = Some(StackCount::new(12));
        let (bar, picked) = state(&mut app);
        assert!(!bar);
        assert_eq!(picked, Some(item_ui::PENDING_EQUIPMENT));
        assert_ne!(picked, plain);
    }

    fn item() -> InventoryItem {
        InventoryItem {
            container: 1,
            index: 1,
            item_no: 536,
            quantity: 1,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        }
    }

    /// Installed furniture rows are dim in the own Mog House
    /// (docs/safe-furnishing-dimming-observations.json) and white outdoors
    /// (docs/owed-checks-focustarget-bank2-seacom-delivery-paired-observations-implement-0e8f-w93-20261225.json).
    #[test]
    fn locked_furnishings_dim_only_in_the_safe_inside_the_house() {
        let mut slot = item();
        assert!(!dim_locked_safe_furnishing(&slot, true, true));
        slot.locked = true;
        assert!(dim_locked_safe_furnishing(&slot, true, true));
        assert!(!dim_locked_safe_furnishing(&slot, true, false));
        assert!(!dim_locked_safe_furnishing(&slot, false, true));
        slot.container = ffxi_proto::map::container::LOC_INVENTORY;
        assert!(!dim_locked_safe_furnishing(&slot, true, true));
    }

    #[test]
    fn a_furnishing_of_the_other_floor_is_told_apart() {
        let slot = item();
        let mut snapshot = SceneSnapshot::default();
        let placed = |floor| kuluu_snapshot::FurnishingPlacement {
            container: slot.container,
            slot: slot.index,
            item: slot.item_no,
            floor,
            column: 0,
            level: 0,
            row: 0,
            rotation: 0,
            growth: 0,
            seed: 0,
            mannequin: None,
        };
        snapshot.furnishings = vec![placed(1)];
        assert!(!on_other_floor(&slot, &snapshot), "outside the Mog House");
        snapshot.myroom = Some(kuluu_snapshot::MyRoom {
            model: 0,
            sub_map: 0,
        });
        assert!(on_other_floor(&slot, &snapshot));
        snapshot.furnishings = vec![placed(0)];
        assert!(!on_other_floor(&slot, &snapshot));
        snapshot.furnishings.clear();
        assert!(!on_other_floor(&slot, &snapshot));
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
                right_container: 0,
                inventory: Vec::new(),
                inventory_capacity: 30,
                storage_cursor: 0,
                inventory_cursor: 0,
                storage_start: 0,
                inventory_start: 0,
                options: None,
                switch_rows: Vec::new(),
                quantity: None,
                manual: None,
            }),
            ..default()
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

    /// The container list draws the provider rows with the level cursor, and
    /// the list keeps that row marked while the storage window takes input.
    #[test]
    fn the_container_list_draws_the_provider_rows_at_the_cursor() {
        for active in [false, true] {
            let app = presented_app(active);
            let world = app.world();
            let (list, _) = world
                .iter_entities()
                .find_map(|entity| {
                    let surface = entity.get::<Surface>()?;
                    matches!(surface, Surface::Containers)
                        .then(|| (entity.get::<MenuList>().cloned(), entity.id()))
                })
                .unwrap();
            let list = list.unwrap();
            assert_eq!(list.rows, vec![MenuListRow::pill("Mog Safe")]);
            assert_eq!(list.cursor, Some(0));
            assert_eq!(list.focused, !active);
        }
    }

    /// The resources the surface draws from, with the provider list published.
    fn insert_state(app: &mut App, active: bool) {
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
                        note: None,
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
                        underlined_row: None,
                        retain_route_root: false,
                        untitled_list: false,
                        sideways: None,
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
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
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
        app.insert_resource(dynamic)
            .insert_resource(scene)
            .insert_resource(model)
            .insert_resource(InputMode::Menu(stack));
    }

    pub(super) fn presented_app(active: bool) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Time>()
            .add_plugins(ViewHousePresentationPlugin::new(Startup))
            .configure_sets(
                Update,
                MenuNavigationSet::Pointer.before(ViewHousePresentationSet),
            );
        insert_state(&mut app, active);
        app.update();
        app
    }

    /// Makes the probe's log the chat log that the foot card's anchor reads.
    fn show_chat_log(
        mut commands: Commands,
        logs: Query<Entity, With<crate::hud::BottomLeftStack>>,
    ) {
        use crate::hud::chat_panel::{ChatKind, ChatPanel, ChatPanelGroup};
        for log in &logs {
            commands.entity(log).insert((
                ChatPanelGroup,
                ChatPanel {
                    kind: ChatKind::Social,
                },
            ));
        }
    }

    /// Both panes draw whole rows clear of the detail strip and the log and keep
    /// the cursor's row drawn; at scale 1 they draw their full page.
    #[test]
    fn the_panes_stay_clear_of_the_detail_strip_and_the_log() {
        use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
        const LISTED: usize = 30;
        for (window, scale) in cases() {
            for composition in [StorageComposition::ReadOnly, StorageComposition::Bank] {
                let mut laid = app(window, scale);
                laid.add_plugins(ViewHousePresentationPlugin::new(Startup));
                insert_state(&mut laid, true);
                // A read-only window's strip stands on the log only while the log shows.
                laid.world_mut()
                    .spawn((Window::default(), bevy::window::PrimaryWindow));
                laid.add_systems(PostStartup, show_chat_log);
                for cursor in [0, LISTED - 1, 0] {
                    {
                        let mut screen = laid.world_mut().resource_mut::<ViewHouseScreen>();
                        let view = screen.active.as_mut().unwrap();
                        view.composition = composition;
                        view.storage = (0..LISTED).map(|_| item()).collect();
                        view.inventory = view.storage.clone();
                        view.storage_cursor = cursor;
                        view.storage_start = cursor.saturating_sub(list_view::LIST_ROWS - 1);
                    }
                    settle(&mut laid);
                    let case = format!("{window} x{scale} {composition:?} cursor {cursor}");
                    let panes = rects::<With<RowBudget>>(&mut laid);
                    let rows = rects::<With<StorageRow>>(&mut laid);
                    let strip = rects::<With<DetailStrip>>(&mut laid)[0];
                    let log = rects::<With<crate::hud::BottomLeftStack>>(&mut laid)[0];
                    let height = list_view::ROW_HEIGHT_PX * scale;
                    for pane in &panes {
                        let inside: Vec<Rect> = rows
                            .iter()
                            .copied()
                            .filter(|row| {
                                row.center().x > pane.min.x && row.center().x < pane.max.x
                            })
                            .collect();
                        assert_rows_clear(&mut laid, *pane, &inside, height, &case);
                        assert!(
                            pane.max.y <= strip.min.y + 0.5,
                            "{case}: {pane:?} {strip:?}"
                        );
                    }
                    assert!(strip.max.y <= log.min.y + 0.5, "{case}: {strip:?} {log:?}");
                    let world = laid.world_mut();
                    let drawn = world
                        .query::<&RowBudget>()
                        .iter(world)
                        .next()
                        .unwrap()
                        .visible();
                    if scale == 1.0 {
                        assert_eq!(drawn, list_view::LIST_ROWS, "{case}");
                    }
                    let view = world.resource::<ViewHouseScreen>().active.clone().unwrap();
                    assert!(
                        (view.storage_start..view.storage_start + drawn).contains(&cursor),
                        "{case}: {} {drawn}",
                        view.storage_start
                    );
                }
                // A cut pane at its end, then a smaller UI Scale: the page fills.
                {
                    let mut screen = laid.world_mut().resource_mut::<ViewHouseScreen>();
                    let view = screen.active.as_mut().unwrap();
                    view.storage_cursor = LISTED - 1;
                }
                settle(&mut laid);
                laid.insert_resource(UiScale(1.0));
                settle(&mut laid);
                let view = laid.world().resource::<ViewHouseScreen>().active.clone();
                assert_eq!(
                    view.unwrap().storage_start,
                    LISTED - list_view::LIST_ROWS,
                    "{window} x{scale} {composition:?}"
                );
            }
        }
    }

    fn pane_scrollbar(app: &mut App, pane: StoragePane) -> (Display, Val, Val) {
        let display = app
            .world_mut()
            .query::<(&PaneScrollTrack, &Node)>()
            .iter(app.world())
            .find(|(track, _)| track.0 == pane)
            .map(|(_, node)| node.display)
            .unwrap();
        let (top, height) = app
            .world_mut()
            .query::<(&PaneScrollThumb, &Node)>()
            .iter(app.world())
            .find(|(thumb, _)| thumb.0 == pane)
            .map(|(_, node)| (node.top, node.height))
            .unwrap();
        (display, top, height)
    }

    /// The reference inventory pane draws a scrollbar beside a list longer
    /// than its page (ref-sh41 a5). A pane that fits draws none.
    #[test]
    fn a_pane_longer_than_its_page_draws_the_scrollbar() {
        let mut app = presented_app(true);
        assert_eq!(
            pane_scrollbar(&mut app, StoragePane::Storage).0,
            Display::None
        );
        assert_eq!(
            pane_scrollbar(&mut app, StoragePane::Inventory).0,
            Display::None
        );

        let mut screen = app.world_mut().resource_mut::<ViewHouseScreen>();
        let view = screen.active.as_mut().unwrap();
        view.inventory = (0..20).map(|_| item()).collect();
        view.inventory_start = 5;
        view.inventory_cursor = 5;
        app.update();
        assert_eq!(
            pane_scrollbar(&mut app, StoragePane::Inventory),
            (Display::Flex, Val::Percent(25.0), Val::Percent(50.0))
        );
        assert_eq!(
            pane_scrollbar(&mut app, StoragePane::Storage).0,
            Display::None
        );
    }

    fn press(entity: Entity) -> PointerRelease {
        use bevy::camera::NormalizedRenderTarget;
        use bevy::picking::backend::HitData;
        use bevy::picking::events::Pointer;
        use bevy::picking::pointer::{Location, PointerButton, PointerId};
        PointerRelease {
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
                app.add_message::<bevy::picking::pointer::PointerInput>();
                crate::hud::list_hover::test_pointer::move_mouse(&mut app);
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

    /// The detail strip ends the storage column beside a bank and leaves it
    /// for the chat log in a read-only window.
    #[test]
    fn the_detail_strip_leaves_the_column_only_for_a_read_only_window() {
        let in_column = |app: &mut App| {
            let world = app.world_mut();
            let mut strips = world.query_filtered::<Option<&ChildOf>, With<DetailStrip>>();
            let parent = strips
                .single(world)
                .expect("one strip")
                .map(ChildOf::parent);
            parent.is_some_and(|parent| world.get::<StorageColumn>(parent).is_some())
        };
        let mut app = presented_app(true);
        for (composition, expected) in [
            (StorageComposition::ReadOnly, false),
            (StorageComposition::Bank, true),
        ] {
            {
                let mut screen = app.world_mut().resource_mut::<ViewHouseScreen>();
                screen.active.as_mut().unwrap().composition = composition;
                screen.revision += 1;
            }
            app.update();
            assert_eq!(in_column(&mut app), expected, "{composition:?}");
        }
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
                    items: vec![carried],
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
                if grey { theme::MUTED } else { theme::LIST_TEXT },
                "container {container}"
            );
        }
    }

    /// A Mog Wardrobe takes only items with an equipment slot; other
    /// containers take every item.
    #[test]
    fn a_wardrobe_accepts_only_equipment() {
        let mut view = screen().active.unwrap();
        view.storage_capacity = 80;
        for (container, mask, accepted) in [
            (8, Some(0), false),
            (8, Some(0x0010), true),
            (8, None, true),
            (16, Some(0), false),
            (9, Some(0), true),
            (7, Some(0), true),
        ] {
            view.container = container;
            assert_eq!(
                view.accepts(StoragePane::Inventory, mask),
                accepted,
                "{container} {mask:?}"
            );
            assert!(view.accepts(StoragePane::Storage, mask), "to the inventory");
        }
    }

    /// Both container selectors draw their rows as pill buttons.
    #[test]
    fn both_container_selectors_draw_pill_rows() {
        let mut app = presented_app(false);
        {
            let mut screen = app.world_mut().resource_mut::<ViewHouseScreen>();
            screen.selector = StorageSelector::Moogle;
            screen.revision += 1;
        }
        app.update();
        let world = app.world_mut();
        let mut lists = world.query::<(&Surface, &MenuList)>();
        for (surface, list) in lists.iter(world) {
            if matches!(surface, Surface::Containers | Surface::MoogleContainers) {
                assert!(list.rows.iter().all(|row| row.pill));
            }
        }
    }

    /// The Moogle's list draws in its own window; the View House list stays
    /// hidden while it shows, and the reverse.
    #[test]
    fn the_selector_chooses_which_container_list_draws() {
        let shown = |app: &mut App| {
            let world = app.world_mut();
            let mut surfaces = world.query::<(&Surface, &Node)>();
            surfaces
                .iter(world)
                .filter(|(_, node)| node.display == Display::Flex)
                .filter_map(|(surface, _)| match surface {
                    Surface::Containers => Some(StorageSelector::ViewHouse),
                    Surface::MoogleContainers => Some(StorageSelector::Moogle),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut app = presented_app(false);
        assert_eq!(shown(&mut app), vec![StorageSelector::ViewHouse]);
        {
            let mut screen = app.world_mut().resource_mut::<ViewHouseScreen>();
            screen.selector = StorageSelector::Moogle;
            screen.revision += 1;
        }
        app.update();
        assert_eq!(shown(&mut app), vec![StorageSelector::Moogle]);
        // A read-only Mog Locker opened from the Moogle's list hides it; the
        // View House list stays beside the same window.
        let mut locker = screen().active.unwrap();
        locker.composition = StorageComposition::ReadOnly;
        locker.origin = StorageOrigin::Selector;
        for (selector, expected) in [
            (StorageSelector::Moogle, vec![]),
            (StorageSelector::ViewHouse, vec![StorageSelector::ViewHouse]),
        ] {
            {
                let mut screen = app.world_mut().resource_mut::<ViewHouseScreen>();
                screen.selector = selector;
                screen.active = Some(locker.clone());
                screen.revision += 1;
            }
            app.update();
            assert_eq!(shown(&mut app), expected, "{selector:?}");
        }
        let world = app.world_mut();
        let mut places = world.query_filtered::<&HudPlace, With<Surface>>();
        assert_eq!(
            places
                .iter(world)
                .filter(|place| place.region == HudRegion::AboveChat)
                .count(),
            1,
            "only the Moogle list follows the chat log"
        );
    }

    /// A furnishing's storage line holds an element icon, which only a tinted
    /// line draws.
    #[test]
    fn every_detail_line_draws_game_icons() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Time>()
            .add_plugins(ViewHousePresentationPlugin::new(Startup));
        app.update();
        let world = app.world_mut();
        let mut lines =
            world.query_filtered::<Has<crate::hud::tinted_text::TintedText>, With<DetailText>>();
        assert_eq!(lines.iter(world).count(), DETAIL_LINES);
        assert!(lines.iter(world).all(|tinted| tinted));
        assert!(app.is_plugin_added::<crate::hud::tinted_text::TintedTextPlugin>());
    }

    /// The Storage window describes its item on the shared item card: the plate, the card
    /// insets and the proportional list face, which the HUD typography keeps.
    #[test]
    fn the_storage_card_is_the_item_description_card() {
        use crate::hud::item_screen::card_checks;
        use crate::hud::typography::{HudTypographyPlugin, ProportionalFace};
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Assets<bevy::text::Font>>()
            .init_resource::<Time>()
            .add_plugins((
                HudTypographyPlugin::default(),
                ViewHousePresentationPlugin::new(Startup),
            ));
        let probe = app
            .world_mut()
            .spawn((ProportionalFace, Text::new("Say"), TextFont::default()))
            .id();
        app.update();
        let world = app.world_mut();
        let list = world.get::<TextFont>(probe).unwrap().font.clone();
        let texts: Vec<Entity> = world
            .query_filtered::<Entity, With<DetailText>>()
            .iter(world)
            .collect();
        assert_eq!(texts.len(), DETAIL_LINES);
        for text in texts {
            card_checks::assert_card_text(world, text);
            assert_eq!(world.get::<TextFont>(text).unwrap().font, list);
        }
        let icon = world
            .query_filtered::<Entity, With<DetailIcon>>()
            .single(world)
            .unwrap();
        card_checks::assert_card_plate(world, icon);
        let badges = world
            .query_filtered::<Entity, With<ViewHouseBadges>>()
            .single(world)
            .unwrap();
        let frame = card_checks::card_of(world, badges);
        card_checks::assert_card_insets(world, frame);
    }

    #[test]
    fn omitted_mode_draws_no_surface_or_empty_item_prompt() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Time>()
            .add_plugins(ViewHousePresentationPlugin::new(Startup));
        app.update();
        let world = app.world_mut();
        let mut surfaces = world.query_filtered::<&Node, With<Surface>>();
        assert_eq!(surfaces.iter(world).count(), 9);
        assert!(surfaces
            .iter(world)
            .all(|node| node.display == Display::None));
        let mut texts = world.query_filtered::<&Text, With<DetailText>>();
        assert!(texts.iter(world).all(|text| text.0.is_empty()));
        let mut rows = world.query::<&ContainerRow>();
        assert_eq!(rows.iter(world).count(), 2 * CONTAINER_ROWS);
        assert!(rows.iter(world).all(|row| row.selection.is_none()));
    }
}
