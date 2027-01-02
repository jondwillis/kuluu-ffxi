use super::window_cues::{pool_box_cues, LevelCues};
use super::*;
use crate::view_native::count_pointer::RetrieveHold;
use kuluu_render::hud::stack_count::{HeldStep, StackCount};

use kuluu_render::hud::menu::{DynamicMenu, DynamicMenuAction, MenuRowActivated};
use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render::input_mode::ItemDropStep;

/// The item number of a linkshell, which asks every drop question.
const LINKSHELL_ITEM: u16 = 513;
/// The extdata kinds that make a weapon or armor augmented.
const KIND_AUGMENTED: u8 = 2;
const KIND_RANKED: u8 = 3;

/// Items whose augmented kind does not count as augmented for a drop (the list
/// at 0x1037E440, game 30261102_0).
const AUGMENTED_DROPS_AT_ONCE: [u16; 50] = [
    0x40DF, 0x415F, 0x4199, 0x41FC, 0x4238, 0x4337, 0x437B, 0x442B, 0x4430, 0x4463, 0x4465, 0x4477,
    0x44B5, 0x44D0, 0x44F6, 0x4523, 0x454E, 0x454F, 0x4550, 0x456D, 0x4581, 0x4597, 0x45A3, 0x460D,
    0x4618, 0x4624, 0x4653, 0x4655, 0x4672, 0x4684, 0x4685, 0x46B1, 0x46C8, 0x46E0, 0x46E2, 0x4729,
    0x47CA, 0x47FA, 0x480B, 0x483C, 0x489D, 0x489E, 0x48A0, 0x491F, 0x4920, 0x4941, 0x4942, 0x49A3,
    0x4A00, 0x4A9E,
];

/// What the drop questions read about an item from its DAT block.
pub(super) struct DropItemFacts {
    pub flags: u16,
    pub item_type: u8,
    pub name: String,
}

type ItemFacts = Box<dyn Fn(u16) -> Option<DropItemFacts> + Send + Sync>;

/// The item facts and question texts of the install. An item with no facts
/// drops at the first Yes.
#[derive(Resource, Default)]
pub(super) struct DropData {
    pub items: Option<ItemFacts>,
    /// `Really dispose of the %s?`
    pub protected: Option<String>,
    pub shell_unrecycled: Option<String>,
    pub shell_disbanded: Option<String>,
}

impl DropData {
    fn facts(&self, item_no: u16) -> Option<DropItemFacts> {
        self.items.as_ref()?(item_no)
    }

    /// Whether the first Yes leads to another question: a Rare or Ex item, a
    /// linkshell, or an augmented weapon or armor piece.
    fn asks_again(
        &self,
        snapshot: &kuluu_snapshot::SceneSnapshot,
        container: u8,
        index: u8,
        item_no: u16,
    ) -> bool {
        use ffxi_dat::item_dat::{ITEM_FLAG_EX, ITEM_FLAG_RARE};
        if item_no == LINKSHELL_ITEM {
            return true;
        }
        let Some(facts) = self.facts(item_no) else {
            return false;
        };
        if facts.flags & (ITEM_FLAG_RARE | ITEM_FLAG_EX) != 0 {
            return true;
        }
        let kind = snapshot
            .item_augment_headers
            .iter()
            .find(|h| h.container == container && h.slot == index && h.item == item_no)
            .map(|h| h.kind);
        ffxi_proto::decode::takes_augments(item_no, facts.item_type)
            && match kind {
                Some(KIND_AUGMENTED) => !AUGMENTED_DROPS_AT_ONCE.contains(&item_no),
                Some(KIND_RANKED) => true,
                _ => false,
            }
    }

    /// The text of one question; None when the install gave none.
    fn question(&self, step: ItemDropStep, item_no: u16) -> Option<String> {
        match step {
            ItemDropStep::Protected => {
                let name = self.facts(item_no)?.name;
                Some(self.protected.as_ref()?.replacen("%s", &name, 1))
            }
            ItemDropStep::ShellUnrecycled => self.shell_unrecycled.clone(),
            ItemDropStep::ShellDisbanded => self.shell_disbanded.clone(),
        }
    }
}

/// The question a Yes leads to; None when it drops the item.
fn next_drop_step(step: ItemDropStep, item_no: u16) -> Option<ItemDropStep> {
    match step {
        ItemDropStep::Protected if item_no == LINKSHELL_ITEM => Some(ItemDropStep::ShellUnrecycled),
        ItemDropStep::Protected | ItemDropStep::ShellDisbanded => None,
        ItemDropStep::ShellUnrecycled => Some(ItemDropStep::ShellDisbanded),
    }
}

fn load_drop_data(root: Res<crate::view_native::DatRootRes>, mut data: ResMut<DropData>) {
    use ffxi_dat::menu_text::{
        MenuTextTable, NOTICE_MESSAGE_FILE_ID, NOTICE_SHELL_DISBANDED, NOTICE_SHELL_UNRECYCLED,
    };
    use ffxi_dat::xistring::{format_text, XiStringTable, FORMAT_TEXT_FILE_ID};
    let Some(root) = root.get() else {
        *data = DropData::default();
        return;
    };
    let table = ffxi_dat::item_dat::ItemTable::open_from_root(root);
    data.items = Some(Box::new(move |item_no| {
        table.lookup(item_no).map(|item| DropItemFacts {
            flags: item.flags,
            item_type: item.item_type,
            name: item.name,
        })
    }));
    data.protected = XiStringTable::open(root, FORMAT_TEXT_FILE_ID)
        .and_then(|formats| formats.text(format_text::DISPOSE_PROTECTED));
    let notices = MenuTextTable::open_from_root(root, NOTICE_MESSAGE_FILE_ID);
    data.shell_unrecycled = notices.get(NOTICE_SHELL_UNRECYCLED).map(str::to_owned);
    data.shell_disbanded = notices.get(NOTICE_SHELL_DISBANDED).map(str::to_owned);
}

