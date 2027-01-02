//! The wares list of a browsed bazaar (View Wares in the /check window).
//!
//! Reference observation (pinned reference 4cb22de, Bazaar browse and confirm
//! frames): a fixed-height list of `<icon> <name> ....... <price> G` rows, a
//! Current Gil box under its left end, and the focused item's description
//! panel beside the box. Sizing a stack swaps the gil box for the quantity
//! picker; confirming a purchase hides the gil box and opens a Buy/Cancel list
//! over the chat log with Cancel as the default.
//!
//! Rows come straight from the server's s2c 0x105 packets, one per priced
//! seller slot; the seller's own bazaar is the authority, so this window only
//! renders what arrived and sends purchases by slot index.

use crate::hud::style::{self, pt};
use crate::hud::tinted_text::{add_tinted_text, write_game_text, TintedText};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render_ui::row_budget::{
    BudgetCard, BudgetFixed, BudgetFrame, BudgetSlot, RowBudget, UncutCard,
};
use kuluu_snapshot::{BazaarEntry, SceneSnapshot};

use crate::hud::chrome::menu_frame;
use crate::hud::delivery::current_gil;
use crate::hud::detail_badges::{spawn_title_row, DetailBadges, TitleInset};
use crate::hud::digit_spinner::{self, DigitSpinner, SpinnerSlot, SpinnerUnit};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_detail;
use crate::hud::item_screen::{
    add_detail_icon_plates, detail_card_text, detail_columns_frame, spawn_detail_columns,
};
use crate::hud::item_ui::{self, set_icon, text_font, theme, transparent_placeholder};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::list_view::{self, name_color, row_color, ListViewport, LIST_ROWS};
use crate::hud::menu_list::{self, MenuList, MenuListRow};
use ffxi_dat::item_dat::ItemTable;
use ffxi_dat::sysmes::{SysMesDat, SysMesParams};
use kuluu_render_core::snapshot::{sysmes_chat_lines, SceneState};
use kuluu_snapshot::ChatLine;

/// LSB's purchase validator caps a single buy at 99
/// (vendor/server/src/map/packets/c2s/0x106_bazaar_buy.cpp validate).
pub const MAX_BUY_QUANTITY: u32 = 99;

/// Cursor + pending-purchase state for the wares window. The row list itself
/// lives in the snapshot.
#[derive(Resource, Debug, Clone, Default)]
pub struct BazaarScreenState {
    pub cursor: usize,
    pub viewport: ListViewport,
    /// Rows the window has room for. `None` before a layout measured it.
    pub page_rows: Option<usize>,
    /// Active quantity picker for the focused row, once confirmed into.
    pub quantity: Option<DigitSpinner>,
    /// Sized purchase awaiting the "Purchase N x for Y gil?" answer.
    pub pending: Option<PendingBuy>,
}

/// The Buy/Cancel menu that answers the purchase prompt (reference confirm frame).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BazaarPurchaseConfirm {
    Buy,
    /// The reference starts on Cancel, so a stray confirm buys nothing.
    #[default]
    Cancel,
}

impl BazaarPurchaseConfirm {
    pub fn toggle(&mut self) {
        *self = match self {
            Self::Buy => Self::Cancel,
            Self::Cancel => Self::Buy,
        };
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Buy => "Buy",
            Self::Cancel => "Cancel",
        }
    }

    /// The row of the two-row menu that holds the cursor.
    pub fn slot(self) -> usize {
        match self {
            Self::Buy => 0,
            Self::Cancel => 1,
        }
    }
}

/// A purchase the player has sized but not yet confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingBuy {
    pub index: u8,
    pub item_no: u16,
    pub quantity: u32,
    pub total_gil: u32,
    pub confirm: BazaarPurchaseConfirm,
}

