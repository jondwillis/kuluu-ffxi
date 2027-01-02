//! Native storage browsing owns selection without acquiring an item-command publisher.

use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::DatRoot;
use kuluu_render::audio::AudioSet;
use kuluu_render::audio_state::{CursorRowState, MenuCue};
use kuluu_render::hud::item_dat_root::ItemDatRoot;
use kuluu_render::hud::item_detail::{ItemAutoSort, ItemSortType, ItemSortValues, SortOptions};
use kuluu_render::hud::item_ui;
use kuluu_render::hud::menu::sort_by_display_order;
use kuluu_render::hud::menu_help_bar::{MOVE_ITEM_HINT, SORT_CONFIRM_HINT};
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::stack_count::StackCount;
use kuluu_render::hud::view_house::{
    on_other_floor, StorageComposition, StorageMove, StorageOptionsFocus, StorageOrigin,
    StoragePane, StorageSelector, StorageSwitchRow, StorageView, ViewHouseItemIdentity,
    ViewHousePresentationAvailable, ViewHouseRowHovered, ViewHouseRowPressed,
    ViewHouseRowSelection, ViewHouseScreen, OPTION_BUTTONS, SWITCH_OPTION,
};
use kuluu_render::input_mode::{DialogCursor, MogHouseMenuOrigin};
use kuluu_render::list_cursor::ListViewport;
use kuluu_render::{Action, Bindings, InputMode, MenuKind, MenuStack, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{InventoryItem, SceneSnapshot, Stage};

use super::held_modifiers::SidewaysTurn;
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction, ProviderMenuBridge};
use super::window_cues::{storage_cue, LevelCues};
use super::{KeyEventStreams, WorldKeyClaims};
use crate::item_order_store::StorageOrders;
use crate::view_native::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use crate::view_native::command_surface::{
    error_message, notice_message, system_message, CommandFeedback, MessageResource,
};
use crate::view_native::input::CommandTx;
use crate::view_native::slash_commands::StorageCommandIssued;
use crate::view_native::target_selection::TargetSelectionSet;
use crate::view_native::{input::handle_input_system, AppPhase};

const OWNER: MenuProviderId = MenuProviderId("native-view-house");
const ROUTE: MenuRoute = MenuRoute::ViewHouse;
const VISIBLE_ROWS: usize = 10;

#[derive(Clone, Copy)]
struct Container {
    id: u8,
    /// The row in the container list.
    label: &'static str,
    /// The storage window's title, which abbreviates some labels.
    title: &'static str,
    help: &'static str,
    /// The help line while the other pane has focus and a move would come
    /// here. The install's Mog Safe sentence has no full stop.
    move_help: &'static str,
}

const CONTAINERS: [Container; 15] = [
    Container {
        id: 1,
        label: "Mog Safe",
        title: "Mog Safe",
        help: "View content of Mog Safe. Items can only be removed or stored when inside your Mog House or Rent-a-Room.",
        move_help: "Move an item to your Mog Safe",
    },
    Container {
        id: 9,
        label: "Mog Safe 2",
        title: "Safe 2",
        help: "View content of Mog Safe. Items can only be removed or stored when inside your Mog House.",
        move_help: "Move an item to your Mog Safe 2.",
    },
    Container {
        id: 2,
        label: "Storage",
        title: "Storage",
        help: "View content of Storage. Items can only be removed or stored when inside your Mog House.",
        move_help: "Move an item to your Storage.",
    },
    Container {
        id: 4,
        label: "Mog Locker",
        title: "Locker",
        help: "View content of Mog Locker. Items can only be removed or stored when inside your Mog House.",
        move_help: "Move an item to your Mog Locker.",
    },
    Container {
        id: 5,
        label: "Mog Satchel",
        title: "Satchel",
        help: "Remove or store items in your Mog Satchel.",
        move_help: "Move an item to your Mog Satchel.",
    },
    Container {
        id: 6,
        label: "Mog Sack",
        title: "Mog Sack",
        help: "Remove or store items in your Mog Sack.",
        move_help: "Move an item to your Mog Sack.",
    },
    Container {
        id: 7,
        label: "Mog Case",
        title: "Mog Case",
        help: "Remove or store items in your Mog Case.",
        move_help: "Move an item to your Mog Case.",
    },
    Container {
        id: 8,
        label: "Mog Wardrobe",
        title: "M.Ward.",
        help: "Remove or store items in your Mog Wardrobe.",
        move_help: "Move an item to your Mog Wardrobe.",
    },
    Container {
        id: 10,
        label: "Mog Wardrobe 2",
        title: "M.Ward. 2",
        help: "Remove or store items in your second Mog Wardrobe.",
        move_help: "Move an item to your Mog Wardrobe 2.",
    },
    Container {
        id: 11,
        label: "Mog Wardrobe 3",
        title: "M.Ward. 3",
        help: "Remove or store items in your third Mog Wardrobe.",
        move_help: "Move an item to your Mog Wardrobe 3.",
    },
    Container {
        id: 12,
        label: "Mog Wardrobe 4",
        title: "M.Ward. 4",
        help: "Remove or store items in your fourth Mog Wardrobe.",
        move_help: "Move an item to your Mog Wardrobe 4.",
    },
    Container {
        id: 13,
        label: "Mog Wardrobe 5",
        title: "M.Ward. 5",
        help: "Remove or store items in your fifth Mog Wardrobe.",
        move_help: "Move an item to your Mog Wardrobe 5.",
    },
    Container {
        id: 14,
        label: "Mog Wardrobe 6",
        title: "M.Ward. 6",
        help: "Remove or store items in your sixth Mog Wardrobe.",
        move_help: "Move an item to your Mog Wardrobe 6.",
    },
    Container {
        id: 15,
        label: "Mog Wardrobe 7",
        title: "M.Ward. 7",
        help: "Remove or store items in your seventh Mog Wardrobe.",
        move_help: "Move an item to your Mog Wardrobe 7.",
    },
    Container {
        id: 16,
        label: "Mog Wardrobe 8",
        title: "M.Ward. 8",
        help: "Remove or store items in your eighth Mog Wardrobe.",
        move_help: "Move an item to your Mog Wardrobe 8.",
    },
];

/// The Recycling Bin has a command and no row in the container list. The
/// reference shows no help line for its inventory pane.
const RECYCLE_BIN: Container = Container {
    id: ffxi_proto::map::container::LOC_RECYCLEBIN,
    label: "Recycling Bin",
    title: "Recycling Bin",
    help: "",
    move_help: "",
};

/// The help bar title and line of a row in the Moogle's Storage list
/// (docs/moogle-storage-observations.md). The Mog Locker row keeps its full
/// name, and the Mog House safes and Storage describe the Moogle's care.
fn moogle_row(container: Container) -> (&'static str, &'static str) {
    use ffxi_proto::map::container::{LOC_MOGLOCKER, LOC_MOGSAFE, LOC_MOGSAFE2, LOC_STORAGE};
    match container.id {
        LOC_MOGSAFE | LOC_MOGSAFE2 => (container.title, MOOGLE_CARE_HELP),
        LOC_STORAGE => (
            container.title,
            "Leave items in the extra storage space of your Mog House furniture.",
        ),
        LOC_MOGLOCKER => (container.label, container.help),
        _ => (container.title, container.help),
    }
}

const MOOGLE_CARE_HELP: &str = "Leave items in the care of your moogle.";

/// The inventory as the content of a pane. It has no row in the container
/// list, and the Switch list draws its row apart.
const INVENTORY: Container = Container {
    id: ffxi_proto::map::container::LOC_INVENTORY,
    label: "Inventory",
    title: "Items",
    help: "",
    move_help: "Move an item to your inventory.",
};

fn container(id: u8) -> Option<Container> {
    CONTAINERS
        .iter()
        .chain([&RECYCLE_BIN, &INVENTORY])
        .find(|entry| entry.id == id)
        .copied()
}

pub struct ViewHouseMenuPlugin;

/// The Mog Menu's Storage row asks for the Moogle's Storage list. The dialog
/// input owner sets it; [`ViewHouseMenuPlugin`] takes it on the same frame.
#[derive(Resource, Default)]
pub struct MoogleStorageRequest(pub Option<MoogleStorageOpen>);

#[derive(Debug, Clone)]
pub struct MoogleStorageOpen {
    /// The Commands menu beneath the Mog Menu, when the Mog Menu opened from
    /// it. Closing the list reopens the Mog Menu over the same parent.
    pub origin: Option<MogHouseMenuOrigin>,
}

#[derive(Resource, Default)]
struct ViewHouseRuntime {
    context: Option<(u32, u64, bool)>,
    source: Option<Arc<DatRoot>>,
    suppress_keys: bool,
    available: bool,
    /// The container the list reopens on. The reference keeps it across zone
    /// changes and a logoff and re-entry in the same process
    /// (docs/storage-window-zone-logoff-observations.json); another
    /// character starts without one.
    remembered_container: Option<u8>,
    /// The character [`Self::remembered_container`] belongs to.
    remembered_for: Option<u32>,
    selector_open: bool,
    /// Set while the container list is the Moogle's Storage list.
    moogle: Option<MoogleStorageOpen>,
    /// The Moogle list's row when it last closed. The reference reopened the
    /// list there in the same visit, even on a row that opened nothing.
    moogle_row: Option<u8>,
    /// The mode Escape on the Moogle list hands back to, applied on the next
    /// frame. Dialog input runs later in the frame and would read the same
    /// Escape as a cancel of the reopened Mog Menu.
    moogle_return: Option<InputMode>,
    /// The Options row and Switch list row where each last had the cursor.
    /// The reference reopened both there while the Storage list stayed open,
    /// across closing and reopening a window.
    options_row: usize,
    switch_row: usize,
}

impl Plugin for ViewHouseMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>()
            .init_resource::<ViewHouseScreen>()
            .init_resource::<ViewHouseRuntime>()
            .init_resource::<MoogleStorageRequest>()
            .init_resource::<StorageOrders>()
            .init_resource::<WorldKeyClaims>()
            .add_message::<ProviderMenuAction>()
            .add_message::<StorageCommandIssued>()
            .add_message::<CommandFeedbackEmitted>()
            .add_message::<ViewHouseRowHovered>()
            .add_message::<ViewHouseRowPressed>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(ROUTE, OWNER)
            .expect("View House requires one route owner");
        app.add_systems(
            Update,
            (reconcile, publish)
                .chain()
                .after(crate::item_order_store::sync_item_order)
                .after(crate::item_order_store::sync_storage_order)
                .in_set(MenuNavigationSet::Providers)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            open_moogle_list
                .after(super::dialog::dialog_mouse_system)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            open_from_command
                .after(super::text_input_system)
                .before(CommandFeedbackSet)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            storage_pointer
                .after(MenuNavigationSet::Pointer)
                .after(super::text_input_system)
                .before(super::mouse_nav_dispatch_system)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            (prepare_selector, open_container, publish)
                .chain()
                .in_set(NativeProviderMenuSet::Effects)
                // A refused list closes in the frame that opened it, before the
                // menu cues hear a level that opens.
                .before(AudioSet::Produce)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), reset);
        add_storage_keys(app);
    }
}

/// Target selection reads the pressed key itself and acts in World mode only,
/// so it must run before the Escape that closes a window returns to the world.
fn add_storage_keys(app: &mut App) {
    app.add_systems(
        Update,
        storage_keys
            .after(handle_input_system)
            .after(TargetSelectionSet)
            .before(super::text_input_system)
            .run_if(in_state(AppPhase::InGame)),
    );
}

fn owns_mode(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(stack) if stack.current().is_some_and(|level|
        level.kind == MenuKind::Provided { route: ROUTE, page: MenuPageId::ROOT }))
}

