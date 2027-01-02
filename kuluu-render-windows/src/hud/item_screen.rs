use crate::hud::detail_line_fit::{add_detail_line_fit, FitDetailLines, FitDetailTitle};
use crate::hud::list_hover::ListHover;
use crate::hud::style::pt;
use crate::hud::tinted_text::{add_tinted_text, write_game_text, TintedText};
use crate::hud::window_pane::WindowPane;
use bevy::picking::events::{PointerClick, PointerRelease};
use bevy::picking::hover::Hovered;
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::text::LineHeight;
use bevy::ui::UiGlobalTransform;
use bevy::ui_widgets::Button;
pub use kuluu_render_ui::hud_hide::CompassClockCluster;
use kuluu_render_ui::hud_hide::{CompassHides, HudHidden};
use kuluu_render_ui::row_budget::{cap_card, fit_rows, top_of, FLOOR_GAP_PT};

use crate::hud::chrome::{self, menu_frame};
use crate::hud::compass::presence::{self, CompassPresence};
use crate::hud::detail_badges::{spawn_title_row, DetailBadges, TitleInset};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_detail::{self, ItemMenuFocus, SortOptionId, SortOptions, SORT_OPTIONS};
use crate::hud::item_ui::{self, cursor_prefix, text_font, theme};
use crate::hud::list_view;
use crate::hud::menu::{self, DynamicMenuRow, MenuRowActivated};
use crate::hud::menu_list::{self, MenuList, MenuListRow};
use crate::hud::stack_count::{self, StackCount, StackCountPart};
use crate::hud::style;
use kuluu_render_core::audio_state::MenuCue;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_hints::InputHints;
use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuLevel, MenuStack};

pub use crate::hud::list_view::{step_cursor, ListViewport, LIST_ROWS as ITEM_LIST_ROWS};

/// The label colour of the item Manual move picked.
pub(super) const PICKED: Color = theme::PICKED_NAME;

pub(crate) const DETAIL_ICON_PX: f32 = 32.0;

pub(crate) const LIST_WIDTH_PX: f32 = 182.0;
/// The gap between the Recycle Bin list and the inventory list beside it.
const COMPANION_GAP_PX: f32 = 2.0;

pub(crate) const DETAIL_WIDTH_PX: f32 = 366.0;
/// The description card's lines take the item row text size.
pub(crate) const DETAIL_FONT_PX: f32 = style::text_size::LIST.pt();
pub(crate) const DETAIL_LINE_PX: f32 = 16.0;
pub(crate) const DETAIL_INSET_X: f32 = 7.0;
pub(crate) const DETAIL_ICON_GAP_PX: f32 = 11.0;
/// How far the page arrow reaches below the card's last row, into its bottom padding.
const CONTINUE_LIFT_PX: f32 = 1.0;

pub const OPTIONS_TITLE: &str = "Options";

pub const OPTIONS_SORT_LABEL: &str = "Sort";

/// The pool window's Option box: "+ : Spoils Options" above a Done button.
/// Neither one's action is observed; both are drawn only.
const TREASURE_OPTIONS_TITLE: &str = "Option";
const TREASURE_OPTIONS_LABEL: &str = "Spoils Options";
const TREASURE_DONE: &str = "Done";

/// The bag the Items window shows, an LSB CONTAINER_ID. Set by the Mog Menu
/// storage rows and cycled from the window itself.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ItemScreenContainer(pub u8);

/// The Items window's page offset, and the rows its page draws when the window
/// is too short for a full page.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ItemListViewport(pub crate::hud::list_view::ListViewport, pub Option<usize>);

impl ItemListViewport {
    /// Rows the list draws.
    pub fn visible_rows(&self) -> usize {
        self.1.unwrap_or(list_view::LIST_ROWS)
    }

    /// Left/Right by the drawn page, in place of the full page of
    /// [`ListViewport::page_keeping_row`].
    pub fn page_keeping_row(&mut self, cursor: usize, total: usize, forward: bool) -> usize {
        let rows = self.visible_rows();
        self.0.page_rows_keeping_row(cursor, total, rows, forward)
    }
}

impl std::ops::Deref for ItemListViewport {
    type Target = crate::hud::list_view::ListViewport;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for ItemListViewport {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Ordered stages of the Items window. The Inventory, Usable Items and
/// Treasure Pool modes share one window, so one plugin draws all three.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemsWindowSet {
    /// Shows or hides the window, card and Options box for the input mode.
    Layout,
    /// Keeps the list cursor on a row after rows leave the list.
    Cursor,
    /// Draws the list rows, header and detail card.
    Rows,
    /// Draws the scrollbar, the companion list and the compass yield.
    Decor,
    /// Hover and press on the drawn rows and the Options box.
    Pointer,
}

/// Owns the Items window: its entities, its per-frame presentation and the
/// pointer handling on its rows.
///
/// The bag, page offset and focus resources stay with the HUD's shared state,
/// because the menu input owner writes them whether or not the window draws.
/// Keyboard input, confirmations and item commands stay with that owner.
pub struct ItemsWindowPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl ItemsWindowPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for ItemsWindowPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        add_detail_icon_plates(app);
        list_view::add_scroll_grip(app);
        app.init_resource::<ItemScreenContainer>()
            .init_resource::<ItemListViewport>()
            .init_resource::<ItemMenuFocus>()
            .init_resource::<item_detail::ItemDetailPage>()
            .init_resource::<SortOptions>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .add_message::<MenuRowActivated>()
            .add_message::<item_detail::InventorySortRequested>();
        app.configure_sets(
            Update,
            (
                ItemsWindowSet::Layout,
                ItemsWindowSet::Cursor.after(menu::refresh_dynamic_menu_rows),
                ItemsWindowSet::Rows
                    .after(ItemsWindowSet::Cursor)
                    .after(menu::refresh_dynamic_menu_rows)
                    .before(menu_list::MenuListSet),
                ItemsWindowSet::Decor.after(ItemsWindowSet::Rows),
            ),
        );
        app.add_systems(self.spawn_schedule, spawn_item_screen)
            .add_systems(
                Update,
                (
                    (
                        update_item_screen_layout,
                        dock_item_detail_card,
                        update_retrieve_count,
                        update_item_list_input,
                    )
                        .in_set(ItemsWindowSet::Layout),
                    (
                        fit_item_list_rows,
                        reconcile_item_list_cursor,
                        drag_item_list_grip,
                    )
                        .chain()
                        .in_set(ItemsWindowSet::Cursor),
                    update_item_screen.in_set(ItemsWindowSet::Rows),
                    (
                        update_item_scrollbar,
                        update_item_companion,
                        yield_compass_and_clock
                            .after(crate::hud::trade::update_trade_window)
                            .after(ItemsWindowSet::Layout)
                            .after(menu_list::MenuListSet),
                    )
                        .in_set(ItemsWindowSet::Decor),
                    (
                        item_row_mouse_hover_system,
                        item_row_mouse_click_system,
                        sort_option_mouse_system,
                    )
                        .in_set(ItemsWindowSet::Pointer),
                ),
            );
    }
}

/// Retail's bag-flip order in the item window.
/// The retail order is unverified.
pub const BAG_DISPLAY_ORDER: &[u8] = {
    use ffxi_proto::map::container as c;
    &[
        c::LOC_INVENTORY,
        c::LOC_MOGSAFE,
        c::LOC_MOGSAFE2,
        c::LOC_STORAGE,
        c::LOC_MOGLOCKER,
        c::LOC_MOGSATCHEL,
        c::LOC_MOGSACK,
        c::LOC_MOGCASE,
        c::LOC_WARDROBE,
        c::LOC_WARDROBE2,
        c::LOC_WARDROBE3,
        c::LOC_WARDROBE4,
        c::LOC_WARDROBE5,
        c::LOC_WARDROBE6,
        c::LOC_WARDROBE7,
        c::LOC_WARDROBE8,
        c::LOC_TEMPITEMS,
    ]
};

/// Whether `id` is browsable right now. Mirrors LSB's 0x029 validContainers
/// (vendor/server/src/map/packets/c2s/0x029_item_move.cpp): Safe/Safe 2F/
/// Storage/Locker only inside your own Mog House, everything else whenever the
/// server granted it capacity. Temporary items are server-managed (never a
/// move destination) but stay viewable.
pub fn container_accessible(snap: &kuluu_snapshot::SceneSnapshot, id: u8) -> bool {
    use ffxi_proto::map::container as c;
    let granted = snap.container(id).is_some_and(|v| v.capacity > 0);
    let mh_only = matches!(
        id,
        c::LOC_MOGSAFE | c::LOC_MOGSAFE2 | c::LOC_STORAGE | c::LOC_MOGLOCKER
    );
    // Safe 2F additionally needs profile.mhflag & 0x20 and
    // main.ENABLE_MOG_HOUSE_2F (vendor/server/settings/default/main.lua)
    // server-side; the server streams its capacity regardless, so capacity
    // alone over-offers it, and a server with the setting off refuses what
    // this predicate still offers.
    let flag_ok = id != c::LOC_MOGSAFE2 || snap.mh_2f_unlocked == Some(true);
    granted && flag_ok && (!mh_only || snap.myroom.is_some())
}

/// The bags the window can flip through, in display order.
pub fn accessible_containers(snap: &kuluu_snapshot::SceneSnapshot) -> Vec<u8> {
    BAG_DISPLAY_ORDER
        .iter()
        .copied()
        .filter(|&id| {
            id == ffxi_proto::map::container::LOC_INVENTORY || container_accessible(snap, id)
        })
        .collect()
}

/// Whether the Items window offers `id` as a pane. Outside the Mog House the
/// reference shows no Mog Case, Wardrobe or Temporary pane even when the
/// server grants them. Mog House
/// panes keep the server rule. The reference window key shows no bag pane here
/// in either place, so this window reaches them only through the optional tab
/// strip and key cycle. The Recycle Bin shows once
/// the Options box opened it; it is no flip target, so it has no place in
/// [`BAG_DISPLAY_ORDER`].
pub fn items_window_shows(snap: &kuluu_snapshot::SceneSnapshot, id: u8) -> bool {
    use ffxi_proto::map::container as c;
    let hidden_outside = matches!(
        id,
        c::LOC_MOGCASE
            | c::LOC_WARDROBE
            | c::LOC_WARDROBE2
            | c::LOC_WARDROBE3
            | c::LOC_WARDROBE4
            | c::LOC_WARDROBE5
            | c::LOC_WARDROBE6
            | c::LOC_WARDROBE7
            | c::LOC_WARDROBE8
            | c::LOC_TEMPITEMS
    );
    id == c::LOC_INVENTORY
        || (id == c::LOC_RECYCLEBIN && container_accessible(snap, id))
        || (container_accessible(snap, id)
            && (snap.myroom.is_some() || !hidden_outside)
            && super::item_container_access::ContainerAccess::from_snapshot(snap).browsable(id))
}

/// The Mog Locker pane the Mog Menu opens inside the Mog House without a
/// lease. The reference shows it empty beside the access refusal, though the
/// pane is not one of the window's flip targets then.
pub fn locker_opened_without_lease(snap: &kuluu_snapshot::SceneSnapshot, id: u8) -> bool {
    id == ffxi_proto::map::container::LOC_MOGLOCKER
        && snap.myroom.is_some()
        && snap.storage_access.is_some()
}

/// The unleased Locker pane stands alone: the reference shows it titled
/// "Locker" with no bag tabs and no Options box (g6/r6 ml1.png,
/// g8/r6/k12.png).
pub fn unleased_locker_pane(snap: &kuluu_snapshot::SceneSnapshot, id: u8) -> bool {
    locker_opened_without_lease(snap, id) && snap.container(id).is_none_or(|c| c.capacity == 0)
}

/// The refused Locker pane draws no list text, not even a placeholder row.
fn refused_locker_lists_nothing(snap: &kuluu_snapshot::SceneSnapshot, id: u8, rows: usize) -> bool {
    rows == 0 && locker_opened_without_lease(snap, id)
}

/// The Items window panes in display order (see [`items_window_shows`]).
pub fn items_window_bags(snap: &kuluu_snapshot::SceneSnapshot) -> Vec<u8> {
    BAG_DISPLAY_ORDER
        .iter()
        .copied()
        .filter(|&id| items_window_shows(snap, id))
        .collect()
}