impl BazaarScreenState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Rows the list draws and pages by.
    pub fn rows(&self) -> usize {
        self.page_rows.unwrap_or(LIST_ROWS)
    }

    fn follow(&mut self, len: usize) {
        self.viewport.follow_rows(self.cursor, len, self.rows());
    }

    /// Keep the cursor inside a list the server may have shrunk under us.
    pub fn clamp(&mut self, len: usize) {
        self.cursor = self.cursor.min(len.saturating_sub(1));
        self.follow(len);
        if len == 0 {
            self.quantity = None;
            self.pending = None;
        }
    }

    /// Moves the cursor `dy` rows, stopping at both ends
    /// (docs/charts/ui-menus-cursor-ends.md).
    pub fn move_cursor(&mut self, dy: i32, len: usize) {
        if len == 0 {
            return;
        }
        self.cursor = self.cursor.saturating_add_signed(dy as isize).min(len - 1);
        self.follow(len);
    }

    /// Open the quantity picker for `entry`, or `None` for a single item (unverified lead: the reference
    /// buys a lone item outright rather than asking for a count).
    pub fn begin_quantity(entry: &BazaarEntry) -> Option<DigitSpinner> {
        let max = entry.quantity.min(MAX_BUY_QUANTITY);
        (max > 1).then(|| DigitSpinner::item(max))
    }

    pub fn stage_purchase(&mut self, entry: &BazaarEntry, quantity: u32) -> PendingBuy {
        let buy = PendingBuy {
            index: entry.index,
            item_no: entry.item_no,
            quantity,
            total_gil: entry.total_price(quantity),
            confirm: BazaarPurchaseConfirm::default(),
        };
        self.quantity = None;
        self.pending = Some(buy);
        buy
    }
}

/// The purchase prompt line from system message 94, such as `Purchase a
/// workshop anvil for 7 gil?` with the item name green. Reference observation
/// (pinned reference 4cb22de, f_100e0a50): item slot 0, count and gil are
/// filled. `None` without the message table or the item's names.
pub fn purchase_prompt_line(
    sysmes: &mut SysMesDat,
    table: &ItemTable,
    item_no: u16,
    quantity: u32,
    total_gil: u32,
) -> Option<ChatLine> {
    let item = table.lookup(item_no)?;
    let singular = (!item.log_name.is_empty()).then_some(item.log_name.as_str());
    let plural = (!item.log_name_plural.is_empty()).then_some(item.log_name_plural.as_str());
    let article = table.log_article(item_no).map(|a| a.word());
    let mut params = SysMesParams {
        items: [singular, None, None, None, None, None, None, None],
        item_plurals: [plural, None, None, None, None, None, None, None],
        item_articles: [article, None, None, None, None, None, None, None],
        ..Default::default()
    };
    params.b_numbers[0] = i64::from(item_no);
    params.b_numbers[1] = i64::from(quantity);
    params.b_numbers[2] = i64::from(total_gil);
    params.e_numbers[0] = i64::from(item_no);
    params.e_numbers[1] = i64::from(quantity);
    params.e_numbers[2] = i64::from(total_gil);
    let line = sysmes.message(ffxi_dat::sysmes::bazaar::PURCHASE_PROMPT, &params)?;
    sysmes_chat_lines(&line).into_iter().next()
}

pub use ffxi_vocab::gil::group_digits;

#[derive(Component)]
pub struct BazaarPanel;

#[derive(Clone, Copy, PartialEq, Eq)]
enum BazaarRole {
    RowName(usize),
    RowPrice(usize),
    Spinner(SpinnerSlot),
    DetailName,
    DetailBody,
}

#[derive(Component, Clone, Copy)]
pub(crate) struct BazaarText(BazaarRole);

#[derive(Component, Clone, Copy)]
pub(crate) struct BazaarRowIcon(usize);

#[derive(Component)]
pub(crate) struct BazaarDetailIcon;

#[derive(Component)]
pub(crate) struct BazaarBadges;

#[derive(Component)]
pub(crate) struct BazaarRowBar(usize);

/// The Current Gil box, hidden while the Buy/Cancel menu answers a purchase.
#[derive(Component)]
pub(crate) struct BazaarGilBox;

/// The Buy/Cancel menu over the chat log.
#[derive(Component)]
pub(crate) struct BazaarConfirmList;

#[derive(Component)]
pub(crate) struct BazaarScrollTrack;

#[derive(Component)]
pub(crate) struct BazaarScrollThumb;

/// The wares list window width (reference wares frame, x 15..290).
const BAZAAR_PANEL_WIDTH_PX: f32 = 274.0;
const PRICE_COL_PX: f32 = 80.0;
/// The Current Gil box width (reference wares frame, x 15..129).
const GIL_BOX_PX: f32 = 114.0;
const GIL_BOX_MIN_HEIGHT_PX: f32 = 56.0;
/// The gap between the list window, its boxes, and the description panel.
const LIST_GAP_PX: f32 = 2.0;