fn source_matches(previous: Option<&Arc<DatRoot>>, current: Option<&Arc<DatRoot>>) -> bool {
    match (previous, current) {
        (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
        (None, None) => true,
        _ => false,
    }
}

fn bump(screen: &mut ViewHouseScreen) {
    screen.revision = screen
        .revision
        .checked_add(1)
        .expect("storage revision exhausted");
}

fn ready(snapshot: &SceneSnapshot) -> bool {
    snapshot.stage == Stage::InZone
        && snapshot.self_char_id.is_some()
        && snapshot.inventory_initial_load_complete
        && snapshot.storage_access.is_some()
}

/// The containers a Moogle's list offers. A Nomad Moogle outside any Mog House
/// omits the house-only Storage row
/// (docs/nomad-moogle-menu-observations.md).
fn moogle_list(snapshot: &SceneSnapshot) -> Vec<Container> {
    CONTAINERS
        .iter()
        .copied()
        .filter(|container| {
            container.id != ffxi_proto::map::container::LOC_STORAGE || snapshot.self_in_mog_house()
        })
        .collect()
}

fn selectable(snapshot: &SceneSnapshot, container: Container) -> bool {
    if !ready(snapshot) {
        return false;
    }
    let known_container = snapshot.containers.iter().any(|bag| bag.id == container.id);
    known_container
        && match container.id {
            9 => snapshot.mh_2f_unlocked == Some(true),
            5 => snapshot
                .storage_access
                .as_ref()
                .is_some_and(|facts| facts.satchel_selectable),
            _ => true,
        }
}

fn composition(snapshot: &SceneSnapshot, container: u8) -> StorageComposition {
    let bank = match container {
        1 | 2 | 9 => snapshot.self_in_mog_house(),
        4 => {
            snapshot.self_in_mog_house()
                && snapshot
                    .storage_access
                    .as_ref()
                    .is_some_and(|facts| facts.locker_access)
        }
        _ => true,
    };
    if bank {
        StorageComposition::Bank
    } else {
        StorageComposition::ReadOnly
    }
}

fn capacity(snapshot: &SceneSnapshot, container: u8) -> Option<u16> {
    // The observed Locker display uses its legacy capacity even when wide access is zero.
    if container == 4 {
        return snapshot
            .storage_access
            .as_ref()?
            .legacy_display_capacities
            .get(4)
            .copied();
    }
    snapshot
        .containers
        .iter()
        .find(|bag| bag.id == container)
        .map(|bag| bag.capacity)
}

fn items(snapshot: &SceneSnapshot, container: u8) -> Option<Vec<InventoryItem>> {
    let mut items: Vec<_> = snapshot
        .containers
        .iter()
        .find(|bag| bag.id == container)?
        .items
        .iter()
        .filter(|item| item.index != 0 && item.item_no != 0 && item.quantity != 0)
        .cloned()
        .collect();
    items.sort_by_key(|item| item.index);
    Some(items)
}

/// Rows that arrive while a window is open list last, as the reference did
/// after a move. With `keep_previous` the rows already shown also keep their
/// earlier order; otherwise they keep the order `next` already has.
fn arrival_order(previous: &[InventoryItem], next: &mut Vec<InventoryItem>, keep_previous: bool) {
    let shown = |item: &InventoryItem| {
        previous
            .iter()
            .position(|old| old.index == item.index && old.item_no == item.item_no)
    };
    let (mut kept, fresh): (Vec<_>, Vec<_>) = std::mem::take(next)
        .into_iter()
        .partition(|item| shown(item).is_some());
    if keep_previous {
        kept.sort_by_key(|item| shown(item));
    }
    kept.extend(fresh);
    *next = kept;
}

/// The rows of one pane: the inventory in its saved order, any other container
/// in slot order.
fn pane_items(
    snapshot: &SceneSnapshot,
    container: u8,
    inventory_order: &[u8],
) -> Option<Vec<InventoryItem>> {
    let mut rows = items(snapshot, container)?;
    if container == ffxi_proto::map::container::LOC_INVENTORY {
        sort_by_display_order(inventory_order, &mut rows, |item| Some(item.index));
    }
    Some(rows)
}

/// A window as it opens: `container` on the left, the inventory on the right.
fn storage_view(
    snapshot: &SceneSnapshot,
    container: Container,
    inventory_order: &[u8],
) -> Option<StorageView> {
    storage_view_panes(snapshot, container, INVENTORY, inventory_order)
}

fn storage_view_panes(
    snapshot: &SceneSnapshot,
    container: Container,
    right: Container,
    inventory_order: &[u8],
) -> Option<StorageView> {
    if !selectable(snapshot, container) || !selectable(snapshot, right) {
        return None;
    }
    Some(StorageView {
        container: container.id,
        caption: container.title.into(),
        origin: StorageOrigin::Selector,
        composition: composition(snapshot, container.id),
        focused: StoragePane::Storage,
        storage: pane_items(snapshot, container.id, inventory_order)?,
        storage_capacity: capacity(snapshot, container.id)?,
        right_container: right.id,
        inventory: pane_items(snapshot, right.id, inventory_order)?,
        inventory_capacity: capacity(snapshot, right.id)?,
        storage_cursor: 0,
        inventory_cursor: 0,
        storage_start: 0,
        inventory_start: 0,
        options: None,
        switch_rows: switch_rows(snapshot, container.id, right.id),
        quantity: None,
        manual: None,
    })
}

/// Shows a freshly opened window's panes in each container's saved order;
/// slots the order does not name keep slot order at the end. The inventory's
/// order is in [`SortOptions`].
fn apply_storage_order(view: &mut StorageView, orders: Option<&StorageOrders>) {
    let Some(orders) = orders else {
        return;
    };
    let panes = [
        (view.container, &mut view.storage),
        (view.right_container, &mut view.inventory),
    ];
    for (id, rows) in panes {
        if id == ffxi_proto::map::container::LOC_INVENTORY {
            continue;
        }
        let Some(order) = orders.0.get(&id) else {
            continue;
        };
        rows.sort_by_key(|item| {
            order
                .iter()
                .position(|slot| *slot == item.index)
                .unwrap_or(usize::MAX)
        });
    }
}

/// The Switch list beside an open window: Inventory, then the storage rows.
/// The reference dimmed the open container and the rows it could not open as
/// a two-pane window, such as the Mog Locker without a lease.
fn switch_rows(snapshot: &SceneSnapshot, open: u8, right: u8) -> Vec<StorageSwitchRow> {
    std::iter::once(StorageSwitchRow {
        container: ffxi_proto::map::container::LOC_INVENTORY,
        label: "Inventory".into(),
        enabled: true,
    })
    .chain(CONTAINERS.iter().map(|container| StorageSwitchRow {
        container: container.id,
        label: container.label.into(),
        enabled: container.id != open
            && container.id != right
            && selectable(snapshot, *container)
            && composition(snapshot, container.id) == StorageComposition::Bank,
    }))
    .collect()
}

/// The help bar title and line of the Inventory row in the Switch list.
const SWITCH_INVENTORY_HELP: (&str, &str) =
    ("Inventory", "Move an item to or from your inventory.");

/// The Options rows before [`SWITCH_OPTION`], in [`OPTION_BUTTONS`] order.
const AUTO_OPTION: usize = 0;
const MANUAL_OPTION: usize = 1;

/// The help bar title and line of each Options row.
const OPTION_HELP: [(&str, &str); 3] = [
    ("Auto-sort", "Automatically rearrange items."),
    ("Manual Sort", "Manually rearrange items."),
    ("Switch", "Display a different storage system."),
];

fn preserve_cursor(previous: &[InventoryItem], cursor: usize, next: &[InventoryItem]) -> usize {
    previous
        .get(cursor)
        .and_then(|selected| {
            next.iter().position(|item| {
                ViewHouseItemIdentity::from(item) == ViewHouseItemIdentity::from(selected)
            })
        })
        .unwrap_or_else(|| cursor.min(next.len().saturating_sub(1)))
}

/// The first row of a pane that keeps `cursor` visible in `total` rows, with
/// no blank row below the last one. A list that shrank scrolls back up.
fn clamp_start(cursor: usize, start: usize, total: usize) -> usize {
    start
        .min(cursor)
        .max(cursor.saturating_sub(VISIBLE_ROWS - 1))
        .min(total.saturating_sub(VISIBLE_ROWS))
}

#[allow(clippy::too_many_arguments)]
fn reconcile(
    scene: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    root: Option<Res<ItemDatRoot>>,
    presenter: Option<Res<ViewHousePresentationAvailable>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    sort: Option<Res<SortOptions>>,
    mut runtime: ResMut<ViewHouseRuntime>,
    mut screen: ResMut<ViewHouseScreen>,
    mut providers: ResMut<MenuProviders>,
) {
    runtime.suppress_keys = false;
    let snapshot = &scene.snapshot;
    if let Some(id) = snapshot.self_char_id {
        if runtime.remembered_for != Some(id) {
            runtime.remembered_container = None;
        }
        runtime.remembered_for = Some(id);
    }
    let source = root.as_ref().and_then(|root| root.0.as_ref());
    let context = snapshot
        .self_char_id
        .map(|id| (id, snapshot.zone_generation, snapshot.self_in_mog_house()));
    let changed = runtime.context.is_some()
        && (runtime.context != context || !source_matches(runtime.source.as_ref(), source));
    runtime.context = context;
    runtime.source = source.cloned();
    runtime.available = !changed
        && ready(snapshot)
        && source.is_some()
        && presenter.is_some()
        && input.is_some()
        && sort.is_some();
    if changed
        || !ready(snapshot)
        || source.is_none()
        || presenter.is_none()
        || input.is_none()
        || sort.is_none()
    {
        runtime.suppress_keys = owns_mode(&mode);
        runtime.selector_open = false;
        runtime.moogle = None;
        runtime.moogle_row = None;
        runtime.moogle_return = None;
        runtime.options_row = 0;
        runtime.switch_row = 0;
        let selector = std::mem::take(&mut screen.selector);
        if screen.active.take().is_some() || changed || selector != StorageSelector::ViewHouse {
            bump(&mut screen);
        }
        providers.clear_route(ROUTE);
        return;
    }
    if !owns_mode(&mode) {
        runtime.moogle = None;
        // Whether the rows survive leaving the Storage list was not observed.
        runtime.options_row = 0;
        runtime.switch_row = 0;
        let selector = std::mem::take(&mut screen.selector);
        if screen.active.take().is_some() || selector != StorageSelector::ViewHouse {
            bump(&mut screen);
        }
        return;
    }
    if let Some(previous) = screen.active.as_ref() {
        let next = container(previous.container).and_then(|left| {
            let order = &sort.as_ref()?.order;
            let open = |right| storage_view_panes(snapshot, left, right, order);
            // A right pane whose container went away shows the inventory again.
            container(previous.right_container)
                .and_then(open)
                .or_else(|| open(INVENTORY).filter(|_| left.id != INVENTORY.id))
        });
        // A command window has no container list to fall back to.
        if next.is_none() && previous.origin == StorageOrigin::Command {
            *mode = InputMode::World;
        }
        let next = next.map(|mut next| {
            next.origin = previous.origin;
            let bank = next.composition == StorageComposition::Bank;
            next.focused = if bank {
                previous.focused
            } else {
                StoragePane::Storage
            };
            // Only a bank window has the Options box.
            next.options = previous.options.filter(|_| bank);
            next.manual = previous.manual.filter(|_| bank);
            // The inventory's order is saved, so only its new rows move.
            if previous.container == next.container {
                let keep = next.container != INVENTORY.id;
                arrival_order(&previous.storage, &mut next.storage, keep);
            }
            if previous.right_container == next.right_container {
                let keep = next.right_container != INVENTORY.id;
                arrival_order(&previous.inventory, &mut next.inventory, keep);
            }
            next.storage_cursor =
                preserve_cursor(&previous.storage, previous.storage_cursor, &next.storage);
            next.inventory_cursor = preserve_cursor(
                &previous.inventory,
                previous.inventory_cursor,
                &next.inventory,
            );
            next.storage_start = clamp_start(
                next.storage_cursor,
                previous.storage_start,
                next.storage.len(),
            );
            next.inventory_start = clamp_start(
                next.inventory_cursor,
                previous.inventory_start,
                next.inventory.len(),
            );
            // A picked item that left the pane drops the pick, not the mode.
            if let Some(moving) = next.manual {
                let (rows, _, _) = next.rows(next.focused);
                let picked = moving
                    .picked
                    .filter(|slot| rows.iter().any(|item| item.index == *slot));
                next.manual = Some(StorageMove { picked });
            }
            // The count control survives a refresh while its stack stays.
            next.quantity = previous.quantity.and_then(|count| {
                let (rows, cursor, _) = next.rows(next.focused);
                let max = rows.get(cursor)?.quantity;
                (bank && max > 1).then(|| StackCount {
                    value: count.value.min(max),
                    held: count.held,
                    ..StackCount::new(max)
                })
            });
            next
        });
        if screen.active != next {
            screen.active = next;
            bump(&mut screen);
        }
    }
}

fn publish(
    scene: Res<SceneState>,
    screen: Res<ViewHouseScreen>,
    runtime: Res<ViewHouseRuntime>,
    mode: Res<InputMode>,
    mut providers: ResMut<MenuProviders>,
) {
    if !runtime.available || runtime.suppress_keys || !ready(&scene.snapshot) {
        return;
    }
    let moogle = runtime.moogle.is_some();
    let listed: Vec<Container> = if moogle {
        moogle_list(&scene.snapshot)
    } else {
        CONTAINERS.to_vec()
    };
    let active = screen.active.as_ref();
    let (title, counter, active_help) = active
        .map(|view| {
            if view.quantity.is_some() {
                (
                    kuluu_render::hud::view_house::QUANTITY_TITLE.into(),
                    None,
                    Some(kuluu_render::hud::view_house::QUANTITY_HELP.into()),
                )
            } else if let Some((title, help)) = options_help(view, moogle) {
                (title.into(), None, Some(help.into()))
            } else if view.manual.is_some() {
                let (title, counter) = pane_title(view);
                (title, Some(counter), Some(MOVE_ITEM_HINT.into()))
            } else {
                let (title, counter) = pane_title(view);
                (title, Some(counter), Some(move_hint(view)))
            }
        })
        .unwrap_or_else(|| {
            // The Moogle's list titles the help bar with the cursor row.
            let title = moogle
                .then(|| list_cursor(&mode))
                .flatten()
                .and_then(|row| listed.get(row))
                .map_or("View House", |container| moogle_row(*container).0);
            (title.into(), None, None)
        });
    let rows = listed
        .iter()
        .map(|container| MenuProviderRow {
            note: None,
            id: MenuRowId(u64::from(container.id)),
            label: container.label.into(),
            help: active_help.clone().unwrap_or_else(|| {
                if moogle {
                    moogle_row(*container).1.into()
                } else {
                    container.help.into()
                }
            }),
            enabled: selectable(&scene.snapshot, *container),
            action: MenuRowAction::Domain(MenuActionId(u64::from(container.id))),
        })
        .collect();
    providers
        .publish_presented(
            ROUTE,
            OWNER,
            MenuPageId::ROOT,
            MenuPageContent {
                title,
                rows,
                // Down on the Moogle list's last row returned to its first.
                vertical: if moogle {
                    MenuVerticalPolicy::Wrap
                } else {
                    MenuVerticalPolicy::Clamp
                },
                presentation: MenuPresentation {
                    surface: MenuSurface::FeatureOwned,
                    // The container list leaves the Commands box showing behind it.
                    retain_root_backdrop: active.is_none(),
                    counter,
                    underlined_row: None,
                    retain_route_root: false,
                    untitled_list: false,
                    sideways: None,
                },
            },
        )
        .expect("View House owns its unique container rows");
}

/// The focused pane's help bar title and item count.
fn pane_title(view: &StorageView) -> (String, (usize, usize)) {
    let title = match view.focused {
        StoragePane::Storage => view.caption.clone(),
        StoragePane::Inventory => container(view.right_container)
            .map(|entry| entry.title.to_owned())
            .unwrap_or_default(),
    };
    let (rows, _, _) = view.rows(view.focused);
    let capacity = usize::from(view.capacity_of(view.focused));
    (title, (rows.len(), capacity))
}

/// The help line of the focused pane, which names the container a move goes
/// to. The left pane shows it only on an item of a bank window.
fn move_hint(view: &StorageView) -> String {
    let (rows, cursor, _) = view.rows(view.focused);
    let shown = view.focused == StoragePane::Inventory
        || (view.composition == StorageComposition::Bank && rows.get(cursor).is_some());
    container(view.container_of(view.focused.other()))
        .filter(|_| shown)
        .map(|entry| entry.move_help.to_owned())
        .unwrap_or_default()
}

/// The help bar title and line while the Options box or the Switch list has
/// the cursor. The Switch list's storage rows reuse the help of the list
/// that opened the window.
fn options_help(view: &StorageView, moogle: bool) -> Option<(&'static str, &'static str)> {
    match view.options? {
        StorageOptionsFocus::Options(row) => OPTION_HELP.get(row).copied(),
        // The reference titles the prompt Items for either pane.
        StorageOptionsFocus::SortConfirm { .. } => Some(("Items", SORT_CONFIRM_HINT)),
        StorageOptionsFocus::Switch(row) => {
            let entry = view.switch_rows.get(row)?;
            if entry.container == ffxi_proto::map::container::LOC_INVENTORY {
                return Some(SWITCH_INVENTORY_HELP);
            }
            let container = container(entry.container)?;
            Some(if moogle {
                moogle_row(container)
            } else {
                (container.title, container.help)
            })
        }
    }
}

fn prepare_selector(
    mut mode: ResMut<InputMode>,
    scene: Res<SceneState>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    providers: Res<MenuProviders>,
    mut runtime: ResMut<ViewHouseRuntime>,
    mut cues: LevelCues,
) {
    let active = runtime.available && !runtime.suppress_keys && owns_mode(&mode);
    let opening = active && !runtime.selector_open;
    runtime.selector_open = active;
    if !opening {
        return;
    }
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    // Direct container commands have no parent. They use their own access rules.
    // Before the own house record the row refuses with the same sounds and no
    // line. The Moogle's list does not come through this row.
    let visitor = scene.snapshot.self_in_another_mog_house();
    let pending = runtime.moogle.is_none() && scene.snapshot.self_house_record_pending();
    if (visitor || pending) && stack.pop() {
        if visitor {
            feedback.write(CommandFeedbackEmitted(another_mog_house_refusal()));
        }
        // The row plays the error sound and then its own confirm
        // (docs/charts/audio-system-sound-triggers.md, "Refusals").
        cues.report([MenuCue::Refuse, MenuCue::Confirm]);
        runtime.selector_open = false;
        return;
    }
    let remembered = if runtime.moogle.is_some() {
        runtime.moogle_row
    } else {
        runtime.remembered_container
    };
    let Some(container) = remembered else {
        return;
    };
    let row = providers
        .projection(ROUTE, MenuPageId::ROOT)
        .filter(|projection| projection.presentation.surface == MenuSurface::FeatureOwned)
        .and_then(|projection| {
            projection
                .rows
                .iter()
                .position(|row| row.id == MenuRowId(u64::from(container)))
        });
    let Some(row) = row else {
        if runtime.moogle.is_some() {
            runtime.moogle_row = None;
        } else {
            runtime.remembered_container = None;
        }
        return;
    };
    if let Some(level) = stack.current_mut() {
        level.cursor = row;
    }
}

fn open_container(
    mut actions: MessageReader<ProviderMenuAction>,
    scene: Res<SceneState>,
    mode: Res<InputMode>,
    providers: Res<MenuProviders>,
    mut runtime: ResMut<ViewHouseRuntime>,
    sort: Option<Res<SortOptions>>,
    orders: Option<Res<StorageOrders>>,
    mut screen: ResMut<ViewHouseScreen>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    for action in actions.read() {
        let Some(sort) = sort.as_ref() else { continue };
        if !owns_mode(&mode)
            || !runtime.available
            || runtime.suppress_keys
            || screen.active.is_some()
            || action.selection.projection.route != ROUTE
            || action.selection.projection.page != MenuPageId::ROOT
            || !providers
                .resolve(action.selection)
                .is_ok_and(|row| row.action == MenuRowAction::Domain(action.action))
        {
            continue;
        }
        let InputMode::Menu(stack) = &*mode else {
            continue;
        };
        let selected = stack.current().and_then(|level| {
            providers
                .projection(ROUTE, MenuPageId::ROOT)?
                .rows
                .get(level.cursor)
        });
        if selected.is_none_or(|row| row.id != action.selection.row) {
            continue;
        }
        let Some(container) = CONTAINERS.iter().find(|container| {
            u64::from(container.id) == action.action.0 && action.selection.row.0 == action.action.0
        }) else {
            continue;
        };
        // The reference shows no refusal here.
        if held_after_job_choice(&scene.snapshot, *container)
            || awaits_house_record(&scene.snapshot, container.id)
        {
            continue;
        }
        if let Some(mut view) = storage_view(&scene.snapshot, *container, &sort.order) {
            apply_storage_order(&mut view, orders.as_deref());
            // Conservative native scope: only a successfully opened child updates retained container memory.
            runtime.remembered_container = Some(container.id);
            if let Some(notice) = locker_notice(&scene.snapshot, container.id) {
                feedback.write(CommandFeedbackEmitted(notice));
            }
            let own_house =
                scene.snapshot.self_in_mog_house() && !scene.snapshot.self_in_another_mog_house();
            // Read-only windows, Back, and every open outside the own house print
            // nothing (docs/moogle-storage-observations.md).
            if own_house && view.composition == StorageComposition::Bank {
                feedback.write(CommandFeedbackEmitted(CommandFeedback::MoogleLine {
                    index: system_message::MOOGLE_LOOK_AFTER_ITEMS,
                }));
            }
            screen.active = Some(view);
            bump(&mut screen);
        }
    }
}

/// The cursor row of the container list while View House owns the input.
fn list_cursor(mode: &InputMode) -> Option<usize> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    owns_mode(mode).then(|| stack.current().map(|level| level.cursor))?
}

/// Opens the Moogle's Storage list over the Commands menu the Mog Menu came
/// from. The Mog Menu is not drawn while the list is open.
fn open_moogle_list(
    mut request: ResMut<MoogleStorageRequest>,
    scene: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    mut runtime: ResMut<ViewHouseRuntime>,
    mut screen: ResMut<ViewHouseScreen>,
) {
    let Some(open) = request.0.take() else {
        return;
    };
    if !runtime.available || runtime.suppress_keys || !ready(&scene.snapshot) {
        tracing::warn!("moogle storage: the list cannot open yet");
        return;
    }
    let mut stack = open
        .origin
        .as_ref()
        .map_or_else(MenuStack::root, |origin| (*origin.parent).clone());
    stack.push(MenuKind::Provided {
        route: ROUTE,
        page: MenuPageId::ROOT,
    });
    *mode = InputMode::Menu(stack);
    runtime.moogle = Some(open);
    runtime.selector_open = false;
    screen.active = None;
    screen.selector = StorageSelector::Moogle;
    bump(&mut screen);
}

/// Escape on the Moogle's list reopens the Mog Menu, which the session
/// draws again on its Storage row. The list keeps the input until the next
/// frame applies the returned mode.
fn close_moogle_list(
    mode: &InputMode,
    runtime: &mut ViewHouseRuntime,
    providers: &MenuProviders,
    commands: &CommandTx,
) {
    let row = list_cursor(mode)
        .and_then(|row| providers.projection(ROUTE, MenuPageId::ROOT)?.rows.get(row))
        .and_then(|row| u8::try_from(row.id.0).ok());
    let Some(open) = runtime.moogle.as_ref() else {
        return;
    };
    runtime.moogle_row = row;
    runtime.moogle_return = Some(if commands.0.try_send(AgentCommand::OpenMogMenu).is_err() {
        tracing::warn!("moogle storage: the Mog Menu request was dropped");
        InputMode::World
    } else {
        match open.origin.clone() {
            Some(origin) => InputMode::Dialog(DialogCursor {
                mog_house_origin: Some(MogHouseMenuOrigin {
                    opened: false,
                    ..origin
                }),
                ..Default::default()
            }),
            // The session's frame enters Dialog mode from the world.
            None => InputMode::World,
        }
    });
}

/// Hands the input back from a closed Moogle list.
fn apply_moogle_return(
    mode: &mut InputMode,
    runtime: &mut ViewHouseRuntime,
    screen: &mut ViewHouseScreen,
) {
    let Some(next) = runtime.moogle_return.take() else {
        return;
    };
    runtime.moogle = None;
    *mode = next;
    screen.selector = StorageSelector::ViewHouse;
    bump(screen);
}

fn locker_leased(snapshot: &SceneSnapshot) -> bool {
    snapshot
        .storage_access
        .as_ref()
        .is_some_and(|facts| facts.locker_access)
}

/// Whether the house record test keeps `container` closed: the Mog Safe, Mog
/// Safe 2, Storage and a leased Mog Locker before the own house record arrives.
/// A locker without a lease is answered before the test
/// (docs/charts/slash-commands-mog-house-words.md, The record test elsewhere).
fn awaits_house_record(snapshot: &SceneSnapshot, container: u8) -> bool {
    use ffxi_proto::map::container::{LOC_MOGLOCKER, LOC_MOGSAFE, LOC_MOGSAFE2, LOC_STORAGE};
    snapshot.self_house_record_pending()
        && (matches!(container, LOC_MOGSAFE | LOC_MOGSAFE2 | LOC_STORAGE)
            || (container == LOC_MOGLOCKER && locker_leased(snapshot)))
}

