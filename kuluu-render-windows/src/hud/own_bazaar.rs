//! The player's own bazaar: the Set Prices list with its price control and
//! Sell/Cancel answers, and the Edit Comment box.
//!
//! The route owner in the native client publishes the menu pages and fills
//! [`OwnBazaarScreen`]; this module draws them. The observed reference flow is
//! in docs/bazaar-observations.md.

use crate::hud::tinted_text::{add_tinted_text, write_game_text, TintedText};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render_ui::row_budget::{
    BudgetCard, BudgetFixed, BudgetFrame, BudgetSlot, RowBudget, UncutCard,
};
use kuluu_snapshot::{InventoryItem, SceneSnapshot};

use super::chrome::menu_frame;
use super::detail_badges::{spawn_title_row, DetailBadges, TitleInset};
use super::item_dat_root::{ItemDatRoot, ItemIconCache};
use super::item_screen::{
    add_detail_icon_plates, detail_card_frame, detail_card_text, detail_columns_frame,
    spawn_detail_columns, stack_count_label,
};
use super::item_ui::{self, set_icon, transparent_placeholder};
use super::layout::{HudPlace, HudRegion};
use super::list_view::{self, name_color, row_color, ListViewport, LIST_ROWS};
use super::menu::sort_by_display_order;
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use super::menu_navigation::{MenuNavigationSet, MenuPageId, MenuRoute};
use super::stack_count::{self, StackCount, StackCountPart};
use super::style::{self, space, text_size, theme};
use crate::hud::bazaar_view::group_digits;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

pub use kuluu_render_ui::search_nav::{CommentDraft, COMMENT_LINES, COMMENT_LINE_LETTERS};

/// The help bar title on every Bazaar page.
pub const HELP_TITLE: &str = "Set Bazaar";
/// The title of the side menu that holds Set Prices and Edit Comment.
pub const MENU_TITLE: &str = "Bazaar";
pub const ROOT_HELP: &str =
    "Select merchandise from your inventory to place on sale in your bazaar.";
pub const SET_PRICES_HELP: &str = "Select merchandise to put on sale and set its unit price.";
pub const EDIT_COMMENT_HELP: &str = "Edit the message in your comment box.";
pub const PRICES_HELP: &str = "Set the going price of merchandise in your bazaar.";
pub const COMMENT_EDIT_HELP: &str = "Edit the message in your comment box. \
                                     Three lines of up to 40 letters per line are available.";
/// The highest unit price the server accepts
/// (vendor/server/src/map/packets/c2s/0x10a_bazaar_itemset.cpp validate).
pub const PRICE_MAX: u32 = 99_999_999;

/// A page of the Bazaar route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnBazaarPage {
    /// The side menu with Set Prices and Edit Comment.
    Root,
    Prices,
    Comment,
}

impl OwnBazaarPage {
    pub fn id(self) -> MenuPageId {
        match self {
            Self::Root => MenuPageId::ROOT,
            Self::Prices => MenuPageId(1),
            Self::Comment => MenuPageId(2),
        }
    }

    pub fn kind(self) -> MenuKind {
        MenuKind::Provided {
            route: MenuRoute::Bazaar,
            page: self.id(),
        }
    }

    /// The Bazaar page a menu level shows, if any.
    pub fn of(kind: MenuKind) -> Option<Self> {
        let MenuKind::Provided {
            route: MenuRoute::Bazaar,
            page,
        } = kind
        else {
            return None;
        };
        [Self::Root, Self::Prices, Self::Comment]
            .into_iter()
            .find(|candidate| candidate.id() == page)
    }

    /// The Bazaar page that has input, and its cursor.
    pub fn current(mode: Option<&InputMode>) -> Option<(Self, usize)> {
        let InputMode::Menu(stack) = mode? else {
            return None;
        };
        let level = stack.current()?;
        Some((Self::of(level.kind)?, level.cursor))
    }
}

/// Whether the server lets an inventory item go on sale. It refuses currency
/// and Ex items, and an item that is busy for another reason than the bazaar
/// (0x10a_bazaar_itemset.cpp process). Equipped and linkshell items are
/// locked, so they list dim, as the reference shows them.
pub fn price_row_eligible(item: &InventoryItem) -> bool {
    item.bazaar_price > 0
        || (!item.locked && !item.unselectable && ffxi_vocab::item_flags::bazaarable(item.item_no))
}

/// One row of the Set Prices list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PriceRow {
    /// LOC_INVENTORY slot.
    pub index: u8,
    pub item_no: u16,
    pub quantity: u32,
    /// The current unit price, or 0 when the item is not on sale.
    pub price: u32,
    pub eligible: bool,
}