/// The quantity picker's box over the Current Gil box.
#[derive(Component)]
pub(crate) struct BazaarQuantityBox;

/// Draws another player's Bazaar list and its scrollbar from
/// [`BazaarScreenState`]. The HUD keeps the state and the input owner drives
/// it, so omitting this plugin leaves Bazaar routing intact with no window.
pub struct BazaarViewPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl BazaarViewPresentationPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for BazaarViewPresentationPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        add_detail_icon_plates(app);
        list_view::add_scroll_grip(app);
        app.add_systems(Update, drag_bazaar_grip.before(update_bazaar_view));
        app.add_systems(self.spawn_schedule, spawn_bazaar_view)
            .add_systems(
                Update,
                (
                    follow_bazaar_budget,
                    update_bazaar_view,
                    update_bazaar_scrollbar,
                )
                    .chain()
                    .before(crate::hud::menu_list::MenuListSet),
            );
    }
}

pub(crate) fn spawn_bazaar_view(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = transparent_placeholder(&mut images);

    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            BazaarPanel,
            RowBudget::new(LIST_ROWS, list_view::ROW_HEIGHT_PX),
            crate::hud::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            Node {
                row_gap: pt(4.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                display: Display::None,
                ..default()
            },
            GlobalZIndex(item_ui::WINDOW_Z),
        ))
        .with_children(|root| {
            let (mut n, bg, bd) = menu_frame();
            n.width = pt(BAZAAR_PANEL_WIDTH_PX);
            n.flex_direction = FlexDirection::Row;
            n.column_gap = pt(LIST_GAP_PX);
            root.spawn((n, bg, bd, BudgetFrame)).with_children(|p| {
                p.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    min_width: pt(0.0),
                    ..default()
                })
                .with_children(|list| {
                    for i in 0..LIST_ROWS {
                        list_view::spawn_compact_item_row(
                            list,
                            placeholder.clone(),
                            (),
                            BazaarRowBar(i),
                            BazaarRowIcon(i),
                            (),
                            BazaarText(BazaarRole::RowName(i)),
                        )
                        .insert(BudgetSlot(i))
                        .with_children(|row| {
                            // A fixed price column, pinned to the row's right
                            // edge as in the reference wares frame.
                            row.spawn(Node {
                                width: pt(PRICE_COL_PX),
                                flex_shrink: 0.0,
                                justify_content: JustifyContent::FlexEnd,
                                ..default()
                            })
                            .with_children(|cell| {
                                cell.spawn((
                                    BazaarText(BazaarRole::RowPrice(i)),
                                    Text::new(""),
                                    text_font(13.0),
                                    TextColor(theme::TEXT),
                                    list_view::row_label_layout(),
                                ));
                            });
                        });
                    }
                });
                list_view::spawn_scrollbar(p, BazaarScrollTrack, BazaarScrollThumb);
            });

            root.spawn((
                BudgetFixed(4.0),
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexStart,
                    column_gap: pt(LIST_GAP_PX),
                    ..default()
                },
            ))
            .with_children(|under| {
                super::gil_panel::spawn_current_gil_marked(
                    under,
                    pt(GIL_BOX_PX),
                    GIL_BOX_MIN_HEIGHT_PX,
                    (BazaarGilBox, Visibility::Inherited),
                    (),
                    |g| {
                        // The quantity picker covers the balance while a purchase is sized.
                        super::exchange_panes::spawn_gil_cover(g, BazaarQuantityBox, |b| {
                            digit_spinner::spawn_row(b, digit_spinner::slots(), |s| {
                                BazaarText(BazaarRole::Spinner(s))
                            });
                        });
                    },
                );

                spawn_wares_card(under, placeholder.clone());
            });
        });

    // The Buy/Cancel answers stand on the chat log while a purchase waits.
    let (list, mut n, bg, bd) = menu_list::frame();
    n.margin = UiRect::bottom(style::space::GUTTER.val());
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            BazaarConfirmList,
            BudgetCard,
            UncutCard,
            HudPlace::at(HudRegion::AboveChat),
            list,
            n,
            bg,
            bd,
            GlobalZIndex(item_ui::WINDOW_Z),
        ))
        .with_children(|p| {
            menu_list::spawn_slots(p, 2, |_, _| {});
        });
}