/// The "Select active window" key (Numpad + on the full keyboard) inside the
/// Items window. It toggles focus between the current list and the Options box
/// and leaves the bag and list cursor alone, outdoors and in the Mog House
/// (reference observations,
/// docs/items-numpad-plus-outdoors-reference-implement-084c-w477-20261225.json
/// and docs/menu-checks-mog-house-implement-084c-w469-20261225.json).
///
/// With [`SortOptions::window_key_cycles_bags`] set (an enhancement) each press
/// instead steps through every pane in display order, then the Options box,
/// then back to the first pane. Returns the newly shown bag id when the bag
/// changed (the caller resets the list cursor).
pub fn select_active_window(
    snap: &kuluu_snapshot::SceneSnapshot,
    active: &mut ItemScreenContainer,
    focus: &mut ItemMenuFocus,
    sort: &SortOptions,
) -> Option<u8> {
    if !sort.window_key_cycles_bags {
        if focus.sort_focused() {
            focus.exit_sort();
        } else {
            // The box reopens on its last row.
            focus.enter_sort(sort.cursor);
        }
        return None;
    }
    let bags = items_window_bags(snap);
    if focus.sort_focused() {
        focus.exit_sort();
        let first = *bags.first()?;
        (first != active.0).then(|| {
            active.0 = first;
            first
        })
    } else {
        let pos = bags.iter().position(|&id| id == active.0).unwrap_or(0);
        match bags.get(pos + 1) {
            Some(&next) => {
                active.0 = next;
                Some(next)
            }
            None => {
                // The box reopens on its last row.
                focus.enter_sort(sort.cursor);
                None
            }
        }
    }
}

/// The Options box's Recycle Bin row: browse the bin when the server grants
/// one, returning focus to the list. Returns whether the bag changed (the
/// caller resets the list cursor).
pub fn open_recycle_bin(
    snap: &kuluu_snapshot::SceneSnapshot,
    active: &mut ItemScreenContainer,
    focus: &mut ItemMenuFocus,
) -> bool {
    let bin = ffxi_proto::map::container::LOC_RECYCLEBIN;
    if !container_accessible(snap, bin) {
        return false;
    }
    focus.exit_sort();
    if active.0 == bin {
        return false;
    }
    active.0 = bin;
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemRole {
    ListRowText(usize),
    ListBadge(usize),
    DetailName,
    DetailRow(usize),
    OptionsTitle,
    OptionsSortLabel,
    /// The Auto prompt's "Commands" box below the options (Yes, No).
    ConfirmTitle,
    ConfirmRow(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IconSlot {
    ListRow(usize),
    Detail,
}

/// The top-left list window.
#[derive(Component)]
pub(crate) struct ItemWindowRoot;

/// The top-right Options box (Sort: Auto / Manual / Recycle Bin), occupying
/// the slot the per-item submenu takes over while it is open.
#[derive(Component)]
pub(crate) struct ItemOptionsRoot;

#[derive(Component)]
struct ItemOptionsPanel;

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct ItemScreenPresentationParts<'w, 's> {
    bars: Query<'w, 's, (&'static ItemRowBar, &'static mut Visibility)>,
    badges: Query<'w, 's, &'static mut DetailBadges, With<ItemDetailBadges>>,
    page: ResMut<'w, item_detail::ItemDetailPage>,
    continuation: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<ItemDetailContinue>,
            Without<ItemText>,
            Without<ItemIcon>,
            Without<ItemOptionsPanel>,
        ),
    >,
    // Disjoint from `update_item_screen`'s other `&mut Node` queries, which Bevy otherwise
    // rejects at startup (B0001).
    options_panel: Query<
        'w,
        's,
        (&'static mut MenuList, &'static mut Node),
        (With<ItemOptionsPanel>, Without<ItemText>, Without<ItemIcon>),
    >,
}

#[derive(Component, Clone, Copy)]
pub(crate) enum ItemOptionsAction {
    Sort(SortOptionId),
    Confirm(usize),
}

/// The item card docked above the chat log in the bottom-left stack; the reference (unverified lead)
/// shows it in place of the compass and clock while the list is open.
#[derive(Component)]
pub(crate) struct ItemDetailCard;

/// The Items detail card's badge row.
#[derive(Component)]
pub(crate) struct ItemDetailBadges;

/// The triangle at the card's lower right that marks a further description page.
#[derive(Component)]
struct ItemDetailContinue;

/// A surface that takes the place of the compass and clock while its node is
/// displayed. The surface owner adds this mark; only
/// [`yield_compass_and_clock`] changes the cluster.
#[derive(Component)]
pub struct CoversCompassClock;

/// Shows and hides the compass and clock: the one place that combines every
/// reason. The cluster leaves the layout while a [`CoversCompassClock`] surface
/// or the map is displayed, or while the server locks the player; a
/// [`CompassHides`] reason keeps its place. It must run after the systems that
/// show those surfaces.
///
/// With a [`CompassPresence`] the cluster stays drawn until the transition ends,
/// out of the flow, so the window that takes its place stands there at once. A
/// zone change cuts it, and it opens again on arrival.
pub(crate) fn yield_compass_and_clock(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    covers: Query<&Node, (With<CoversCompassClock>, Without<CompassClockCluster>)>,
    hidden: Option<Res<HudHidden>>,
    time: Option<Res<Time>>,
    mut cluster: Query<
        (
            &mut Node,
            &mut Visibility,
            &CompassHides,
            Option<&mut CompassPresence>,
        ),
        With<CompassClockCluster>,
    >,
) {
    // The reference map screen draws no compass or clock.
    #[cfg(not(target_arch = "wasm32"))]
    let map_open = mode
        .as_deref()
        .is_some_and(crate::hud::map_screen::map_open);
    // Wasm omits the map presenter, so it cannot cover the cluster.
    #[cfg(target_arch = "wasm32")]
    let map_open = {
        let _ = mode;
        false
    };
    let locked = scene.is_some_and(|scene| scene.snapshot.self_server_locked());
    let covered = map_open || locked || covers.iter().any(|node| node.display != Display::None);
    let zone_change =
        hidden.is_some_and(|hidden| hidden.zoning || hidden.mog_house_exit || hidden.zone_load);
    let dt = time.map_or(0.0, |time| time.delta_secs());
    for (mut node, mut visibility, hides, transition) in &mut cluster {
        let away = covered || hides.any();
        let gone = match transition {
            Some(mut transition) => {
                let mut next = *transition;
                if zone_change {
                    next.cut();
                } else {
                    next.step(away, dt);
                }
                transition.set_if_neq(next);
                next.hidden()
            }
            None => away,
        };
        presence::place(&mut node, &mut visibility, covered, gone);
    }
}

#[derive(Component, Clone, Copy)]
pub(crate) struct ItemText(ItemRole);

#[derive(Component, Clone, Copy)]
pub(crate) struct ItemIcon(IconSlot);

/// The per-list-row flex container (icon + label). Carries `Button` so the row
/// is mouse-selectable; toggling its `Node` display hides the whole row.
#[derive(Component, Clone, Copy)]
pub(crate) struct ItemListRow(usize);

/// The top edge of list row `i`, in flow with the rows.
#[derive(Component, Clone, Copy)]
pub(crate) struct ItemRowAnchor(pub(crate) usize);

/// The cursor bar behind list row `i`.
#[derive(Component, Clone, Copy)]
pub(crate) struct ItemRowBar(usize);

#[derive(Component)]
pub(crate) struct ItemScrollTrack;

#[derive(Component)]
pub(crate) struct ItemScrollThumb;

/// The row holding the active bag's list and, in the Recycle Bin, the
/// inventory list beside it.
#[derive(Component)]
struct ItemListPair;

/// The read-only inventory list the Recycle Bin window shows beside the bin.
#[derive(Component)]
pub(crate) struct ItemCompanionBox;

#[derive(Component)]
pub(crate) struct CompanionRowBar;

#[derive(Component)]
pub(crate) struct CompanionRowTag(usize);

#[derive(Component)]
pub(crate) struct CompanionIcon(usize);

#[derive(Component)]
pub(crate) struct CompanionBadge(usize);

#[derive(Component)]
pub(crate) struct CompanionLabel(usize);

/// Which list the item window is showing. Inventory is the full main-menu bag
/// browser (tabs + options + per-item submenu on select); Usable is the action
/// ring's cross-container "Items" list (no tabs, no options, use-on-select);
/// Treasure is the party's treasure pool (Option box, Cast Lot / Pass submenu).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ItemScreenMode {
    Inventory,
    Usable,
    Treasure,
}

/// Levels that stack on top of the list while the reference keeps it on screen.
pub fn is_item_submenu(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::ItemAction { .. }
            | MenuKind::ItemDropConfirm { .. }
            | MenuKind::ItemDropQuestion { .. }
            | MenuKind::ItemRetrieve { .. }
            | MenuKind::TreasureAction { .. }
    )
}

/// The Items/UsableItems level the window renders, looking through the
/// per-item submenu levels stacked above it.
pub fn item_list_level(stack: &MenuStack) -> Option<&MenuLevel> {
    stack
        .levels
        .iter()
        .rev()
        .find(|l| !is_item_submenu(l.kind))
        .filter(|l| {
            matches!(
                l.kind,
                MenuKind::Items | MenuKind::UsableItems | MenuKind::TreasurePool
            )
        })
}

pub(crate) fn item_screen_mode(mode: &InputMode) -> Option<ItemScreenMode> {
    let InputMode::Menu(stack) = mode.menu_presentation() else {
        return None;
    };
    match item_list_level(stack)?.kind {
        MenuKind::Items => Some(ItemScreenMode::Inventory),
        MenuKind::UsableItems => Some(ItemScreenMode::Usable),
        MenuKind::TreasurePool => Some(ItemScreenMode::Treasure),
        _ => None,
    }
}

pub fn items_open(mode: &InputMode) -> bool {
    item_screen_mode(mode).is_some()
}

fn submenu_open(mode: &InputMode) -> bool {
    match mode.menu_presentation() {
        InputMode::Menu(stack) => stack.current().is_some_and(|l| is_item_submenu(l.kind)),
        _ => false,
    }
}

fn items_cursor(mode: &InputMode) -> usize {
    match mode.menu_presentation() {
        InputMode::Menu(stack) => item_list_level(stack).map(|l| l.cursor).unwrap_or(0),
        _ => 0,
    }
}

/// The page start and cursor after the list changed to `total` rows. The
/// cursor stays on a row. When the page must move up to stay full, a cursor
/// on that page keeps its drawn row. The reference did this when a Potion
/// use removed a row near the end (docs/items-window-observations.md).
pub fn reconciled_list_cursor(
    start: usize,
    cursor: usize,
    total: usize,
    rows: usize,
) -> (usize, usize) {
    let last = total.saturating_sub(1);
    let max_start = total.saturating_sub(rows);
    if start > max_start && cursor >= start {
        return (max_start, (max_start + (cursor - start)).min(last));
    }
    (start.min(max_start), cursor.min(last))
}

/// The space the window keeps between its list and the dock row under it.
const WINDOW_ROW_GAP_PX: f32 = 6.0;
/// The list box's height around its rows: its border and padding.
const LIST_CHROME_PX: f32 = 10.0;
const _: () = assert!(FLOOR_GAP_PT == super::BOTTOM_LEFT_ROW_GAP_PX + WINDOW_ROW_GAP_PX);

/// The list and the item card share the left column with the chat log. The list
/// grows down from the top and the card stands on the log, so in a short window
/// the list draws fewer rows. A card too tall to leave room for one row is cut
/// at its foot.
fn fit_item_list_rows(
    mode: Res<InputMode>,
    logs: Query<(&ComputedNode, &UiGlobalTransform), With<crate::hud::BottomLeftStack>>,
    boxes: Query<(&ComputedNode, &UiGlobalTransform), With<ItemListBox>>,
    mut cards: Query<(&mut Node, &ComputedNode), With<ItemDetailCard>>,
    mut viewport: ResMut<ItemListViewport>,
    mut rows: Query<(&mut Node, AnyOf<(&ItemListRow, &CompanionRowTag)>), Without<ItemDetailCard>>,
) {
    if item_screen_mode(&mode).is_none() {
        return;
    }
    let (Ok((log, log_at)), Ok((list, list_at))) = (logs.single(), boxes.single()) else {
        return;
    };
    if list.size().y <= 0.0 {
        return;
    }
    let list_top = top_of(list, list_at);
    let floor = top_of(log, log_at) - FLOOR_GAP_PT;
    let mut card = cards.single_mut().ok();
    let drawn = card.as_ref().map_or(0.0, |(_, computed)| {
        computed.size().y * computed.inverse_scale_factor()
    });
    let fit = fit_rows(
        list_top,
        floor,
        drawn,
        LIST_CHROME_PX,
        list_view::ROW_HEIGHT_PX,
        list_view::LIST_ROWS,
    );
    if let Some((node, _)) = card.as_mut() {
        cap_card(node, drawn, fit.card_room);
    }
    let visible = fit.rows;
    let want = (visible < list_view::LIST_ROWS).then_some(visible);
    if viewport.1 != want {
        viewport.1 = want;
    }
    for (mut node, (row, companion)) in &mut rows {
        let Some(index) = row.map(|row| row.0).or(companion.map(|row| row.0)) else {
            continue;
        };
        set_display(&mut node, index < visible);
    }
}