/// The line the reference prints as the Mog Locker opens inside a Mog House
/// without a lease; the window still opens read-only. Outdoors it prints
/// nothing (docs/storage-opening-feedback-observations.json).
fn locker_notice(snapshot: &SceneSnapshot, container: u8) -> Option<CommandFeedback> {
    (container == ffxi_proto::map::container::LOC_MOGLOCKER
        && snapshot.self_in_mog_house()
        && !locker_leased(snapshot))
    .then(|| {
        CommandFeedback::game_message(MessageResource::Errors, error_message::NO_MOG_LOCKER_ACCESS)
    })
}

/// The Moogle's line as a container command opens its window in the own Mog
/// House. The Mog Locker, Mog Satchel and Mog Safe 2 were not observed
/// opening there, and the Recycling Bin printed nothing
/// (docs/command-sweep-npc-player-moghouse-paired-observations-implement-0e8f-w86-20261225.json).
fn command_moogle_line(snapshot: &SceneSnapshot, container: u8) -> Option<CommandFeedback> {
    use ffxi_proto::map::container::{
        LOC_MOGCASE, LOC_MOGSACK, LOC_MOGSAFE, LOC_STORAGE, LOC_WARDROBE, LOC_WARDROBE2,
        LOC_WARDROBE3, LOC_WARDROBE4, LOC_WARDROBE5, LOC_WARDROBE6, LOC_WARDROBE7, LOC_WARDROBE8,
    };
    let listed = matches!(
        container,
        LOC_MOGSAFE
            | LOC_STORAGE
            | LOC_MOGSACK
            | LOC_MOGCASE
            | LOC_WARDROBE
            | LOC_WARDROBE2
            | LOC_WARDROBE3
            | LOC_WARDROBE4
            | LOC_WARDROBE5
            | LOC_WARDROBE6
            | LOC_WARDROBE7
            | LOC_WARDROBE8
    );
    (listed && snapshot.self_in_mog_house() && !snapshot.self_in_another_mog_house()).then_some(
        CommandFeedback::MoogleLine {
            index: system_message::MOOGLE_LOOK_AFTER_ITEMS,
        },
    )
}

/// What a container command prints instead of opening its window, when the
/// character cannot use the container here.
fn command_refusal(
    snapshot: &SceneSnapshot,
    container: Container,
    line: &str,
) -> Option<CommandFeedback> {
    use ffxi_proto::map::container::{LOC_MOGSAFE, LOC_MOGSAFE2, LOC_MOGSATCHEL, LOC_STORAGE};
    let selectable = selectable(snapshot, container);
    // The line of a missing Mog Safe 2 comes before the hold and the house
    // record test.
    if (held_after_job_choice(snapshot, container) || awaits_house_record(snapshot, container.id))
        && (selectable || container.id != LOC_MOGSAFE2)
    {
        return Some(CommandFeedback::CommandError {
            echo: line.to_owned(),
        });
    }
    if !selectable {
        return Some(match container.id {
            LOC_MOGSATCHEL => CommandFeedback::CommandError {
                echo: line.to_owned(),
            },
            LOC_MOGSAFE2 => CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::CANNOT_USE_NOW,
            ),
            _ => CommandFeedback::Silent,
        });
    }
    // The reference refused the Mog Safe and Storage in another character's
    // Mog House. An unlocked Mog Safe 2 was not observed there; it is refused
    // with them.
    (matches!(container.id, LOC_MOGSAFE | LOC_MOGSAFE2 | LOC_STORAGE)
        && snapshot.self_in_another_mog_house())
    .then(another_mog_house_refusal)
}

/// Whether the hold after a job choice keeps `container` closed. The Recycling Bin has no hold
/// (docs/charts/packet-request-bytes.md, Hold after a job choice).
fn held_after_job_choice(snapshot: &SceneSnapshot, container: Container) -> bool {
    snapshot.moogle_menu_held && container.id != ffxi_proto::map::container::LOC_RECYCLEBIN
}

fn another_mog_house_refusal() -> CommandFeedback {
    CommandFeedback::game_message(MessageResource::Errors, error_message::ANOTHER_MOG_HOUSE)
}

/// Answers a typed container command: opens the window alone, or prints the
/// reference's refusal (docs/storage-command-observations.json). While any
/// other window holds the input it prints the close-window line, which the
/// reference was observed to print with a storage window open. The engaged
/// Commands list, which the player cannot close, does not count as one.
#[allow(clippy::too_many_arguments)]
fn open_from_command(
    mut issued: MessageReader<StorageCommandIssued>,
    scene: Res<SceneState>,
    sort: Option<Res<SortOptions>>,
    orders: Option<Res<StorageOrders>>,
    bridge: ProviderMenuBridge,
    runtime: Res<ViewHouseRuntime>,
    mut mode: ResMut<InputMode>,
    mut screen: ResMut<ViewHouseScreen>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    for request in issued.read() {
        let Some(container) = container(request.container) else {
            continue;
        };
        if !mode.at_base() {
            feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::CLOSE_OPEN_WINDOW,
            )));
            continue;
        }
        let snapshot = &scene.snapshot;
        let drawable = runtime.available && !runtime.suppress_keys && ready(snapshot);
        if let Some(refusal) =
            command_refusal(snapshot, container, &request.line).filter(|_| drawable)
        {
            feedback.write(CommandFeedbackEmitted(refusal));
            continue;
        }
        let opened = sort
            .as_ref()
            .filter(|_| drawable)
            .and_then(|sort| storage_view(snapshot, container, &sort.order))
            .zip(bridge.open_direct(MenuKind::Provided {
                route: ROUTE,
                page: MenuPageId::ROOT,
            }));
        let Some((mut view, next)) = opened else {
            tracing::warn!(
                container = container.id,
                "storage command: the window cannot open yet"
            );
            continue;
        };
        if let Some(notice) = locker_notice(snapshot, container.id) {
            feedback.write(CommandFeedbackEmitted(notice));
        }
        if let Some(line) = command_moogle_line(snapshot, container.id) {
            feedback.write(CommandFeedbackEmitted(line));
        }
        view.origin = StorageOrigin::Command;
        apply_storage_order(&mut view, orders.as_deref());
        *mode = next;
        screen.active = Some(view);
        bump(&mut screen);
    }
}

/// The containers in the order the held step walks them.
const STEP_ORDER: [u8; 16] = [0, 1, 9, 2, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 16];

/// The usable container one step from the focused pane's, wrapping at both ends. The other pane's
/// container is skipped, and the Recycling Bin is outside the walk.
fn stepped_container(view: &StorageView, forward: bool) -> Option<u8> {
    let open = view.container_of(view.focused);
    let waiting = view.container_of(view.focused.other());
    let at = STEP_ORDER.iter().position(|id| *id == open)?;
    let len = STEP_ORDER.len();
    (1..len)
        .map(|step| STEP_ORDER[(at + if forward { step } else { len - step }) % len])
        .find(|id| {
            *id != waiting
                && (*id == INVENTORY.id
                    || view
                        .switch_rows
                        .iter()
                        .any(|row| row.enabled && row.container == *id))
        })
}

/// The window after the focused pane takes the container `id`. The other pane keeps its rows and
/// its cursor.
fn stepped_view(
    snapshot: &SceneSnapshot,
    view: &StorageView,
    id: u8,
    inventory_order: &[u8],
    orders: Option<&StorageOrders>,
) -> Option<StorageView> {
    let (left, right) = match view.focused {
        StoragePane::Storage => (id, view.right_container),
        StoragePane::Inventory => (view.container, id),
    };
    let mut next = storage_view_panes(
        snapshot,
        container(left)?,
        container(right)?,
        inventory_order,
    )?;
    apply_storage_order(&mut next, orders);
    next.origin = view.origin;
    next.focused = view.focused;
    match view.focused.other() {
        StoragePane::Storage => {
            next.storage.clone_from(&view.storage);
            next.storage_cursor = view.storage_cursor;
            next.storage_start = view.storage_start;
        }
        StoragePane::Inventory => {
            next.inventory.clone_from(&view.inventory);
            next.inventory_cursor = view.inventory_cursor;
            next.inventory_start = view.inventory_start;
        }
    }
    Some(next)
}

/// What Left and Right do in a bank window while a modifier is held.
#[derive(Debug, PartialEq, Eq)]
enum HeldSideways {
    /// No modifier is held, or the key is neither of the two.
    Plain,
    /// The focused pane took the key.
    Taken,
    /// The focused pane shows this container.
    Open(u8),
}

/// A held modifier pages the focused pane, or steps it to another container
/// (docs/charts/input-window-gamepad.md).
fn held_sideways(
    view: &mut StorageView,
    key: &bevy::input::keyboard::Key,
    bindings: &Bindings,
    turn: SidewaysTurn,
) -> HeldSideways {
    let forward = bindings.matches_logical(Action::NavRight, key);
    if view.composition != StorageComposition::Bank
        || view.quantity.is_some()
        || !turn.pages()
        || !(forward || bindings.matches_logical(Action::NavLeft, key))
    {
        return HeldSideways::Plain;
    }
    if turn == SidewaysTurn::Step && view.container != RECYCLE_BIN.id {
        return stepped_container(view, forward).map_or(HeldSideways::Taken, HeldSideways::Open);
    }
    let (total, cursor, start) = match view.focused {
        StoragePane::Storage => (
            view.storage.len(),
            &mut view.storage_cursor,
            &mut view.storage_start,
        ),
        StoragePane::Inventory => (
            view.inventory.len(),
            &mut view.inventory_cursor,
            &mut view.inventory_start,
        ),
    };
    let mut window = ListViewport { start: *start };
    *cursor = window.page_rows_keeping_row(*cursor, total, VISIBLE_ROWS, forward);
    *start = window.start;
    HeldSideways::Taken
}

fn navigate_storage(
    view: &mut StorageView,
    key: &bevy::input::keyboard::Key,
    bindings: &Bindings,
) -> bool {
    if bindings.matches_logical(Action::NavCancel, key) {
        return true;
    }
    if view.composition == StorageComposition::Bank {
        if bindings.matches_logical(Action::NavRight, key) {
            focus_pane(view, StoragePane::Inventory);
        }
        if bindings.matches_logical(Action::NavLeft, key) {
            focus_pane(view, StoragePane::Storage);
        }
    }
    step_pane_cursor(view, key, bindings);
    false
}

/// Gives the keys to `pane`. Its cursor goes to the drawn row that the other pane's cursor is on,
/// or to its last item (docs/charts/input-window-gamepad.md, "Page modifier").
fn focus_pane(view: &mut StorageView, pane: StoragePane) {
    if view.focused == pane {
        return;
    }
    let onto = |row: usize, start: usize, len: usize| (start + row).min(len.saturating_sub(1));
    match pane {
        StoragePane::Inventory => {
            let row = view.storage_cursor.saturating_sub(view.storage_start);
            view.inventory_cursor = onto(row, view.inventory_start, view.inventory.len());
        }
        StoragePane::Storage => {
            let row = view.inventory_cursor.saturating_sub(view.inventory_start);
            view.storage_cursor = onto(row, view.storage_start, view.storage.len());
        }
    }
    view.focused = pane;
}

/// Up and Down move the focused pane's cursor and stop at both ends.
fn step_pane_cursor(view: &mut StorageView, key: &bevy::input::keyboard::Key, bindings: &Bindings) {
    let (rows, cursor, start) = match view.focused {
        StoragePane::Storage => (
            &view.storage,
            &mut view.storage_cursor,
            &mut view.storage_start,
        ),
        StoragePane::Inventory => (
            &view.inventory,
            &mut view.inventory_cursor,
            &mut view.inventory_start,
        ),
    };
    if bindings.matches_logical(Action::NavUp, key) {
        *cursor = cursor.saturating_sub(1);
    }
    if bindings.matches_logical(Action::NavDown, key) {
        *cursor = (*cursor + 1).min(rows.len().saturating_sub(1));
    }
    *start = clamp_start(*cursor, *start, rows.len());
}

/// What a key did in a bank window's transfer step.
enum Transfer {
    /// The key is not a transfer key; the panes handle it.
    Ignored,
    /// The transfer step took the key. It may ask for a move.
    Handled(Option<AgentCommand>),
}

/// The move that Enter asks for in a bank window: the item under the focused
/// pane's cursor goes to the other pane's container. The reference moved a
/// single item at once, with no prompt, and opened the count control
/// (`No. of Items`) for a stack of two or more
/// (kuluu-next-f6s0.24.1.1, kuluu-next-f6s0.24.1.4). Locked items stay,
/// because the server refuses to move them. Escape inside the count control
/// is not observed; it returns to the panes and moves nothing.
fn transfer(
    view: &mut StorageView,
    key: &bevy::input::keyboard::Key,
    bindings: &Bindings,
) -> Transfer {
    if view.composition != StorageComposition::Bank {
        return Transfer::Ignored;
    }
    if let Some(count) = view.quantity.as_mut() {
        if bindings.matches_logical(Action::NavUp, key) {
            count.up();
        } else if bindings.matches_logical(Action::NavDown, key) {
            count.down();
        } else if bindings.matches_logical(Action::NavLeft, key) {
            count.left();
        } else if bindings.matches_logical(Action::NavRight, key) {
            count.right();
        } else if bindings.matches_logical(Action::NavCancel, key) {
            view.quantity = None;
        } else if bindings.matches_logical(Action::NavConfirm, key) {
            let chosen = count.value;
            view.quantity = None;
            return Transfer::Handled(moved_item(view).map(|(item, to_container)| {
                AgentCommand::MoveItem {
                    quantity: chosen.min(item.quantity),
                    from_container: item.container,
                    to_container,
                    from_slot: item.index,
                    to_slot: None,
                }
            }));
        }
        return Transfer::Handled(None);
    }
    if !bindings.matches_logical(Action::NavConfirm, key) {
        return Transfer::Ignored;
    }
    let Some((item, to_container)) = moved_item(view) else {
        return Transfer::Handled(None);
    };
    if item.quantity > 1 {
        view.quantity = Some(StackCount::new(item.quantity));
        return Transfer::Handled(None);
    }
    Transfer::Handled(Some(AgentCommand::MoveItem {
        quantity: item.quantity,
        from_container: item.container,
        to_container,
        from_slot: item.index,
        to_slot: None,
    }))
}

/// The item under the focused pane's cursor and the container Enter moves it
/// to, which is the other pane's. Locked and unselectable items do not move.
/// Nothing moves into a full pane: with the inventory at 30/30 the reference
/// opened no count control for a Mog Safe stack and moved nothing
/// (kuluu-next-f6s0.24.1.6). The two panes never show one container.
fn moved_item(view: &StorageView) -> Option<(&InventoryItem, u8)> {
    let (rows, cursor, _) = view.rows(view.focused);
    let item = rows.get(cursor)?;
    let to = view.focused.other();
    (pane_has_room(view, to) && !item.locked && !item.unselectable)
        .then_some((item, view.container_of(to)))
}

fn pane_has_room(view: &StorageView, pane: StoragePane) -> bool {
    view.rows(pane).0.len() < usize::from(view.capacity_of(pane))
}

/// Whether the cursor is on a furnishing of the other floor.
fn other_floor_row(view: &StorageView, snapshot: &SceneSnapshot) -> bool {
    let (rows, cursor, _) = view.rows(view.focused);
    view.composition == StorageComposition::Bank
        && view.quantity.is_none()
        && pane_has_room(view, view.focused.other())
        && rows
            .get(cursor)
            .is_some_and(|item| on_other_floor(item, snapshot))
}

/// Moves a list cursor one row up or down. Both lists beside the window wrap
/// at either end, as the reference's did.
fn wrap_step(cursor: usize, len: usize, down: bool) -> usize {
    match (len, down) {
        (0, _) => 0,
        (_, true) => (cursor + 1) % len,
        (_, false) => cursor.checked_sub(1).unwrap_or(len - 1).min(len - 1),
    }
}

/// What Enter chose in the Options box or the Switch list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OptionsChoice {
    /// Auto's prompt answered Yes.
    AutoSort,
    /// An enabled storage row of the Switch list.
    Open(u8),
}

/// Handles a key while the Options box, Auto's prompt or the Switch list has
/// the input. The Inventory row of the Switch list does nothing.
fn navigate_options(
    view: &mut StorageView,
    key: &bevy::input::keyboard::Key,
    bindings: &Bindings,
    runtime: &mut ViewHouseRuntime,
) -> Option<OptionsChoice> {
    let up = bindings.matches_logical(Action::NavUp, key);
    let down = bindings.matches_logical(Action::NavDown, key);
    let confirm = bindings.matches_logical(Action::NavConfirm, key);
    let cancel = bindings.matches_logical(Action::NavCancel, key);
    match view.options? {
        StorageOptionsFocus::Options(row) => {
            if cancel || bindings.matches_logical(Action::SelectActiveWindow, key) {
                view.options = None;
            } else if up || down {
                runtime.options_row = wrap_step(row, OPTION_BUTTONS.len(), down);
                view.options = Some(StorageOptionsFocus::Options(runtime.options_row));
            } else if confirm && row == AUTO_OPTION {
                view.options = Some(StorageOptionsFocus::SortConfirm { yes: false });
            } else if confirm && row == MANUAL_OPTION {
                enter_manual(view);
            } else if confirm && row == SWITCH_OPTION {
                let row = runtime
                    .switch_row
                    .min(view.switch_rows.len().saturating_sub(1));
                view.options = Some(StorageOptionsFocus::Switch(row));
            }
            None
        }
        StorageOptionsFocus::SortConfirm { yes } => {
            if up || down {
                view.options = Some(StorageOptionsFocus::SortConfirm { yes: !yes });
            } else if confirm && yes {
                view.options = None;
                return Some(OptionsChoice::AutoSort);
            } else if confirm || cancel {
                view.options = Some(StorageOptionsFocus::Options(AUTO_OPTION));
            }
            None
        }
        StorageOptionsFocus::Switch(row) => {
            if cancel {
                view.options = Some(StorageOptionsFocus::Options(SWITCH_OPTION));
            } else if up || down {
                runtime.switch_row = wrap_step(row, view.switch_rows.len(), down);
                view.options = Some(StorageOptionsFocus::Switch(runtime.switch_row));
            } else if confirm {
                return view
                    .switch_rows
                    .get(row)
                    .filter(|entry| {
                        entry.enabled
                            && entry.container != ffxi_proto::map::container::LOC_INVENTORY
                    })
                    .map(|entry| OptionsChoice::Open(entry.container));
            }
            None
        }
    }
}