/// The whole inventory without gil, in the Items list's display `order`, so an
/// item gained in the session lists last.
pub fn price_rows(snapshot: &SceneSnapshot, order: &[u8]) -> Vec<PriceRow> {
    let mut rows: Vec<PriceRow> = snapshot
        .inventory_main()
        .iter()
        .filter(|item| {
            item.index != 0 && item.item_no != 0 && item.item_no != ffxi_proto::map::GIL_ITEM_NO
        })
        .map(|item| PriceRow {
            index: item.index,
            item_no: item.item_no,
            quantity: item.quantity,
            price: item.bazaar_price,
            eligible: price_row_eligible(item),
        })
        .collect();
    sort_by_display_order(order, &mut rows, |row| Some(row.index));
    rows
}

/// The Sell/Cancel answers after a price is entered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PriceAnswer {
    Sell,
    Cancel,
}

/// A price being entered for one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PriceEntry {
    pub index: u8,
    pub item_no: u16,
    pub price: StackCount,
    /// The answer under the cursor once the price is confirmed.
    pub answer: Option<PriceAnswer>,
}

impl PriceEntry {
    /// The control opens on the row's current price.
    pub fn open(row: &PriceRow) -> Self {
        Self {
            index: row.index,
            item_no: row.item_no,
            price: StackCount::price(row.price, PRICE_MAX),
            answer: None,
        }
    }
}

/// What the Bazaar route owner shows, written by that owner.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnBazaarScreen {
    pub rows: Vec<PriceRow>,
    pub entry: Option<PriceEntry>,
    pub comment: CommentDraft,
}

/// Inserted by [`OwnBazaarPresentationPlugin`]. The route owner publishes its
/// feature-owned pages only while this exists.
#[derive(Resource)]
pub struct OwnBazaarPresentationReady;

pub struct OwnBazaarPresentationPlugin;

impl Plugin for OwnBazaarPresentationPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        add_detail_icon_plates(app);
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        list_view::add_scroll_grip(app);
        app.add_systems(Update, drag_prices_grip.before(MenuListSet));
        app.insert_resource(OwnBazaarPresentationReady)
            .init_resource::<OwnBazaarScreen>()
            .init_resource::<PricesViewport>()
            .add_systems(
                Update,
                (
                    (spawn_prices_surface, spawn_comment_surface, spawn_side_menu),
                    (
                        update_prices_frame,
                        update_side_menu,
                        update_prices_texts,
                        update_prices_icons,
                        update_comment_surface,
                    )
                        .chain()
                        .before(MenuListSet),
                )
                    .chain()
                    .after(MenuNavigationSet::Presentation)
                    .before(super::chrome::apply_panel_chrome),
            );
    }
}

#[derive(Component)]
struct PricesSurface;

/// The Bazaar side menu, kept drawn without input under Set Prices and Edit Comment.
#[derive(Component)]
struct PricesSideMenu;

#[derive(Component)]
struct PricesSideList;

/// The rows of the side menu, in the order the route publishes them.
const SIDE_ROWS: [&str; 2] = ["Set Prices", "Edit Comment"];

#[derive(Component)]
struct PricesAnswers;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum PricesText {
    RowName(usize),
    /// The stack quantity over a row's icon.
    RowCount(usize),
    RowPrice(usize),
    DetailName,
    DetailBody,
    Price(StackCountPart),
}

#[derive(Component)]
struct PricesRowBar(usize);

#[derive(Component)]
struct PricesRowIcon(usize);

#[derive(Component)]
struct PricesDetailIcon;

#[derive(Component)]
struct PricesCard;

#[derive(Component)]
struct PricesBadges;

/// The Current Gil box, which the Sell and Cancel answers hide.
#[derive(Component)]
struct PricesGilBox;

#[derive(Component)]
struct PricesControl;

#[derive(Component)]
struct PricesScrollTrack;

#[derive(Component)]
struct PricesScrollThumb;

#[derive(Component)]
struct CommentSurface;

#[derive(Component)]
#[require(kuluu_render_ui::ui_font::TypedText)]
struct CommentLine(usize);

/// Body lines of the item card.
const DETAIL_LINES: usize = 4;

fn wants(mode: Option<&InputMode>, page: OwnBazaarPage) -> bool {
    OwnBazaarPage::current(mode).is_some_and(|(open, _)| open == page)
}