/// Keeps the item list cursor on a row when rows leave the list, such as a
/// used-up stack.
pub(crate) fn reconcile_item_list_cursor(
    mut mode: ResMut<InputMode>,
    state: Res<SceneState>,
    sort: Res<SortOptions>,
    active_bag: Res<ItemScreenContainer>,
    mut viewport: ResMut<ItemListViewport>,
) {
    let Some(screen_mode) = item_screen_mode(&mode) else {
        return;
    };
    let total = list_rows(&state.snapshot, screen_mode, active_bag.0, &sort).len();
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let Some(level) = stack
        .levels
        .iter_mut()
        .rev()
        .find(|l| !is_item_submenu(l.kind))
    else {
        return;
    };
    let (start, cursor) =
        reconciled_list_cursor(viewport.start, level.cursor, total, viewport.visible_rows());
    if viewport.start != start {
        viewport.start = start;
    }
    if level.cursor != cursor {
        level.cursor = cursor;
        mode.set_changed();
    }
}

/// Pages the item list while its scroll grip is held.
fn drag_item_list_grip(
    mut mode: ResMut<InputMode>,
    state: Res<SceneState>,
    sort: Res<SortOptions>,
    active_bag: Res<ItemScreenContainer>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<ItemScrollThumb>>,
    mut viewport: ResMut<ItemListViewport>,
) {
    let (Some(screen_mode), Ok(thumb)) = (item_screen_mode(&mode), thumbs.single()) else {
        return;
    };
    let total = list_rows(&state.snapshot, screen_mode, active_bag.0, &sort).len();
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let Some(level) = stack
        .levels
        .last_mut()
        .filter(|level| !is_item_submenu(level.kind))
    else {
        return;
    };
    let page = viewport.visible_rows();
    if let Some((start, cursor)) = drag.page_for(thumb, viewport.start, level.cursor, total, page) {
        viewport.start = start;
        level.cursor = cursor;
        mode.set_changed();
    }
}

/// The rows the window lists for its mode: the active bag's slots (Inventory)
/// or every usable item across bags (Usable). Built here rather than read from
/// `DynamicMenu` because that resource follows the top level, which is the
/// per-item submenu while one is open.
pub(crate) fn list_rows(
    snap: &kuluu_snapshot::SceneSnapshot,
    mode: ItemScreenMode,
    bag: u8,
    sort: &SortOptions,
) -> Vec<DynamicMenuRow> {
    match mode {
        ItemScreenMode::Inventory => menu::items_window_rows(snap, bag, &sort.order),
        ItemScreenMode::Usable => menu::usable_item_rows(snap),
        ItemScreenMode::Treasure => menu::treasure_pool_rows(snap),
    }
}

fn row_item_no(rows: &[DynamicMenuRow], idx: usize) -> Option<u16> {
    rows.get(idx)?.action.item_no()
}

pub(crate) fn spawn_item_screen(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = item_ui::transparent_placeholder(&mut images);

    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ItemWindowRoot,
            Pickable::IGNORE,
            crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::LeftStack),
            Node {
                align_items: AlignItems::FlexStart,
                flex_direction: FlexDirection::Column,
                row_gap: pt(WINDOW_ROW_GAP_PX),
                display: Display::None,
                ..default()
            },
            GlobalZIndex(item_ui::WINDOW_Z),
        ))
        .with_children(|col| {
            col.spawn((
                ItemListPair,
                Pickable::IGNORE,
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexStart,
                    column_gap: pt(COMPANION_GAP_PX),
                    ..default()
                },
            ))
            .with_children(|pair| {
                spawn_list_box(pair, placeholder.clone());
                spawn_companion_box(pair, placeholder);
            });
            col.spawn((
                RetrieveDockRow,
                Pickable::IGNORE,
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexStart,
                    column_gap: pt(COMPANION_GAP_PX),
                    ..default()
                },
            ))
            .with_children(spawn_retrieve_box);
        });

    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ItemOptionsRoot,
            crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::RightMenus),
            Node {
                display: Display::None,
                // The box's heading stands above its top rule; this room keeps
                // it clear of the panels on the top row.
                margin: UiRect::top(style::space::TITLE_RULE_OFFSET.val()),
                ..default()
            },
            GlobalZIndex(item_ui::WINDOW_Z),
        ))
        .with_children(spawn_options_box);
}

/// One part of the Recycle Bin's amount selector.
#[derive(Component, Clone, Copy)]
pub(crate) struct RetrieveCount(StackCountPart);

/// The box around the Recycle Bin's amount selector, left of the item card under the bin list.
#[derive(Component)]
pub(crate) struct RetrieveBox;

/// The row under the two Recycle Bin lists that holds the amount selector and the item card.
#[derive(Component)]
pub(crate) struct RetrieveDockRow;

fn spawn_retrieve_box(row: &mut ChildSpawnerCommands) {
    let (mut node, bg, border) = menu_frame();
    node.display = Display::None;
    node.padding = UiRect::axes(pt(14.0), pt(8.0));
    node.align_items = AlignItems::Center;
    node.justify_content = JustifyContent::Center;
    row.spawn((RetrieveBox, node, bg, border, Pickable::IGNORE))
        .with_children(|boxed| stack_count::spawn(boxed, RetrieveCount));
}

/// The amount selector of the open Recycle Bin row.
fn retrieve_count(mode: &InputMode) -> Option<StackCount> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let level = stack.current()?;
    let MenuKind::ItemRetrieve { quantity, .. } = level.kind else {
        return None;
    };
    let mut count = StackCount::new(quantity);
    count.value = (level.cursor as u32 + 1).min(count.max);
    Some(count)
}

pub(crate) fn update_retrieve_count(
    mode: Res<InputMode>,
    mut boxes: Query<&mut Node, With<RetrieveBox>>,
    mut parts: Query<(
        &RetrieveCount,
        &mut Text,
        &mut TextColor,
        &mut BackgroundColor,
    )>,
) {
    let count = retrieve_count(&mode);
    for mut node in &mut boxes {
        set_display(&mut node, count.is_some());
    }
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

/// The reference docks the item card under the two lists in the Recycle Bin, right of the
/// amount selector when it is open, and elsewhere in the bottom-left stack. The card keeps one
/// entity and moves between the two parents.
pub(crate) fn dock_item_detail_card(
    mode: Res<InputMode>,
    active_bag: Option<Res<ItemScreenContainer>>,
    windows: Query<Entity, With<RetrieveDockRow>>,
    cards: Query<(Entity, &ChildOf), With<ItemDetailCard>>,
    mut home: Local<Option<Entity>>,
    mut commands: Commands,
) {
    let (Ok(window), Ok((card, parent))) = (windows.single(), cards.single()) else {
        return;
    };
    let browsing_bin = item_screen_mode(&mode).is_some_and(|screen| {
        active_bag
            .as_ref()
            .is_some_and(|bag| companion_shown(screen, bag.0))
    });
    let parent = parent.parent();
    if browsing_bin && parent != window {
        *home = Some(parent);
        commands.entity(card).insert(ChildOf(window));
    } else if !browsing_bin && parent == window {
        if let Some(home) = *home {
            commands.entity(card).insert(ChildOf(home));
        }
    }
}

/// The face, size, tracking and pitch of a description card's name and rows.
pub(crate) fn detail_text_style() -> impl Bundle {
    (
        list_view::list_row_text_style(),
        LineHeight::Px(DETAIL_LINE_PX),
    )
}

/// The name, or a run of body rows, of an item description card. Every card that
/// describes an item letters it with these parts.
pub(crate) fn detail_card_text(mark: impl Bundle) -> impl Bundle {
    (
        mark,
        Text::new(""),
        detail_text_style(),
        TextColor(theme::LIST_TEXT),
    )
}

/// A run of body rows of a description card: [`detail_card_text`] that keeps
/// each authored line on one row. Its parent must be the column that sets its
/// width.
pub(crate) fn detail_body_text(mark: impl Bundle) -> impl Bundle {
    (detail_card_text(mark), FitDetailLines)
}

/// The space an item description card keeps inside its frame.
pub(crate) fn detail_card_padding() -> UiRect {
    UiRect::axes(pt(DETAIL_INSET_X), pt(3.0))
}

/// The hidden frame of an item description card. The owner sets the direction
/// of its parts.
pub(crate) fn detail_card_frame() -> (Node, BackgroundColor, (BorderColor, chrome::PanelChrome)) {
    let (mut node, fill, border) = menu_frame();
    node.width = pt(DETAIL_WIDTH_PX);
    node.min_height = pt(56.0);
    node.padding = detail_card_padding();
    node.row_gap = pt(0.0);
    node.display = Display::None;
    (node, fill, border)
}

/// The box of a card's icon plate.
#[derive(Component)]
pub(crate) struct DetailIconPlate;

/// On a card's icon: while true, the plate stays as an empty item slot with no
/// art.
#[derive(Component, Default, PartialEq, Eq)]
pub(crate) struct KeptEmptyPlate(pub(crate) bool);

/// Adds [`hide_empty_detail_plates`]. Each window with a card adds it through
/// [`add_detail_icon_plates`].
struct DetailIconPlatePlugin;

impl Plugin for DetailIconPlatePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            hide_empty_detail_plates.before(bevy::ui::UiSystems::Content),
        );
    }
}

/// Adds [`DetailIconPlatePlugin`] unless another window already did, and the
/// line fit that every such card takes.
pub(crate) fn add_detail_icon_plates(app: &mut App) {
    add_detail_line_fit(app);
    if !app.is_plugin_added::<DetailIconPlatePlugin>() {
        app.add_plugins(DetailIconPlatePlugin);
    }
}

/// Hides each plate whose icon shows no art, unless its [`KeptEmptyPlate`] asks
/// for the empty slot. The reference draws an empty card while no item is
/// focused (docs/storage-access-observations.json).
fn hide_empty_detail_plates(
    mut plates: Query<(Entity, &mut Node), With<DetailIconPlate>>,
    children: Query<&Children>,
    icons: Query<(&Node, &ImageNode, Option<&KeptEmptyPlate>), Without<DetailIconPlate>>,
) {
    for (plate, mut node) in &mut plates {
        let shown = children.iter_descendants(plate).any(|child| {
            icons.get(child).is_ok_and(|(icon, art, kept)| {
                kept.is_some_and(|kept| kept.0)
                    || (icon.display != Display::None && art.color.alpha() > 0.0)
            })
        });
        set_display(&mut node, shown);
    }
}