/// Shows the open drop question in the shared Yes | No window, and takes down
/// only the question it showed.
fn publish_drop_question(
    mode: Option<Res<InputMode>>,
    data: Res<DropData>,
    prompt: Option<ResMut<YesNoPrompt>>,
    mut shown: Local<Option<String>>,
) {
    let Some(mut prompt) = prompt else {
        return;
    };
    let want = mode.as_deref().and_then(|mode| {
        let InputMode::Menu(stack) = mode else {
            return None;
        };
        let level = stack.current()?;
        let MenuKind::ItemDropQuestion { item_no, step, .. } = level.kind else {
            return None;
        };
        Some((data.question(step, item_no)?, level.cursor))
    });
    match want {
        Some(want) => {
            *shown = Some(want.0.clone());
            if prompt.0.as_ref() != Some(&want) {
                prompt.0 = Some(want);
            }
        }
        None => {
            let Some(own) = shown.take() else {
                return;
            };
            if prompt.0.as_ref().is_some_and(|(text, _)| *text == own) {
                prompt.0 = None;
            }
        }
    }
}

/// Owns the Items window input: the Options box (sort and Recycle Bin),
/// manual move, bag paging and selection, and confirm on the Items list, the
/// usable-item list, the item submenu and the drop questions, by key and row
/// click. Use goes through the sub-target cursor; Drop asks first, and again
/// for a protected item. The
/// shared menu keeps Escape on the list and the root-level bag reset. The
/// description page key also turns the Equipment window's candidate card. The
/// HUD draws the window. Without this plugin the Items rows confirm nothing.
pub struct InventoryMenuPlugin;

impl Plugin for InventoryMenuPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MenuConfirmOwners>()
            .init_resource::<kuluu_render::hud::item_detail::ItemDetailPage>()
            .init_resource::<kuluu_render::hud::item_detail::EquipmentDetailPage>()
            .init_resource::<DropData>()
            .add_message::<MenuRowActivated>()
            // Outside the game phase too: the DAT root changes once, at the launcher, and a
            // change condition sees that change even when the phase holds its system back.
            .add_systems(
                Update,
                load_drop_data
                    .run_if(resource_exists_and_changed::<crate::view_native::DatRootRes>),
            )
            .add_systems(
                Update,
                publish_drop_question
                    .after(inventory_menu_input_system)
                    .after(super::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                Update,
                inventory_menu_input_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(owns_inventory_menu);
    }
}

fn owns_inventory_menu(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::Items
            | MenuKind::UsableItems
            | MenuKind::ItemAction { .. }
            | MenuKind::ItemDropConfirm { .. }
            | MenuKind::ItemDropQuestion { .. }
            | MenuKind::ItemRetrieve { .. }
    )
}

#[derive(bevy::ecs::system::SystemParam)]
struct InventoryWriters<'w> {
    bindings: Res<'w, Bindings>,
    dynamic: Res<'w, DynamicMenu>,
    graphics: Res<'w, kuluu_render::GraphicsSettings>,
    target: Res<'w, Target>,
    cmd_tx: Res<'w, CommandTx>,
    item_boundary: Option<Res<'w, super::super::slash_commands::ItemSubmissionBoundary>>,
    scene_state: ResMut<'w, SceneState>,
    item_bag: ResMut<'w, kuluu_render::hud::item_screen::ItemScreenContainer>,
    item_menu_focus: ResMut<'w, kuluu_render::hud::item_detail::ItemMenuFocus>,
    sort_options: ResMut<'w, kuluu_render::hud::item_detail::SortOptions>,
    item_viewport: ResMut<'w, kuluu_render::hud::item_screen::ItemListViewport>,
    detail_page: ResMut<'w, kuluu_render::hud::item_detail::ItemDetailPage>,
    equipment_page: ResMut<'w, kuluu_render::hud::item_detail::EquipmentDetailPage>,
    maze_request: Option<ResMut<'w, super::maze_monger::MazePickerRequest>>,
    synthesis_request: Option<ResMut<'w, super::synthesis::SynthesisOpenRequest>>,
    drop_data: Res<'w, DropData>,
    retrieve_hold: Option<Res<'w, RetrieveHold>>,
}

impl InventoryWriters<'_> {
    fn targets(&mut self) -> InventoryTargets<'_> {
        InventoryTargets {
            bindings: &self.bindings,
            dynamic: &self.dynamic,
            dlss_supported: self.graphics.dlss_supported,
            target_id: self.target.id,
            cmd_tx: &self.cmd_tx.0,
            item_boundary: self.item_boundary.as_deref(),
            scene_state: &mut self.scene_state,
            item_bag: &mut self.item_bag,
            item_menu_focus: &mut self.item_menu_focus,
            sort_options: &mut self.sort_options,
            item_viewport: &mut self.item_viewport,
            maze_request: self.maze_request.as_deref_mut(),
            synthesis_request: self.synthesis_request.as_deref_mut(),
            drop_data: &self.drop_data,
            retrieve_held: self
                .retrieve_hold
                .as_deref()
                .map(|hold| hold.0)
                .unwrap_or_default(),
        }
    }
}

/// What an Items key or click reads and writes.
pub(super) struct InventoryTargets<'a> {
    pub bindings: &'a Bindings,
    pub dynamic: &'a DynamicMenu,
    pub dlss_supported: bool,
    pub target_id: Option<u32>,
    pub cmd_tx: &'a Sender<AgentCommand>,
    pub item_boundary: Option<&'a super::super::slash_commands::ItemSubmissionBoundary>,
    pub scene_state: &'a mut SceneState,
    pub item_bag: &'a mut kuluu_render::hud::item_screen::ItemScreenContainer,
    pub item_menu_focus: &'a mut kuluu_render::hud::item_detail::ItemMenuFocus,
    pub sort_options: &'a mut kuluu_render::hud::item_detail::SortOptions,
    pub item_viewport: &'a mut kuluu_render::hud::item_screen::ItemListViewport,
    /// Present when the tabula picker is installed.
    pub maze_request: Option<&'a mut super::maze_monger::MazePickerRequest>,
    /// Present when the Synthesis window is installed.
    pub synthesis_request: Option<&'a mut super::synthesis::SynthesisOpenRequest>,
    pub drop_data: &'a DropData,
    /// The held step of the Recycle Bin's amount selector.
    pub retrieve_held: HeldStep,
}