fn spawn_prices_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    mut images: Option<ResMut<Assets<Image>>>,
    surfaces: Query<Entity, Or<(With<PricesSurface>, With<PricesAnswers>)>>,
) {
    let active = wants(mode.as_deref(), OwnBazaarPage::Prices);
    if !active {
        for entity in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    }
    if !surfaces.is_empty() {
        return;
    }
    let placeholder = images
        .as_deref_mut()
        .map(transparent_placeholder)
        .unwrap_or_default();
    commands
        .spawn((
            PricesSurface,
            RowBudget::new(LIST_ROWS, list_view::ROW_HEIGHT_PX),
            super::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: list_view::UNDER_LIST_ROW_GAP.val(),
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|root| {
            let (mut list, fill, border) = list_view::list_box_frame();
            list.width = space::PANEL_WIDTH.times(2.4).val();
            list.flex_direction = FlexDirection::Row;
            list.column_gap = space::GUTTER.times(2.0).val();
            root.spawn((list, fill, border, BudgetFrame))
                .with_children(|frame| {
                    frame
                        .spawn(Node {
                            flex_direction: FlexDirection::Column,
                            flex_grow: 1.0,
                            min_width: Val::ZERO,
                            ..default()
                        })
                        .with_children(|rows| {
                            for slot in 0..LIST_ROWS {
                                list_view::spawn_compact_item_row(
                                    rows,
                                    placeholder.clone(),
                                    (),
                                    PricesRowBar(slot),
                                    PricesRowIcon(slot),
                                    PricesText::RowCount(slot),
                                    PricesText::RowName(slot),
                                )
                                .insert(BudgetSlot(slot))
                                .with_children(|row| {
                                    row.spawn(list_view::row_value(PricesText::RowPrice(slot)));
                                });
                            }
                        });
                    list_view::spawn_railed_scrollbar(frame, PricesScrollTrack, PricesScrollThumb);
                });
            root.spawn((
                BudgetFixed(list_view::UNDER_LIST_ROW_GAP.pt()),
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexStart,
                    column_gap: list_view::UNDER_LIST_COLUMN_GAP.val(),
                    ..default()
                },
            ))
            .with_children(|under| {
                super::gil_panel::spawn_current_gil_marked(
                    under,
                    space::PANEL_WIDTH.val(),
                    0.0,
                    PricesGilBox,
                    (),
                    |_| {},
                );
                spawn_price_boxes(under, placeholder.clone());
            });
        });
    // The answers stand on the chat log, as the shop's do.
    let (list, mut node, fill, border) = menu_list::frame();
    node.margin = UiRect::bottom(space::GUTTER.val());
    commands
        .spawn((
            PricesAnswers,
            BudgetCard,
            UncutCard,
            super::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::AboveChat),
            list,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|answers| menu_list::spawn_slots(answers, 2, |_, _| {}));
}

/// The shared item card of the focused row, and the price control that takes its place.
fn spawn_price_boxes(under: &mut ChildSpawnerCommands, placeholder: Handle<Image>) {
    let (mut card, fill, border) = detail_columns_frame();
    card.display = Display::Flex;
    under
        .spawn((PricesCard, card, fill, border))
        .with_children(|card| {
            spawn_detail_columns(
                card,
                (PricesDetailIcon, ImageNode::new(placeholder)),
                |lines| {
                    spawn_title_row(lines, TitleInset::CARD, PricesBadges, |title| {
                        title.spawn((card_text(PricesText::DetailName), TextLayout::no_wrap()));
                    });
                    lines.spawn(card_text(PricesText::DetailBody));
                },
            );
        });
    let (mut control, fill, border) = detail_card_frame();
    control.justify_content = JustifyContent::Center;
    under
        .spawn((PricesControl, control, fill, border))
        .with_children(|control| {
            stack_count::spawn_cap_below(control, PricesText::Price);
        });
}

/// A line of the item card, in the shared card role with the parts the list's text query writes.
fn card_text(role: PricesText) -> impl Bundle {
    (
        detail_card_text(role),
        TintedText::default(),
        BackgroundColor(Color::NONE),
    )
}

fn set_display(node: &mut Mut<Node>, shown: bool) {
    let want = if shown { Display::Flex } else { Display::None };
    if node.display != want {
        node.display = want;
    }
}

/// The Sell/Cancel answers while the price waits for them.
fn answer_list(entry: Option<&PriceEntry>) -> Option<MenuList> {
    let answer = entry?.answer?;
    Some(MenuList {
        question: None,
        rows: vec![MenuListRow::pill("Sell"), MenuListRow::pill("Cancel")],
        cursor: Some(match answer {
            PriceAnswer::Sell => 0,
            PriceAnswer::Cancel => 1,
        }),
        focused: true,
    })
}

fn row_price(row: &PriceRow) -> String {
    if row.price == 0 {
        String::new()
    } else {
        format!("{} G", group_digits(row.price))
    }
}

/// The first list row drawn and the rows the window has room for, `None`
/// before a layout measured it. The page follows the provider's cursor, and the
/// route owner moves it with the cursor on a page key.
#[derive(Resource, Default)]
pub struct PricesViewport(pub ListViewport, pub Option<usize>);

impl PricesViewport {
    /// Rows the list draws and pages by.
    pub fn rows(&self) -> usize {
        self.1.unwrap_or(LIST_ROWS)
    }
}

/// The item names, icons and cards. Each part is optional, so a headless app
/// still draws the rows.
#[derive(SystemParam)]
struct ItemArt<'w> {
    dat_root: Option<Res<'w, ItemDatRoot>>,
    icon_cache: Option<ResMut<'w, ItemIconCache>>,
    images: Option<ResMut<'w, Assets<Image>>>,
}