/// The card's item icon on its slot plate, level with the card text. `icon`
/// carries the `ImageNode`.
pub(crate) fn spawn_detail_icon(parent: &mut ChildSpawnerCommands, icon: impl Bundle) {
    parent
        .spawn((
            DetailIconPlate,
            Node {
                margin: UiRect::top(pt(8.0)),
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .with_children(|slot| {
            list_view::spawn_item_plate(slot, pt(DETAIL_ICON_PX), icon);
        });
}

/// Lays `card` out as an icon plate with a text column beside it, as the
/// reference card under an item list does. `lines` fills the column.
pub(crate) fn spawn_detail_columns(
    card: &mut ChildSpawnerCommands,
    icon: impl Bundle,
    lines: impl FnOnce(&mut ChildSpawnerCommands),
) {
    spawn_detail_icon(card, icon);
    card.spawn(Node {
        flex_direction: FlexDirection::Column,
        flex_grow: 1.0,
        flex_basis: pt(0.0),
        min_width: pt(0.0),
        ..default()
    })
    .with_children(lines);
}

/// The hidden frame of a card that [`spawn_detail_columns`] fills.
pub(crate) fn detail_columns_frame() -> (Node, BackgroundColor, (BorderColor, chrome::PanelChrome))
{
    let (mut node, fill, border) = detail_card_frame();
    node.flex_direction = FlexDirection::Row;
    node.column_gap = pt(DETAIL_ICON_GAP_PX);
    (node, fill, border)
}

/// Spawned inside the bottom-left stack's compass column so the card sits
/// where the reference docks it: above the chat log, in the compass/clock slot.
pub fn spawn_item_detail_card_as_child(col: &mut ChildSpawnerCommands, placeholder: Handle<Image>) {
    let (mut n, bg, bd) = detail_card_frame();
    n.max_width = Val::Percent(100.0);
    // Offset the card toward the log without changing its parent's intrinsic height.
    n.top = pt(2.0);
    col.spawn((ItemDetailCard, CoversCompassClock, n, bg, bd))
        .with_children(|p| {
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: pt(DETAIL_ICON_GAP_PX),
                flex_grow: 1.0,
                min_width: pt(0.0),
                ..default()
            })
            .with_children(|h| {
                spawn_detail_icon(h, (ItemIcon(IconSlot::Detail), ImageNode::new(placeholder)));
                h.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    flex_basis: pt(0.0),
                    min_width: pt(0.0),
                    ..default()
                })
                .with_children(|c| {
                    spawn_title_row(c, TitleInset::CARD, ItemDetailBadges, |title| {
                        title
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                height: pt(DETAIL_LINE_PX),
                                overflow: Overflow::clip(),
                                ..default()
                            })
                            .with_children(|clip| {
                                clip.spawn((
                                    detail_card_text(ItemText(ItemRole::DetailName)),
                                    FitDetailTitle,
                                    TextLayout::no_wrap(),
                                ));
                            });
                    });
                    for i in 0..style::DETAIL_ROWS {
                        c.spawn((
                            detail_body_text(ItemText(ItemRole::DetailRow(i))),
                            TintedText::default(),
                            Node {
                                min_width: pt(0.0),
                                display: Display::None,
                                ..default()
                            },
                        ));
                    }
                });
            });
            // The arrow stands over the last row, so this row adds no height to the card.
            p.spawn((
                ItemDetailContinue,
                Node {
                    align_self: AlignSelf::FlexEnd,
                    margin: UiRect {
                        top: pt(CONTINUE_LIFT_PX - DETAIL_LINE_PX),
                        bottom: pt(-CONTINUE_LIFT_PX),
                        ..default()
                    },
                    display: Display::None,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|mark| {
                mark.spawn((
                    Text::new(crate::hud::chat_panel::PROMPT_MARKER),
                    text_font(DETAIL_FONT_PX),
                    LineHeight::Px(DETAIL_LINE_PX),
                    TextColor(theme::TEXT),
                    Pickable::IGNORE,
                ));
            });
        });
}

/// The inventory list beside the Recycle Bin (g5 rb8c.png). It has no cursor
/// or scrollbar: the bin list owns the cursor and the window moves items
/// from bin to inventory.
fn spawn_companion_box(pair: &mut ChildSpawnerCommands, placeholder: Handle<Image>) {
    let (mut n, bg, bd) = list_view::list_box_frame();
    n.width = pt(LIST_WIDTH_PX);
    n.display = Display::None;
    pair.spawn((ItemCompanionBox, Pickable::IGNORE, n, bg, bd))
        .with_children(|list| {
            for i in 0..ITEM_LIST_ROWS {
                list_view::spawn_compact_item_row(
                    list,
                    placeholder.clone(),
                    CompanionRowTag(i),
                    CompanionRowBar,
                    CompanionIcon(i),
                    CompanionBadge(i),
                    CompanionLabel(i),
                );
            }
        });
}

/// The frame of the item list window.
#[derive(Component)]
struct ItemListBox;

/// Counts overlay the compact icons without contributing to row layout.
fn spawn_list_box(col: &mut ChildSpawnerCommands, placeholder: Handle<Image>) {
    let (mut n, bg, bd) = menu_frame();
    n.width = pt(LIST_WIDTH_PX);
    n.max_width = Val::Percent(100.0);
    n.padding = UiRect {
        left: pt(2.0),
        right: pt(2.0),
        top: pt(3.0),
        bottom: pt(5.0),
    };
    n.flex_direction = FlexDirection::Row;
    n.column_gap = pt(4.0);
    col.spawn((ItemListBox, WindowPane::ItemList, n, bg, bd))
        .with_children(|p| {
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                min_width: pt(0.0),
                row_gap: pt(0.0),
                ..default()
            })
            .with_children(|list| {
                // The reference draws all ten rows, empty slots included.
                for i in 0..ITEM_LIST_ROWS {
                    // A zero-height node at the row's top edge. A window that opens
                    // beside a row hangs from it, because the row clips overflow.
                    list.spawn((
                        ItemRowAnchor(i),
                        Pickable::IGNORE,
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::ZERO,
                            flex_shrink: 0.0,
                            ..default()
                        },
                    ));
                    list_view::spawn_compact_item_row(
                        list,
                        placeholder.clone(),
                        ItemListRow(i),
                        ItemRowBar(i),
                        ItemIcon(IconSlot::ListRow(i)),
                        ItemText(ItemRole::ListBadge(i)),
                        ItemText(ItemRole::ListRowText(i)),
                    );
                }
            });
            p.spawn(list_view::scrollbar_dock()).with_children(|dock| {
                list_view::spawn_scrollbar(dock, ItemScrollTrack, ItemScrollThumb);
            });
        });
}

fn spawn_options_box(root: &mut ChildSpawnerCommands) {
    let (list, node, bg, border) = menu_list::frame();
    root.spawn((
        ItemOptionsPanel,
        WindowPane::ItemOptions,
        list,
        node,
        bg,
        border,
    ))
    .with_children(|p| {
        chrome::spawn_title_row(p, |row| {
            style::spawn_title(row, ItemText(ItemRole::OptionsTitle), OPTIONS_TITLE);
        });
        p.spawn(Node {
            height: menu_list::ROW_HEIGHT.val(),
            padding: UiRect::horizontal(menu_list::FRAME_PADDING.val()),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            style::spawn_outlined(
                row,
                Node::default(),
                ItemText(ItemRole::OptionsSortLabel),
                "",
                menu_list::LABEL_SIZE,
                theme::TEXT,
            );
        });
        menu_list::spawn_slots(p, SORT_OPTIONS.len(), |row, slot| {
            row.insert(ItemOptionsAction::Sort(SORT_OPTIONS[slot]));
        });
        spawn_text(p, ItemRole::ConfirmTitle, 13.0, theme::TITLE);
        for i in 0..CONFIRM_ROWS.len() {
            p.spawn((
                ItemText(ItemRole::ConfirmRow(i)),
                ItemOptionsAction::Confirm(i),
                Button,
                Text::new(""),
                text_font(12.0),
                TextColor(theme::LIST_TEXT),
            ));
        }
    });
}

/// Room left of each Options bar.
const OPTIONS_BAR_INDENT: style::Length = style::Length::points(14.0);

/// The Auto prompt's rows; the prompt opens on No.
pub(super) const CONFIRM_ROWS: [&str; 2] = ["Yes", "No"];
pub(super) const CONFIRM_TITLE: &str = "Commands";

fn spawn_text(p: &mut ChildSpawnerCommands, role: ItemRole, size: f32, color: Color) {
    style::spawn_text(p, ItemText(role), size, color);
}

pub(crate) fn set_display(node: &mut Mut<Node>, visible: bool) {
    let want = if visible {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != want {
        node.display = want;
    }
}

pub fn option_label(id: SortOptionId) -> &'static str {
    match id {
        SortOptionId::Auto => "Auto",
        SortOptionId::Manual => "Manual",
        SortOptionId::RecycleBin => "Recycle Bin",
    }
}

/// Shows or hides the window's three surfaces: list, Options box and item
/// card. The Options box belongs to the full inventory browser only; the
/// per-item submenu takes its screen slot while open.
pub(crate) fn update_item_screen_layout(
    mode: Res<InputMode>,
    mut focus: ResMut<ItemMenuFocus>,
    state: Option<Res<SceneState>>,
    active_bag: Option<Res<ItemScreenContainer>>,
    mut root_q: Query<&mut Node, (With<ItemWindowRoot>, Without<ItemOptionsRoot>)>,
    mut options_q: Query<
        &mut Node,
        (
            With<ItemOptionsRoot>,
            Without<ItemWindowRoot>,
            Without<ItemDetailCard>,
        ),
    >,
    mut card_q: Query<
        &mut Node,
        (
            With<ItemDetailCard>,
            Without<ItemWindowRoot>,
            Without<ItemOptionsRoot>,
        ),
    >,
    mut page: ResMut<item_detail::ItemDetailPage>,
) {
    let screen_mode = item_screen_mode(&mode);
    let open = screen_mode.is_some();
    if !open {
        page.reset();
    }
    if let Ok(mut node) = root_q.single_mut() {
        set_display(&mut node, open);
    }
    if let Ok(mut node) = card_q.single_mut() {
        set_display(&mut node, open);
    }
    let bin_browsed = screen_mode.is_some_and(|screen| {
        active_bag
            .as_ref()
            .is_some_and(|bag| companion_shown(screen, bag.0))
    });
    let options_visible = matches!(
        screen_mode,
        Some(ItemScreenMode::Inventory | ItemScreenMode::Treasure)
    ) && !submenu_open(&mode)
        && !bin_browsed
        && !state
            .zip(active_bag)
            .is_some_and(|(state, bag)| unleased_locker_pane(&state.snapshot, bag.0));
    if let Ok(mut node) = options_q.single_mut() {
        set_display(&mut node, options_visible);
    }
    if !options_visible && *focus != ItemMenuFocus::List {
        focus.exit_sort();
    }
}

/// The list loses input to the menus that open on one of its rows.
fn update_item_list_input(
    mode: Res<InputMode>,
    mut lists: Query<&mut chrome::PanelChrome, With<ItemListBox>>,
) {
    for mut chrome in &mut lists {
        chrome::set_menu_input(&mut chrome, !submenu_open(&mode));
    }
}