/// The shared item card of the focused ware, with its badges.
fn spawn_wares_card(under: &mut ChildSpawnerCommands, placeholder: Handle<Image>) {
    let (mut card, fill, border) = detail_columns_frame();
    card.display = Display::Flex;
    under.spawn((card, fill, border)).with_children(|card| {
        spawn_detail_columns(
            card,
            (BazaarDetailIcon, ImageNode::new(placeholder)),
            |lines| {
                spawn_title_row(lines, TitleInset::CARD, BazaarBadges, |title| {
                    title.spawn((
                        detail_card_text(BazaarText(BazaarRole::DetailName)),
                        TintedText::default(),
                        TextLayout::no_wrap(),
                    ));
                });
                lines.spawn((
                    detail_card_text(BazaarText(BazaarRole::DetailBody)),
                    TintedText::default(),
                ));
            },
        );
    });
}

/// The Buy/Cancel menu, drawn only while a purchase awaits its answer.
fn confirm_list(confirm: BazaarPurchaseConfirm) -> MenuList {
    MenuList {
        question: None,
        rows: vec![
            MenuListRow::pill(BazaarPurchaseConfirm::Buy.label()),
            MenuListRow::pill(BazaarPurchaseConfirm::Cancel.label()),
        ],
        cursor: Some(confirm.slot()),
        focused: true,
    }
}

/// The nodes and labels the wares window updates.
#[derive(SystemParam)]
struct BazaarWidgets<'w, 's> {
    panel_q: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<BazaarPanel>,
            Without<BazaarText>,
            Without<BazaarRowIcon>,
            Without<BazaarDetailIcon>,
            Without<BazaarQuantityBox>,
            Without<BazaarGilBox>,
            Without<BazaarConfirmList>,
        ),
    >,
    lists: Query<
        'w,
        's,
        (&'static mut Node, &'static mut MenuList),
        (
            With<BazaarConfirmList>,
            Without<BazaarPanel>,
            Without<BazaarText>,
            Without<BazaarGilBox>,
            Without<BazaarQuantityBox>,
            Without<BazaarRowIcon>,
        ),
    >,
    text_q: Query<
        'w,
        's,
        (
            &'static BazaarText,
            &'static mut Text,
            Option<&'static mut TintedText>,
            &'static mut TextColor,
            Option<&'static mut BackgroundColor>,
        ),
        Without<BazaarRowIcon>,
    >,
    icon_q: Query<
        'w,
        's,
        (
            &'static BazaarRowIcon,
            &'static mut Node,
            &'static mut ImageNode,
        ),
        (Without<BazaarDetailIcon>, Without<BazaarRowBar>),
    >,
    detail_icon_q: Query<'w, 's, &'static mut ImageNode, With<BazaarDetailIcon>>,
    quantity_box: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<BazaarQuantityBox>,
            Without<BazaarGilBox>,
            Without<BazaarPanel>,
            Without<BazaarConfirmList>,
            Without<BazaarRowIcon>,
        ),
    >,
    gil_boxes: Query<
        'w,
        's,
        (&'static mut Node, &'static mut Visibility),
        (
            With<BazaarGilBox>,
            Without<BazaarQuantityBox>,
            Without<BazaarPanel>,
            Without<BazaarConfirmList>,
            Without<BazaarText>,
            Without<BazaarRowIcon>,
            Without<BazaarDetailIcon>,
            Without<BazaarRowBar>,
        ),
    >,
    bars: Query<'w, 's, (&'static BazaarRowBar, &'static mut Visibility)>,
    badges: Query<'w, 's, &'static mut DetailBadges, With<BazaarBadges>>,
}