/// What a key did on an Items level.
pub(super) enum InventoryKey {
    /// Not an Items key; the shared menu handles it.
    Unclaimed,
    /// Used; `Some` switches the input mode.
    Claimed(Option<Box<InputMode>>),
}

/// The item description card the page key turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PagedCard {
    Items,
    Equipment,
}

/// Whether `ev` turns the page of an item description card. The page key has no setting of its
/// own: it is every key of [`Action::OpenMenu`], and a held key turns one page
/// (docs/charts/npc-event-opcodes-stepped-over.md, "The page key of the item card").
pub(super) fn is_card_page_key(
    ev: &KeyboardInput,
    held: Option<&ButtonInput<KeyCode>>,
    bindings: &Bindings,
) -> bool {
    !ev.repeat && bindings.matches_press(Action::OpenMenu, ev.key_code, held)
}

fn paged_card(kind: MenuKind) -> Option<PagedCard> {
    match kind {
        MenuKind::Items => Some(PagedCard::Items),
        MenuKind::Equipment | MenuKind::EquipInventory | MenuKind::EquipSlot(_) => {
            Some(PagedCard::Equipment)
        }
        _ => None,
    }
}

fn inventory_menu_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<MenuRowActivated>,
    mut mode: ResMut<InputMode>,
    mut writers: InventoryWriters,
    mut claims: ResMut<WorldKeyClaims>,
    mut cues: LevelCues,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let presses: Vec<&KeyboardInput> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .collect();
    // The page key of the focused item description. It is consumed before the
    // general Items keys and sends no inventory command; the HUD decides
    // whether the focused item has a second page.
    for ev in &presses {
        let InputMode::Menu(stack) = &*mode else {
            break;
        };
        let Some(card) = stack.current().and_then(|level| paged_card(level.kind)) else {
            continue;
        };
        if !is_card_page_key(ev, events.held.as_deref(), &writers.bindings) {
            continue;
        }
        match card {
            PagedCard::Items => writers.detail_page.request_turn(),
            PagedCard::Equipment => writers.equipment_page.0.request_turn(),
        }
        claims.claim(&ev.logical_key);
    }
    let keys: Vec<Key> = presses.iter().map(|ev| ev.logical_key.clone()).collect();
    let clicked: Vec<usize> = clicks.read().map(|ev| ev.slot).collect();
    for key in keys {
        let InputMode::Menu(stack) = &mut *mode else {
            return;
        };
        let in_pool_box =
            *writers.item_menu_focus == kuluu_render::hud::item_detail::ItemMenuFocus::PoolDone;
        if let InventoryKey::Claimed(next) = inventory_key(&key, stack, &mut writers.targets()) {
            claims.claim(&key);
            if in_pool_box {
                cues.report(pool_box_cues(&key, &writers.bindings));
            }
            if let Some(next) = next {
                *mode = *next;
            }
        }
    }
    for slot in clicked {
        let InputMode::Menu(stack) = &mut *mode else {
            return;
        };
        let Some(level) = stack.current_mut().filter(|l| owns_inventory_menu(l.kind)) else {
            continue;
        };
        level.cursor = slot;
        if let Some(next) = confirm_inventory_row(stack, &mut writers.targets()) {
            *mode = next;
        }
    }
}

/// The Items Options box's reading of `key`. Only Cancel leaves it here: the reference box
/// ignores every direction (docs/charts/input-gamepad-options-box.md). The window key leaves
/// it before this.
fn options_box_key(bindings: &Bindings, key: &Key) -> kuluu_render::hud::item_detail::SortPaneKey {
    use kuluu_render::hud::item_detail::SortPaneKey;
    if bindings.matches_logical(Action::NavUp, key) {
        SortPaneKey::Up
    } else if bindings.matches_logical(Action::NavDown, key) {
        SortPaneKey::Down
    } else if bindings.matches_logical(Action::NavConfirm, key) {
        SortPaneKey::Confirm
    } else if bindings.matches_logical(Action::NavCancel, key) {
        SortPaneKey::Exit
    } else {
        SortPaneKey::Other
    }
}

/// One key on the Treasure Pool list. The window key goes to the Option box and back, and the box
/// then has every key; the shared menu has the rest of the list
/// (docs/charts/ui-menus-window-key-panes.md#treasure-pool).
fn pool_options_key(key: &Key, t: &mut InventoryTargets) -> InventoryKey {
    use kuluu_render::hud::item_detail::ItemMenuFocus;
    let in_box = *t.item_menu_focus == ItemMenuFocus::PoolDone;
    if t.bindings.matches_logical(Action::SelectActiveWindow, key) {
        *t.item_menu_focus = if in_box {
            ItemMenuFocus::List
        } else {
            ItemMenuFocus::PoolDone
        };
        return InventoryKey::Claimed(None);
    }
    if !in_box {
        return InventoryKey::Unclaimed;
    }
    if t.bindings.matches_logical(Action::NavCancel, key) {
        *t.item_menu_focus = ItemMenuFocus::List;
    } else if t.bindings.matches_logical(Action::NavConfirm, key) {
        pass_on_undecided(t);
        *t.item_menu_focus = ItemMenuFocus::List;
    }
    InventoryKey::Claimed(None)
}