/// The reference draws no list cursor bar while a child menu has input, while
/// the Options box does, or while a chat line is up over the window.
fn list_bar_shown(focus: ItemMenuFocus, mode: &InputMode) -> bool {
    matches!(focus, ItemMenuFocus::List | ItemMenuFocus::Move { .. })
        && !submenu_open(mode)
        && !mode.items_or_status_under_chat()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_item_screen(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    sort: Res<SortOptions>,
    hints: Option<Res<InputHints>>,
    mut active_bag: ResMut<ItemScreenContainer>,
    focus: Res<ItemMenuFocus>,
    mut viewport: ResMut<ItemListViewport>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut presentation: ItemScreenPresentationParts,
    mut text_q: Query<
        (
            &ItemText,
            &mut Text,
            Option<&mut TintedText>,
            &mut TextColor,
            &mut Node,
            &mut TextLayout,
        ),
        Without<ItemIcon>,
    >,
    mut icon_q: Query<(&ItemIcon, &mut Node, &mut ImageNode), Without<ItemText>>,
) {
    let Some(screen_mode) = item_screen_mode(&mode) else {
        return;
    };

    if let Ok((mut list, mut node)) = presentation.options_panel.single_mut() {
        menu_list::present(&mut node, &mut list, options(screen_mode, *focus, &mode));
    }

    let snap = &state.snapshot;

    // Leaving the Mog House (or losing a bag) snaps the view back to the
    // inventory rather than showing a pane the window no longer offers.
    if !items_window_shows(snap, active_bag.0) && !locker_opened_without_lease(snap, active_bag.0) {
        active_bag.0 = ffxi_proto::map::container::LOC_INVENTORY;
    }

    let mut rows = list_rows(snap, screen_mode, active_bag.0, &sort);
    // These lists name items by their DAT menu name ("Adventurer Cpn.", "Hare Meat").
    if matches!(
        screen_mode,
        ItemScreenMode::Inventory | ItemScreenMode::Treasure | ItemScreenMode::Usable
    ) {
        let table = icon_cache.table(&dat_root);
        for row in &mut rows {
            if let Some(item_no) = row.action.item_no() {
                row.label = crate::hud::item_meta::ItemDisplayName::list(table.as_deref(), item_no);
            }
        }
    }
    let total = rows.len();
    let cursor = items_cursor(&mode);
    let page_rows = viewport.visible_rows();
    viewport.follow_rows(cursor, total, page_rows);
    let start = viewport.start;

    let now_vana = crate::hud::item_meta::now_vana_ts();
    let slots: Vec<Option<&kuluu_snapshot::InventoryItem>> = rows
        .iter()
        .map(|row| {
            row.action.item_slot().and_then(|(container, index)| {
                crate::hud::item_meta::find_slot(snap, container, index)
            })
        })
        .collect();
    let items_window = screen_mode == ItemScreenMode::Inventory;
    let dim: Vec<bool> = slots
        .iter()
        .map(|slot| slot.is_some_and(|it| item_ui::item_row_dim(items_window, it, snap, now_vana)))
        .collect();
    let equipped: Vec<bool> = slots
        .iter()
        .map(|slot| slot.is_some_and(|it| item_ui::is_equipped(it, snap)))
        .collect();
    // The cursor row stays white in the reference. Only the drawn page reads the item DAT;
    // the pool and other lists keep plain names.
    let usable: Vec<bool> = rows
        .iter()
        .enumerate()
        .map(|(idx, row)| {
            screen_mode == ItemScreenMode::Inventory
                && idx != cursor
                && (start..start + page_rows).contains(&idx)
                && item_ui::focus_flags(row.action.item_no(), &dat_root, &mut icon_cache)
                    & ffxi_dat::item_dat::ITEM_FLAG_USABLE
                    != 0
        })
        .collect();
    // A slot the player has cast lots on draws its name orange.
    let lotted: Vec<bool> = rows
        .iter()
        .map(|row| match row.action {
            menu::DynamicMenuAction::TreasureSlot { slot, .. } => snap
                .treasure_pool
                .iter()
                .any(|s| s.slot == slot && s.own_entry == kuluu_snapshot::TreasureEntry::Lotted),
            _ => false,
        })
        .collect();
    let count_labels: Vec<Option<String>> = slots
        .iter()
        .map(|slot| slot.and_then(|it| stack_count_label(it.item_no, it.quantity)))
        .collect();

    let focused_item = row_item_no(&rows, cursor);
    let focused_slot = rows.get(cursor).and_then(|r| r.action.item_slot());
    let (detail_name, card, _) = item_ui::focus_card(
        focused_item,
        item_ui::ItemInstance::from_slot(focused_slot),
        snap,
        &dat_root,
        &mut icon_cache,
    );
    let focused_instance = focused_slot
        .zip(focused_item)
        .map(|((container, index), item_no)| (container, index, item_no));
    let instance = item_ui::instance_detail(snap, focused_instance, &dat_root, &mut icon_cache);
    let card_page = card.instance_page(
        &mut presentation.page,
        focused_instance,
        style::DETAIL_ROWS,
        instance,
    );
    let has_second_page = card_page.continues;
    let detail_rows = card_page.rows_under_arrow();
    for mut node in &mut presentation.continuation {
        set_display(&mut node, has_second_page);
    }
    let badge_input = item_ui::with_slot(
        item_ui::badge_input(focused_item, &dat_root, &mut icon_cache),
        focused_slot,
        snap,
    );
    for mut badges in &mut presentation.badges {
        if badges.input != badge_input {
            badges.input = badge_input;
        }
    }
    let sort_label = options_key_line(&hints.as_deref().copied().unwrap_or_default(), screen_mode);

    // The reference marks the row an amount is being set for by its orange
    // name.
    let amount_row = retrieve_count(&mode).map(|_| cursor);
    let list_focused = list_bar_shown(*focus, &mode);
    for (bar, mut visibility) in presentation.bars.iter_mut() {
        let want = if list_focused && start + bar.0 == cursor && cursor < total {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }

    for (tag, mut text, mut ti, mut color, mut node, mut layout) in text_q.iter_mut() {
        let value = role_value(
            tag.0,
            &rows,
            &count_labels,
            cursor,
            start,
            &detail_name,
            &detail_rows,
            &sort_label,
            &focus,
            &dim,
            &equipped,
            &usable,
            &lotted,
            screen_mode,
        );
        // The reference lists nothing, not even a placeholder, in the refused Locker pane.
        let refused_empty = refused_locker_lists_nothing(snap, active_bag.0, total);
        set_display(&mut node, value.visible && !refused_empty);
        if value.visible {
            write_game_text(&mut text, ti.as_mut(), value.text);
        }
        if let ItemRole::DetailRow(i) = tag.0 {
            let right = card_page.right_aligns(i);
            let (linebreak, align) = card_page.row_layout(i);
            let justify = if right && linebreak != bevy::text::LineBreak::NoWrap {
                Justify::Right
            } else {
                Justify::Left
            };
            if layout.justify != justify {
                layout.justify = justify;
            }
            if layout.linebreak != linebreak {
                layout.linebreak = linebreak;
            }
            if node.align_self != align {
                node.align_self = align;
            }
            let space = if right && has_second_page {
                Val::Em(1.0)
            } else {
                Val::ZERO
            };
            if node.padding.right != space {
                node.padding.right = space;
            }
        }
        let line_color = match tag.0 {
            ItemRole::DetailRow(i) => card_page.row_color(i).unwrap_or(value.color),
            ItemRole::ListRowText(i) if amount_row == Some(start + i) => PICKED,
            _ => value.color,
        };
        if color.0 != line_color {
            color.0 = line_color;
        }
    }

    for (icon, mut node, mut image) in icon_q.iter_mut() {
        let item = match icon.0 {
            IconSlot::ListRow(i) => {
                let list_idx = start + i;
                (list_idx < total)
                    .then(|| row_item_no(&rows, list_idx))
                    .flatten()
            }
            IconSlot::Detail => focused_item,
        };
        let handle = item.and_then(|n| icon_cache.ensure(n, &dat_root, &mut images));
        match handle {
            Some(h) => {
                if image.image != h {
                    image.image = h;
                }
                // The list's slot owns the icon's RGB (list_view::ListCursorPlugin).
                if image.color.alpha() != 1.0 {
                    image.color.set_alpha(1.0);
                }
                set_display(&mut node, true);
            }
            None => set_display(&mut node, false),
        }
    }
}

/// The Options box's key hint, one line: "+ :Sort", or "+ :Spoils Options" in
/// the pool window.
fn options_key_line(hints: &InputHints, mode: ItemScreenMode) -> String {
    let pane_label = match mode {
        ItemScreenMode::Treasure => TREASURE_OPTIONS_LABEL,
        _ => OPTIONS_SORT_LABEL,
    };
    hints.window_line(" :", pane_label)
}

/// Whether the window shows the inventory list beside the active bag: only in
/// the Recycle Bin, where items move to the inventory.
pub(crate) fn companion_shown(mode: ItemScreenMode, bag: u8) -> bool {
    mode == ItemScreenMode::Inventory && bag == ffxi_proto::map::container::LOC_RECYCLEBIN
}

/// One button of the Options box.
fn options_button(label: &str) -> MenuListRow {
    MenuListRow {
        indent: Some(OPTIONS_BAR_INDENT),
        ..MenuListRow::pill(label)
    }
}

fn options_menu_list(screen_mode: ItemScreenMode, focus: ItemMenuFocus) -> Option<MenuList> {
    match screen_mode {
        ItemScreenMode::Inventory => {
            let rows = SORT_OPTIONS
                .iter()
                .map(|&id| options_button(option_label(id)))
                .collect();
            let cursor = focus
                .sort_selection()
                .and_then(|selected| SORT_OPTIONS.iter().position(|&id| id == selected));
            Some(MenuList {
                rows,
                cursor,
                focused: focus.sort_focused(),
                ..default()
            })
        }
        ItemScreenMode::Usable => None,
        ItemScreenMode::Treasure => Some(MenuList {
            rows: vec![options_button(TREASURE_DONE)],
            cursor: (focus == ItemMenuFocus::PoolDone).then_some(0),
            focused: focus == ItemMenuFocus::PoolDone,
            ..default()
        }),
    }
}

/// [`options_menu_list`] as drawn: under a chat line it has no pointer.
fn options(
    screen_mode: ItemScreenMode,
    focus: ItemMenuFocus,
    mode: &InputMode,
) -> Option<MenuList> {
    let mut options = options_menu_list(screen_mode, focus)?;
    options.focused &= !mode.items_or_status_under_chat();
    Some(options)
}

/// The list parts the Recycle Bin's inventory column fills.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct CompanionParts<'w, 's> {
    boxes: Query<'w, 's, &'static mut Node, (With<ItemCompanionBox>, Without<CompanionIcon>)>,
    labels: Query<
        'w,
        's,
        (
            &'static CompanionLabel,
            &'static mut Text,
            &'static mut Node,
        ),
        (
            Without<CompanionIcon>,
            Without<ItemCompanionBox>,
            Without<CompanionBadge>,
        ),
    >,
    badges: Query<
        'w,
        's,
        (
            &'static CompanionBadge,
            &'static mut Text,
            &'static mut Node,
        ),
        (
            Without<CompanionIcon>,
            Without<ItemCompanionBox>,
            Without<CompanionLabel>,
        ),
    >,
    icons: Query<
        'w,
        's,
        (
            &'static CompanionIcon,
            &'static mut Node,
            &'static mut ImageNode,
        ),
        (
            Without<ItemCompanionBox>,
            Without<CompanionLabel>,
            Without<CompanionBadge>,
        ),
    >,
}

/// The item art the Recycle Bin's inventory column loads names and icons from.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct CompanionArt<'w> {
    dat_root: Res<'w, ItemDatRoot>,
    icon_cache: ResMut<'w, ItemIconCache>,
    images: ResMut<'w, Assets<Image>>,
}

/// Fills the inventory list beside the Recycle Bin from the first page of the
/// inventory in the shown order.
pub(crate) fn update_item_companion(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    sort: Res<SortOptions>,
    active_bag: Res<ItemScreenContainer>,
    mut art: CompanionArt,
    mut parts: CompanionParts,
) {
    let CompanionArt {
        dat_root,
        icon_cache,
        images,
    } = &mut art;
    let dat_root: &ItemDatRoot = dat_root;
    let CompanionParts {
        boxes,
        labels,
        badges,
        icons,
    } = &mut parts;
    let Some(screen_mode) = item_screen_mode(&mode) else {
        return;
    };
    let shown = companion_shown(screen_mode, active_bag.0);
    if let Ok(mut node) = boxes.single_mut() {
        set_display(&mut node, shown);
    }
    if !shown {
        return;
    }
    let snap = &state.snapshot;
    let mut rows =
        menu::inventory_rows(snap, ffxi_proto::map::container::LOC_INVENTORY, &sort.order);
    rows.truncate(ITEM_LIST_ROWS);
    if let Some(table) = icon_cache.table(dat_root) {
        for row in &mut rows {
            let name = row
                .action
                .item_no()
                .and_then(|n| table.lookup(n))
                .map(|s| s.name);
            if let Some(name) = name.filter(|n| !n.is_empty()) {
                row.label = name;
            }
        }
    }
    let slot_of = |row: &DynamicMenuRow| {
        row.action
            .item_slot()
            .and_then(|(container, index)| crate::hud::item_meta::find_slot(snap, container, index))
    };
    for (tag, mut text, mut node) in labels.iter_mut() {
        let label = rows.get(tag.0).map(|r| r.label.as_str());
        set_display(&mut node, label.is_some());
        if let Some(label) = label {
            if **text != label {
                **text = label.to_string();
            }
        }
    }
    for (tag, mut text, mut node) in badges.iter_mut() {
        let count = rows
            .get(tag.0)
            .and_then(slot_of)
            .and_then(|it| stack_count_label(it.item_no, it.quantity));
        set_display(&mut node, count.is_some());
        if let Some(count) = count {
            if **text != count {
                **text = count;
            }
        }
    }
    for (tag, mut node, mut image) in icons.iter_mut() {
        let handle = rows
            .get(tag.0)
            .and_then(|r| r.action.item_no())
            .and_then(|n| icon_cache.ensure(n, dat_root, images));
        match handle {
            Some(h) => {
                if image.image != h {
                    image.image = h;
                }
                if image.color.alpha() != 1.0 {
                    image.color.set_alpha(1.0);
                }
                set_display(&mut node, true);
            }
            None => set_display(&mut node, false),
        }
    }
}

/// The list's scrollbar: thumb top/height are the viewport's share of the list.
pub(crate) fn update_item_scrollbar(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    sort: Res<SortOptions>,
    active_bag: Res<ItemScreenContainer>,
    viewport: Res<ItemListViewport>,
    mut track_q: Query<&mut Node, (With<ItemScrollTrack>, Without<ItemScrollThumb>)>,
    mut thumb_q: Query<&mut Node, (With<ItemScrollThumb>, Without<ItemScrollTrack>)>,
) {
    let Some(screen_mode) = item_screen_mode(&mode) else {
        return;
    };
    let total = list_rows(&state.snapshot, screen_mode, active_bag.0, &sort).len();
    if let (Ok(mut track), Ok(mut thumb)) = (track_q.single_mut(), thumb_q.single_mut()) {
        let page = viewport.visible_rows();
        list_view::apply_scrollbar_page(&mut track, &mut thumb, viewport.start, total, page);
    }
}