fn update_bazaar_view(
    state: Res<SceneState>,
    screen: Res<BazaarScreenState>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut widgets: BazaarWidgets,
) {
    let Ok(mut panel) = widgets.panel_q.single_mut() else {
        return;
    };
    let snap: &SceneSnapshot = &state.snapshot;
    let Some(view) = snap.bazaar.as_ref() else {
        if panel.display != Display::None {
            panel.display = Display::None;
        }
        for (mut node, mut drawn) in &mut widgets.lists {
            menu_list::present(&mut node, &mut drawn, None);
        }
        return;
    };
    if panel.display != Display::Flex {
        panel.display = Display::Flex;
    }
    // The Buy/Cancel menu answers the purchase prompt; Cancel is the default.
    let want_confirm = screen.pending.as_ref().map(|buy| confirm_list(buy.confirm));
    for (mut node, mut drawn) in &mut widgets.lists {
        menu_list::present(&mut node, &mut drawn, want_confirm.clone());
    }

    let gil = current_gil(snap);
    let confirming = screen.pending.is_some();
    // The reference hides the Current Gil box under the Buy/Cancel menu but
    // keeps its column, so the description panel does not move (reference
    // confirm frame).
    let purse = if confirming {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for (mut node, mut visibility) in &mut widgets.gil_boxes {
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
        if *visibility != purse {
            *visibility = purse;
        }
    }
    // The reference swaps the Current Gil box for the quantity picker while a
    // purchase is being sized.
    let sizing = if screen.quantity.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut widgets.quantity_box {
        if node.display != sizing {
            node.display = sizing;
        }
    }
    let start = screen
        .viewport
        .start
        .min(view.items.len().saturating_sub(screen.rows()));
    for (bar, mut visibility) in &mut widgets.bars {
        let want = if !confirming && start + bar.0 == screen.cursor {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    let focused = view.items.get(screen.cursor);
    let table = icon_cache.table(&dat_root);
    let static_of = |item_no: u16| {
        table
            .as_ref()
            .and_then(|t| item_detail::lookup_static(t, item_no))
    };

    // The wares list carries no instance data, so the card and badges are the
    // item DAT's: a seller's augments and remaining charges are not shown.
    let card_rows = focused.map_or_else(Vec::new, |entry| {
        item_ui::focus_event_card(entry.item_no, &dat_root, &mut icon_cache)
            .1
            .rows
    });
    let badge_input = item_ui::badge_input(
        focused.map(|entry| entry.item_no),
        &dat_root,
        &mut icon_cache,
    );
    for mut badges in &mut widgets.badges {
        if badges.input != badge_input {
            badges.input = badge_input;
        }
    }

    for (tag, mut text, mut tinted, mut color, background) in widgets.text_q.iter_mut() {
        if let (Some(mut background), BazaarRole::Spinner(slot)) = (background, tag.0) {
            let bg = match screen.quantity.as_ref() {
                Some(spin) => digit_spinner::slot_style(spin, slot, SpinnerUnit::Count).2,
                None => Color::NONE,
            };
            if background.0 != bg {
                background.0 = bg;
            }
        }
        let (want, want_color) = match tag.0 {
            BazaarRole::RowName(i) => match view.items.get(start + i) {
                Some(entry) => {
                    let focused = start + i == screen.cursor;
                    let affordable = entry.total_price(1) <= gil;
                    // Browsing keeps the focused name white under its cursor
                    // bar; the count and confirm steps turn the name orange
                    // (reference wares and confirm frames).
                    let child_open = screen.quantity.is_some() || confirming;
                    (
                        item_name(entry.item_no, static_of(entry.item_no).map(|s| s.name)),
                        name_color(affordable, focused && child_open),
                    )
                }
                None => (String::new(), theme::TEXT),
            },
            BazaarRole::RowPrice(i) => match view.items.get(start + i) {
                Some(entry) => (
                    format!("{} G", group_digits(entry.price)),
                    row_color(entry.total_price(1) <= gil),
                ),
                None => (String::new(), theme::TEXT),
            },
            BazaarRole::Spinner(slot) => match screen.quantity.as_ref() {
                Some(spin) => {
                    let (s, c, _) = digit_spinner::slot_style(spin, slot, SpinnerUnit::Count);
                    (s, c)
                }
                None => (String::new(), theme::TEXT),
            },
            BazaarRole::DetailName => match focused {
                Some(entry) => (
                    crate::hud::item_meta::ItemDisplayName::detail(table.as_deref(), entry.item_no),
                    theme::LIST_TEXT,
                ),
                None => ("Nothing for sale.".to_string(), theme::MUTED),
            },
            BazaarRole::DetailBody => (card_rows.join("\n"), theme::LIST_TEXT),
        };
        write_game_text(&mut text, tinted.as_mut(), want);
        if color.0 != want_color {
            color.0 = want_color;
        }
    }

    for (icon, mut node, mut image) in widgets.icon_q.iter_mut() {
        let handle = view
            .items
            .get(start + icon.0)
            .and_then(|e| icon_cache.ensure(e.item_no, &dat_root, &mut images));
        list_view::set_slot_icon(&mut node, &mut image, handle);
    }
    if let Ok(mut image) = widgets.detail_icon_q.single_mut() {
        let handle = focused.and_then(|e| icon_cache.ensure(e.item_no, &dat_root, &mut images));
        set_icon(&mut image, handle);
    }
}

/// Takes the page from the window's row budget and keeps the cursor row on it.
fn follow_bazaar_budget(
    state: Res<SceneState>,
    mut screen: ResMut<BazaarScreenState>,
    budgets: Query<&RowBudget, With<BazaarPanel>>,
) {
    let (Ok(budget), Some(view)) = (budgets.single(), state.snapshot.bazaar.as_ref()) else {
        return;
    };
    let rows = budget.visible();
    let mut viewport = screen.viewport;
    viewport.follow_rows(screen.cursor, view.items.len(), rows);
    if screen.page_rows != Some(rows) || screen.viewport != viewport {
        screen.page_rows = Some(rows);
        screen.viewport = viewport;
    }
}

/// Pages the wares list while its scroll grip is held.
fn drag_bazaar_grip(
    state: Res<SceneState>,
    mut screen: ResMut<BazaarScreenState>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<BazaarScrollThumb>>,
) {
    let (Some(view), Ok(thumb)) = (state.snapshot.bazaar.as_ref(), thumbs.single()) else {
        return;
    };
    if screen.quantity.is_some() || screen.pending.is_some() {
        return;
    }
    let (start, cursor) = (screen.viewport.start, screen.cursor);
    let rows = screen.rows();
    if let Some((start, cursor)) = drag.page_for(thumb, start, cursor, view.items.len(), rows) {
        screen.viewport.start = start;
        screen.cursor = cursor;
    }
}

/// The wares list's scrollbar, in its own system so its `&mut Node` queries stay
/// disjoint from the panel's.
pub(crate) fn update_bazaar_scrollbar(
    state: Res<SceneState>,
    screen: Res<BazaarScreenState>,
    mut track_q: Query<&mut Node, (With<BazaarScrollTrack>, Without<BazaarScrollThumb>)>,
    mut thumb_q: Query<&mut Node, (With<BazaarScrollThumb>, Without<BazaarScrollTrack>)>,
) {
    let Some(view) = state.snapshot.bazaar.as_ref() else {
        return;
    };
    if let (Ok(mut track), Ok(mut thumb)) = (track_q.single_mut(), thumb_q.single_mut()) {
        list_view::apply_scrollbar_page(
            &mut track,
            &mut thumb,
            screen.viewport.start,
            view.items.len(),
            screen.rows(),
        );
    }
}

pub fn item_name(item_no: u16, dat_name: Option<String>) -> String {
    dat_name
        .filter(|n| !n.is_empty())
        .or_else(|| ffxi_vocab::item_names::lookup(item_no).map(str::to_string))
        .unwrap_or_else(|| format!("Item #{item_no}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(index: u8, item_no: u16, quantity: u32, price: u32, tax_rate: u16) -> BazaarEntry {
        BazaarEntry {
            index,
            item_no,
            quantity,
            price,
            tax_rate,
        }
    }

    #[test]
    fn the_wares_card_carries_one_badge_row() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_bazaar_view);
        app.update();
        let world = app.world_mut();
        let badges = world
            .query_filtered::<Entity, With<BazaarBadges>>()
            .single(world)
            .expect("one badge row");
        let card = crate::hud::item_screen::card_checks::card_of(world, badges);
        assert_eq!(
            world.get::<Node>(card).expect("card").width,
            detail_columns_frame().0.width
        );
    }

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<super::BazaarPanel, _>(
            super::spawn_bazaar_view,
        );
    }

    #[test]
    fn total_price_applies_the_zone_tax() {
        // 5% tax = 500 hundredths of a percent (LSB tax/10000 basis points).
        let e = entry(1, 4096, 12, 1000, 500);
        assert_eq!(e.total_price(1), 1050);
        assert_eq!(e.total_price(3), 3150);
        // A tax-free zone charges the asking price exactly.
        assert_eq!(entry(1, 4096, 12, 1000, 0).total_price(4), 4000);
    }

    #[test]
    fn purchase_prompt_line_comes_from_system_message_94() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let table = ItemTable::open_from_root(&root);
        let Some(mut sysmes) = SysMesDat::open(&root) else {
            return;
        };
        let one = purchase_prompt_line(&mut sysmes, &table, 4096, 1, 7).expect("one-unit prompt");
        assert_eq!(one.text, "Purchase a fire crystal for 7 gil?");
        assert_eq!(
            one.channel,
            kuluu_snapshot::ChatChannel::GameMessage {
                log_mode: Some(138)
            }
        );
        let item: Vec<&str> = one
            .spans
            .iter()
            .filter(|s| s.kind == kuluu_snapshot::ChatSpanKind::Item)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(item, ["fire crystal"], "the item name is green");
        let two = purchase_prompt_line(&mut sysmes, &table, 4096, 2, 14).expect("stack prompt");
        assert_eq!(two.text, "Purchase 2 fire crystals for 14 gil?");
    }

    #[test]
    fn confirm_menu_defaults_to_cancel_and_lists_buy_above_cancel() {
        let mut confirm = BazaarPurchaseConfirm::default();
        assert_eq!(confirm, BazaarPurchaseConfirm::Cancel);
        let list = confirm_list(confirm);
        let labels: Vec<&str> = list.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["Buy", "Cancel"]);
        assert_eq!(list.cursor, Some(1));
        assert!(list.rows.iter().all(|r| r.pill));
        confirm.toggle();
        assert_eq!(confirm_list(confirm).cursor, Some(0));
    }

    #[test]
    fn cursor_stops_at_both_ends_and_follows_a_shrinking_list() {
        let mut s = BazaarScreenState::default();
        s.move_cursor(-1, 3);
        assert_eq!(s.cursor, 0, "up from the top");
        s.move_cursor(1, 3);
        assert_eq!(s.cursor, 1);
        s.cursor = 2;
        s.move_cursor(1, 3);
        assert_eq!(s.cursor, 2, "down from the last row");
        s.clamp(1);
        assert_eq!(s.cursor, 0, "a sold-out list pulls the cursor back");
    }

    #[test]
    fn an_empty_list_leaves_the_cursor_alone_and_drops_the_pending_buy() {
        let mut s = BazaarScreenState {
            cursor: 0,
            viewport: ListViewport::default(),
            page_rows: None,
            quantity: Some(DigitSpinner::item(5)),
            pending: Some(PendingBuy {
                index: 1,
                item_no: 4096,
                quantity: 2,
                total_gil: 10,
                confirm: BazaarPurchaseConfirm::Cancel,
            }),
        };
        s.move_cursor(1, 0);
        assert_eq!(s.cursor, 0);
        s.clamp(0);
        assert!(s.quantity.is_none());
        assert!(s.pending.is_none());
    }

    #[test]
    fn quantity_picker_only_opens_for_a_real_stack() {
        assert!(BazaarScreenState::begin_quantity(&entry(1, 4096, 1, 100, 0)).is_none());
        let spin = BazaarScreenState::begin_quantity(&entry(1, 4096, 12, 100, 0)).expect("stack");
        assert_eq!(spin.cap, 12);
        assert_eq!(spin.confirm(), 1, "defaults to one like retail");
    }

    #[test]
    fn quantity_picker_respects_the_server_cap() {
        let spin = BazaarScreenState::begin_quantity(&entry(1, 4096, 250, 100, 0)).expect("stack");
        assert_eq!(spin.cap, MAX_BUY_QUANTITY);
    }

    #[test]
    fn staging_a_purchase_prices_it_and_closes_the_picker() {
        let mut s = BazaarScreenState {
            quantity: Some(DigitSpinner::item(5)),
            ..Default::default()
        };
        let buy = s.stage_purchase(&entry(3, 4096, 5, 1000, 500), 4);
        assert_eq!((buy.index, buy.quantity, buy.total_gil), (3, 4, 4200));
        assert!(s.quantity.is_none(), "picker closes behind the prompt");
        assert_eq!(s.pending, Some(buy));
    }

    #[test]
    fn the_page_trails_the_cursor_by_a_row_at_a_time() {
        const LEN: usize = 30;
        let mut s = BazaarScreenState::default();
        for _ in 0..LIST_ROWS - 1 {
            s.move_cursor(1, LEN);
        }
        assert_eq!(
            (s.cursor, s.viewport.start),
            (LIST_ROWS - 1, 0),
            "the last drawn row needs no scroll"
        );
        s.move_cursor(1, LEN);
        assert_eq!((s.cursor, s.viewport.start), (LIST_ROWS, 1));
        s.move_cursor(-1, LEN);
        assert_eq!(
            (s.cursor, s.viewport.start),
            (LIST_ROWS - 1, 1),
            "coming back inside the page leaves it where it was"
        );
    }

    #[test]
    fn a_page_step_to_the_end_carries_the_page_with_it() {
        const LEN: usize = 30;
        let mut s = BazaarScreenState::default();
        s.move_cursor(LEN as i32, LEN);
        assert_eq!(
            (s.cursor, s.viewport.start),
            (LEN - 1, LEN - LIST_ROWS),
            "the last row has to be drawn"
        );
    }

    #[test]
    fn a_sold_out_list_pulls_the_page_back_to_the_top() {
        let mut s = BazaarScreenState {
            cursor: 25,
            viewport: ListViewport { start: 16 },
            ..Default::default()
        };
        s.clamp(4);
        assert_eq!((s.cursor, s.viewport.start), (3, 0));
    }

    /// A ware name too long for its column has to clip on its row: the row plate
    /// is a fixed height and the label sits inside a clipping column, so the list
    /// cannot grow out from under the page that indexes it.
    #[test]
    fn a_long_ware_name_clips_instead_of_growing_its_row() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_bazaar_view);
        app.update();

        let world = app.world_mut();
        let mut labels = world.query::<(Entity, &BazaarText, &TextLayout)>();
        let rows: Vec<(Entity, LineBreak, Justify)> = labels
            .iter(world)
            .filter(|(_, tag, _)| matches!(tag.0, BazaarRole::RowName(_)))
            .map(|(e, _, layout)| (e, layout.linebreak, layout.justify))
            .collect();
        assert_eq!(rows.len(), LIST_ROWS);

        for (label, linebreak, justify) in rows {
            let want = list_view::row_label_layout();
            assert_eq!(linebreak, want.linebreak);
            assert_eq!(justify, want.justify);
            let clip = world.get::<ChildOf>(label).expect("label has a column").0;
            let clip_node = world.get::<Node>(clip).expect("column is a node");
            assert_eq!(clip_node.overflow, list_view::row_label_clip().overflow);
            assert_eq!(clip_node.flex_basis, list_view::row_label_clip().flex_basis);
            let plate = world.get::<ChildOf>(clip).expect("column has a row").0;
            let plate_node = world.get::<Node>(plate).expect("row is a node");
            assert_eq!(plate_node.height, list_view::compact_row_node().height);
            assert_eq!(plate_node.overflow, list_view::compact_row_node().overflow);
        }
    }

    #[test]
    fn the_list_stays_clear_of_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{app, assert_budgeted, cases};
        const LISTED: u8 = 30;
        let view = kuluu_snapshot::BazaarView {
            items: (0..LISTED).map(|i| entry(i, 4096, 1, 10, 0)).collect(),
            ..Default::default()
        };
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            laid.insert_resource(SceneState {
                snapshot: SceneSnapshot {
                    bazaar: Some(view.clone()),
                    ..Default::default()
                },
                ..Default::default()
            })
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<BazaarScreenState>()
            .add_plugins(BazaarViewPresentationPlugin::new(Startup));
            for cursor in [0, usize::from(LISTED) - 1, 0] {
                let mut screen = laid.world_mut().resource_mut::<BazaarScreenState>();
                screen.cursor = cursor;
                let case = format!("{window} x{scale} cursor {cursor}");
                let visible = assert_budgeted::<BazaarPanel>(
                    &mut laid,
                    scale,
                    LIST_ROWS,
                    list_view::ROW_HEIGHT_PX,
                    &case,
                );
                let start = laid.world().resource::<BazaarScreenState>().viewport.start;
                assert!(
                    (start..start + visible).contains(&cursor),
                    "{case}: {start}"
                );
            }
        }
    }
}