type AnswerQuery<'w, 's> =
    Query<'w, 's, (&'static mut Node, &'static mut MenuList), With<PricesAnswers>>;
type BoxQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Node, Has<PricesCard>),
    (
        Or<(With<PricesCard>, With<PricesControl>)>,
        Without<PricesAnswers>,
    ),
>;
type ScrollQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Node, Has<PricesScrollTrack>),
    (
        Or<(With<PricesScrollTrack>, With<PricesScrollThumb>)>,
        Without<PricesCard>,
        Without<PricesControl>,
        Without<PricesAnswers>,
    ),
>;
type TextQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static PricesText,
        &'static mut Text,
        Option<&'static mut TintedText>,
        &'static mut TextColor,
        &'static mut BackgroundColor,
        &'static mut Node,
    ),
>;
type RowIconQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static PricesRowIcon,
        &'static mut Node,
        &'static mut ImageNode,
    ),
>;
type DetailIconQuery<'w, 's> =
    Query<'w, 's, &'static mut ImageNode, (With<PricesDetailIcon>, Without<PricesRowIcon>)>;

fn prices_cursor(mode: Option<&InputMode>) -> Option<usize> {
    match OwnBazaarPage::current(mode)? {
        (OwnBazaarPage::Prices, cursor) => Some(cursor),
        _ => None,
    }
}

/// Pages the price list while its scroll grip is held.
fn drag_prices_grip(
    mode: Option<ResMut<InputMode>>,
    screen: Res<OwnBazaarScreen>,
    mut viewport: ResMut<PricesViewport>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<PricesScrollThumb>>,
) {
    let rows = viewport.rows();
    let (Some(mut mode), Ok(thumb)) = (mode, thumbs.single()) else {
        return;
    };
    let Some(cursor) = prices_cursor(Some(&mode)) else {
        return;
    };
    if screen.entry.is_some() {
        return;
    }
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let total = screen.rows.len();
    let Some((start, cursor)) = drag.page_for(thumb, viewport.0.start, cursor, total, rows) else {
        return;
    };
    let Some(level) = stack.levels.last_mut() else {
        return;
    };
    viewport.0.start = start;
    level.cursor = cursor;
    mode.set_changed();
}