struct RoleValue {
    text: String,
    color: Color,
    visible: bool,
}

fn hidden() -> RoleValue {
    RoleValue {
        text: String::new(),
        color: theme::TEXT,
        visible: false,
    }
}

fn plain(text: String, color: Color) -> RoleValue {
    RoleValue {
        text,
        color,
        visible: true,
    }
}

pub(crate) fn stack_count_label(item_no: u16, quantity: u32) -> Option<String> {
    (quantity > 1 || (quantity == 1 && ffxi_vocab::item_flags::stack_size(item_no) > 1))
        .then(|| quantity.to_string())
}

#[allow(clippy::too_many_arguments)]
fn role_value(
    role: ItemRole,
    rows: &[DynamicMenuRow],
    count_labels: &[Option<String>],
    cursor: usize,
    start: usize,
    detail_name: &str,
    detail_rows: &[String],
    sort_label: &str,
    focus: &ItemMenuFocus,
    dim: &[bool],
    equipped: &[bool],
    usable: &[bool],
    lotted: &[bool],
    screen_mode: ItemScreenMode,
) -> RoleValue {
    let total = rows.len();
    let treasure = screen_mode == ItemScreenMode::Treasure;
    match role {
        ItemRole::ListRowText(i) => {
            let list_idx = start + i;
            if total == 0 {
                return if i == 0 && !treasure {
                    plain("(inventory empty)".to_string(), theme::MUTED)
                } else {
                    hidden()
                };
            }
            match rows.get(list_idx) {
                Some(entry) => {
                    let picked = match *focus {
                        ItemMenuFocus::Move { picked: Some(slot) } => {
                            menu::item_row_slot(entry) == Some(slot)
                        }
                        _ => false,
                    };
                    // The row bar marks the cursor; text keeps its colour, and
                    // worn rows stay green.
                    let worn = equipped.get(list_idx) == Some(&true);
                    let color = if picked || lotted.get(list_idx) == Some(&true) {
                        PICKED
                    } else if !worn && menu::is_temporary_row(entry) {
                        item_ui::TEMPORARY
                    } else {
                        item_ui::item_name_color(
                            worn,
                            usable.get(list_idx) == Some(&true),
                            dim.get(list_idx) == Some(&true),
                            theme::LIST_TEXT,
                        )
                    };
                    plain(entry.label.clone(), color)
                }
                None => hidden(),
            }
        }
        ItemRole::ListBadge(i) => {
            let list_idx = start + i;
            match count_labels.get(list_idx).and_then(Option::as_ref) {
                Some(label) if list_idx < total => plain(label.clone(), theme::TEXT),
                _ => hidden(),
            }
        }
        ItemRole::DetailName => plain(
            detail_name.to_string(),
            item_ui::item_name_color(
                equipped.get(cursor) == Some(&true),
                false,
                false,
                theme::LIST_TEXT,
            ),
        ),
        ItemRole::DetailRow(i) => match detail_rows.get(i) {
            Some(line) => plain(line.clone(), theme::LIST_TEXT),
            None => hidden(),
        },
        ItemRole::OptionsTitle if treasure => {
            plain(TREASURE_OPTIONS_TITLE.to_string(), theme::TITLE)
        }
        ItemRole::OptionsSortLabel if treasure => plain(sort_label.to_string(), theme::MUTED),
        ItemRole::ConfirmTitle | ItemRole::ConfirmRow(_) if treasure => hidden(),
        ItemRole::OptionsTitle => plain(OPTIONS_TITLE.to_string(), theme::TITLE),
        ItemRole::OptionsSortLabel => plain(sort_label.to_string(), theme::MUTED),
        ItemRole::ConfirmTitle => match *focus {
            ItemMenuFocus::SortConfirm { .. } => plain(CONFIRM_TITLE.to_string(), theme::TITLE),
            _ => hidden(),
        },
        ItemRole::ConfirmRow(i) => match (*focus, CONFIRM_ROWS.get(i)) {
            (ItemMenuFocus::SortConfirm { yes }, Some(label)) => {
                let is_cursor = (i == 0) == yes;
                let color = if is_cursor {
                    theme::CURSOR
                } else {
                    theme::LIST_TEXT
                };
                plain(format!("{}{label}", cursor_prefix(is_cursor)), color)
            }
            _ => hidden(),
        },
    }
}

/// Pointer movement transfers pane focus; layout-driven hover changes cannot override the keyboard.
pub(crate) fn item_row_mouse_hover_system(
    mut mode: ResMut<InputMode>,
    viewport: Res<ItemListViewport>,
    state: Res<SceneState>,
    sort: Res<SortOptions>,
    active_bag: Res<ItemScreenContainer>,
    mut focus: ResMut<ItemMenuFocus>,
    mut hover: ListHover,
    rows: Query<(Entity, &Hovered, &ItemListRow)>,
    cues: Option<ResMut<Messages<MenuCue>>>,
) {
    let pointed = hover.take(rows.iter().map(|(row, hovered, _)| (row, hovered.0)));
    let Some((_, _, row)) = pointed.and_then(|row| rows.get(row).ok()) else {
        return;
    };
    let Some(screen_mode) = item_screen_mode(&mode) else {
        return;
    };
    if submenu_open(&mode) {
        return;
    }
    let total = list_rows(&state.snapshot, screen_mode, active_bag.0, &sort).len();
    let start = viewport.start;
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let Some(level) = stack.current_mut() else {
        return;
    };
    let list_idx = start + row.0;
    if list_idx < total {
        if focus.beside_list() {
            focus.exit_sort();
            sound_pane_switch(cues);
        }
        if level.cursor != list_idx {
            level.cursor = list_idx;
        }
    }
}

/// Using an item waits for the release. The reference only moves the cursor to a pressed row,
/// and a press that drags off the row onto the open world does nothing.
pub(crate) fn item_row_mouse_click_system(
    mode: Res<InputMode>,
    viewport: Res<ItemListViewport>,
    state: Res<SceneState>,
    sort: Res<SortOptions>,
    focus: Res<ItemMenuFocus>,
    active_bag: Res<ItemScreenContainer>,
    rows: Query<&ItemListRow>,
    mut out: MessageWriter<MenuRowActivated>,
    mut clicks: MessageReader<PointerClick>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = super::primary_clicked_rows(&mut clicks, &rows, &parents);
    if !matches!(*mode, InputMode::Menu(_)) {
        return;
    }
    let Some(screen_mode) = item_screen_mode(&mode) else {
        return;
    };
    // Picking an item in Manual move mode is unobserved; do not open its menu.
    if submenu_open(&mode) || matches!(*focus, ItemMenuFocus::Move { .. }) {
        return;
    }
    let total = list_rows(&state.snapshot, screen_mode, active_bag.0, &sort).len();
    let start = viewport.start;
    for row in pressed_rows {
        let list_idx = start + row.0;
        if list_idx < total {
            out.write(MenuRowActivated {
                slot: list_idx,
                provider: None,
            });
        }
    }
}

/// The pointer moves the keys to another pane with the sound of the window key
/// (docs/charts/input-window-pointer.md#windows-with-panes).
fn sound_pane_switch(cues: Option<ResMut<Messages<MenuCue>>>) {
    if let Some(mut cues) = cues {
        cues.write(MenuCue::Switch);
    }
}

pub(crate) fn sort_option_mouse_system(
    mut mode: ResMut<InputMode>,
    state: Res<SceneState>,
    mut sort: ResMut<SortOptions>,
    mut focus: ResMut<ItemMenuFocus>,
    mut active_bag: ResMut<ItemScreenContainer>,
    mut sort_req: MessageWriter<item_detail::InventorySortRequested>,
    mut hover: ListHover,
    rows: Query<(Entity, &Hovered, &ItemOptionsAction)>,
    targets: Query<&ItemOptionsAction>,
    mut releases: MessageReader<PointerRelease>,
    parents: Query<&ChildOf>,
    cues: Option<ResMut<Messages<MenuCue>>>,
) {
    let pointed = hover.take(rows.iter().map(|(row, hovered, _)| (row, hovered.0)));
    let pressed_rows = super::primary_released_rows(&mut releases, &targets, &parents);
    if !matches!(*mode, InputMode::Menu(_)) {
        return;
    }
    // The pool window's Done button takes a slot of the same box and has no action.
    if item_screen_mode(&mode) != Some(ItemScreenMode::Inventory) || submenu_open(&mode) {
        return;
    }
    // The open Auto prompt keeps the pointer off the option rows.
    let prompt_open = matches!(*focus, ItemMenuFocus::SortConfirm { .. });
    if let Some((_, _, ItemOptionsAction::Sort(id))) = pointed.and_then(|row| rows.get(row).ok()) {
        if !prompt_open {
            let from_list = !focus.beside_list();
            sort.cursor = *id;
            focus.enter_sort(*id);
            if from_list {
                sound_pane_switch(cues);
            }
        }
    }
    for action in pressed_rows {
        // Mouse activation follows the keyboard path (unobserved for the mouse).
        let key = match *action {
            ItemOptionsAction::Sort(id) if !prompt_open => {
                sort.cursor = id;
                focus.enter_sort(id);
                item_detail::SortPaneKey::Confirm
            }
            ItemOptionsAction::Confirm(i) if prompt_open => {
                *focus = ItemMenuFocus::SortConfirm { yes: i == 0 };
                item_detail::SortPaneKey::Confirm
            }
            _ => continue,
        };
        match item_detail::sort_pane_key(&mut focus, &mut sort, key) {
            Some(SortOptionId::RecycleBin) => {
                if open_recycle_bin(&state.snapshot, &mut active_bag, &mut focus) {
                    reset_list_cursor(&mut mode);
                }
            }
            Some(SortOptionId::Manual) => reset_list_cursor(&mut mode),
            Some(SortOptionId::Auto) => {
                sort_req.write(item_detail::InventorySortRequested {
                    container: ffxi_proto::map::container::LOC_INVENTORY,
                });
            }
            None => {}
        }
    }
}