/// Passes on each pool item for which the player has neither cast a lot nor passed.
fn pass_on_undecided(t: &mut InventoryTargets) {
    let undecided: Vec<u8> = t
        .scene_state
        .snapshot
        .treasure_pool
        .iter()
        .filter(|item| item.own_entry == kuluu_snapshot::TreasureEntry::None)
        .map(|item| item.slot)
        .collect();
    for slot in undecided {
        if let Err(e) = t.cmd_tx.try_send(AgentCommand::TreasurePass { slot }) {
            push_debug_chat_line(t.scene_state, format!("pass dropped (channel): {e}"));
        }
    }
}

/// One key on an Items level.
pub(super) fn inventory_key(
    key: &Key,
    stack: &mut MenuStack,
    t: &mut InventoryTargets,
) -> InventoryKey {
    let Some((kind, cursor)) = stack.current().map(|l| (l.kind, l.cursor)) else {
        return InventoryKey::Unclaimed;
    };
    if kind == MenuKind::TreasurePool {
        return pool_options_key(key, t);
    }
    if !owns_inventory_menu(kind) {
        return InventoryKey::Unclaimed;
    }
    let entry_count = kuluu_render::hud::menu::entry_count(kind, t.dynamic, t.dlss_supported);
    // The "Select active window" key (Numpad + on the full keyboard) toggles
    // focus between the item list and the Options box, as the reference does
    // (docs/items-numpad-plus-outdoors-reference-implement-084c-w477-20261225.json);
    // the enhanced bag tabs add the other bags to that cycle. Up/Down clamp at
    // both ends, and Left/Right shift cursor and page together by a full row
    // count.
    use kuluu_render::hud::item_detail::{sort_pane_key, ItemMenuFocus, SortOptionId};
    use kuluu_render::hud::item_screen::step_cursor;
    if let MenuKind::ItemRetrieve {
        index, quantity, ..
    } = kind
    {
        return retrieve_key(key, stack, t, index, quantity, cursor);
    }
    if matches!(kind, MenuKind::ItemDropQuestion { .. }) {
        return drop_question_key(key, stack, t);
    }
    if kind == MenuKind::Items {
        if t.bindings.matches_logical(Action::SelectActiveWindow, key) {
            if kuluu_render::hud::item_screen::select_active_window(
                &t.scene_state.snapshot,
                t.item_bag,
                t.item_menu_focus,
                t.sort_options,
            )
            .is_some()
            {
                if let Some(level) = stack.current_mut() {
                    level.cursor = 0;
                }
            }
            return InventoryKey::Claimed(None);
        }
        if t.item_menu_focus.sort_focused() {
            let pane_key = options_box_key(t.bindings, key);
            match sort_pane_key(t.item_menu_focus, t.sort_options, pane_key) {
                Some(SortOptionId::RecycleBin) => {
                    if kuluu_render::hud::item_screen::open_recycle_bin(
                        &t.scene_state.snapshot,
                        t.item_bag,
                        t.item_menu_focus,
                    ) {
                        if let Some(level) = stack.current_mut() {
                            level.cursor = 0;
                        }
                    }
                }
                // Move mode starts on row 1.
                Some(SortOptionId::Manual) => {
                    if let Some(level) = stack.current_mut() {
                        level.cursor = 0;
                    }
                }
                // Auto answered Yes: send ITEM_STACK. The display order
                // follows the Sort Type in item_detail::apply_items_auto_order.
                Some(SortOptionId::Auto) => {
                    if let Err(e) = t.cmd_tx.try_send(AgentCommand::StackInventory {
                        container: ffxi_proto::map::container::LOC_INVENTORY,
                    }) {
                        push_debug_chat_line(t.scene_state, format!("sort dropped (channel): {e}"));
                    }
                }
                None => {}
            }
            return InventoryKey::Claimed(None);
        }
        // Manual move mode: Enter picks the
        // row's item, Enter again inserts it at the cursor row and keeps
        // move mode. Escape returns to Options on Manual; with an item
        // picked that is unobserved and drops the pick too.
        if let ItemMenuFocus::Move { picked } = *t.item_menu_focus {
            if t.bindings.matches_logical(Action::NavCancel, key) {
                t.item_menu_focus.enter_sort(SortOptionId::Manual);
                return InventoryKey::Claimed(None);
            }
            if t.bindings.matches_logical(Action::NavConfirm, key) {
                let rows = &t.dynamic.rows;
                let picked = match (picked, rows.get(cursor)) {
                    (None, Some(row)) => kuluu_render::hud::menu::item_row_slot(row),
                    (Some(slot), Some(_)) => {
                        t.sort_options.order =
                            kuluu_render::hud::menu::items_moved_order(rows, slot, cursor);
                        None
                    }
                    (_, None) => None,
                };
                *t.item_menu_focus = ItemMenuFocus::Move { picked };
                return InventoryKey::Claimed(None);
            }
        }
    }
    let page = if t.bindings.matches_logical(Action::NavLeft, key) {
        Some(false)
    } else if t.bindings.matches_logical(Action::NavRight, key) {
        Some(true)
    } else {
        None
    };
    if let Some(forward) = page {
        if let Some(level) = stack.current_mut() {
            level.cursor = t
                .item_viewport
                .page_keeping_row(level.cursor, entry_count, forward);
        }
        return InventoryKey::Claimed(None);
    }
    let step = if t.bindings.matches_logical(Action::NavUp, key) {
        Some(false)
    } else if t.bindings.matches_logical(Action::NavDown, key) {
        Some(true)
    } else {
        None
    };
    if let Some(down) = step {
        if let Some(level) = stack.current_mut() {
            level.cursor = step_cursor(level.cursor, entry_count, down);
        }
        return InventoryKey::Claimed(None);
    }
    if t.bindings.matches_logical(Action::NavConfirm, key) {
        return InventoryKey::Claimed(confirm_inventory_row(stack, t).map(Box::new));
    }
    InventoryKey::Unclaimed
}