/// The row that a key finds in a storage window. A row is dim when Enter does nothing on it.
fn row_under_cursor(view: &StorageView, snapshot: &SceneSnapshot) -> Option<CursorRowState> {
    let open = match view.options {
        Some(StorageOptionsFocus::Switch(row)) => view.switch_rows.get(row)?.enabled,
        Some(_) => true,
        None => {
            let (rows, cursor, _) = view.rows(view.focused);
            let item = rows.get(cursor)?;
            match view.manual {
                Some(StorageMove { picked: None }) => true,
                Some(_) => !dim_destination(item, view.focused, snapshot),
                None if view.composition == StorageComposition::Bank => {
                    moved_item(view).is_some() && !other_floor_row(view, snapshot)
                }
                None => return None,
            }
        }
    };
    Some(CursorRowState::of(open))
}

/// Manual's move mode takes the focused pane's cursor, on its first row.
fn enter_manual(view: &mut StorageView) {
    view.options = None;
    view.manual = Some(StorageMove::default());
    match view.focused {
        StoragePane::Storage => (view.storage_cursor, view.storage_start) = (0, 0),
        StoragePane::Inventory => (view.inventory_cursor, view.inventory_start) = (0, 0),
    }
}

/// The reference refused Enter on a dim destination such as a placed
/// furnishing.
fn dim_destination(item: &InventoryItem, pane: StoragePane, snapshot: &SceneSnapshot) -> bool {
    item.locked
        || item.unselectable
        || ((pane == StoragePane::Inventory
            || item.container == ffxi_proto::map::container::LOC_INVENTORY)
            && (item_ui::is_equipped(item, snapshot)
                || item_ui::is_equipped_linkshell(item, snapshot)))
}

/// Handles a key in Manual's move mode. The pane keeps the input: Left and
/// Right do nothing. Escape drops a pick, then returns to Options on Manual.
/// Returns whether Enter reordered the pane.
fn manual_keys(
    view: &mut StorageView,
    key: &bevy::input::keyboard::Key,
    bindings: &Bindings,
    snapshot: &SceneSnapshot,
) -> bool {
    let Some(moving) = view.manual else {
        return false;
    };
    if bindings.matches_logical(Action::NavCancel, key) {
        if moving.picked.is_some() {
            view.manual = Some(StorageMove::default());
        } else {
            view.manual = None;
            view.options = Some(StorageOptionsFocus::Options(MANUAL_OPTION));
        }
        return false;
    }
    if !bindings.matches_logical(Action::NavConfirm, key) {
        step_pane_cursor(view, key, bindings);
        return false;
    }
    let pane = view.focused;
    let (rows, to) = match pane {
        StoragePane::Storage => (&mut view.storage, view.storage_cursor),
        StoragePane::Inventory => (&mut view.inventory, view.inventory_cursor),
    };
    let Some(target) = rows.get(to) else {
        return false;
    };
    let Some(picked) = moving.picked else {
        view.manual = Some(StorageMove {
            picked: Some(target.index),
        });
        return false;
    };
    if dim_destination(target, pane, snapshot) {
        return false;
    }
    view.manual = Some(StorageMove::default());
    let Some(from) = rows.iter().position(|item| item.index == picked) else {
        return false;
    };
    let item = rows.remove(from);
    rows.insert(to.min(rows.len()), item);
    from != to
}

/// Auto Yes on the focused pane. Type 1 orders it by DAT sort value then item
/// id, as the Items window does; Type 2 keeps the order
/// (docs/items-auto-sort-observations.md). The cursor keeps its row.
fn auto_sort_pane(view: &mut StorageView, values: &ItemSortValues, kind: ItemSortType) {
    if kind != ItemSortType::One {
        return;
    }
    let rows = match view.focused {
        StoragePane::Storage => &mut view.storage,
        StoragePane::Inventory => &mut view.inventory,
    };
    rows.sort_by_key(|item| (values.key(item.item_no), item.index));
}

/// Keeps the focused pane's order: the inventory's in [`SortOptions`], which
/// the Items window shows too, a storage container's in [`StorageOrders`].
fn keep_pane_order(
    view: &StorageView,
    sort: Option<&mut SortOptions>,
    orders: Option<&mut StorageOrders>,
) {
    let (rows, _, _) = view.rows(view.focused);
    let slots: Vec<u8> = rows.iter().map(|item| item.index).collect();
    let container = view.container_of(view.focused);
    if container == ffxi_proto::map::container::LOC_INVENTORY {
        if let Some(sort) = sort {
            sort.order = slots;
        }
    } else if let Some(orders) = orders {
        orders.0.insert(container, slots);
    }
}

/// Numpad+ in a bank window focuses the Options box on its last row.
fn focus_options(
    view: &mut StorageView,
    key: &bevy::input::keyboard::Key,
    bindings: &Bindings,
    runtime: &ViewHouseRuntime,
) -> bool {
    let focus = view.options.is_none()
        && view.manual.is_none()
        && view.composition == StorageComposition::Bank
        && bindings.matches_logical(Action::SelectActiveWindow, key);
    if focus {
        view.options = Some(StorageOptionsFocus::Options(runtime.options_row));
    }
    focus
}

fn storage_keys(
    mut events: KeyEventStreams,
    mut mode: ResMut<InputMode>,
    bindings: Res<Bindings>,
    mut runtime: ResMut<ViewHouseRuntime>,
    cutscene: Option<Res<kuluu_render::cutscene::CutsceneMode>>,
    scene: Res<SceneState>,
    providers: Option<Res<MenuProviders>>,
    commands: Option<Res<CommandTx>>,
    mut claims: ResMut<WorldKeyClaims>,
    mut screen: ResMut<ViewHouseScreen>,
    mut sort: Option<ResMut<SortOptions>>,
    mut orders: Option<ResMut<StorageOrders>>,
    sort_values: Option<Res<ItemSortValues>>,
    auto_sort: Option<Res<ItemAutoSort>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut cues: LevelCues,
) {
    let keys: Vec<_> = events
        .keyboard
        .read()
        .chain(events.pad.read().map(|event| &event.0))
        .filter(|event| event.state == bevy::input::ButtonState::Pressed)
        .map(|event| event.logical_key.clone())
        .collect();
    apply_moogle_return(&mut mode, &mut runtime, &mut screen);
    let active = owns_mode(&mode) && screen.active.is_some();
    let moogle_list = owns_mode(&mode)
        && screen.active.is_none()
        && runtime.moogle.is_some()
        && !runtime.suppress_keys;
    if moogle_list {
        let (Some(commands), Some(providers)) = (commands.as_ref(), providers.as_ref()) else {
            return;
        };
        if let Some(key) = keys
            .iter()
            .find(|key| bindings.matches_logical(Action::NavCancel, key))
        {
            claims.claim(key);
            close_moogle_list(&mode, &mut runtime, providers, commands);
        }
        return;
    }
    if !active && !runtime.suppress_keys {
        return;
    }
    if cutscene.as_ref().is_some_and(|mode| mode.active) && scene.snapshot.dialog.is_some() {
        return;
    }
    for key in keys {
        // Claims cover the entire batch, including keys following the cancel that closes the pane.
        claims.claim(&key);
        if let Some(view) = screen.active.as_mut().filter(|_| active) {
            let before = view.clone();
            let sideways = if view.options.is_some() || view.manual.is_some() {
                HeldSideways::Plain
            } else {
                held_sideways(view, &key, &bindings, events.modifiers.sideways())
            };
            let row = row_under_cursor(view, &scene.snapshot);
            if let HeldSideways::Open(id) = sideways {
                if let Some(next) = sort.as_ref().and_then(|sort| {
                    stepped_view(&scene.snapshot, view, id, &sort.order, orders.as_deref())
                }) {
                    screen.active = Some(next);
                    bump(&mut screen);
                }
            } else if view.options.is_some() {
                let choice = navigate_options(view, &key, &bindings, &mut runtime);
                let origin = view.origin;
                let right = view.right_container;
                if choice == Some(OptionsChoice::AutoSort) {
                    let fallback = ItemSortValues::default();
                    auto_sort_pane(
                        view,
                        sort_values.as_deref().unwrap_or(&fallback),
                        auto_sort.as_ref().map(|auto| auto.kind).unwrap_or_default(),
                    );
                    let inventory = view.container_of(view.focused)
                        == ffxi_proto::map::container::LOC_INVENTORY;
                    if let Some(sort) = sort.as_mut().filter(|_| inventory) {
                        sort.auto = true;
                    }
                    keep_pane_order(view, sort.as_deref_mut(), orders.as_deref_mut());
                    let command = AgentCommand::StackInventory {
                        container: view.container_of(view.focused),
                    };
                    if let Some(commands) = commands.as_ref() {
                        if commands.0.try_send(command).is_err() {
                            warn!("view house: command channel full; sort dropped");
                        }
                    }
                }
                // The chosen container replaces the window in place. Escape
                // from it still returns to the row that opened the first one.
                if let Some(mut next) = match choice {
                    Some(OptionsChoice::Open(id)) => container(id),
                    _ => None,
                }
                .zip(sort.as_ref())
                .zip(container(right))
                .and_then(|((left, sort), right)| {
                    storage_view_panes(&scene.snapshot, left, right, &sort.order)
                }) {
                    next.origin = origin;
                    apply_storage_order(&mut next, orders.as_deref());
                    screen.active = Some(next);
                }
                if screen.active.as_ref() != Some(&before) {
                    bump(&mut screen);
                }
            } else if sideways == HeldSideways::Taken {
                if screen.active.as_ref() != Some(&before) {
                    bump(&mut screen);
                }
            } else if view.manual.is_some() {
                if manual_keys(view, &key, &bindings, &scene.snapshot) {
                    keep_pane_order(view, sort.as_deref_mut(), orders.as_deref_mut());
                }
                if screen.active.as_ref() != Some(&before) {
                    bump(&mut screen);
                }
            } else if focus_options(view, &key, &bindings, &runtime) {
                bump(&mut screen);
            } else if bindings.matches_logical(Action::NavConfirm, &key)
                && other_floor_row(view, &scene.snapshot)
            {
                feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
                    MessageResource::Notices,
                    notice_message::OTHER_FLOOR,
                )));
            } else if let Transfer::Handled(command) = transfer(view, &key, &bindings) {
                // The panes follow the server's inventory update.
                if let (Some(command), Some(commands)) = (command, commands.as_ref()) {
                    if commands.0.try_send(command).is_err() {
                        warn!("view house: command channel full; item move dropped");
                    }
                }
                if screen.active.as_ref() != Some(&before) {
                    bump(&mut screen);
                }
            } else if navigate_storage(view, &key, &bindings) {
                // A command window closes to the world; one opened from the
                // container list returns to the list.
                if view.origin == StorageOrigin::Command {
                    *mode = InputMode::World;
                }
                screen.active = None;
                bump(&mut screen);
            } else if screen.active.as_ref() != Some(&before) {
                bump(&mut screen);
            }
            let after = screen.active.as_ref();
            cues.report(storage_cue(&key, &bindings, &before, after, row));
        }
    }
}

fn select_pointer(screen: &mut ViewHouseScreen, selection: ViewHouseRowSelection) {
    if screen.revision != selection.revision {
        return;
    }
    let Some(view) = screen.active.as_mut() else {
        return;
    };
    if view.focused != selection.pane || view.options.is_some() {
        return;
    }
    let (rows, cursor, start) = match selection.pane {
        StoragePane::Storage => (
            &view.storage,
            &mut view.storage_cursor,
            &mut view.storage_start,
        ),
        StoragePane::Inventory => (
            &view.inventory,
            &mut view.inventory_cursor,
            &mut view.inventory_start,
        ),
    };
    let item = rows.get(selection.row).map(ViewHouseItemIdentity::from);
    if item != selection.item || (item.is_none() && (!rows.is_empty() || selection.row != 0)) {
        return;
    }
    if *cursor != selection.row {
        *cursor = selection.row;
        *start = clamp_start(*cursor, *start, rows.len());
        bump(screen);
    }
}

fn storage_pointer(
    mut hovered: MessageReader<ViewHouseRowHovered>,
    mut pressed: MessageReader<ViewHouseRowPressed>,
    mode: Res<InputMode>,
    providers: Res<MenuProviders>,
    mut screen: ResMut<ViewHouseScreen>,
) {
    let selections: Vec<_> = hovered
        .read()
        .map(|event| event.0)
        .chain(pressed.read().map(|event| event.0))
        .collect();
    if !owns_mode(&mode)
        || !providers
            .projection(ROUTE, MenuPageId::ROOT)
            .is_some_and(|projection| projection.presentation.surface == MenuSurface::FeatureOwned)
    {
        return;
    }
    for selection in selections {
        select_pointer(&mut screen, selection);
    }
}