fn reset_list_cursor(mode: &mut InputMode) {
    if let InputMode::Menu(stack) = mode {
        if let Some(level) = stack.current_mut() {
            level.cursor = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_items_window_stays_drawn_under_a_chat_line() {
        use super::{item_screen_mode, ItemScreenMode};
        use kuluu_render_ui::input_mode::{ChatBuffer, InputMode, MenuKind, MenuStack};

        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        let mut line = ChatBuffer::from_world();
        line.under_menu = Some(Box::new(InputMode::Menu(stack)));
        let mode = InputMode::Chat(line);
        assert_eq!(item_screen_mode(&mode), Some(ItemScreenMode::Inventory));
        assert!(crate::hud::item_detail::item_detail_open(&mode));
        assert!(!super::list_bar_shown(super::ItemMenuFocus::List, &mode));
    }

    #[test]
    fn the_refused_locker_lists_no_placeholder_row() {
        let locker = ffxi_proto::map::container::LOC_MOGLOCKER;
        let mut snap = kuluu_snapshot::SceneSnapshot {
            myroom: Some(kuluu_snapshot::MyRoom {
                model: 1,
                sub_map: 0,
            }),
            storage_access: Some(kuluu_snapshot::StorageAccessFacts {
                legacy_display_capacities: vec![30; 18],
                satchel_selectable: true,
                locker_access: false,
            }),
            ..Default::default()
        };
        assert!(refused_locker_lists_nothing(&snap, locker, 0));
        assert!(!refused_locker_lists_nothing(&snap, locker, 1));
        assert!(!refused_locker_lists_nothing(
            &snap,
            ffxi_proto::map::container::LOC_INVENTORY,
            0
        ));
        snap.myroom = None;
        assert!(!refused_locker_lists_nothing(&snap, locker, 0));
    }

    use super::*;

    #[test]
    fn stack_labels_include_single_stackable_items_only() {
        for quantity in [1, 2, 12] {
            assert_eq!(
                stack_count_label(4099, quantity),
                Some(quantity.to_string())
            );
        }
        assert_eq!(stack_count_label(4358, 1), Some("1".into()));
        assert_eq!(stack_count_label(16534, 1), None);
        assert_eq!(stack_count_label(u16::MAX, 1), None);
        assert_eq!(stack_count_label(4099, 0), None);
    }

    #[test]
    fn the_cursor_row_keeps_its_label_and_colour() {
        let row = |item_no, index| DynamicMenuRow {
            label: format!("item {item_no}"),
            action: menu::DynamicMenuAction::OpenItemAction {
                container: 0,
                index,
                item_no,
            },
        };
        let rows = [row(16534, 5), row(536, 6)];
        let value = |i, equipped: &[bool], usable: &[bool]| {
            role_value(
                ItemRole::ListRowText(i),
                &rows,
                &[None, None],
                0,
                0,
                "",
                &[],
                "",
                &ItemMenuFocus::List,
                &[false, false],
                equipped,
                usable,
                &[false, false],
                ItemScreenMode::Inventory,
            )
        };
        let cursor = value(0, &[false, false], &[false, false]);
        assert_eq!(cursor.text, "item 16534", "no cursor glyph");
        assert_eq!(cursor.color, theme::LIST_TEXT);
        assert_eq!(
            value(0, &[true, false], &[true, false]).color,
            item_ui::EQUIPPED
        );
        assert_eq!(
            value(1, &[false, false], &[false, true]).color,
            item_ui::USABLE
        );
        assert!(
            !value(2, &[false, false], &[false, false]).visible,
            "empty rows carry no text"
        );
    }

    #[test]
    fn pool_rows_turn_orange_after_a_lot_and_the_option_box_reads_spoils() {
        let rows = [
            DynamicMenuRow {
                label: "Rabbit Hide".into(),
                action: menu::DynamicMenuAction::TreasureSlot {
                    slot: 0,
                    item_no: 856,
                },
            },
            DynamicMenuRow {
                label: "Hare Meat".into(),
                action: menu::DynamicMenuAction::TreasureSlot {
                    slot: 1,
                    item_no: 4358,
                },
            },
        ];
        let value = |role, rows: &[DynamicMenuRow]| {
            role_value(
                role,
                rows,
                &[None, None],
                0,
                0,
                "",
                &[],
                "+ :Spoils Options",
                &ItemMenuFocus::List,
                &[false, false],
                &[false, false],
                &[false, false],
                &[true, false],
                ItemScreenMode::Treasure,
            )
        };
        assert_eq!(value(ItemRole::ListRowText(0), &rows).color, PICKED);
        assert_eq!(
            value(ItemRole::ListRowText(1), &rows).color,
            theme::LIST_TEXT
        );
        assert_eq!(value(ItemRole::OptionsTitle, &rows).text, "Option");
        assert!(
            !value(ItemRole::ListRowText(0), &[]).visible,
            "an empty pool draws no placeholder text"
        );
    }

    #[test]
    fn the_pool_option_box_has_one_hint_line_above_done() {
        assert_eq!(
            options_key_line(&InputHints::default(), ItemScreenMode::Treasure),
            "+ :Spoils Options"
        );
        assert_eq!(
            options_key_line(&InputHints::default(), ItemScreenMode::Inventory),
            "+ :Sort"
        );

        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(spawn_options_box);
        });
        app.update();
        let world = app.world_mut();
        let hint = world
            .query::<(&ItemText, &TextLayout)>()
            .iter(world)
            .find(|(text, _)| text.0 == ItemRole::OptionsSortLabel)
            .map(|(_, layout)| layout.linebreak)
            .expect("hint line");
        assert_eq!(hint, bevy::text::LineBreak::NoWrap, "the hint never wraps");
        let frame = world
            .query_filtered::<&Node, With<crate::hud::chrome::PanelChrome>>()
            .iter(world)
            .next()
            .expect("option frame");
        assert_eq!(frame.width, Val::Auto, "a long hint widens the box");
        assert_ne!(frame.min_width, Val::Auto, "the box keeps its least width");
    }

    #[test]
    fn inventory_sort_options_use_the_shared_row_order_and_focus() {
        let list = options_menu_list(
            ItemScreenMode::Inventory,
            ItemMenuFocus::Sort(SortOptionId::Manual),
        )
        .expect("inventory options");
        assert_eq!(
            list.rows
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["Auto", "Manual", "Recycle Bin"]
        );
        assert_eq!(list.cursor, Some(1));
        assert!(list.focused);
        assert!(list.rows.iter().all(|row| row.pill));

        let list = options_menu_list(ItemScreenMode::Inventory, ItemMenuFocus::List)
            .expect("inventory options");
        assert_eq!(list.cursor, None);
        assert!(!list.focused);

        let list = options_menu_list(
            ItemScreenMode::Inventory,
            ItemMenuFocus::SortConfirm { yes: false },
        )
        .expect("inventory options");
        assert_eq!(list.cursor, None);
        assert!(list.focused);

        assert!(options_menu_list(ItemScreenMode::Usable, ItemMenuFocus::List).is_none());
        let done =
            options_menu_list(ItemScreenMode::Treasure, ItemMenuFocus::List).expect("pool options");
        assert_eq!(done.rows.len(), 1);
        assert_eq!(done.rows[0].label, "Done");
        assert!(done.rows[0].pill, "Done is drawn as a button");
        assert_eq!((done.cursor, done.focused), (None, false));
        let done = options_menu_list(ItemScreenMode::Treasure, ItemMenuFocus::PoolDone)
            .expect("pool options");
        assert_eq!((done.cursor, done.focused), (Some(0), true));
    }

    #[test]
    fn viewport_scrolls_one_row_when_cursor_leaves_the_page() {
        let mut v = ItemListViewport::default();
        let total = 59;
        for cursor in 0..ITEM_LIST_ROWS {
            v.follow(cursor, total);
            assert_eq!(v.start, 0, "cursor {cursor} stays on the first page");
        }
        v.follow(ITEM_LIST_ROWS, total);
        assert_eq!(v.start, 1, "one past the page scrolls by one row");
        v.follow(ITEM_LIST_ROWS - 1, total);
        assert_eq!(v.start, 1, "moving back inside the page leaves it");
        v.follow(0, total);
        assert_eq!(v.start, 0, "moving above the page scrolls back up");
    }

    /// Reference Right/Left (docs/items-window-observations.md,
    /// 59-item list): from a page-aligned view the next page shows with the
    /// cursor on its top row; after a one-row scroll the page and cursor shift
    /// together so the cursor stays on the bottom row; both clamp at the last
    /// page with no wrap.
    #[test]
    fn paging_shifts_page_and_cursor_together() {
        let total = 59;
        let mut v = ItemListViewport::default();
        let mut cursor = 0;
        cursor = v.page_keeping_row(cursor, total, true);
        assert_eq!((v.start, cursor), (10, 10));

        let mut v = ItemListViewport(list_view::ListViewport { start: 1 }, None);
        let mut cursor = 10;
        for expect in [(11, 20), (21, 30), (31, 40), (41, 50), (49, 58), (49, 58)] {
            cursor = v.page_keeping_row(cursor, total, true);
            v.follow(cursor, total);
            assert_eq!((v.start, cursor), expect);
        }
        cursor = v.page_keeping_row(cursor, total, false);
        v.follow(cursor, total);
        assert_eq!((v.start, cursor), (39, 48));
        for _ in 0..6 {
            cursor = v.page_keeping_row(cursor, total, false);
            v.follow(cursor, total);
        }
        assert_eq!((v.start, cursor), (0, 0), "clamped at the first row");
    }

    /// The reference rows and page tops of
    /// docs/items-cursor-row-rule-implement-084c-w78-20261224.json: 28 rows,
    /// three Rights and three Lefts from row 5.
    #[test]
    fn paging_keeps_the_row_on_the_page_until_the_page_cannot_move() {
        let total = 28;
        let mut v = ItemListViewport::default();
        let mut cursor = 4;
        for (forward, expect) in [
            (true, (10, 14)),
            (true, (18, 22)),
            (true, (18, 27)),
            (false, (8, 17)),
            (false, (0, 9)),
            (false, (0, 0)),
        ] {
            cursor = v.page_keeping_row(cursor, total, forward);
            assert_eq!((v.start, cursor), expect);
        }
        for (row, top) in [(0, 0), (4, 4), (17, 17), (24, 18), (27, 18)] {
            assert_eq!(list_view::ListViewport::reopened(row, total).start, top);
        }
    }

    #[test]
    fn short_lists_never_scroll() {
        let mut v = ItemListViewport(list_view::ListViewport { start: 3 }, None);
        v.follow(4, 5);
        assert_eq!(v.start, 0);
        assert_eq!(v.page_keeping_row(2, 5, true), 4);
        assert_eq!(v.start, 0);
    }

    #[test]
    fn cursor_steps_clamp_at_both_ends() {
        assert_eq!(step_cursor(0, 59, false), 0);
        assert_eq!(step_cursor(5, 59, false), 4);
        assert_eq!(step_cursor(58, 59, true), 58);
        assert_eq!(step_cursor(0, 0, true), 0);
    }

    #[test]
    fn a_shrinking_list_keeps_the_cursor_on_its_drawn_row() {
        // 30 rows drawn from row 20; the cursor on row 28 (the first of two
        // Potions) is the ninth drawn row. A used-up row leaves 29 rows, the
        // page moves up to row 19, and the cursor stays the ninth drawn row.
        assert_eq!(reconciled_list_cursor(20, 28, 29, ITEM_LIST_ROWS), (19, 27));
        // The last row leaving clamps the cursor to the new last row.
        assert_eq!(reconciled_list_cursor(0, 4, 4, ITEM_LIST_ROWS), (0, 3));
        // A cursor above a stale page keeps its row; the page follows it later.
        assert_eq!(reconciled_list_cursor(20, 0, 15, ITEM_LIST_ROWS), (5, 0));
        // An unchanged list keeps both.
        assert_eq!(reconciled_list_cursor(20, 28, 30, ITEM_LIST_ROWS), (20, 28));
        assert_eq!(reconciled_list_cursor(3, 2, 0, ITEM_LIST_ROWS), (0, 0));
    }

    pub(super) fn snapshot_with_bags(caps: &[(u8, u16)]) -> kuluu_snapshot::SceneSnapshot {
        kuluu_snapshot::SceneSnapshot {
            containers: caps
                .iter()
                .map(|&(id, capacity)| kuluu_snapshot::ContainerView {
                    id,
                    capacity,
                    items: Vec::new(),
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn the_item_list_weakens_and_drops_its_bar_under_the_action_menu() {
        let mut app = App::new();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        app.insert_resource(InputMode::Menu(stack.clone()))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|col| {
                    spawn_list_box(col, Handle::default());
                });
            })
            .add_systems(Update, update_item_list_input);
        let state = |app: &mut App| {
            let world = app.world_mut();
            let weak = world
                .query_filtered::<&chrome::PanelChrome, With<ItemListBox>>()
                .single(world)
                .expect("the list frame")
                .lacks_input();
            let bar = list_bar_shown(ItemMenuFocus::List, world.resource::<InputMode>());
            (weak, bar)
        };
        app.update();
        assert_eq!(state(&mut app), (false, true));

        stack.push(MenuKind::ItemAction {
            container: 0,
            index: 0,
            item_no: 4096,
        });
        app.insert_resource(InputMode::Menu(stack.clone()));
        app.update();
        assert_eq!(state(&mut app), (true, false));

        stack.pop();
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        assert_eq!(state(&mut app), (false, true));
    }

    #[test]
    fn item_list_level_looks_through_the_item_submenu() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        stack.current_mut().unwrap().cursor = 7;
        stack.push(MenuKind::ItemAction {
            container: 0,
            index: 7,
            item_no: 4096,
        });
        let level = item_list_level(&stack).expect("list level under the submenu");
        assert_eq!(level.kind, MenuKind::Items);
        assert_eq!(level.cursor, 7);
        let mode = InputMode::Menu(stack.clone());
        assert_eq!(item_screen_mode(&mode), Some(ItemScreenMode::Inventory));
        assert!(submenu_open(&mode));
        assert_eq!(items_cursor(&mode), 7);

        stack.pop();
        assert!(!submenu_open(&InputMode::Menu(stack.clone())));
        stack.pop();
        assert!(item_list_level(&stack).is_none());
    }

    #[test]
    fn select_active_window_toggles_the_list_and_options_with_bags_held() {
        use ffxi_proto::map::container as c;
        let mut snap = snapshot_with_bags(&[
            (c::LOC_INVENTORY, 30),
            (c::LOC_MOGSAFE, 80),
            (c::LOC_MOGSATCHEL, 30),
            (c::LOC_MOGSACK, 30),
            (c::LOC_WARDROBE, 80),
        ]);
        for myroom in [
            None,
            Some(kuluu_snapshot::MyRoom {
                model: 289,
                sub_map: 0,
            }),
        ] {
            snap.myroom = myroom;
            let mut active = ItemScreenContainer(c::LOC_INVENTORY);
            let mut focus = ItemMenuFocus::default();
            let sort = SortOptions::default();
            for _ in 0..2 {
                assert_eq!(
                    select_active_window(&snap, &mut active, &mut focus, &sort),
                    None
                );
                assert_eq!(focus.sort_selection(), Some(SortOptionId::Auto));
                assert_eq!(active.0, c::LOC_INVENTORY);
                assert_eq!(
                    select_active_window(&snap, &mut active, &mut focus, &sort),
                    None
                );
                assert!(!focus.sort_focused());
                assert_eq!(active.0, c::LOC_INVENTORY);
            }
        }
    }

    #[test]
    fn select_active_window_with_bag_cycling_steps_bags_then_sort_then_wraps() {
        use ffxi_proto::map::container as c;
        let snap = snapshot_with_bags(&[
            (c::LOC_INVENTORY, 30),
            (c::LOC_MOGSATCHEL, 30),
            (c::LOC_MOGSACK, 30),
        ]);
        let mut active = ItemScreenContainer(c::LOC_INVENTORY);
        let mut focus = ItemMenuFocus::default();
        let sort = SortOptions {
            window_key_cycles_bags: true,
            ..Default::default()
        };
        assert_eq!(
            select_active_window(&snap, &mut active, &mut focus, &sort),
            Some(c::LOC_MOGSATCHEL)
        );
        assert_eq!(
            select_active_window(&snap, &mut active, &mut focus, &sort),
            Some(c::LOC_MOGSACK)
        );
        // Past the last bag: focus moves into the sort box, bag unchanged.
        assert_eq!(
            select_active_window(&snap, &mut active, &mut focus, &sort),
            None
        );
        assert_eq!(focus.sort_selection(), Some(SortOptionId::Auto));
        assert_eq!(active.0, c::LOC_MOGSACK);
        // Next press wraps back to the first bag and leaves the sort box.
        assert_eq!(
            select_active_window(&snap, &mut active, &mut focus, &sort),
            Some(c::LOC_INVENTORY)
        );
        assert!(!focus.sort_focused());
    }

    #[test]
    fn items_window_hides_case_wardrobes_and_temp_outside_the_mog_house() {
        use ffxi_proto::map::container as c;
        // Readability's grant: case and wardrobes 80, no satchel.
        let mut snap = snapshot_with_bags(&[
            (c::LOC_INVENTORY, 30),
            (c::LOC_MOGCASE, 80),
            (c::LOC_WARDROBE, 80),
            (c::LOC_WARDROBE8, 80),
            (c::LOC_TEMPITEMS, 80),
        ]);
        assert_eq!(items_window_bags(&snap), [c::LOC_INVENTORY]);
        // Move destinations keep the server rule.
        assert!(accessible_containers(&snap).contains(&c::LOC_WARDROBE));
        snap.myroom = Some(kuluu_snapshot::MyRoom {
            model: 289,
            sub_map: 0,
        });
        assert!(items_window_bags(&snap).contains(&c::LOC_MOGCASE));
    }

    /// The window snaps a pane it does not show back to the Inventory.
    #[test]
    fn the_opened_recycle_bin_stays_shown_and_is_no_flip_target() {
        use ffxi_proto::map::container as c;
        let snap = snapshot_with_bags(&[(c::LOC_INVENTORY, 30), (c::LOC_RECYCLEBIN, 10)]);
        let mut active = ItemScreenContainer(c::LOC_INVENTORY);
        assert!(open_recycle_bin(
            &snap,
            &mut active,
            &mut ItemMenuFocus::default()
        ));
        assert!(items_window_shows(&snap, active.0));
        assert_eq!(items_window_bags(&snap), [c::LOC_INVENTORY]);
        let no_bin = snapshot_with_bags(&[(c::LOC_INVENTORY, 30)]);
        assert!(!items_window_shows(&no_bin, c::LOC_RECYCLEBIN));
    }

    #[test]
    fn a_mog_house_visitor_sees_the_inventory_list_alone() {
        use ffxi_proto::map::container as c;
        let mut snap = snapshot_with_bags(&[
            (c::LOC_INVENTORY, 30),
            (c::LOC_MOGSAFE, 80),
            (c::LOC_MOGCASE, 80),
            (c::LOC_WARDROBE, 80),
            (c::LOC_TEMPITEMS, 80),
        ]);
        snap.myroom = Some(kuluu_snapshot::MyRoom {
            model: 289,
            sub_map: 0,
        });
        snap.mh_guest = Some(false);
        let own = items_window_bags(&snap);
        assert!(own.contains(&c::LOC_MOGSAFE) && own.contains(&c::LOC_WARDROBE));
        snap.mh_guest = Some(true);
        assert_eq!(items_window_bags(&snap), [c::LOC_INVENTORY]);
    }

    #[test]
    fn select_active_window_with_one_bag_toggles_sort_box() {
        use ffxi_proto::map::container as c;
        let snap = snapshot_with_bags(&[(c::LOC_INVENTORY, 30)]);
        let mut active = ItemScreenContainer(c::LOC_INVENTORY);
        let mut focus = ItemMenuFocus::default();
        let sort = SortOptions {
            auto: true,
            cursor: SortOptionId::Manual,
            ..Default::default()
        };
        assert_eq!(
            select_active_window(&snap, &mut active, &mut focus, &sort),
            None
        );
        // The box reopens on its remembered row, not the active mode.
        assert_eq!(focus.sort_selection(), Some(SortOptionId::Manual));
        assert_eq!(
            select_active_window(&snap, &mut active, &mut focus, &sort),
            None
        );
        assert!(!focus.sort_focused());
        assert_eq!(active.0, c::LOC_INVENTORY);
    }

    #[test]
    fn recycle_bin_opens_only_when_granted() {
        use ffxi_proto::map::container as c;
        let mut active = ItemScreenContainer(c::LOC_INVENTORY);
        let mut focus = ItemMenuFocus::Sort(SortOptionId::RecycleBin);
        let none = snapshot_with_bags(&[(c::LOC_INVENTORY, 30)]);
        assert!(!open_recycle_bin(&none, &mut active, &mut focus));
        assert_eq!(active.0, c::LOC_INVENTORY);
        assert!(
            focus.sort_focused(),
            "an ungranted bin leaves the box focused"
        );

        let granted = snapshot_with_bags(&[(c::LOC_INVENTORY, 30), (c::LOC_RECYCLEBIN, 10)]);
        assert!(open_recycle_bin(&granted, &mut active, &mut focus));
        assert_eq!(active.0, c::LOC_RECYCLEBIN);
        assert!(!focus.sort_focused());
        assert!(
            !open_recycle_bin(&granted, &mut active, &mut focus),
            "already showing the bin: no cursor reset"
        );
    }

    #[test]
    fn the_inventory_list_sits_beside_only_the_recycle_bin() {
        use ffxi_proto::map::container as c;
        assert!(companion_shown(
            ItemScreenMode::Inventory,
            c::LOC_RECYCLEBIN
        ));
        assert!(!companion_shown(
            ItemScreenMode::Inventory,
            c::LOC_INVENTORY
        ));
        assert!(!companion_shown(
            ItemScreenMode::Inventory,
            c::LOC_MOGSATCHEL
        ));
        assert!(!companion_shown(ItemScreenMode::Usable, c::LOC_RECYCLEBIN));
    }

    #[test]
    fn every_option_has_a_label() {
        for &id in SORT_OPTIONS {
            assert!(!option_label(id).is_empty());
        }
    }
}