/// One key on a further drop question. Its buttons sit side by side
/// (docs/charts/input-two-row-confirm-boxes.md). Cancel answers No.
fn drop_question_key(key: &Key, stack: &mut MenuStack, t: &mut InventoryTargets) -> InventoryKey {
    if t.bindings.matches_logical(Action::NavConfirm, key) {
        return InventoryKey::Claimed(confirm_inventory_row(stack, t).map(Box::new));
    }
    if t.bindings.matches_logical(Action::NavCancel, key) {
        stack.pop();
    } else if super::confirm_box::arrow(t.bindings, key).is_some() {
        if let Some(level) = stack.current_mut() {
            level.cursor = ConfirmShape::SideBySide.after_key(level.cursor, t.bindings, key);
        }
    } else {
        return InventoryKey::Unclaimed;
    }
    InventoryKey::Claimed(None)
}

/// Sends the drop of the whole stack the slot holds now; an emptied or
/// reused slot sends nothing.
fn drop_slot(t: &mut InventoryTargets, container: u8, index: u8, item_no: u16) {
    let quantity =
        kuluu_render::hud::item_meta::find_slot(&t.scene_state.snapshot, container, index)
            .filter(|slot| slot.item_no == item_no)
            .map(|slot| slot.quantity);
    if let Some(quantity) = quantity {
        send_drop(t, container, index, quantity);
    }
}

fn send_drop(t: &mut InventoryTargets, container: u8, index: u8, quantity: u32) {
    if let Err(e) = t.cmd_tx.try_send(AgentCommand::DropItem {
        container,
        index,
        quantity,
    }) {
        push_system_chat_line(t.scene_state, format!("[menu] drop dropped: {e}"));
    }
}

/// One key on the Recycle Bin's amount selector: Up and Down step the amount,
/// Left takes the stack, Right returns to one. Cancel is left to the shared menu.
fn retrieve_key(
    key: &Key,
    stack: &mut MenuStack,
    t: &mut InventoryTargets,
    index: u8,
    quantity: u32,
    cursor: usize,
) -> InventoryKey {
    let mut count = StackCount::new(quantity);
    count.value = (cursor as u32 + 1).min(count.max);
    count.held = t.retrieve_held;
    if t.bindings.matches_logical(Action::NavConfirm, key) {
        take_from_bin(t, index, count.value);
        stack.pop();
        return InventoryKey::Claimed(None);
    }
    if t.bindings.matches_logical(Action::NavUp, key) {
        count.up();
    } else if t.bindings.matches_logical(Action::NavDown, key) {
        count.down();
    } else if t.bindings.matches_logical(Action::NavLeft, key) {
        count.left();
    } else if t.bindings.matches_logical(Action::NavRight, key) {
        count.right();
    } else {
        return InventoryKey::Unclaimed;
    }
    if let Some(level) = stack.current_mut() {
        level.cursor = count.value as usize - 1;
    }
    InventoryKey::Claimed(None)
}

fn take_from_bin(t: &mut InventoryTargets, from_slot: u8, quantity: u32) {
    if let Err(e) = t.cmd_tx.try_send(AgentCommand::MoveItem {
        quantity,
        from_container: ffxi_proto::map::container::LOC_RECYCLEBIN,
        to_container: ffxi_proto::map::container::LOC_INVENTORY,
        from_slot,
        to_slot: None,
    }) {
        push_system_chat_line(t.scene_state, format!("[menu] take out dropped: {e}"));
    }
}