/// The answers, the card or price control, the cursor bar and the scrollbar.
fn update_prices_frame(
    mode: Option<Res<InputMode>>,
    screen: Res<OwnBazaarScreen>,
    mut viewport: ResMut<PricesViewport>,
    mut answers: AnswerQuery,
    mut boxes: BoxQuery,
    mut gil_box: Query<&mut Visibility, (With<PricesGilBox>, Without<PricesRowBar>)>,
    mut bars: Query<(&PricesRowBar, &mut Visibility)>,
    mut scrollbar: ScrollQuery,
    budgets: Query<&RowBudget, With<PricesSurface>>,
) {
    let Some(cursor) = prices_cursor(mode.as_deref()) else {
        return;
    };
    let entry = screen.entry.as_ref();
    for (mut node, mut list) in &mut answers {
        menu_list::present(&mut node, &mut list, answer_list(entry));
    }
    // The price control takes the item card's place until the answers show.
    let answering = entry.is_some_and(|entry| entry.answer.is_some());
    let controlling = entry.is_some() && !answering;
    for (mut node, is_card) in &mut boxes {
        set_display(&mut node, is_card != controlling);
    }
    // The answers hide the gil box but leave its room, so the card stays put.
    for mut visibility in &mut gil_box {
        let want = if answering {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    let total = screen.rows.len();
    if let Ok(budget) = budgets.single() {
        viewport.1 = Some(budget.visible());
    }
    let rows = viewport.rows();
    viewport.0.follow_rows(cursor, total, rows);
    let start = viewport.0.start;
    for (bar, mut visibility) in &mut bars {
        let want = if entry.is_none() && start + bar.0 == cursor && cursor < total {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    let mut scroll_nodes: Vec<_> = scrollbar.iter_mut().collect();
    if let [(track, true), (thumb, false)] | [(thumb, false), (track, true)] =
        scroll_nodes.as_mut_slice()
    {
        list_view::apply_scrollbar_page(track, thumb, start, total, rows);
    }
}

/// The side menu the page opened from keeps its rows and the cursor row that
/// opened it. It has no input, so it draws no pointer.
fn update_side_menu(
    mode: Option<Res<InputMode>>,
    mut side: Query<(&mut Node, &mut MenuList), With<PricesSideList>>,
) {
    let Some(InputMode::Menu(stack)) = mode.as_deref() else {
        return;
    };
    let cursor = stack
        .levels
        .iter()
        .find(|level| OwnBazaarPage::of(level.kind) == Some(OwnBazaarPage::Root))
        .map_or(0, |level| level.cursor);
    for (mut node, mut list) in &mut side {
        let want = MenuList {
            question: None,
            rows: SIDE_ROWS.map(MenuListRow::pill).to_vec(),
            cursor: Some(cursor),
            focused: false,
        };
        menu_list::present(&mut node, &mut list, Some(want));
    }
}

fn update_prices_texts(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    screen: Res<OwnBazaarScreen>,
    viewport: Res<PricesViewport>,
    mut art: ItemArt,
    mut texts: TextQuery,
    mut badge_rows: Query<&mut DetailBadges, With<PricesBadges>>,
) {
    let Some(cursor) = prices_cursor(mode.as_deref()) else {
        return;
    };
    let entry = screen.entry.as_ref();
    let rows = &screen.rows;
    let start = viewport.0.start;
    let snapshot = scene.as_ref().map(|scene| &scene.snapshot);
    let focused = rows.get(cursor).copied();
    let table = match (art.icon_cache.as_deref_mut(), art.dat_root.as_deref()) {
        (Some(cache), Some(root)) => cache.table(root),
        _ => None,
    };
    let (detail_name, detail_rows) = match (
        snapshot,
        art.icon_cache.as_deref_mut(),
        art.dat_root.as_deref(),
        focused,
    ) {
        (Some(snapshot), Some(cache), Some(root), Some(row)) => item_ui::focus_detail(
            Some(row.item_no),
            item_ui::ItemInstance::Slot {
                container: 0,
                index: row.index,
            },
            snapshot,
            root,
            cache,
        ),
        (_, _, _, Some(row)) => (
            super::item_detail::list_name(table.as_deref(), row.item_no),
            Vec::new(),
        ),
        _ => (String::new(), Vec::new()),
    };
    if let (Some(cache), Some(root)) = (art.icon_cache.as_deref_mut(), art.dat_root.as_deref()) {
        let input = item_ui::badge_input(focused.map(|row| row.item_no), root, cache);
        let input = match (snapshot, focused) {
            (Some(snapshot), Some(row)) => {
                item_ui::with_slot(input, Some((0, row.index)), snapshot)
            }
            _ => input,
        };
        for mut badges in &mut badge_rows {
            if badges.input != input {
                badges.input = input;
            }
        }
    }
    for (role, mut text, mut ti, mut color, mut background, mut node) in &mut texts {
        let (want, tint, fill) = match *role {
            PricesText::RowName(slot) => match rows.get(start + slot) {
                Some(row) => (
                    super::item_detail::list_name(table.as_deref(), row.item_no),
                    name_color(row.eligible, entry.is_some_and(|e| e.index == row.index)),
                    Color::NONE,
                ),
                None => (String::new(), theme::TEXT, Color::NONE),
            },
            PricesText::RowCount(slot) => (
                rows.get(start + slot)
                    .and_then(|row| stack_count_label(row.item_no, row.quantity))
                    .unwrap_or_default(),
                theme::TEXT,
                Color::NONE,
            ),
            PricesText::RowPrice(slot) => match rows.get(start + slot) {
                Some(row) => (row_price(row), row_color(row.eligible), Color::NONE),
                None => (String::new(), theme::TEXT, Color::NONE),
            },
            PricesText::DetailName => (detail_name.clone(), theme::LIST_TEXT, Color::NONE),
            PricesText::DetailBody => (
                detail_rows
                    .iter()
                    .take(DETAIL_LINES)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n"),
                theme::LIST_TEXT,
                Color::NONE,
            ),
            PricesText::Price(part) => stack_count::part_style(entry.map(|e| &e.price), part),
        };
        // The count node takes no room over an icon that shows none.
        if matches!(role, PricesText::RowCount(_)) {
            set_display(&mut node, !want.is_empty());
        }
        write_game_text(&mut text, ti.as_mut(), want);
        if color.0 != tint {
            color.0 = tint;
        }
        if background.0 != fill {
            background.0 = fill;
        }
    }
}

fn update_prices_icons(
    mode: Option<Res<InputMode>>,
    screen: Res<OwnBazaarScreen>,
    viewport: Res<PricesViewport>,
    mut art: ItemArt,
    mut icons: RowIconQuery,
    mut detail_icon: DetailIconQuery,
) {
    let Some(cursor) = prices_cursor(mode.as_deref()) else {
        return;
    };
    let (Some(cache), Some(root), Some(images)) = (
        art.icon_cache.as_deref_mut(),
        art.dat_root.as_deref(),
        art.images.as_deref_mut(),
    ) else {
        return;
    };
    let rows = &screen.rows;
    let start = viewport.0.start;
    for (icon, mut node, mut image) in &mut icons {
        let handle = rows
            .get(start + icon.0)
            .and_then(|row| cache.ensure(row.item_no, root, images));
        list_view::set_slot_icon(&mut node, &mut image, handle);
    }
    if let Ok(mut image) = detail_icon.single_mut() {
        set_icon(
            &mut image,
            rows.get(cursor)
                .and_then(|row| cache.ensure(row.item_no, root, images)),
        );
    }
}

/// The side menu that opened the page stays drawn in the menu column under
/// Set Prices and Edit Comment.
fn spawn_side_menu(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    surfaces: Query<Entity, With<PricesSideMenu>>,
) {
    let active = wants(mode.as_deref(), OwnBazaarPage::Prices)
        || wants(mode.as_deref(), OwnBazaarPage::Comment);
    if !active {
        for entity in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    }
    if !surfaces.is_empty() {
        return;
    }
    commands
        .spawn((
            PricesSideMenu,
            HudPlace::at(HudRegion::RightMenus),
            Node::default(),
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|column| {
            let (list, mut node, fill, border) = menu_list::frame();
            node.display = Display::Flex;
            // The title stands above the frame, clear of the top row.
            node.margin = UiRect::top(space::TITLE_PROTRUSION.val());
            column
                .spawn((PricesSideList, list, node, fill, border))
                .with_children(|pane| {
                    super::chrome::spawn_title_row(pane, |row| {
                        style::spawn_title(row, (), MENU_TITLE);
                    });
                    menu_list::spawn_slots(pane, SIDE_ROWS.len(), |_, _| {});
                });
        });
}

fn spawn_comment_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    surfaces: Query<Entity, With<CommentSurface>>,
) {
    if !wants(mode.as_deref(), OwnBazaarPage::Comment) {
        for entity in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    }
    if !surfaces.is_empty() {
        return;
    }
    let (mut node, fill, border) = menu_frame();
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::all(space::GUTTER.times(3.0).val());
    node.margin = UiRect::bottom(space::GUTTER.val());
    // Forty letters of the body face, with room for the caret.
    node.min_width = space::PANEL_WIDTH.times(3.0).val();
    commands
        .spawn((
            CommentSurface,
            HudPlace::at(HudRegion::AboveChat),
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|lines| {
            for line in 0..COMMENT_LINES {
                lines.spawn((
                    CommentLine(line),
                    Text::new(""),
                    style::text_font(text_size::BODY),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                    TextLayout::no_wrap(),
                    Node {
                        min_height: style::Length::points(16.0).val(),
                        ..default()
                    },
                ));
            }
        });
}

/// The caret is a bar after the last letter of the caret line.
pub const CARET: char = '|';

/// What line `line` of the comment box shows.
pub fn comment_line_text(draft: &CommentDraft, line: usize) -> String {
    let text = draft.lines.get(line).cloned().unwrap_or_default();
    if line == draft.caret_line {
        format!("{text}{CARET}")
    } else {
        text
    }
}

fn update_comment_surface(
    mode: Option<Res<InputMode>>,
    screen: Res<OwnBazaarScreen>,
    mut lines: Query<(&CommentLine, &mut Text)>,
) {
    if !wants(mode.as_deref(), OwnBazaarPage::Comment) {
        return;
    }
    for (line, mut text) in &mut lines {
        let want = comment_line_text(&screen.comment, line.0);
        if text.0 != want {
            text.0 = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;
    use kuluu_snapshot::ContainerView;

    fn item(index: u8, item_no: u16, locked: bool, price: u32) -> InventoryItem {
        InventoryItem {
            container: 0,
            index,
            item_no,
            quantity: 1,
            locked,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: price,
        }
    }

    fn snapshot(items: Vec<InventoryItem>) -> SceneSnapshot {
        SceneSnapshot {
            containers: vec![ContainerView {
                id: 0,
                capacity: 30,
                items,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn the_list_is_the_whole_bag_with_equipped_and_ex_rows_dim() {
        // Slot 0 is gil. 16608 Onion Sword, 512 New Linkshell (Ex), 4413 Apple Pie.
        let snap = snapshot(vec![
            item(0, ffxi_proto::map::GIL_ITEM_NO, false, 0),
            item(1, 16608, true, 0),
            item(2, 512, false, 0),
            item(3, 4413, false, 0),
            item(4, 4413, true, 3),
        ]);
        let rows = price_rows(&snap, &[]);
        assert_eq!(
            rows.iter()
                .map(|row| (row.index, row.eligible, row.price))
                .collect::<Vec<_>>(),
            vec![(1, false, 0), (2, false, 0), (3, true, 0), (4, true, 3)],
            "equipped and Ex rows are dim; a priced row stays bright though it is locked"
        );
        assert_eq!(row_price(&rows[3]), "3 G");
        assert_eq!(row_price(&rows[2]), "");
    }

    #[test]
    fn the_list_takes_the_items_display_order() {
        // Slots 2 and 3 were freed and refilled, so the order names them last.
        let snap = snapshot(vec![
            item(1, 4413, false, 0),
            item(2, 4413, false, 0),
            item(3, 4413, false, 0),
            item(4, 4413, false, 0),
        ]);
        let slots = |order: &[u8]| {
            price_rows(&snap, order)
                .iter()
                .map(|row| row.index)
                .collect::<Vec<_>>()
        };
        assert_eq!(slots(&[1, 4, 2, 3]), [1, 4, 2, 3]);
        assert_eq!(slots(&[]), [1, 2, 3, 4]);
    }

    #[test]
    fn the_control_opens_on_the_current_price_and_the_answers_open_on_cancel() {
        let row = PriceRow {
            index: 4,
            item_no: 4413,
            quantity: 1,
            price: 3,
            eligible: true,
        };
        let mut entry = PriceEntry::open(&row);
        assert_eq!((entry.price.value, entry.price.min), (3, 0));
        assert_eq!(entry.price.max, PRICE_MAX);
        assert!(answer_list(Some(&entry)).is_none());
        entry.answer = Some(PriceAnswer::Cancel);
        let list = answer_list(Some(&entry)).expect("answers");
        assert_eq!(
            list.rows
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["Sell", "Cancel"]
        );
        assert!(
            list.rows.iter().all(|row| row.pill),
            "the answers are pills"
        );
        assert_eq!(list.cursor, Some(1));
    }

    #[test]
    fn the_comment_is_three_padded_lines_of_forty_letters() {
        let mut draft = CommentDraft::default();
        for letter in "Survey goods".chars() {
            draft.type_letter(letter);
        }
        assert_eq!(comment_line_text(&draft, 0), "Survey goods|");
        let message = draft.message();
        assert_eq!(message.len(), 120);
        assert!(message.starts_with("Survey goods "));
        draft.next_line();
        for _ in 0..50 {
            draft.type_letter('x');
        }
        assert_eq!(
            draft.lines[1].len(),
            COMMENT_LINE_LETTERS,
            "a line holds 40 letters"
        );
        draft.next_line();
        draft.next_line();
        assert_eq!(draft.caret_line, 2, "the third line keeps the caret");
        draft.erase();
        assert_eq!(
            draft.caret_line, 2,
            "Backspace on an empty line neither moves the caret nor joins lines"
        );
        draft.caret_line = 1;
        draft.type_letter('\u{e9}');
        assert_eq!(draft.lines[1].len(), COMMENT_LINE_LETTERS);
    }

    fn app_on(page: OwnBazaarPage) -> App {
        let mut app = App::new();
        let mut stack = MenuStack::default();
        stack.push(OwnBazaarPage::Root.kind());
        if page != OwnBazaarPage::Root {
            stack.push(page.kind());
        }
        app.insert_resource(InputMode::Menu(stack))
            .insert_resource(SceneState::default())
            .add_plugins(OwnBazaarPresentationPlugin);
        menu_list::probe::add_draw(&mut app);
        app
    }

    #[test]
    fn each_page_draws_only_its_own_surface_and_closing_removes_it() {
        let mut app = app_on(OwnBazaarPage::Prices);
        app.world_mut().resource_mut::<OwnBazaarScreen>().rows = vec![PriceRow {
            index: 1,
            item_no: 4413,
            quantity: 1,
            price: 3,
            eligible: true,
        }];
        app.update();
        app.update();
        let count = |app: &mut App, f: fn(&World, Entity) -> bool| {
            let world = app.world_mut();
            let entities: Vec<Entity> = world.query::<Entity>().iter(world).collect();
            entities.into_iter().filter(|e| f(world, *e)).count()
        };
        assert_eq!(
            count(&mut app, |w, e| w.get::<PricesSurface>(e).is_some()),
            1
        );
        assert_eq!(
            count(&mut app, |w, e| w.get::<CommentSurface>(e).is_some()),
            0
        );
        let world = app.world_mut();
        let prices: Vec<String> = world
            .query::<(&PricesText, &Text)>()
            .iter(world)
            .filter(|(role, _)| matches!(role, PricesText::RowPrice(0)))
            .map(|(_, text)| text.0.clone())
            .collect();
        assert_eq!(prices, ["3 G"]);

        // Entering a price shows the control and then the answers.
        app.world_mut().resource_mut::<OwnBazaarScreen>().entry = Some(PriceEntry {
            answer: Some(PriceAnswer::Cancel),
            ..PriceEntry::open(&PriceRow {
                index: 1,
                item_no: 4413,
                quantity: 1,
                price: 3,
                eligible: true,
            })
        });
        app.update();
        let world = app.world_mut();
        let answers = world
            .query_filtered::<Entity, With<PricesAnswers>>()
            .single(world)
            .unwrap();
        let shown = menu_list::probe::shown(world, answers);
        assert_eq!(
            shown
                .iter()
                .map(|row| (row.label.as_str(), row.pointer))
                .collect::<Vec<_>>(),
            [("Sell", false), ("Cancel", true)]
        );

        // The side menu stays drawn without a pointer, on the row that opened the page.
        let world = app.world_mut();
        let side = world
            .query_filtered::<Entity, With<PricesSideList>>()
            .single(world)
            .unwrap();
        let shown = menu_list::probe::shown(world, side);
        assert_eq!(
            shown
                .iter()
                .map(|row| (row.label.as_str(), row.pointer))
                .collect::<Vec<_>>(),
            [("Set Prices", false), ("Edit Comment", false)]
        );

        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(
            count(&mut app, |w, e| w.get::<PricesSideMenu>(e).is_some()),
            0
        );
        assert_eq!(
            count(&mut app, |w, e| w.get::<PricesSurface>(e).is_some()),
            0
        );
        assert_eq!(
            count(&mut app, |w, e| w.get::<PricesAnswers>(e).is_some()),
            0
        );
    }

    #[test]
    fn the_item_card_carries_one_badge_row() {
        let mut app = app_on(OwnBazaarPage::Prices);
        app.update();
        let world = app.world_mut();
        let badges = world
            .query_filtered::<Entity, With<PricesBadges>>()
            .single(world)
            .expect("one badge row");
        let card = crate::hud::item_screen::card_checks::card_of(world, badges);
        assert!(world.get::<PricesCard>(card).is_some());
    }

    #[test]
    fn the_card_and_the_price_control_take_the_shared_item_card_width() {
        let mut app = app_on(OwnBazaarPage::Prices);
        app.update();
        let world = app.world_mut();
        let card = world
            .query_filtered::<&Node, With<PricesCard>>()
            .single(world)
            .unwrap()
            .width;
        let control = world
            .query_filtered::<&Node, With<PricesControl>>()
            .single(world)
            .unwrap()
            .width;
        let shared = detail_card_frame().0.width;
        assert_eq!((card, control), (shared, shared));
    }

    #[test]
    fn each_stack_in_the_price_list_draws_its_quantity_on_the_icon() {
        const FIRE_CRYSTAL: u16 = 4096;
        const ONION_SWORD: u16 = 16534;
        let row = |index, item_no, quantity| PriceRow {
            index,
            item_no,
            quantity,
            price: 0,
            eligible: true,
        };
        let mut app = app_on(OwnBazaarPage::Prices);
        app.world_mut().resource_mut::<OwnBazaarScreen>().rows =
            vec![row(1, FIRE_CRYSTAL, 12), row(2, ONION_SWORD, 1)];
        app.update();
        app.update();
        let world = app.world_mut();
        let drawn: Vec<String> = world
            .query_filtered::<(&Text, &Node), With<crate::hud::item_grid::CompactStackCount>>()
            .iter(world)
            .filter(|(_, node)| node.display != Display::None)
            .map(|(text, _)| text.0.clone())
            .collect();
        assert_eq!(drawn, ["12"]);
    }

    #[test]
    fn the_comment_page_draws_the_caret_line() {
        let mut app = app_on(OwnBazaarPage::Comment);
        app.world_mut()
            .resource_mut::<OwnBazaarScreen>()
            .comment
            .type_letter('A');
        app.update();
        app.update();
        let world = app.world_mut();
        let mut lines: Vec<(usize, String)> = world
            .query::<(&CommentLine, &Text)>()
            .iter(world)
            .map(|(line, text)| (line.0, text.0.clone()))
            .collect();
        lines.sort();
        assert_eq!(
            lines,
            [
                (0, "A|".to_string()),
                (1, String::new()),
                (2, String::new())
            ]
        );
        let side = world
            .query_filtered::<Entity, With<PricesSideList>>()
            .single(world)
            .unwrap();
        let shown = menu_list::probe::shown(world, side);
        assert_eq!(
            shown
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["Set Prices", "Edit Comment"]
        );
        assert!(shown.iter().all(|row| !row.pointer));
    }

    #[test]
    fn the_list_stays_clear_of_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{app, assert_budgeted, cases};
        const LISTED: u8 = 30;
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            let screen = OwnBazaarScreen {
                rows: (1..=LISTED)
                    .map(|index| PriceRow {
                        index,
                        item_no: 4096,
                        quantity: 1,
                        price: 10,
                        eligible: true,
                    })
                    .collect(),
                ..Default::default()
            };
            laid.add_plugins(OwnBazaarPresentationPlugin)
                .insert_resource(screen);
            for cursor in [0, usize::from(LISTED) - 1, 0] {
                let mut stack = MenuStack::root();
                stack.push(OwnBazaarPage::Prices.kind());
                stack.current_mut().unwrap().cursor = cursor;
                laid.insert_resource(InputMode::Menu(stack));
                let case = format!("{window} x{scale} cursor {cursor}");
                let visible = assert_budgeted::<PricesSurface>(
                    &mut laid,
                    scale,
                    LIST_ROWS,
                    list_view::ROW_HEIGHT_PX,
                    &case,
                );
                let start = laid.world().resource::<PricesViewport>().0.start;
                assert!(
                    (start..start + visible).contains(&cursor),
                    "{case}: {start}"
                );
            }
        }
    }
}