/// The parts every item description card shares, for the tests of its owners.
#[cfg(test)]
pub(crate) mod card_checks {
    use super::*;

    /// A name or body row draws the card's face, size, tracking and pitch.
    pub(crate) fn assert_card_text(world: &World, text: Entity) {
        let font = world.get::<TextFont>(text).expect("card text");
        assert_eq!(
            font.font_size,
            crate::hud::style::text_font(crate::hud::style::text_size::LIST).font_size
        );
        assert!(world
            .get::<crate::hud::typography::ProportionalFace>(text)
            .is_some());
        assert_eq!(
            world.get::<bevy::text::LetterSpacing>(text),
            Some(&bevy::text::LetterSpacing::Px(
                crate::hud::style::text_size::LIST_ROW_TRACKING_PX
            ))
        );
        assert_eq!(
            world.get::<LineHeight>(text),
            Some(&LineHeight::Px(DETAIL_LINE_PX))
        );
    }

    /// The icon stands on a slot plate of the card icon's size.
    pub(crate) fn assert_card_plate(world: &World, icon: Entity) {
        let plate = world.get::<ChildOf>(icon).expect("icon plate").parent();
        assert!(world
            .get::<crate::hud::list_view::ListSlot>(plate)
            .is_some());
        let node = world.get::<Node>(plate).unwrap();
        let side = crate::hud::style::pt(DETAIL_ICON_PX);
        assert_eq!((node.width, node.height), (side, side));
    }

    /// The framed card that holds `part`.
    pub(crate) fn card_of(world: &World, part: Entity) -> Entity {
        let mut at = part;
        while let Some(parent) = world.get::<ChildOf>(at).map(ChildOf::parent) {
            at = parent;
            if world.get::<chrome::PanelChrome>(at).is_some() {
                break;
            }
        }
        at
    }

    /// The frame holds its parts at the card's insets.
    pub(crate) fn assert_card_insets(world: &World, frame: Entity) {
        assert_eq!(
            world.get::<Node>(frame).unwrap().padding,
            detail_card_frame().0.padding
        );
    }
}

#[cfg(test)]
#[path = "item_screen/pointer_tests.rs"]
mod pointer_tests;

/// Runs a window's `spawn` system and requires that its root `M` starts hidden and carries the
/// [`CoversCompassClock`] mark.
#[cfg(test)]
pub(crate) fn assert_covers_compass_clock<M: Component, Marker>(
    spawn: impl IntoSystem<(), (), Marker> + 'static,
) {
    use bevy::ecs::system::RunSystemOnce;

    let mut world = World::new();
    world.init_resource::<Assets<Image>>();
    world.run_system_once(spawn).unwrap();
    let node = world
        .query_filtered::<&Node, (With<M>, With<CoversCompassClock>)>()
        .single(&world)
        .expect("one marked root");
    assert_eq!(node.display, Display::None);
}

#[cfg(test)]
mod cover_tests {
    use super::*;

    #[test]
    fn the_compass_and_clock_yield_only_while_a_cover_is_displayed() {
        let mut app = App::new();
        app.insert_resource(InputMode::World)
            .add_systems(Update, yield_compass_and_clock);
        let cluster = app
            .world_mut()
            .spawn((CompassClockCluster, Node::default()))
            .id();
        let hidden = Node {
            display: Display::None,
            ..default()
        };
        let cover = app.world_mut().spawn((CoversCompassClock, hidden)).id();
        let display = |app: &App| app.world().get::<Node>(cluster).unwrap().display;

        app.update();
        assert_eq!(display(&app), Display::Flex);

        app.world_mut().get_mut::<Node>(cover).unwrap().display = Display::Flex;
        app.update();
        assert_eq!(display(&app), Display::None);

        app.world_mut().get_mut::<Node>(cover).unwrap().display = Display::None;
        app.update();
        assert_eq!(display(&app), Display::Flex);
    }

    #[test]
    fn the_compass_and_clock_yield_while_the_server_locks_the_player() {
        let mut app = App::new();
        app.insert_resource(InputMode::World)
            .init_resource::<SceneState>()
            .add_systems(Update, yield_compass_and_clock);
        let cluster = app
            .world_mut()
            .spawn((CompassClockCluster, Node::default()))
            .id();
        let display = |app: &App| app.world().get::<Node>(cluster).unwrap().display;

        let locks: [fn(&mut kuluu_snapshot::SceneSnapshot); 4] = [
            |s| s.self_frozen = true,
            |s| s.self_charmed = true,
            |s| s.self_server_status = 6,
            |s| s.self_server_status = 50,
        ];
        for lock in locks {
            lock(&mut app.world_mut().resource_mut::<SceneState>().snapshot);
            app.update();
            assert_eq!(display(&app), Display::None);
            app.world_mut().resource_mut::<SceneState>().snapshot = Default::default();
            app.update();
            assert_eq!(display(&app), Display::Flex);
        }
    }
}

#[cfg(test)]
#[path = "item_screen/plugin_tests.rs"]
mod plugin_tests;