/// Confirm on the Items list, the usable list, the item submenu or a drop
/// question. Retail lists Use for every item and refuses an unusable or
/// cooling-down one silently: no sub-target cursor, no chat line, the
/// submenu stays put. No on a drop question returns to the Item submenu, on
/// Drop (docs/charts/chat-client-side-lines.md#second-drop-question). The
/// last Yes drops and returns to the list.
/// The retail refusal behaviour is unverified here.
fn confirm_inventory_row(stack: &mut MenuStack, t: &mut InventoryTargets) -> Option<InputMode> {
    let (kind, cursor) = stack.current().map(|l| (l.kind, l.cursor))?;
    if let MenuKind::ItemDropConfirm {
        container,
        index,
        item_no,
        quantity,
    } = kind
    {
        let label = kuluu_render::hud::menu::entry_label(kind, cursor, t.dynamic);
        if label != kuluu_render::hud::menu::DROP_CONFIRM_YES {
            stack.pop();
            return None;
        }
        if t.drop_data
            .asks_again(&t.scene_state.snapshot, container, index, item_no)
        {
            let step = ItemDropStep::Protected;
            if t.drop_data.question(step, item_no).is_none() {
                push_system_chat_line(
                    t.scene_state,
                    "[menu] no drop question in the install; the item is kept".to_string(),
                );
            } else if let Some(level) = stack.current_mut() {
                level.kind = MenuKind::ItemDropQuestion {
                    container,
                    index,
                    item_no,
                    step,
                };
                level.cursor = kuluu_render::hud::menu::DROP_CONFIRM_DEFAULT;
                return None;
            }
        } else {
            send_drop(t, container, index, quantity);
        }
        stack.pop();
        stack.pop();
        return None;
    }
    if let MenuKind::ItemDropQuestion {
        container,
        index,
        item_no,
        step,
    } = kind
    {
        let yes = kuluu_render::hud::menu::entry_label(kind, cursor, t.dynamic)
            == kuluu_render::hud::menu::DROP_CONFIRM_YES;
        if !yes {
            stack.pop();
            return None;
        }
        if let Some(step) = next_drop_step(step, item_no) {
            if let Some(level) = stack.current_mut() {
                level.kind = MenuKind::ItemDropQuestion {
                    container,
                    index,
                    item_no,
                    step,
                };
                level.cursor = kuluu_render::hud::menu::DROP_CONFIRM_DEFAULT;
            }
            return None;
        }
        drop_slot(t, container, index, item_no);
        stack.pop();
        stack.pop();
        return None;
    }
    let Some(action) = kuluu_render::hud::menu::entry_action(kind, cursor, t.dynamic) else {
        push_system_chat_line(t.scene_state, format!("[menu] {kind:?} list is empty"));
        return None;
    };
    match action {
        DynamicMenuAction::OpenItemAction {
            container,
            index,
            item_no,
        } if container == ffxi_proto::map::container::LOC_RECYCLEBIN => {
            let quantity =
                kuluu_render::hud::item_meta::find_slot(&t.scene_state.snapshot, container, index)
                    .map_or(1, |slot| slot.quantity);
            if quantity > 1 {
                stack.push(MenuKind::ItemRetrieve {
                    index,
                    item_no,
                    quantity,
                });
            } else {
                take_from_bin(t, index, quantity);
            }
            return None;
        }
        DynamicMenuAction::OpenItemAction {
            container,
            index,
            item_no,
        } => {
            use kuluu_render::hud::{item_meta, item_ui};
            let snap = &t.scene_state.snapshot;
            let dim = item_meta::find_slot(snap, container, index).is_some_and(|slot| {
                item_ui::item_row_dim(true, slot, snap, item_meta::now_vana_ts())
            });
            if dim {
                return None;
            }
            stack.push(MenuKind::ItemAction {
                container,
                index,
                item_no,
            });
            return None;
        }
        DynamicMenuAction::DropItem {
            container,
            index,
            item_no,
            quantity,
        } => {
            // Drop on a locked slot does nothing: no confirm, no request, no
            // chat line
            // (docs/equipped-item-drop-paired-observations-implement-084c-w53-20261224.json).
            let locked =
                kuluu_render::hud::item_meta::find_slot(&t.scene_state.snapshot, container, index)
                    .is_some_and(|slot| slot.locked);
            if locked {
                return None;
            }
            stack.push(MenuKind::ItemDropConfirm {
                container,
                index,
                item_no,
                quantity,
            });
            if let Some(level) = stack.current_mut() {
                level.cursor = kuluu_render::hud::menu::DROP_CONFIRM_DEFAULT;
            }
            return None;
        }
        DynamicMenuAction::UseItem {
            container,
            index,
            item_no,
            ..
        } => {
            // A tabula in the inventory opens its picker: c2s 0x0D8 names only
            // an inventory slot.
            if container == ffxi_proto::map::container::LOC_INVENTORY
                && ffxi_proto::maze::tabula_editable(item_no).is_some()
            {
                if let Some(request) = t.maze_request.as_deref_mut() {
                    request.0 = Some(super::maze_monger::PickerTarget {
                        container,
                        index,
                        item_no,
                    });
                    stack.pop();
                    stack.push(MenuKind::MazeTabula);
                    return None;
                }
            }
            // A crystal in the inventory opens the Synthesis grid and sends
            // no item use (docs/interaction-pairs-paired-observations-survey-131d-w379-20261208.json).
            if container == ffxi_proto::map::container::LOC_INVENTORY
                && kuluu_render::hud::synthesis::is_crystal(item_no)
            {
                if let Some(request) = t.synthesis_request.as_deref_mut() {
                    request.0 = Some(index);
                    return None;
                }
            }
            let snap = &t.scene_state.snapshot;
            let usable = kuluu_render::hud::item_meta::find_slot(snap, container, index)
                .is_some_and(|slot| {
                    kuluu_render::hud::menu::item_usable_now(snap, slot)
                        && !kuluu_render::hud::item_meta::item_unusable(
                            slot,
                            kuluu_render::hud::item_meta::now_vana_ts(),
                        )
                });
            if !usable {
                return None;
            }
        }
        _ => {}
    }
    if let Some(sub_action) = sub_target_action_for(action) {
        // The sub-target confirm step: the cursor always shows, seeded on the current
        // target when it passes the mask, else self, else the nearest candidate.
        // Escape restores this menu with its cursor. Unverified lead: does the
        // reference seed the cursor in this order?
        let return_to = InputMode::Menu(stack.clone());
        let mut next = open_sub_target(sub_action, t.target_id, t.scene_state, return_to);
        if let Some(InputMode::SubTarget(state)) = next.as_mut() {
            state.item_origin = super::menu::items_list_origin(stack, &t.scene_state.snapshot);
        }
        return next;
    }
    let moved = matches!(action, DynamicMenuAction::MoveItem { .. });
    let entities = t.scene_state.snapshot.entities.clone();
    dispatch_dynamic_menu_action(
        action,
        t.target_id,
        kuluu_snapshot::Vec3::default(),
        &entities,
        t.cmd_tx,
        t.scene_state,
        t.item_boundary,
    );
    // Item moves retain the bag; one-shot actions close it.
    if moved {
        stack.pop();
        None
    } else {
        Some(InputMode::World)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_direction_does_not_leave_the_items_options_box() {
        use kuluu_render::hud::item_detail::SortPaneKey;
        let bindings = Bindings::default();
        for key in [Key::ArrowLeft, Key::ArrowRight] {
            assert_eq!(options_box_key(&bindings, &key), SortPaneKey::Other);
        }
        assert_eq!(options_box_key(&bindings, &Key::Escape), SortPaneKey::Exit);
    }

    #[test]
    fn the_page_key_turns_the_items_card_and_the_equipment_candidate_card() {
        assert_eq!(paged_card(MenuKind::Items), Some(PagedCard::Items));
        for kind in [
            MenuKind::Equipment,
            MenuKind::EquipInventory,
            MenuKind::EquipSlot(4),
        ] {
            assert_eq!(paged_card(kind), Some(PagedCard::Equipment), "{kind:?}");
        }
        assert_eq!(paged_card(MenuKind::EquipmentStorage), None);
        assert_eq!(paged_card(MenuKind::UsableItems), None);
    }

    #[test]
    fn the_page_key_is_every_menu_key_of_the_keyboard_size() {
        use kuluu_render::keybinds::Preset;
        let turns = |preset: Preset, key_code, modifier: Option<KeyCode>, repeat| {
            let mut held = ButtonInput::default();
            for key in modifier.into_iter().chain([key_code]) {
                held.press(key);
            }
            let press = KeyboardInput {
                key_code,
                logical_key: Key::Character("-".into()),
                state: ButtonState::Pressed,
                text: None,
                repeat,
                window: Entity::PLACEHOLDER,
            };
            is_card_page_key(&press, Some(&held), &preset.bindings())
        };
        let ctrl = Some(KeyCode::ControlLeft);
        let alt = Some(KeyCode::AltLeft);
        let (full, compact) = (Preset::Standard, Preset::Compact2);
        let (dash, numpad) = (KeyCode::Minus, KeyCode::NumpadSubtract);

        assert!(turns(full, numpad, None, false));
        assert!(!turns(full, numpad, ctrl, false));
        assert!(!turns(full, numpad, None, true), "a held key");
        assert!(!turns(full, dash, None, false));
        assert!(turns(compact, dash, None, false));
        for preset in [full, compact] {
            assert!(turns(preset, dash, ctrl, false));
            assert!(turns(preset, dash, alt, false));
        }
    }

    #[test]
    fn the_bin_selector_moves_the_chosen_amount_to_the_inventory() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let bindings = Bindings::default();
        let dynamic = DynamicMenu::default();
        let mut scene = SceneState::default();
        let mut bag = Default::default();
        let mut focus = Default::default();
        let mut sort = Default::default();
        let mut viewport = Default::default();
        let mut targets = InventoryTargets {
            bindings: &bindings,
            dynamic: &dynamic,
            dlss_supported: false,
            target_id: None,
            cmd_tx: &tx,
            item_boundary: None,
            scene_state: &mut scene,
            item_bag: &mut bag,
            item_menu_focus: &mut focus,
            sort_options: &mut sort,
            item_viewport: &mut viewport,
            maze_request: None,
            synthesis_request: None,
            drop_data: &Default::default(),
            retrieve_held: Default::default(),
        };
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        stack.push(MenuKind::ItemRetrieve {
            index: 3,
            item_no: 4096,
            quantity: 12,
        });
        for _ in 0..4 {
            inventory_key(&Key::ArrowUp, &mut stack, &mut targets);
        }
        inventory_key(&Key::Enter, &mut stack, &mut targets);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::MoveItem {
                quantity: 5,
                from_slot: 3,
                from_container: ffxi_proto::map::container::LOC_RECYCLEBIN,
                to_container: ffxi_proto::map::container::LOC_INVENTORY,
                to_slot: None,
            })
        ));
        assert_eq!(stack.current().map(|l| l.kind), Some(MenuKind::Items));
    }

    const SLOT: u8 = 2;
    const PLAIN: u16 = 4096;
    /// An armor id the augment exclusions of a drop do not list.
    const ARMOR: u16 = 0x3000;
    const YES: [Key; 2] = [Key::ArrowUp, Key::Enter];
    const YES_AGAIN: [Key; 2] = [Key::ArrowLeft, Key::Enter];

    fn drop_data(flags: u16, item_type: u8) -> DropData {
        DropData {
            items: Some(Box::new(move |_| {
                Some(DropItemFacts {
                    flags,
                    item_type,
                    name: "Test Item".to_owned(),
                })
            })),
            protected: Some("Really dispose of the %s?".to_owned()),
            shell_unrecycled: Some("Unrecycled?".to_owned()),
            shell_disbanded: Some("Disbanded?".to_owned()),
        }
    }

    /// Presses `keys` on the drop confirm of one `item_no` and returns the
    /// quantities sent and the level left on top.
    fn drop_keys(
        item_no: u16,
        data: &DropData,
        augment_kind: Option<u8>,
        keys: &[Key],
    ) -> (Vec<u32>, MenuKind, usize) {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let bindings = Bindings::default();
        let dynamic = DynamicMenu::default();
        let mut scene = SceneState::default();
        scene
            .snapshot
            .containers
            .push(kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 30,
                items: vec![kuluu_snapshot::InventoryItem {
                    container: 0,
                    index: SLOT,
                    item_no,
                    quantity: 3,
                    locked: false,
                    unselectable: false,
                    lock_flg: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                    bazaar_price: 0,
                }],
            });
        if let Some(kind) = augment_kind {
            scene
                .snapshot
                .item_augment_headers
                .push(kuluu_snapshot::ItemAugmentHeader {
                    container: 0,
                    slot: SLOT,
                    item: item_no,
                    kind,
                    sub_kind: 0,
                    extdata: [0; 12],
                });
        }
        let mut bag = Default::default();
        let mut focus = Default::default();
        let mut sort = Default::default();
        let mut viewport = Default::default();
        let mut targets = InventoryTargets {
            bindings: &bindings,
            dynamic: &dynamic,
            dlss_supported: false,
            target_id: None,
            cmd_tx: &tx,
            item_boundary: None,
            scene_state: &mut scene,
            item_bag: &mut bag,
            item_menu_focus: &mut focus,
            sort_options: &mut sort,
            item_viewport: &mut viewport,
            maze_request: None,
            synthesis_request: None,
            drop_data: data,
            retrieve_held: Default::default(),
        };
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        stack.push(MenuKind::ItemAction {
            container: 0,
            index: SLOT,
            item_no,
        });
        stack.push(MenuKind::ItemDropConfirm {
            container: 0,
            index: SLOT,
            item_no,
            quantity: 3,
        });
        stack.current_mut().expect("confirm").cursor =
            kuluu_render::hud::menu::DROP_CONFIRM_DEFAULT;
        for key in keys {
            inventory_key(key, &mut stack, &mut targets);
        }
        let mut sent = Vec::new();
        while let Ok(command) = rx.try_recv() {
            match command {
                AgentCommand::DropItem {
                    container: 0,
                    index: SLOT,
                    quantity,
                } => sent.push(quantity),
                other => panic!("unexpected command {other:?}"),
            }
        }
        let top = stack.current().expect("level");
        (sent, top.kind, top.cursor)
    }

    fn question(item_no: u16, step: ItemDropStep) -> MenuKind {
        MenuKind::ItemDropQuestion {
            container: 0,
            index: SLOT,
            item_no,
            step,
        }
    }

    #[test]
    fn a_plain_item_drops_at_the_first_yes() {
        let (sent, top, _) = drop_keys(PLAIN, &drop_data(0, 1), None, &YES);
        assert_eq!((sent, top), (vec![3], MenuKind::Items));
    }

    #[test]
    fn no_on_the_first_question_returns_to_the_item_submenu() {
        let (sent, top, _) = drop_keys(PLAIN, &drop_data(0, 1), None, &[Key::Enter]);
        assert!(sent.is_empty());
        assert_eq!(
            top,
            MenuKind::ItemAction {
                container: 0,
                index: SLOT,
                item_no: PLAIN,
            }
        );
    }

    #[test]
    fn a_protected_item_asks_again_with_no_highlighted() {
        use ffxi_dat::item_dat::{ITEM_FLAG_EX, ITEM_FLAG_RARE};
        for (item_no, data, augment) in [
            (PLAIN, drop_data(ITEM_FLAG_RARE, 1), None),
            (PLAIN, drop_data(ITEM_FLAG_EX, 1), None),
            (LINKSHELL_ITEM, drop_data(0, 6), None),
            (ARMOR, drop_data(0, 5), Some(KIND_AUGMENTED)),
            (ARMOR, drop_data(0, 5), Some(KIND_RANKED)),
            (
                AUGMENTED_DROPS_AT_ONCE[0],
                drop_data(0, 5),
                Some(KIND_RANKED),
            ),
        ] {
            assert_eq!(
                drop_keys(item_no, &data, augment, &YES),
                (vec![], question(item_no, ItemDropStep::Protected), 1),
                "{item_no} {augment:?}"
            );
            let keys = [&YES[..], &YES_AGAIN].concat();
            if item_no != LINKSHELL_ITEM {
                let (sent, top, _) = drop_keys(item_no, &data, augment, &keys);
                assert_eq!((sent, top), (vec![3], MenuKind::Items), "{item_no}");
            }
        }
    }

    #[test]
    fn a_listed_augmented_item_and_an_augment_free_type_drop_at_once() {
        for (item_no, item_type) in [(AUGMENTED_DROPS_AT_ONCE[0], 5), (PLAIN, 1)] {
            let (sent, _, _) = drop_keys(
                item_no,
                &drop_data(0, item_type),
                Some(KIND_AUGMENTED),
                &YES,
            );
            assert_eq!(sent, [3], "{item_no}");
        }
    }

    #[test]
    fn no_and_cancel_keep_the_item_and_return_to_the_item_submenu() {
        use ffxi_dat::item_dat::ITEM_FLAG_EX;
        let data = drop_data(ITEM_FLAG_EX, 1);
        for answer in [
            &[Key::Enter][..],
            &[Key::ArrowLeft, Key::ArrowUp, Key::Escape],
        ] {
            let keys = [&YES[..], answer].concat();
            let (sent, top, _) = drop_keys(PLAIN, &data, None, &keys);
            assert!(sent.is_empty(), "{answer:?}");
            assert_eq!(
                top,
                MenuKind::ItemAction {
                    container: 0,
                    index: SLOT,
                    item_no: PLAIN,
                }
            );
        }
    }

    #[test]
    fn a_linkshell_answers_three_questions() {
        let data = drop_data(0, 6);
        let keys = [&YES[..], &YES_AGAIN, &YES_AGAIN].concat();
        assert_eq!(
            drop_keys(LINKSHELL_ITEM, &data, None, &keys),
            (
                vec![],
                question(LINKSHELL_ITEM, ItemDropStep::ShellDisbanded),
                1
            )
        );
        let keys = [&keys[..], &YES_AGAIN].concat();
        let (sent, top, _) = drop_keys(LINKSHELL_ITEM, &data, None, &keys);
        assert_eq!((sent, top), (vec![3], MenuKind::Items));
    }

    /// The only change of the DAT root comes from the launcher.
    #[test]
    fn the_drop_data_loads_before_the_game_phase() {
        use crate::view_native::{AppPhase, DatRootRes};
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .add_plugins(InventoryMenuPlugin)
            .init_resource::<DatRootRes>()
            .insert_resource(drop_data(0, 1));
        app.update();
        assert!(
            app.world().resource::<DropData>().protected.is_none(),
            "a root without an install resets the texts"
        );
    }

    #[test]
    fn the_drop_question_takes_down_only_its_own_prompt() {
        let mut stack = MenuStack::root();
        stack.push(question(PLAIN, ItemDropStep::Protected));
        let mut app = App::new();
        app.insert_resource(drop_data(0, 1))
            .insert_resource(InputMode::Menu(stack))
            .init_resource::<YesNoPrompt>()
            .add_systems(Update, publish_drop_question);
        app.update();
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some(("Really dispose of the Test Item?".to_owned(), 0))
        );
        app.insert_resource(InputMode::Menu(MenuStack::root()));
        app.update();
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);
        app.world_mut().resource_mut::<YesNoPrompt>().0 = Some(("Other?".to_owned(), 1));
        app.update();
        assert!(app.world().resource::<YesNoPrompt>().0.is_some());
    }
}