fn reset(
    mut screen: ResMut<ViewHouseScreen>,
    mut runtime: ResMut<ViewHouseRuntime>,
    request: Option<ResMut<MoogleStorageRequest>>,
    mut providers: ResMut<MenuProviders>,
) {
    if let Some(mut request) = request {
        request.0 = None;
    }
    screen.active = None;
    screen.selector = StorageSelector::ViewHouse;
    bump(&mut screen);
    *runtime = ViewHouseRuntime {
        remembered_container: runtime.remembered_container,
        remembered_for: runtime.remembered_for,
        ..default()
    };
    providers.clear_route(ROUTE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use kuluu_render::{MenuStack, Target};
    use kuluu_snapshot::{ContainerView, StorageAccessFacts};

    fn snapshot(inside: bool, positive: bool) -> SceneSnapshot {
        let mut snapshot = SceneSnapshot {
            stage: Stage::InZone,
            self_char_id: Some(3),
            inventory_initial_load_complete: true,
            mh_2f_unlocked: Some(positive),
            storage_access: Some(StorageAccessFacts {
                legacy_display_capacities: vec![30; 18],
                satchel_selectable: positive,
                locker_access: inside && positive,
            }),
            ..default()
        };
        if inside {
            snapshot.myroom = Some(kuluu_snapshot::MyRoom {
                model: 1,
                sub_map: 0,
            });
        }
        for id in 0..18 {
            snapshot.containers.push(ContainerView {
                id,
                capacity: match id {
                    0 => 30,
                    1 | 9 => 50,
                    2 | 6 => 0,
                    4 | 5 if !positive => 0,
                    _ => 80,
                },
                items: Vec::new(),
            });
        }
        if let Some(facts) = snapshot.storage_access.as_mut() {
            facts.legacy_display_capacities[4] = if positive { 30 } else { 0 };
        }
        snapshot
    }

    fn mode() -> InputMode {
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 15;
        stack.push(MenuKind::Provided {
            route: ROUTE,
            page: MenuPageId::ROOT,
        });
        InputMode::Menu(stack)
    }

    fn item(index: u8, item_no: u16) -> InventoryItem {
        InventoryItem {
            container: 0,
            index,
            item_no,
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

    fn six_item_snapshot() -> SceneSnapshot {
        let mut data = snapshot(false, true);
        data.containers[0].items = [13005, 12883, 12631, 12754, 16534, 536]
            .into_iter()
            .enumerate()
            .map(|(index, id)| item(index as u8 + 1, id))
            .collect();
        data
    }

    fn policy_app(data: SceneSnapshot) -> (App, std::path::PathBuf) {
        // Parallel tests can read the same clock value, so a counter names
        // the directory.
        static NEXT_DIR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "kuluu-view-house-order-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_DIR.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
        std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
        let source = Arc::new(DatRoot::open(&path).unwrap().with_overlays(Vec::new()));
        let mut providers = MenuProviders::default();
        providers.register(ROUTE, OWNER).unwrap();
        let mut app = App::new();
        app.init_resource::<SortOptions>()
            .insert_resource(providers)
            .insert_resource(ViewHouseScreen::default())
            .insert_resource(ViewHouseRuntime::default())
            .insert_resource(SceneState {
                snapshot: data,
                ..default()
            })
            .insert_resource(ItemDatRoot(Some(source)))
            .insert_resource(ProviderMenuInputAvailable)
            .insert_resource(ViewHousePresentationAvailable)
            .insert_resource(mode())
            .add_systems(
                Update,
                (reconcile, publish)
                    .chain()
                    .in_set(MenuNavigationSet::Providers)
                    .after(crate::item_order_store::sync_item_order),
            );
        (app, path)
    }

    fn retention_app() -> (App, std::path::PathBuf) {
        let (mut app, path) = policy_app(snapshot(false, true));
        app.add_message::<ProviderMenuAction>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(
                Update,
                (prepare_selector, open_container, publish)
                    .chain()
                    .in_set(NativeProviderMenuSet::Effects)
                    .after(MenuNavigationSet::Providers),
            );
        app.update();
        (app, path)
    }

    fn queue_container(app: &mut App, container: u8) {
        let projection = app
            .world()
            .resource::<MenuProviders>()
            .projection(ROUTE, MenuPageId::ROOT)
            .unwrap();
        let row = projection
            .rows
            .iter()
            .position(|row| row.id == MenuRowId(u64::from(container)))
            .unwrap();
        let action = ProviderMenuAction {
            selection: kuluu_render::hud::menu_navigation::MenuRowSelection {
                projection: projection.key,
                row: MenuRowId(u64::from(container)),
            },
            action: MenuActionId(u64::from(container)),
        };
        {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                panic!("expected selector");
            };
            stack.current_mut().unwrap().cursor = row;
        }
        app.world_mut().write_message(action);
    }

    fn close_selector(app: &mut App) {
        {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                panic!("expected selector");
            };
            stack.pop();
        }
        app.update();
    }

    fn enter_selector(app: &mut App) {
        let mut mode = app.world_mut().resource_mut::<InputMode>();
        let InputMode::Menu(stack) = &mut *mode else {
            panic!("expected parent menu");
        };
        stack.push(MenuKind::Provided {
            route: ROUTE,
            page: MenuPageId::ROOT,
        });
    }

    /// A world-mode app with the command reader and the storage keys.
    fn command_app(data: SceneSnapshot) -> (App, std::path::PathBuf) {
        let (mut app, path) = policy_app(data);
        app.insert_resource(InputMode::World)
            .insert_resource(Bindings::default())
            .init_resource::<WorldKeyClaims>()
            .add_message::<KeyboardInput>()
            .add_message::<crate::view_native::gamepad_input::PadKeyEvent>()
            .add_message::<StorageCommandIssued>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(
                Update,
                (storage_keys, open_from_command)
                    .chain()
                    .before(MenuNavigationSet::Providers),
            );
        // The first frame establishes availability and publishes the page.
        app.update();
        (app, path)
    }

    fn issue(app: &mut App, container: u8, line: &str) -> Vec<CommandFeedback> {
        app.world_mut().write_message(StorageCommandIssued {
            container,
            line: line.into(),
        });
        app.update();
        app.world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .map(|emitted| emitted.0)
            .collect()
    }

    fn moogle_line() -> CommandFeedback {
        CommandFeedback::MoogleLine {
            index: system_message::MOOGLE_LOOK_AFTER_ITEMS,
        }
    }

    #[test]
    fn storage_commands_print_the_moogle_line_in_the_own_mog_house_only() {
        for (container, line, inside, expected) in [
            (1, "/bank", true, true),
            (2, "/storage", true, true),
            (6, "/sack", true, true),
            (7, "/case", true, true),
            (8, "/wardrobe", true, true),
            (10, "/wardrobe2", true, true),
            (11, "/wardrobe3", true, true),
            (12, "/wardrobe4", true, true),
            (13, "/wardrobe5", true, true),
            (14, "/wardrobe6", true, true),
            (15, "/wardrobe7", true, true),
            (16, "/wardrobe8", true, true),
            (17, "/recycle", true, false),
            (6, "/sack", false, false),
            (7, "/case", false, false),
            (8, "/wardrobe", false, false),
        ] {
            let mut data = snapshot(inside, true);
            data.mh_guest = inside.then_some(false);
            let (mut app, path) = command_app(data);
            let want = if expected {
                vec![moogle_line()]
            } else {
                Vec::new()
            };
            assert_eq!(
                issue(&mut app, container, line),
                want,
                "{line} inside {inside}"
            );
            assert!(app.world().resource::<ViewHouseScreen>().active.is_some());
            std::fs::remove_dir_all(path).unwrap();
        }
    }

    #[test]
    fn a_job_choice_refuses_the_storage_commands_but_the_recycling_bin() {
        for (container, line, safe_2, refused) in [
            (1, "/bank", true, true),
            (2, "/storage", true, true),
            (4, "/locker", true, true),
            (5, "/satchel", true, true),
            (8, "/wardrobe", true, true),
            (9, "/bank2", true, true),
            (9, "/bank2", false, false),
            (17, "/recycle", true, false),
        ] {
            let mut data = snapshot(true, true);
            data.mh_guest = Some(false);
            data.mh_2f_unlocked = Some(safe_2);
            data.moogle_menu_held = true;
            let (mut app, path) = command_app(data);
            let error = CommandFeedback::CommandError { echo: line.into() };
            assert_eq!(
                issue(&mut app, container, line).contains(&error),
                refused,
                "{line}, Mog Safe 2 {safe_2}"
            );
            std::fs::remove_dir_all(path).unwrap();
        }
    }

    #[test]
    fn storage_commands_before_the_house_record_give_the_command_error() {
        for (container, line, zone, leased, refused) in [
            (1, "/bank", 230, true, true),
            (2, "/storage", 241, true, true),
            (4, "/locker", 236, true, true),
            (4, "/locker", 236, false, false),
            (9, "/bank2", 232, true, true),
            (5, "/satchel", 230, true, false),
            (1, "/bank", 233, true, false),
            (1, "/bank", 237, true, false),
        ] {
            let mut data = snapshot(true, true);
            data.zone_id = Some(zone);
            if let Some(facts) = data.storage_access.as_mut() {
                facts.locker_access = leased;
            }
            let (mut app, path) = command_app(data);
            let error = CommandFeedback::CommandError { echo: line.into() };
            assert_eq!(
                issue(&mut app, container, line).contains(&error),
                refused,
                "{line} in zone {zone}, leased {leased}"
            );
            std::fs::remove_dir_all(path).unwrap();
        }
    }

    #[test]
    fn the_view_house_row_refuses_without_a_line_before_the_house_record() {
        let mut data = snapshot(true, true);
        data.zone_id = Some(230);
        let (mut app, path) = command_app(data);
        app.add_systems(Update, prepare_selector.after(MenuNavigationSet::Providers))
            .add_message::<MenuCue>();
        app.insert_resource(mode());
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("expected the View House parent");
        };
        assert_eq!(stack.levels.len(), 1);
        assert!(app
            .world()
            .resource::<Messages<CommandFeedbackEmitted>>()
            .is_empty());
        let cues: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<MenuCue>>()
            .drain()
            .collect();
        assert_eq!(cues, [MenuCue::Refuse, MenuCue::Confirm]);
        std::fs::remove_dir_all(path).unwrap();
    }

    fn press(app: &mut App, logical_key: Key, key_code: KeyCode) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key,
            state: bevy::input::ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    fn help_line(app: &App) -> String {
        app.world()
            .resource::<MenuProviders>()
            .projection(ROUTE, MenuPageId::ROOT)
            .unwrap()
            .rows[0]
            .help
            .clone()
    }

    /// The reference closed a `/bank` window on one Escape and kept the self
    /// target (docs/owed-checks-focustarget-bank2-seacom-delivery-paired-observations-implement-0e8f-w93-20261225.json).
    #[test]
    fn escape_that_closes_a_command_storage_window_keeps_the_target() {
        use crate::view_native::target_selection::{
            plugin::tests::input_app, TargetSelectionPlugin,
        };

        let mut app = input_app(false);
        // Added first, so only an explicit ordering puts target selection ahead.
        add_storage_keys(&mut app);
        app.add_plugins(TargetSelectionPlugin);
        let mut view = storage_view(&snapshot(false, true), CONTAINERS[0], &[]).unwrap();
        view.origin = StorageOrigin::Command;
        app.insert_resource(ViewHouseRuntime::default())
            .insert_resource(ViewHouseScreen {
                revision: 1,
                active: Some(view),
                ..default()
            })
            .init_resource::<WorldKeyClaims>()
            .add_message::<CommandFeedbackEmitted>()
            .add_message::<KeyboardInput>()
            .add_message::<crate::view_native::gamepad_input::PadKeyEvent>();
        app.update();
        app.world_mut().resource_mut::<SceneState>().snapshot = snapshot(false, true);
        app.world_mut().resource_mut::<Target>().id = Some(3);
        *app.world_mut().resource_mut::<InputMode>() = mode();

        let escape = |app: &mut App| {
            {
                let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                keys.reset_all();
                keys.press(KeyCode::Escape);
            }
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::Escape,
                logical_key: Key::Escape,
                state: bevy::input::ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            app.update();
        };
        escape(&mut app);
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert_eq!(app.world().resource::<Target>().id, Some(3));
        escape(&mut app);
        assert_eq!(app.world().resource::<Target>().id, None);
    }

    #[test]
    fn a_container_command_opens_the_window_over_the_engaged_list() {
        let (mut app, path) = command_app(six_item_snapshot());
        app.insert_resource(super::super::world_commands::fixture::engaged_list());
        assert!(issue(&mut app, 6, "/sack").is_empty());
        assert!(owns_mode(app.world().resource::<InputMode>()));
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn a_container_command_opens_the_window_alone_and_cancel_returns_to_the_world() {
        let (mut app, path) = command_app(six_item_snapshot());
        assert!(issue(&mut app, 6, "/sack").is_empty());
        assert!(owns_mode(app.world().resource::<InputMode>()));
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.levels.len(), 1, "the window has no parent menu");
        {
            let view = app
                .world()
                .resource::<ViewHouseScreen>()
                .active
                .clone()
                .unwrap();
            assert_eq!(view.origin, StorageOrigin::Command);
            assert_eq!(view.composition, StorageComposition::Bank);
            assert_eq!(view.caption, "Mog Sack");
        }
        assert_eq!(
            app.world()
                .resource::<ViewHouseRuntime>()
                .remembered_container,
            None,
            "a command leaves the container list's memory alone"
        );
        press(&mut app, Key::ArrowRight, KeyCode::ArrowRight);
        assert_eq!(help_line(&app), "Move an item to your Mog Sack.");
        assert_eq!(
            app.world()
                .resource::<ViewHouseScreen>()
                .active
                .as_ref()
                .unwrap()
                .origin,
            StorageOrigin::Command,
            "a refreshed view keeps its origin"
        );
        press(&mut app, Key::Escape, KeyCode::Escape);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn house_containers_open_read_only_outdoors_with_the_window_titles() {
        for (container, title, count) in [
            (1, "Mog Safe", (0, 50)),
            (4, "Locker", (0, 0)),
            (2, "Storage", (0, 0)),
            (8, "M.Ward.", (0, 80)),
            (10, "M.Ward. 2", (0, 80)),
            (17, "Recycling Bin", (0, 80)),
        ] {
            let (mut app, path) = command_app(snapshot(false, false));
            assert!(issue(&mut app, container, "/x").is_empty(), "{title}");
            let view = app
                .world()
                .resource::<ViewHouseScreen>()
                .active
                .clone()
                .unwrap();
            assert_eq!(
                view.composition,
                if container <= 4 {
                    StorageComposition::ReadOnly
                } else {
                    StorageComposition::Bank
                },
                "{title}"
            );
            let projection = app
                .world()
                .resource::<MenuProviders>()
                .projection(ROUTE, MenuPageId::ROOT)
                .unwrap();
            assert_eq!(projection.title, title);
            assert_eq!(projection.presentation.counter, Some(count), "{title}");
            press(&mut app, Key::ArrowRight, KeyCode::ArrowRight);
            if container == 17 {
                assert_eq!(help_line(&app), "", "the Recycling Bin has no help line");
            }
            std::fs::remove_dir_all(path).unwrap();
        }
    }

    #[test]
    fn a_missing_satchel_and_a_locked_second_safe_print_their_own_refusals() {
        let (mut app, path) = command_app(snapshot(false, false));
        assert_eq!(
            issue(&mut app, 5, "/satchel"),
            vec![CommandFeedback::CommandError {
                echo: "/satchel".into()
            }]
        );
        assert_eq!(
            issue(&mut app, 9, "/bank2"),
            vec![CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::CANNOT_USE_NOW
            )]
        );
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        std::fs::remove_dir_all(path).unwrap();

        let (mut app, path) = command_app(snapshot(false, true));
        assert!(issue(&mut app, 5, "/satchel").is_empty());
        assert_eq!(
            app.world()
                .resource::<ViewHouseScreen>()
                .active
                .as_ref()
                .unwrap()
                .caption,
            "Satchel"
        );
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn a_second_command_with_a_window_open_prints_the_close_window_line() {
        let (mut app, path) = command_app(snapshot(false, true));
        assert!(issue(&mut app, 7, "/case").is_empty());
        assert_eq!(
            issue(&mut app, 6, "/sack"),
            vec![CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::CLOSE_OPEN_WINDOW
            )]
        );
        assert_eq!(
            app.world()
                .resource::<ViewHouseScreen>()
                .active
                .as_ref()
                .unwrap()
                .container,
            7
        );
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn guest_view_house_confirm_keeps_its_parent_and_refuses_each_attempt() {
        let mut data = snapshot(true, true);
        data.mh_guest = Some(true);
        let (mut app, path) = command_app(data);
        app.add_systems(Update, prepare_selector.after(MenuNavigationSet::Providers))
            .add_message::<MenuCue>();
        app.insert_resource(mode());
        for attempt in 0..2 {
            if attempt > 0 {
                enter_selector(&mut app);
            }
            app.update();
            let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
                panic!("expected the View House parent");
            };
            assert_eq!(stack.levels.len(), 1);
            assert_eq!(stack.current().unwrap().cursor, 15);
            assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
            let messages: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<CommandFeedbackEmitted>>()
                .drain()
                .map(|message| message.0)
                .collect();
            assert_eq!(messages, [another_mog_house_refusal()]);
            let cues: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<MenuCue>>()
                .drain()
                .collect();
            assert_eq!(cues, [MenuCue::Refuse, MenuCue::Confirm]);
        }

        app.insert_resource(InputMode::World);
        assert!(issue(&mut app, 5, "/satchel").is_empty());
        let screen = app.world().resource::<ViewHouseScreen>();
        assert_eq!(
            screen.active.as_ref().unwrap().origin,
            StorageOrigin::Command
        );
        assert_eq!(
            screen.active.as_ref().unwrap().composition,
            StorageComposition::Bank
        );
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn another_characters_mog_house_refuses_the_house_containers() {
        let mut data = snapshot(true, true);
        data.mh_guest = Some(true);
        let (mut app, path) = command_app(data);
        let refusal = vec![CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::ANOTHER_MOG_HOUSE,
        )];
        for (container, line) in [(1, "/bank"), (2, "/storage"), (9, "/bank2")] {
            assert_eq!(issue(&mut app, container, line), refusal, "{line}");
            assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        }
        assert!(issue(&mut app, 6, "/sack").is_empty());
        assert_eq!(
            app.world()
                .resource::<ViewHouseScreen>()
                .active
                .as_ref()
                .unwrap()
                .composition,
            StorageComposition::Bank
        );
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn a_storage_row_that_enter_cannot_move_refuses() {
        use kuluu_render::audio_state::MenuCue::{Cancel, Confirm, Refuse};
        let data = snapshot(true, true);
        let mut view = storage_view(&data, CONTAINERS[0], &[]).unwrap();
        view.composition = StorageComposition::Bank;
        view.focused = StoragePane::Storage;
        let bindings = Bindings::default();
        let heard = |view: &StorageView, key: Key| {
            let row = row_under_cursor(view, &data);
            storage_cue(&key, &bindings, view, Some(view), row)
        };
        assert_eq!(heard(&view, Key::Enter), None, "an empty pane");
        view.storage = vec![item(1, 4112)];
        assert_eq!(heard(&view, Key::Enter), Some(Confirm));
        assert_eq!(heard(&view, Key::Escape), Some(Cancel));
        view.storage[0].locked = true;
        assert_eq!(heard(&view, Key::Enter), Some(Refuse));
        view.storage[0].locked = false;
        view.inventory_capacity = 0;
        assert_eq!(heard(&view, Key::Enter), Some(Refuse), "a full inventory");
    }

    #[test]
    fn a_change_of_storage_pane_has_the_switch_sound() {
        use kuluu_render::audio_state::MenuCue::{Move, Switch};
        let before = storage_view(&snapshot(true, true), CONTAINERS[0], &[]).unwrap();
        let mut after = before.clone();
        let heard = |after: &StorageView| {
            let keys = Bindings::default();
            storage_cue(&Key::ArrowLeft, &keys, &before, Some(after), None)
        };
        assert_eq!(heard(&after), None, "toward the pane that has the keys");
        after.storage_cursor = before.storage_cursor + 1;
        assert_eq!(heard(&after), Some(Move));
        after.focused = match before.focused {
            StoragePane::Storage => StoragePane::Inventory,
            StoragePane::Inventory => StoragePane::Storage,
        };
        assert_eq!(heard(&after), Some(Switch));
    }

    #[test]
    fn the_own_mog_house_opens_the_safe_for_transfers() {
        let mut data = snapshot(true, false);
        data.mh_guest = Some(false);
        let (mut app, path) = command_app(data);
        assert_eq!(issue(&mut app, 1, "/bank"), [moogle_line()]);
        assert_eq!(
            app.world()
                .resource::<ViewHouseScreen>()
                .active
                .as_ref()
                .unwrap()
                .composition,
            StorageComposition::Bank
        );
        std::fs::remove_dir_all(path).unwrap();
    }

    fn safe_with_items() -> SceneSnapshot {
        let mut data = snapshot(true, false);
        data.mh_guest = Some(false);
        data.containers[0].items = vec![item(1, 12544), {
            let mut stack = item(2, 4096);
            stack.quantity = 12;
            stack
        }];
        data.containers[1].items = vec![InventoryItem {
            container: 1,
            ..item(1, 12545)
        }];
        data
    }

    fn moves(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    /// Enter moves the item under the cursor to the other pane at once, in
    /// both directions, as the reference did (ref-sh41 a5 to b3). A stack
    /// asks for a count first.
    #[test]
    fn enter_moves_the_selected_item_between_the_panes() {
        let (mut app, path) = command_app(safe_with_items());
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        app.insert_resource(CommandTx(tx));
        assert_eq!(issue(&mut app, 1, "/bank"), [moogle_line()]);

        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(
            moves(&mut rx),
            vec![AgentCommand::MoveItem {
                quantity: 1,
                from_container: 1,
                to_container: 0,
                from_slot: 1,
                to_slot: None,
            }]
        );

        press(&mut app, Key::ArrowRight, KeyCode::ArrowRight);
        press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert!(moves(&mut rx).is_empty(), "a stack opens the count control");
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(
            moves(&mut rx),
            vec![AgentCommand::MoveItem {
                quantity: 1,
                from_container: 0,
                to_container: 1,
                from_slot: 2,
                to_slot: None,
            }]
        );
        assert!(app.world().resource::<ViewHouseScreen>().active.is_some());
        std::fs::remove_dir_all(path).unwrap();
    }

    fn count(app: &App) -> Option<StackCount> {
        app.world()
            .resource::<ViewHouseScreen>()
            .active
            .as_ref()
            .unwrap()
            .quantity
    }

    /// Up and Down step the count, Left takes All, Right returns to 1 and
    /// Enter moves the chosen count (kuluu-next-f6s0.24.1.4).
    #[test]
    fn a_stack_moves_the_count_chosen_in_the_quantity_step() {
        let (mut app, path) = command_app(safe_with_items());
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        app.insert_resource(CommandTx(tx));
        assert_eq!(issue(&mut app, 1, "/bank"), [moogle_line()]);
        press(&mut app, Key::ArrowRight, KeyCode::ArrowRight);
        press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(count(&app).map(|c| (c.value, c.max)), Some((1, 12)));
        press(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        press(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        assert_eq!(count(&app).map(|c| c.value), Some(3));
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(
            moves(&mut rx),
            vec![AgentCommand::MoveItem {
                quantity: 3,
                from_container: 0,
                to_container: 1,
                from_slot: 2,
                to_slot: None,
            }]
        );
        assert!(count(&app).is_none());

        press(&mut app, Key::Enter, KeyCode::Enter);
        press(&mut app, Key::ArrowLeft, KeyCode::ArrowLeft);
        assert_eq!(count(&app).map(|c| c.value), Some(12));
        press(&mut app, Key::ArrowRight, KeyCode::ArrowRight);
        assert_eq!(count(&app).map(|c| c.value), Some(1));
        press(&mut app, Key::ArrowLeft, KeyCode::ArrowLeft);
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(
            moves(&mut rx).first(),
            Some(&AgentCommand::MoveItem {
                quantity: 12,
                from_container: 0,
                to_container: 1,
                from_slot: 2,
                to_slot: None,
            })
        );

        // Escape leaves the step with nothing moved and the window open.
        press(&mut app, Key::Enter, KeyCode::Enter);
        press(&mut app, Key::Escape, KeyCode::Escape);
        assert!(count(&app).is_none());
        assert!(moves(&mut rx).is_empty());
        assert!(app.world().resource::<ViewHouseScreen>().active.is_some());
        std::fs::remove_dir_all(path).unwrap();
    }

    /// With the inventory full, Enter on a Mog Safe stack opens no count
    /// control and moves nothing (kuluu-next-f6s0.24.1.6).
    #[test]
    fn enter_on_a_safe_stack_does_nothing_while_the_inventory_is_full() {
        let mut data = safe_with_items();
        data.containers[0].items = (1..=30).map(|index| item(index, 12544)).collect();
        data.containers[1].items[0].quantity = 12;
        let (mut app, path) = command_app(data);
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        app.insert_resource(CommandTx(tx));
        assert_eq!(issue(&mut app, 1, "/bank"), [moogle_line()]);
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert!(count(&app).is_none(), "no count control opens");
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert!(moves(&mut rx).is_empty());
        assert!(app.world().resource::<ViewHouseScreen>().active.is_some());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn enter_leaves_locked_items_and_read_only_windows_alone() {
        let mut data = safe_with_items();
        data.containers[0].items[0].locked = true;
        let (mut app, path) = command_app(data);
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        app.insert_resource(CommandTx(tx));
        assert_eq!(issue(&mut app, 1, "/bank"), [moogle_line()]);
        press(&mut app, Key::ArrowRight, KeyCode::ArrowRight);
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert!(moves(&mut rx).is_empty());
        std::fs::remove_dir_all(path).unwrap();

        // Outside the Mog House the Safe opens read-only.
        let mut data = safe_with_items();
        data.myroom = None;
        let (mut app, path) = command_app(data);
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        app.insert_resource(CommandTx(tx));
        assert!(
            issue(&mut app, 1, "/bank").is_empty(),
            "no Moogle line outside the house"
        );
        assert_eq!(
            app.world()
                .resource::<ViewHouseScreen>()
                .active
                .as_ref()
                .unwrap()
                .composition,
            StorageComposition::ReadOnly
        );
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert!(moves(&mut rx).is_empty());
        std::fs::remove_dir_all(path).unwrap();
    }

    /// The Locker opens in each case; only a Mog House without a lease adds
    /// the access line.
    #[test]
    fn the_locker_without_a_lease_prints_its_notice_inside_a_mog_house_only() {
        let notice = vec![CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::NO_MOG_LOCKER_ACCESS,
        )];
        for (inside, leased, expected) in [
            (false, false, Vec::new()),
            (true, false, notice.clone()),
            (true, true, Vec::new()),
        ] {
            let (mut app, path) = command_app(snapshot(inside, leased));
            assert_eq!(issue(&mut app, 4, "/locker"), expected, "{inside} {leased}");
            let view = app
                .world()
                .resource::<ViewHouseScreen>()
                .active
                .clone()
                .unwrap();
            assert_eq!(
                view.composition,
                if leased {
                    StorageComposition::Bank
                } else {
                    StorageComposition::ReadOnly
                }
            );
            std::fs::remove_dir_all(path).unwrap();
        }
    }

    /// The window cannot be drawn without its presenter, so nothing opens and
    /// the input stays with the world.
    #[test]
    fn a_command_without_the_presenter_opens_nothing() {
        let (mut app, path) = command_app(snapshot(false, true));
        app.world_mut()
            .remove_resource::<ViewHousePresentationAvailable>();
        app.update();
        assert!(issue(&mut app, 7, "/case").is_empty());
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        std::fs::remove_dir_all(path).unwrap();
    }

    /// A command window that loses its container has no list to return to.
    #[test]
    fn a_command_window_whose_container_goes_away_returns_to_the_world() {
        let (mut app, path) = command_app(snapshot(false, true));
        assert!(issue(&mut app, 5, "/satchel").is_empty());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .storage_access
            .as_mut()
            .unwrap()
            .satchel_selectable = false;
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn completed_case_child_path_restores_before_presentation_and_rejects_stale_safe_action() {
        #[derive(Resource, Default)]
        struct Seen(Vec<usize>);
        let (mut app, path) = retention_app();
        queue_container(&mut app, 7);
        app.update();
        assert_eq!(
            app.world()
                .resource::<ViewHouseScreen>()
                .active
                .as_ref()
                .unwrap()
                .container,
            7
        );
        assert_eq!(
            app.world()
                .resource::<ViewHouseRuntime>()
                .remembered_container,
            Some(7)
        );
        {
            let mut screen = app.world_mut().resource_mut::<ViewHouseScreen>();
            assert!(navigate_storage(
                screen.active.as_mut().unwrap(),
                &Key::Escape,
                &Bindings::default()
            ));
            screen.active = None;
        }
        app.update();
        close_selector(&mut app);
        app.init_resource::<Seen>().add_systems(
            Update,
            (|mode: Res<InputMode>, mut seen: ResMut<Seen>| {
                if owns_mode(&mode) {
                    let InputMode::Menu(stack) = &*mode else {
                        unreachable!()
                    };
                    seen.0.push(stack.current().unwrap().cursor);
                }
            })
            .in_set(MenuNavigationSet::Presentation)
            .after(NativeProviderMenuSet::Effects),
        );
        enter_selector(&mut app);
        queue_container(&mut app, 1);
        app.update();
        assert_eq!(app.world().resource::<Seen>().0, vec![6]);
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.levels[0].cursor, 15);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn highlight_only_does_not_create_or_replace_child_qualified_memory() {
        let (mut app, path) = retention_app();
        {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                unreachable!()
            };
            stack.current_mut().unwrap().cursor = 6;
        }
        app.update();
        close_selector(&mut app);
        enter_selector(&mut app);
        app.update();
        assert_eq!(
            app.world()
                .resource::<ViewHouseRuntime>()
                .remembered_container,
            None
        );
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().cursor, 0);
        queue_container(&mut app, 7);
        app.update();
        app.world_mut().resource_mut::<ViewHouseScreen>().active = None;
        {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                unreachable!()
            };
            stack.current_mut().unwrap().cursor = 8;
        }
        app.update();
        close_selector(&mut app);
        enter_selector(&mut app);
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().cursor, 6);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn retained_disabled_row_restores_focus_without_activating_a_child() {
        let (mut app, path) = retention_app();
        queue_container(&mut app, 9);
        app.update();
        app.world_mut().resource_mut::<ViewHouseScreen>().active = None;
        close_selector(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .mh_2f_unlocked = Some(false);
        enter_selector(&mut app);
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().cursor, 1);
        let projection = app
            .world()
            .resource::<MenuProviders>()
            .projection(ROUTE, MenuPageId::ROOT)
            .unwrap();
        assert!(!projection.rows[1].enabled);
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn missing_retained_identity_clears_memory_without_using_a_stale_row_offset() {
        let (mut app, path) = retention_app();
        let mut providers = app.world_mut().remove_resource::<MenuProviders>().unwrap();
        let projection = providers
            .projection(ROUTE, MenuPageId::ROOT)
            .unwrap()
            .clone();
        providers
            .publish_presented(
                ROUTE,
                OWNER,
                MenuPageId::ROOT,
                MenuPageContent {
                    title: projection.title,
                    rows: projection
                        .rows
                        .into_iter()
                        .filter(|row| row.id != MenuRowId(7))
                        .collect(),
                    vertical: projection.vertical,
                    presentation: projection.presentation,
                },
            )
            .unwrap();
        let mut isolated = App::new();
        isolated
            .init_resource::<SceneState>()
            .add_message::<CommandFeedbackEmitted>()
            .insert_resource(providers)
            .insert_resource(mode())
            .insert_resource(ViewHouseRuntime {
                available: true,
                remembered_container: Some(7),
                ..default()
            })
            .add_systems(Update, prepare_selector);
        isolated.update();
        assert_eq!(
            isolated
                .world()
                .resource::<ViewHouseRuntime>()
                .remembered_container,
            None
        );
        let InputMode::Menu(stack) = isolated.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().cursor, 0);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn context_session_source_and_provider_loss_keep_retention_for_the_same_character() {
        for boundary in 0..10 {
            let (mut app, path) = retention_app();
            queue_container(&mut app, 7);
            app.update();
            close_selector(&mut app);
            match boundary {
                0 => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .zone_generation += 1
                }
                1 => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .self_char_id = Some(4)
                }
                2 => {
                    app.world_mut().resource_mut::<SceneState>().snapshot.stage =
                        Stage::Disconnected
                }
                3 => {
                    app.world_mut().resource_mut::<ItemDatRoot>().0 = None;
                }
                4 => {
                    app.world_mut()
                        .remove_resource::<ViewHousePresentationAvailable>();
                }
                5 => {
                    app.world_mut()
                        .remove_resource::<ProviderMenuInputAvailable>();
                }
                6 => {
                    app.world_mut().remove_resource::<SortOptions>();
                }
                7 => app.world_mut().resource_mut::<SceneState>().snapshot = snapshot(true, true),
                8 => {
                    app.world_mut().resource_mut::<ItemDatRoot>().0 = Some(Arc::new(
                        DatRoot::open(&path).unwrap().with_overlays(Vec::new()),
                    ))
                }
                _ => {
                    app.add_systems(Update, reset.before(MenuNavigationSet::Providers));
                }
            }
            app.update();
            let runtime = app.world().resource::<ViewHouseRuntime>();
            // Only another character drops the remembered row.
            let kept = if boundary == 1 { None } else { Some(7) };
            assert_eq!(runtime.remembered_container, kept, "boundary {boundary}");
            assert!(!runtime.selector_open, "boundary {boundary}");
            if boundary < 9 {
                assert!(
                    app.world()
                        .resource::<MenuProviders>()
                        .projection(ROUTE, MenuPageId::ROOT)
                        .is_none(),
                    "boundary {boundary}"
                );
            }
            let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
                unreachable!()
            };
            assert_eq!(stack.current().unwrap().cursor, 15, "boundary {boundary}");
            std::fs::remove_dir_all(path).unwrap();
        }
    }

    /// A row that arrives while the window is open lists last, whatever its
    /// slot, and the rows already shown keep their order.
    #[test]
    fn arrivals_list_last_and_shown_rows_keep_their_order() {
        let shown = vec![item(3, 100), item(5, 101), item(7, 102)];
        let mut next = vec![item(1, 103), item(3, 100), item(7, 102)];
        arrival_order(&shown, &mut next, true);
        let slots: Vec<_> = next.iter().map(|row| row.index).collect();
        assert_eq!(slots, [3, 7, 1]);

        let mut next = vec![item(1, 103), item(7, 102), item(3, 100)];
        arrival_order(&shown, &mut next, false);
        let slots: Vec<_> = next.iter().map(|row| row.index).collect();
        assert_eq!(slots, [7, 3, 1], "a pane may keep the order it has");
    }

    #[test]
    fn g7_inventory_order_preserves_the_six_physical_instances() {
        let data = six_item_snapshot();
        let before = data.containers.clone();
        let view = storage_view(&data, CONTAINERS[6], &[5, 3, 4, 2, 1, 6]).unwrap();
        assert_eq!(
            view.inventory
                .iter()
                .map(|item| item.index)
                .collect::<Vec<_>>(),
            [5, 3, 4, 2, 1, 6]
        );
        assert_eq!(
            view.inventory
                .iter()
                .map(|item| item.item_no)
                .collect::<Vec<_>>(),
            [16534, 12631, 12754, 12883, 13005, 536]
        );
        assert_eq!(data.containers, before);
    }

    #[test]
    fn shared_order_host_fallback_keeps_duplicates_unlisted_slots_and_unknown_metadata_instances() {
        let mut data = snapshot(false, true);
        data.containers[0].items = vec![
            item(4, u16::MAX),
            item(1, 536),
            item(3, 16534),
            item(2, 12631),
        ];
        data.containers[7].items = vec![
            InventoryItem {
                container: 7,
                ..item(3, 536)
            },
            InventoryItem {
                container: 7,
                ..item(1, 16534)
            },
        ];
        let view = storage_view(&data, CONTAINERS[6], &[3, 3, 99, 1]).unwrap();
        assert_eq!(
            view.inventory
                .iter()
                .map(|item| item.index)
                .collect::<Vec<_>>(),
            [3, 1, 2, 4]
        );
        assert_eq!(view.inventory[3].item_no, u16::MAX);
        assert_eq!(
            view.storage
                .iter()
                .map(|item| item.index)
                .collect::<Vec<_>>(),
            [1, 3]
        );
        assert_eq!(view.inventory.len(), 4);
    }

    #[test]
    fn shared_order_reconciliation_retains_selection_and_rejects_the_previous_revision() {
        let data = six_item_snapshot();
        let original = data.containers.clone();
        let original_order = vec![5, 3, 4, 2, 1, 6];
        let mut view = storage_view(&data, CONTAINERS[6], &original_order).unwrap();
        view.focused = StoragePane::Inventory;
        let selected = ViewHouseItemIdentity::from(&view.inventory[0]);
        let (mut app, path) = policy_app(data);
        app.world_mut().resource_mut::<SortOptions>().order = original_order;
        app.world_mut().resource_mut::<ViewHouseScreen>().active = Some(view);
        app.world_mut().resource_mut::<ViewHouseScreen>().revision = 7;
        app.update();
        assert_eq!(app.world().resource::<ViewHouseScreen>().revision, 7);
        let old_pointer = ViewHouseRowSelection {
            revision: 7,
            pane: StoragePane::Inventory,
            row: 0,
            item: Some(selected),
        };
        app.world_mut().resource_mut::<SortOptions>().order = vec![3, 5, 4, 2, 1, 6];
        app.update();
        {
            let screen = app.world().resource::<ViewHouseScreen>();
            assert_eq!(screen.revision, 8);
            let view = screen.active.as_ref().unwrap();
            assert_eq!(view.inventory_cursor, 1);
            assert_eq!(
                ViewHouseItemIdentity::from(&view.inventory[view.inventory_cursor]),
                selected
            );
        }
        select_pointer(
            &mut app.world_mut().resource_mut::<ViewHouseScreen>(),
            old_pointer,
        );
        assert_eq!(
            app.world()
                .resource::<ViewHouseScreen>()
                .active
                .as_ref()
                .unwrap()
                .inventory_cursor,
            1
        );
        assert_eq!(app.world().resource::<ViewHouseScreen>().revision, 8);
        assert_eq!(
            app.world().resource::<SceneState>().snapshot.containers,
            original
        );
        drop(app);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn missing_shared_order_disables_the_route_and_clears_active_inventory() {
        let data = six_item_snapshot();
        let view = storage_view(&data, CONTAINERS[6], &[]).unwrap();
        let (mut app, path) = policy_app(data);
        app.world_mut().resource_mut::<ViewHouseScreen>().active = Some(view);
        app.update();
        let key = app
            .world()
            .resource::<MenuProviders>()
            .projection(ROUTE, MenuPageId::ROOT)
            .unwrap()
            .key;
        let revision = app.world().resource::<ViewHouseScreen>().revision;
        app.world_mut().remove_resource::<SortOptions>();
        app.update();
        assert!(!app.world().resource::<ViewHouseRuntime>().available);
        assert!(app.world().resource::<ViewHouseRuntime>().suppress_keys);
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        assert_eq!(
            app.world().resource::<ViewHouseScreen>().revision,
            revision + 1
        );
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(ROUTE, MenuPageId::ROOT)
            .is_none());
        app.init_resource::<SortOptions>();
        app.update();
        assert!(app.world().resource::<ViewHouseRuntime>().available);
        assert_ne!(
            app.world()
                .resource::<MenuProviders>()
                .projection(ROUTE, MenuPageId::ROOT)
                .unwrap()
                .key,
            key
        );
        drop(app);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn g4_and_g5_container_matrix_keeps_availability_and_composition_separate() {
        for inside in [false, true] {
            for positive in [false, true] {
                let snapshot = snapshot(inside, positive);
                let outcomes: Vec<_> = CONTAINERS
                    .iter()
                    .map(|container| {
                        storage_view(&snapshot, *container, &[]).map(|view| view.composition)
                    })
                    .collect();
                use StorageComposition::{Bank, ReadOnly};
                let house = if inside { Bank } else { ReadOnly };
                assert_eq!(
                    outcomes,
                    vec![
                        Some(house),
                        positive.then_some(house),
                        Some(house),
                        Some(if inside && positive { Bank } else { ReadOnly }),
                        positive.then_some(Bank),
                        Some(Bank),
                        Some(Bank),
                        Some(Bank),
                        Some(Bank),
                        Some(Bank),
                        Some(Bank),
                        Some(Bank),
                        Some(Bank),
                        Some(Bank),
                        Some(Bank),
                    ]
                );
                let locker = storage_view(&snapshot, CONTAINERS[3], &[]).unwrap();
                assert_eq!(locker.storage_capacity, if positive { 30 } else { 0 });
                if positive && !inside {
                    assert!(!snapshot.storage_access.as_ref().unwrap().locker_access);
                    assert_eq!(snapshot.container(4).unwrap().capacity, 80);
                    assert_eq!(locker.storage_capacity, 30);
                }
            }
        }
    }

    #[test]
    fn readiness_never_converts_missing_container_or_access_into_known_empty() {
        let mut data = snapshot(false, true);
        assert!(storage_view(&data, CONTAINERS[0], &[]).is_some());
        data.containers.retain(|bag| bag.id != 1);
        assert!(storage_view(&data, CONTAINERS[0], &[]).is_none());
        assert!(
            storage_view(&data, CONTAINERS[5], &[]).is_some(),
            "known zero Sack remains available"
        );
        data.storage_access = None;
        assert!(CONTAINERS
            .iter()
            .all(|container| storage_view(&data, *container, &[]).is_none()));
        data = snapshot(false, true);
        data.stage = Stage::Disconnected;
        assert!(!ready(&data));
    }

    #[test]
    fn a_held_modifier_pages_the_pane_or_steps_the_container() {
        let data = snapshot(true, false);
        let mut view = storage_view(&data, CONTAINERS[0], &[]).unwrap();
        view.composition = StorageComposition::Bank;
        view.storage = (1..=25)
            .map(|index| item(index, 100 + u16::from(index)))
            .collect();
        view.storage_cursor = 3;
        view.switch_rows = [(1, false), (9, false), (2, true), (8, true)]
            .map(|(container, enabled)| StorageSwitchRow {
                container,
                label: String::new(),
                enabled,
            })
            .into();
        let bindings = Bindings::default();
        let mut press = |key, turn| {
            let taken = held_sideways(&mut view, &key, &bindings, turn);
            (taken, view.storage_cursor, view.storage_start)
        };
        assert_eq!(
            press(Key::ArrowRight, SidewaysTurn::Plain),
            (HeldSideways::Plain, 3, 0)
        );
        assert_eq!(
            press(Key::ArrowRight, SidewaysTurn::Page),
            (HeldSideways::Taken, 13, 10)
        );
        assert_eq!(
            press(Key::ArrowLeft, SidewaysTurn::Page),
            (HeldSideways::Taken, 3, 0)
        );
        assert_eq!(
            press(Key::ArrowDown, SidewaysTurn::Page),
            (HeldSideways::Plain, 3, 0)
        );
        assert_eq!(
            press(Key::ArrowRight, SidewaysTurn::Step),
            (HeldSideways::Open(2), 3, 0)
        );
        assert_eq!(
            press(Key::ArrowLeft, SidewaysTurn::Step),
            (HeldSideways::Open(8), 3, 0)
        );
        // The right pane steps from its own container and skips the left one, 1.
        view.focused = StoragePane::Inventory;
        let mut step = |right, key| {
            view.right_container = right;
            held_sideways(&mut view, &key, &bindings, SidewaysTurn::Step)
        };
        assert_eq!(step(0, Key::ArrowLeft), HeldSideways::Open(8));
        assert_eq!(step(0, Key::ArrowRight), HeldSideways::Open(2));
        assert_eq!(step(2, Key::ArrowLeft), HeldSideways::Open(0));
        view.focused = StoragePane::Storage;
        view.right_container = 8;
        assert_eq!(
            held_sideways(&mut view, &Key::ArrowLeft, &bindings, SidewaysTurn::Step),
            HeldSideways::Open(0),
            "the left pane takes the inventory once the right one left it"
        );
    }

    #[test]
    fn a_step_changes_the_focused_pane_and_keeps_the_other() {
        let mut data = snapshot(true, false);
        data.containers[0].items = vec![item(1, 100), item(2, 200)];
        let mut view = storage_view(&data, CONTAINERS[0], &[]).unwrap();
        view.focused = StoragePane::Inventory;
        view.storage_cursor = 1;
        view.inventory_cursor = 1;
        let right = stepped_view(&data, &view, 2, &[], None).unwrap();
        assert_eq!((right.container, right.right_container), (1, 2));
        assert_eq!(right.focused, StoragePane::Inventory);
        assert_eq!((right.storage_cursor, right.inventory_cursor), (1, 0));
        let mut view = right;
        view.focused = StoragePane::Storage;
        view.inventory_cursor = 1;
        let left = stepped_view(&data, &view, 0, &[], None).unwrap();
        assert_eq!((left.container, left.right_container), (0, 2));
        assert_eq!(left.storage.len(), 2);
        assert_eq!((left.storage_cursor, left.inventory_cursor), (0, 1));
    }

    #[test]
    fn each_pane_reads_the_rows_and_order_of_its_own_container() {
        let mut data = snapshot(true, false);
        data.containers[0].items = vec![item(1, 100), item(2, 200)];
        data.containers[7].items = vec![item(1, 300), item(2, 400)]
            .into_iter()
            .map(|row| InventoryItem {
                container: 7,
                ..row
            })
            .collect();
        let opened = storage_view(&data, CONTAINERS[0], &[2, 1]).unwrap();
        assert_eq!(opened.right_container, INVENTORY.id);
        let case = container(7).unwrap();
        let mut view = storage_view_panes(&data, CONTAINERS[0], case, &[2, 1]).unwrap();
        let orders = StorageOrders(std::collections::BTreeMap::from([(7, vec![2, 1])]));
        apply_storage_order(&mut view, Some(&orders));
        assert_eq!(view.container_of(StoragePane::Inventory), 7);
        assert_eq!(view.inventory_capacity, 80);
        let slots: Vec<u8> = view.inventory.iter().map(|row| row.index).collect();
        assert_eq!(slots, [2, 1]);
        assert!(view
            .switch_rows
            .iter()
            .all(|row| !row.enabled || (row.container != 1 && row.container != 7)));
        let swapped = storage_view_panes(&data, INVENTORY, case, &[2, 1]).unwrap();
        let slots: Vec<u8> = swapped.storage.iter().map(|row| row.index).collect();
        assert_eq!((swapped.caption.as_str(), slots), ("Items", vec![2, 1]));
    }

    #[test]
    fn a_move_goes_between_the_containers_of_the_two_panes() {
        let mut data = snapshot(true, false);
        data.containers[1].items = vec![InventoryItem {
            container: 1,
            ..item(4, 100)
        }];
        data.containers[7].items = vec![InventoryItem {
            container: 7,
            ..item(9, 200)
        }];
        let case = container(7).unwrap();
        let mut view = storage_view_panes(&data, CONTAINERS[0], case, &[]).unwrap();
        let moved =
            |view: &StorageView| moved_item(view).map(|(row, to)| (row.container, row.index, to));
        assert_eq!(moved(&view), Some((1, 4, 7)));
        view.focused = StoragePane::Inventory;
        assert_eq!(moved(&view), Some((7, 9, 1)));
        view.storage_capacity = 1;
        assert_eq!(moved(&view), None, "the left pane is full");
        let mut orders = StorageOrders::default();
        let mut sort = SortOptions::default();
        keep_pane_order(&view, Some(&mut sort), Some(&mut orders));
        assert_eq!(orders.0.get(&7), Some(&vec![9]));
        assert!(sort.order.is_empty());
    }

    #[test]
    fn captions_counts_and_pointer_follow_each_panes_container() {
        let mut data = snapshot(true, false);
        data.containers[7].items = (1..=2)
            .map(|index| InventoryItem {
                container: 7,
                ..item(index, 100 + u16::from(index))
            })
            .collect();
        let case = container(7).unwrap();
        let mut view = storage_view_panes(&data, INVENTORY, case, &[]).unwrap();
        assert_eq!(pane_title(&view), ("Items".into(), (0, 30)));
        assert_eq!(move_hint(&view), "", "no item under the cursor");
        view.focused = StoragePane::Inventory;
        assert_eq!(pane_title(&view), ("Mog Case".into(), (2, 80)));
        assert_eq!(move_hint(&view), "Move an item to your inventory.");
        let mut screen = ViewHouseScreen {
            revision: 7,
            active: Some(view),
            ..default()
        };
        let row = ViewHouseRowSelection {
            revision: 7,
            pane: StoragePane::Inventory,
            row: 1,
            item: Some(ViewHouseItemIdentity::from(&data.containers[7].items[1])),
        };
        select_pointer(&mut screen, row);
        assert_eq!(screen.active.as_ref().unwrap().inventory_cursor, 1);
    }

    #[test]
    fn inventory_focus_clamps_and_cancel_keeps_container_and_root_cursor() {
        let mut data = snapshot(true, false);
        data.containers[0].items = (1..=6)
            .map(|index| item(index, 100 + u16::from(index)))
            .collect();
        let mut view = storage_view(&data, CONTAINERS[0], &[]).unwrap();
        let bindings = Bindings::default();
        assert!(!navigate_storage(&mut view, &Key::ArrowRight, &bindings));
        assert_eq!(view.focused, StoragePane::Inventory);
        navigate_storage(&mut view, &Key::ArrowUp, &bindings);
        assert_eq!(view.inventory_cursor, 0);
        for _ in 0..8 {
            navigate_storage(&mut view, &Key::ArrowDown, &bindings);
        }
        assert_eq!(view.inventory_cursor, 5);
        navigate_storage(&mut view, &Key::ArrowLeft, &bindings);
        assert_eq!(view.focused, StoragePane::Storage);
        let last = view.storage.len().saturating_sub(1);
        assert_eq!(view.storage_cursor, last.min(5), "the drawn row carries");
        assert!(navigate_storage(&mut view, &Key::Escape, &bindings));
        let InputMode::Menu(stack) = mode() else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().cursor, 0);
        assert_eq!(stack.levels[0].cursor, 15);
    }

    #[test]
    fn pointer_selection_requires_current_revision_pane_and_item_instance() {
        let mut data = snapshot(false, true);
        data.containers[0].items = vec![item(1, 100), item(2, 200)];
        let mut view = storage_view(&data, CONTAINERS[6], &[]).unwrap();
        view.focused = StoragePane::Inventory;
        let mut screen = ViewHouseScreen {
            revision: 7,
            active: Some(view),
            ..default()
        };
        let valid = ViewHouseRowSelection {
            revision: 7,
            pane: StoragePane::Inventory,
            row: 1,
            item: Some(ViewHouseItemIdentity {
                container: 0,
                index: 2,
                item_no: 200,
            }),
        };
        for invalid in [
            ViewHouseRowSelection {
                revision: 6,
                ..valid
            },
            ViewHouseRowSelection {
                pane: StoragePane::Storage,
                ..valid
            },
            ViewHouseRowSelection {
                item: Some(ViewHouseItemIdentity {
                    container: 0,
                    index: 2,
                    item_no: 201,
                }),
                ..valid
            },
            ViewHouseRowSelection {
                row: 9,
                item: None,
                ..valid
            },
        ] {
            select_pointer(&mut screen, invalid);
            assert_eq!(screen.revision, 7);
        }
        select_pointer(&mut screen, valid);
        assert_eq!(screen.active.as_ref().unwrap().inventory_cursor, 1);
        assert_eq!(screen.revision, 8);
        select_pointer(&mut screen, valid);
        assert_eq!(screen.revision, 8);
    }

    #[test]
    fn storage_input_claims_cancel_and_following_enter_without_a_command_resource() {
        let mut app = App::new();
        app.init_resource::<SortOptions>();
        app.insert_resource(mode())
            .insert_resource(Bindings::default())
            .insert_resource(ViewHouseRuntime::default())
            .insert_resource(SceneState {
                snapshot: snapshot(false, true),
                ..default()
            })
            .insert_resource(ViewHouseScreen {
                revision: 1,
                active: storage_view(&snapshot(false, true), CONTAINERS[0], &[]),
                ..default()
            })
            .init_resource::<WorldKeyClaims>()
            .add_message::<KeyboardInput>()
            .add_message::<crate::view_native::gamepad_input::PadKeyEvent>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(Update, storage_keys);
        for (logical_key, key_code) in
            [(Key::Escape, KeyCode::Escape), (Key::Enter, KeyCode::Enter)]
        {
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key,
                state: bevy::input::ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        }
        app.update();
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        assert!(owns_mode(app.world().resource::<InputMode>()));
        assert_eq!(
            app.world().resource::<WorldKeyClaims>().0,
            vec![Key::Escape, Key::Enter]
        );
    }

    #[test]
    fn missing_presenter_and_source_replacement_disable_the_owned_projection() {
        let path =
            std::env::temp_dir().join(format!("kuluu-view-house-policy-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
        std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
        let source = Arc::new(DatRoot::open(&path).unwrap().with_overlays(Vec::new()));
        let mut providers = MenuProviders::default();
        providers.register(ROUTE, OWNER).unwrap();
        let mut app = App::new();
        app.init_resource::<SortOptions>();
        app.insert_resource(providers)
            .insert_resource(ViewHouseScreen::default())
            .insert_resource(ViewHouseRuntime::default())
            .insert_resource(SceneState {
                snapshot: snapshot(false, true),
                ..default()
            })
            .insert_resource(ItemDatRoot(Some(source)))
            .insert_resource(ProviderMenuInputAvailable)
            .insert_resource(mode())
            .add_systems(Update, (reconcile, publish).chain());
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(ROUTE, MenuPageId::ROOT)
            .is_none());
        app.insert_resource(ViewHousePresentationAvailable);
        app.update();
        let key = app
            .world()
            .resource::<MenuProviders>()
            .projection(ROUTE, MenuPageId::ROOT)
            .unwrap()
            .key;
        app.world_mut().resource_mut::<ViewHouseScreen>().active =
            storage_view(&snapshot(false, true), CONTAINERS[0], &[]);
        app.insert_resource(ItemDatRoot(Some(Arc::new(
            DatRoot::open(&path).unwrap().with_overlays(Vec::new()),
        ))));
        app.update();
        assert!(app.world().resource::<ViewHouseRuntime>().suppress_keys);
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(ROUTE, MenuPageId::ROOT)
            .is_none());
        app.update();
        assert_ne!(
            app.world()
                .resource::<MenuProviders>()
                .projection(ROUTE, MenuPageId::ROOT)
                .unwrap()
                .key,
            key
        );
        app.world_mut()
            .remove_resource::<ViewHousePresentationAvailable>();
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(ROUTE, MenuPageId::ROOT)
            .is_none());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn queued_open_rejects_changed_parent_cursor_mode_and_generation() {
        for boundary in 0..4 {
            let mut app = App::new();
            app.init_resource::<SortOptions>();
            let mut providers = MenuProviders::default();
            providers.register(ROUTE, OWNER).unwrap();
            let content = MenuPageContent {
                title: "View House".into(),
                rows: vec![
                    MenuProviderRow {
                        note: None,
                        id: MenuRowId(1),
                        label: "Mog Safe".into(),
                        help: String::new(),
                        enabled: true,
                        action: MenuRowAction::Domain(MenuActionId(1)),
                    },
                    MenuProviderRow {
                        note: None,
                        id: MenuRowId(9),
                        label: "Mog Safe 2".into(),
                        help: String::new(),
                        enabled: true,
                        action: MenuRowAction::Domain(MenuActionId(9)),
                    },
                ],
                vertical: MenuVerticalPolicy::Clamp,
                presentation: MenuPresentation {
                    surface: MenuSurface::FeatureOwned,
                    retain_root_backdrop: false,
                    counter: None,
                    underlined_row: None,
                    retain_route_root: false,
                    untitled_list: false,
                    sideways: None,
                },
            };
            let key = providers
                .publish_presented(ROUTE, OWNER, MenuPageId::ROOT, content.clone())
                .unwrap();
            let action = ProviderMenuAction {
                selection: kuluu_render::hud::menu_navigation::MenuRowSelection {
                    projection: key,
                    row: MenuRowId(1),
                },
                action: MenuActionId(1),
            };
            let mut mode = mode();
            match boundary {
                1 => {
                    if let InputMode::Menu(stack) = &mut mode {
                        stack.current_mut().unwrap().cursor = 1;
                    }
                }
                2 => {
                    if let InputMode::Menu(stack) = &mut mode {
                        stack.pop();
                    }
                }
                3 => {
                    providers.clear_route(ROUTE);
                    providers
                        .publish_presented(ROUTE, OWNER, MenuPageId::ROOT, content)
                        .unwrap();
                }
                _ => {}
            }
            app.insert_resource(providers)
                .insert_resource(mode)
                .insert_resource(SceneState {
                    snapshot: snapshot(false, true),
                    ..default()
                })
                .insert_resource(ViewHouseRuntime {
                    available: true,
                    ..default()
                })
                .insert_resource(ViewHouseScreen::default())
                .add_message::<ProviderMenuAction>()
                .add_message::<CommandFeedbackEmitted>()
                .add_systems(Update, open_container);
            app.world_mut().write_message(action);
            app.update();
            assert_eq!(
                app.world().resource::<ViewHouseScreen>().active.is_some(),
                boundary == 0
            );
        }
    }

    /// The View House owner with the Moogle's list requested from a Mog Menu
    /// that opened over the Commands menu.
    fn moogle_app() -> (
        App,
        std::path::PathBuf,
        tokio::sync::mpsc::Receiver<AgentCommand>,
    ) {
        moogle_app_in(snapshot(true, false))
    }

    fn moogle_app_in(
        snapshot: SceneSnapshot,
    ) -> (
        App,
        std::path::PathBuf,
        tokio::sync::mpsc::Receiver<AgentCommand>,
    ) {
        let (mut app, path) = policy_app(snapshot);
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        app.insert_resource(InputMode::Dialog(DialogCursor::default()))
            .insert_resource(CommandTx(tx))
            .insert_resource(Bindings::default())
            .init_resource::<WorldKeyClaims>()
            .init_resource::<MoogleStorageRequest>()
            .add_message::<KeyboardInput>()
            .add_message::<crate::view_native::gamepad_input::PadKeyEvent>()
            .add_message::<ProviderMenuAction>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(
                Update,
                (storage_keys, open_moogle_list)
                    .chain()
                    .before(MenuNavigationSet::Providers),
            )
            .add_systems(
                Update,
                (prepare_selector, open_container, publish)
                    .chain()
                    .in_set(NativeProviderMenuSet::Effects)
                    .after(MenuNavigationSet::Providers),
            );
        app.update();
        request_moogle_list(&mut app);
        (app, path, rx)
    }

    fn request_moogle_list(app: &mut App) {
        let mut parent = MenuStack::root();
        parent.current_mut().unwrap().cursor = 15;
        app.world_mut().resource_mut::<MoogleStorageRequest>().0 = Some(MoogleStorageOpen {
            origin: Some(MogHouseMenuOrigin {
                parent: Box::new(parent),
                self_char_id: Some(3),
                zone_generation: 0,
                opened: true,
            }),
        });
        app.update();
    }

    fn set_cursor(app: &mut App, row: usize) {
        let mut mode = app.world_mut().resource_mut::<InputMode>();
        let InputMode::Menu(stack) = &mut *mode else {
            panic!("expected the list");
        };
        stack.current_mut().unwrap().cursor = row;
    }

    fn list_page(app: &App) -> kuluu_render::hud::menu_navigation::MenuProjection {
        app.world()
            .resource::<MenuProviders>()
            .projection(ROUTE, MenuPageId::ROOT)
            .unwrap()
            .clone()
    }

    #[test]
    fn the_moogle_list_titles_and_helps_each_row_and_wraps() {
        let (mut app, path, _rx) = moogle_app();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("the list takes the input");
        };
        assert_eq!(
            stack.levels.len(),
            2,
            "the list stands over the Commands menu"
        );
        assert!(owns_mode(app.world().resource::<InputMode>()));
        assert_eq!(
            app.world().resource::<ViewHouseScreen>().selector,
            StorageSelector::Moogle
        );
        let page = list_page(&app);
        assert_eq!(page.vertical, MenuVerticalPolicy::Wrap);
        assert_eq!(page.rows.len(), 15, "no Cancel row");
        assert_eq!(page.title, "Mog Safe");
        let helps: Vec<_> = page.rows.iter().map(|row| row.help.as_str()).collect();
        assert_eq!(helps[0], "Leave items in the care of your moogle.");
        assert_eq!(helps[1], "Leave items in the care of your moogle.");
        assert_eq!(
            helps[2],
            "Leave items in the extra storage space of your Mog House furniture."
        );
        assert_eq!(
            helps[3],
            "View content of Mog Locker. Items can only be removed or stored when inside your Mog House."
        );
        assert_eq!(
            helps[8],
            "Remove or store items in your second Mog Wardrobe."
        );
        for (row, title) in [
            (1, "Safe 2"),
            (3, "Mog Locker"),
            (4, "Satchel"),
            (7, "M.Ward."),
        ] {
            set_cursor(&mut app, row);
            app.update();
            assert_eq!(list_page(&app).title, title, "row {row}");
        }
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn a_nomad_moogle_list_omits_the_house_only_storage_row() {
        let (app, path, _rx) = moogle_app_in(snapshot(false, false));
        let labels: Vec<_> = list_page(&app)
            .rows
            .iter()
            .map(|row| row.label.clone())
            .collect();
        assert_eq!(labels.len(), 14);
        assert_eq!(
            labels[..4],
            ["Mog Safe", "Mog Safe 2", "Mog Locker", "Mog Satchel"]
        );
        assert!(!labels.iter().any(|label| label == "Storage"));
        std::fs::remove_dir_all(path).unwrap();
        let (app, path, _rx) = moogle_app();
        assert_eq!(list_page(&app).rows[2].label, "Storage");
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn escape_on_the_moogle_list_reopens_the_mog_menu_and_keeps_the_row() {
        let (mut app, path, mut rx) = moogle_app();
        set_cursor(&mut app, 4);
        app.update();
        press(&mut app, Key::Escape, KeyCode::Escape);
        assert_eq!(rx.try_recv().unwrap(), AgentCommand::OpenMogMenu);
        assert!(
            owns_mode(app.world().resource::<InputMode>()),
            "dialog input must not read the same Escape"
        );
        app.update();
        let InputMode::Dialog(cursor) = app.world().resource::<InputMode>() else {
            panic!("the Mog Menu takes the input back");
        };
        let origin = cursor.mog_house_origin.as_ref().unwrap();
        assert!(!origin.opened, "the reopened frame has not arrived yet");
        assert_eq!(origin.parent.current().unwrap().cursor, 15);
        assert_eq!(
            app.world().resource::<ViewHouseScreen>().selector,
            StorageSelector::ViewHouse
        );
        request_moogle_list(&mut app);
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("the list takes the input");
        };
        assert_eq!(stack.current().unwrap().cursor, 4, "Mog Satchel again");
        std::fs::remove_dir_all(path).unwrap();
    }

    /// View House prints the Moogle line for a two-pane window inside the own
    /// Mog House only; the Satchel opens two-pane outside too, silently.
    #[test]
    fn view_house_prints_the_moogle_line_for_two_pane_windows_inside_only() {
        for (inside, expected) in [(false, Vec::new()), (true, vec![moogle_line()])] {
            let mut data = snapshot(inside, true);
            data.mh_guest = inside.then_some(false);
            let (mut app, path) = policy_app(data);
            app.add_message::<ProviderMenuAction>()
                .add_message::<CommandFeedbackEmitted>()
                .add_systems(
                    Update,
                    (prepare_selector, open_container, publish)
                        .chain()
                        .in_set(NativeProviderMenuSet::Effects)
                        .after(MenuNavigationSet::Providers),
                );
            app.update();
            drain_feedback(&mut app);
            queue_container(&mut app, 5);
            app.update();
            let view = app.world().resource::<ViewHouseScreen>().active.clone();
            assert_eq!(
                view.map(|view| view.composition),
                Some(StorageComposition::Bank),
                "inside {inside}"
            );
            assert_eq!(drain_feedback(&mut app), expected, "inside {inside}");
            std::fs::remove_dir_all(path).unwrap();
        }
    }

    fn drain_feedback(app: &mut App) -> Vec<CommandFeedback> {
        app.world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .map(|emitted| emitted.0)
            .collect()
    }

    #[test]
    fn a_moogle_storage_window_prints_the_moogle_line_and_escape_returns_to_the_list() {
        let (mut app, path, _rx) = moogle_app();
        drain_feedback(&mut app);
        // The help bar title follows the cursor, so the row is published
        // before Enter selects it.
        set_cursor(&mut app, 7);
        app.update();
        queue_container(&mut app, 8);
        app.update();
        assert_eq!(drain_feedback(&mut app), vec![moogle_line()]);
        let view = app
            .world()
            .resource::<ViewHouseScreen>()
            .active
            .clone()
            .unwrap();
        assert_eq!(view.caption, "M.Ward.");
        assert_eq!(view.composition, StorageComposition::Bank);
        press(&mut app, Key::Escape, KeyCode::Escape);
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        assert!(
            owns_mode(app.world().resource::<InputMode>()),
            "back on the list"
        );
        assert_eq!(
            app.world().resource::<ViewHouseScreen>().selector,
            StorageSelector::Moogle
        );
        // The read-only Locker prints its refusal and no Moogle line.
        set_cursor(&mut app, 3);
        app.update();
        queue_container(&mut app, 4);
        app.update();
        assert_eq!(
            drain_feedback(&mut app),
            vec![CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::NO_MOG_LOCKER_ACCESS
            )]
        );
        std::fs::remove_dir_all(path).unwrap();
    }

    fn window(app: &App) -> StorageView {
        app.world()
            .resource::<ViewHouseScreen>()
            .active
            .clone()
            .expect("a storage window is open")
    }

    fn title(app: &App) -> String {
        list_page(app).title
    }

    /// Opens the Moogle's Mog Wardrobe window with Numpad+ bound to Select
    /// Active Window, as the reference's full keyboard binds it.
    fn moogle_wardrobe() -> (
        App,
        std::path::PathBuf,
        tokio::sync::mpsc::Receiver<AgentCommand>,
    ) {
        let (mut app, path, rx) = moogle_app();
        app.world_mut().resource_mut::<Bindings>().insert(
            Action::SelectActiveWindow,
            kuluu_render::keybinds::KeyBind::new(KeyCode::NumpadAdd),
        );
        set_cursor(&mut app, 7);
        app.update();
        queue_container(&mut app, 8);
        app.update();
        drain_feedback(&mut app);
        (app, path, rx)
    }

    fn numpad_plus(app: &mut App) {
        press(app, Key::Character("+".into()), KeyCode::NumpadAdd);
    }

    #[test]
    fn numpad_plus_focuses_options_whose_rows_title_the_help_bar_and_wrap() {
        let (mut app, path, _rx) = moogle_wardrobe();
        assert_eq!(window(&app).options, None);
        numpad_plus(&mut app);
        assert_eq!(window(&app).options, Some(StorageOptionsFocus::Options(0)));
        assert_eq!(title(&app), "Auto-sort");
        assert_eq!(help_line(&app), "Automatically rearrange items.");
        assert_eq!(list_page(&app).presentation.counter, None);
        press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        assert_eq!(title(&app), "Manual Sort");
        assert_eq!(help_line(&app), "Manually rearrange items.");
        press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        assert_eq!(title(&app), "Switch");
        assert_eq!(help_line(&app), "Display a different storage system.");
        press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        assert_eq!(title(&app), "Auto-sort", "Down on Switch wraps to Auto");
        press(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        assert_eq!(title(&app), "Switch", "Up on Auto wraps to Switch");
        press(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        press(&mut app, Key::Escape, KeyCode::Escape);
        let view = window(&app);
        assert_eq!(view.options, None, "Escape returns to the window");
        assert_eq!(view.focused, StoragePane::Storage);
        assert_eq!(title(&app), "M.Ward.");
        // Numpad+ reopens Options on the row it left, even after the window
        // closes to the Storage list and opens again.
        press(&mut app, Key::Escape, KeyCode::Escape);
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        queue_container(&mut app, 8);
        app.update();
        numpad_plus(&mut app);
        assert_eq!(window(&app).options, Some(StorageOptionsFocus::Options(1)));
        std::fs::remove_dir_all(path).unwrap();
    }

    /// A Mog Safe bank window with a placed furnishing, two loose items and
    /// one inventory item.
    fn sorting_app() -> (
        App,
        std::path::PathBuf,
        tokio::sync::mpsc::Receiver<AgentCommand>,
    ) {
        let (mut app, path, rx) = moogle_app();
        app.world_mut().resource_mut::<Bindings>().insert(
            Action::SelectActiveWindow,
            kuluu_render::keybinds::KeyBind::new(KeyCode::NumpadAdd),
        );
        app.init_resource::<StorageOrders>();
        let placed = InventoryItem {
            locked: true,
            ..item(1, 30)
        };
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            let safe = scene
                .snapshot
                .containers
                .iter_mut()
                .find(|bag| bag.id == 1)
                .unwrap();
            safe.items = vec![placed, item(2, 20), item(3, 10)];
        }
        app.update();
        set_cursor(&mut app, 0);
        app.update();
        queue_container(&mut app, 1);
        app.update();
        drain_feedback(&mut app);
        (app, path, rx)
    }

    fn storage_slots(app: &App) -> Vec<u8> {
        window(app).storage.iter().map(|item| item.index).collect()
    }

    fn open_options(app: &mut App, row: usize) {
        numpad_plus(app);
        while window(app).options != Some(StorageOptionsFocus::Options(row)) {
            press(app, Key::ArrowDown, KeyCode::ArrowDown);
        }
        press(app, Key::Enter, KeyCode::Enter);
    }

    #[test]
    fn auto_asks_sort_items_with_no_chosen_and_no_returns_to_options() {
        let (mut app, path, mut rx) = sorting_app();
        open_options(&mut app, AUTO_OPTION);
        assert_eq!(
            window(&app).options,
            Some(StorageOptionsFocus::SortConfirm { yes: false })
        );
        assert_eq!(title(&app), "Items");
        assert_eq!(help_line(&app), "Sort items?");
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(
            window(&app).options,
            Some(StorageOptionsFocus::Options(AUTO_OPTION))
        );
        assert_eq!(storage_slots(&app), [1, 2, 3]);
        assert!(rx.try_recv().is_err(), "No sends nothing");
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn auto_yes_sorts_the_focused_storage_pane_and_sends_its_container() {
        let (mut app, path, mut rx) = sorting_app();
        press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        open_options(&mut app, AUTO_OPTION);
        press(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        press(&mut app, Key::Enter, KeyCode::Enter);
        let view = window(&app);
        assert_eq!(view.options, None);
        assert_eq!(view.focused, StoragePane::Storage);
        // Without DAT values the Items fallback orders by item id here.
        assert_eq!(storage_slots(&app), [3, 2, 1]);
        assert_eq!(view.storage_cursor, 1, "the cursor keeps its row");
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::StackInventory { container: 1 })
        ));
        assert_eq!(
            app.world().resource::<StorageOrders>().0.get(&1),
            Some(&vec![3, 2, 1])
        );
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn auto_yes_on_the_inventory_pane_sends_category_zero() {
        let (mut app, path, mut rx) = sorting_app();
        press(&mut app, Key::ArrowRight, KeyCode::ArrowRight);
        open_options(&mut app, AUTO_OPTION);
        press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::StackInventory { container: 0 })
        ));
        assert!(app.world().resource::<SortOptions>().auto);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn manual_picks_then_inserts_at_the_cursor_row_without_a_packet() {
        let (mut app, path, mut rx) = sorting_app();
        press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        open_options(&mut app, MANUAL_OPTION);
        let view = window(&app);
        assert_eq!(view.manual, Some(StorageMove::default()));
        assert_eq!((view.options, view.storage_cursor), (None, 0));
        assert_eq!(title(&app), "Mog Safe");
        assert_eq!(help_line(&app), "Select item to move.");
        // Right does not leave the pane.
        press(&mut app, Key::ArrowRight, KeyCode::ArrowRight);
        assert_eq!(window(&app).focused, StoragePane::Storage);
        for _ in 0..5 {
            press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        }
        assert_eq!(window(&app).storage_cursor, 2, "stops at the last item");
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(window(&app).manual, Some(StorageMove { picked: Some(3) }));
        press(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(storage_slots(&app), [1, 3, 2]);
        assert_eq!(window(&app).manual, Some(StorageMove::default()));
        assert!(rx.try_recv().is_err(), "a move sends nothing");
        // The order survives closing to the list and reopening.
        press(&mut app, Key::Escape, KeyCode::Escape);
        press(&mut app, Key::Escape, KeyCode::Escape);
        press(&mut app, Key::Escape, KeyCode::Escape);
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        queue_container(&mut app, 1);
        app.update();
        assert_eq!(storage_slots(&app), [1, 3, 2]);
        assert_eq!(window(&app).manual, None);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn manual_refuses_a_dim_destination() {
        let (mut app, path, _rx) = sorting_app();
        open_options(&mut app, MANUAL_OPTION);
        press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        press(&mut app, Key::Enter, KeyCode::Enter);
        press(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(storage_slots(&app), [1, 2, 3]);
        assert_eq!(window(&app).manual, Some(StorageMove { picked: Some(2) }));
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn manual_escape_drops_the_pick_then_returns_to_options_then_the_window() {
        let (mut app, path, _rx) = sorting_app();
        open_options(&mut app, MANUAL_OPTION);
        press(&mut app, Key::Enter, KeyCode::Enter);
        press(&mut app, Key::Escape, KeyCode::Escape);
        assert_eq!(window(&app).manual, Some(StorageMove::default()));
        press(&mut app, Key::Escape, KeyCode::Escape);
        let view = window(&app);
        assert_eq!(view.manual, None);
        assert_eq!(
            view.options,
            Some(StorageOptionsFocus::Options(MANUAL_OPTION))
        );
        press(&mut app, Key::Escape, KeyCode::Escape);
        assert_eq!(window(&app).options, None);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn the_switch_list_dims_unusable_rows_and_replaces_the_window_in_place() {
        let (mut app, path, _rx) = moogle_wardrobe();
        numpad_plus(&mut app);
        press(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        press(&mut app, Key::Enter, KeyCode::Enter);
        let view = window(&app);
        assert_eq!(view.options, Some(StorageOptionsFocus::Switch(0)));
        assert_eq!(title(&app), "Inventory");
        assert_eq!(help_line(&app), "Move an item to or from your inventory.");
        let rows: Vec<_> = view
            .switch_rows
            .iter()
            .map(|row| (row.label.as_str(), row.enabled))
            .collect();
        // This fixture has no Mog Safe 2, Satchel or Locker lease. The open
        // Mog Wardrobe is dim too.
        assert_eq!(
            rows[..9],
            [
                ("Inventory", true),
                ("Mog Safe", true),
                ("Mog Safe 2", false),
                ("Storage", true),
                ("Mog Locker", false),
                ("Mog Satchel", false),
                ("Mog Sack", true),
                ("Mog Case", true),
                ("Mog Wardrobe", false),
            ]
        );
        assert_eq!(rows.len(), 16);
        press(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        assert_eq!(title(&app), "M.Ward. 8", "Up on Inventory wraps");
        assert_eq!(
            help_line(&app),
            "Remove or store items in your eighth Mog Wardrobe."
        );
        // Escape returns to Options on Switch; the list keeps its row.
        press(&mut app, Key::Escape, KeyCode::Escape);
        assert_eq!(window(&app).options, Some(StorageOptionsFocus::Options(2)));
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(window(&app).options, Some(StorageOptionsFocus::Switch(15)));
        // Enter on the dim Locker row and on Inventory does nothing.
        for _ in 0..11 {
            press(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        }
        assert_eq!(title(&app), "Mog Locker");
        let before = window(&app);
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(window(&app), before);
        for _ in 0..4 {
            press(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        }
        assert_eq!(title(&app), "Inventory");
        let before = window(&app);
        press(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(window(&app), before);
        // Mog Safe replaces the window with its container focused and prints
        // no Moogle line.
        press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        press(&mut app, Key::Enter, KeyCode::Enter);
        let view = window(&app);
        assert_eq!(view.container, 1);
        assert_eq!(view.caption, "Mog Safe");
        assert_eq!(view.origin, StorageOrigin::Selector);
        assert_eq!(view.options, None);
        assert_eq!(view.focused, StoragePane::Storage);
        assert!(drain_feedback(&mut app).is_empty());
        numpad_plus(&mut app);
        assert_eq!(
            window(&app).options,
            Some(StorageOptionsFocus::Options(2)),
            "Options reopens on Switch"
        );
        press(&mut app, Key::Escape, KeyCode::Escape);
        press(&mut app, Key::Escape, KeyCode::Escape);
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("the Storage list takes the input");
        };
        assert_eq!(
            stack.current().unwrap().cursor,
            7,
            "back on the row that opened the first window"
        );
        std::fs::remove_dir_all(path).unwrap();
    }

    /// Numpad+ belongs to the storage window only while View House owns the
    /// input, so the Items window keeps its own Select Active Window path.
    #[test]
    fn numpad_plus_outside_a_storage_window_is_left_to_its_owner() {
        let (mut app, path, _rx) = moogle_wardrobe();
        press(&mut app, Key::Escape, KeyCode::Escape);
        // On the Storage list, Numpad+ does nothing and stays unclaimed.
        app.world_mut().resource_mut::<WorldKeyClaims>().0.clear();
        numpad_plus(&mut app);
        assert!(app.world().resource::<ViewHouseScreen>().active.is_none());
        assert!(app.world().resource::<WorldKeyClaims>().0.is_empty());
        let mut items = MenuStack::root();
        items.push(MenuKind::Items);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(items);
        app.update();
        app.world_mut().resource_mut::<WorldKeyClaims>().0.clear();
        numpad_plus(&mut app);
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("the Items window keeps the input");
        };
        assert_eq!(stack.current().unwrap().kind, MenuKind::Items);
        assert!(app.world().resource::<WorldKeyClaims>().0.is_empty());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn clamp_start_keeps_the_cursor_visible_without_blank_trailing_rows() {
        assert_eq!(clamp_start(9, 1, 10), 0, "withdrawing row 11 of 11");
        assert_eq!(clamp_start(10, 1, 11), 1, "row 11 of 11 at the bottom");
        assert_eq!(clamp_start(3, 0, 3), 0, "a list shorter than a page");
        assert_eq!(clamp_start(0, 4, 4), 0, "a short list never keeps a start");
        assert_eq!(clamp_start(12, 3, 20), 3, "inside a long list");
    }

    /// Withdrawing the last row of a full Mog Safe page scrolls the pane back
    /// to row 1 instead of leaving a blank trailing row.
    #[test]
    fn withdrawing_the_last_safe_row_scrolls_the_pane_to_the_top() {
        let (mut app, path, _rx) = moogle_app();
        app.init_resource::<StorageOrders>();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            let safe = scene
                .snapshot
                .containers
                .iter_mut()
                .find(|bag| bag.id == 1)
                .unwrap();
            safe.items = (1..=11)
                .map(|slot| item(slot, 20 + u16::from(slot)))
                .collect();
        }
        app.update();
        set_cursor(&mut app, 0);
        app.update();
        queue_container(&mut app, 1);
        app.update();
        drain_feedback(&mut app);
        for _ in 0..10 {
            press(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        }
        let view = window(&app);
        assert_eq!((view.storage_cursor, view.storage_start), (10, 1));
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            let safe = scene
                .snapshot
                .containers
                .iter_mut()
                .find(|bag| bag.id == 1)
                .unwrap();
            safe.items.pop();
        }
        app.update();
        let view = window(&app);
        assert_eq!(view.storage.len(), 10);
        assert_eq!((view.storage_cursor, view.storage_start), (9, 0));
        std::fs::remove_dir_all(path).unwrap();
    }
}
