use super::*;

use kuluu_render::hud::menu::{DynamicMenu, DynamicMenuAction, MenuRowActivated};

const EQUIP_SLOT_INDEX_MAX: u8 = (kuluu_render::equip_slot::EquipmentIndex::ALL.len() - 1) as u8;

/// Owns confirm on the Equipment grid, the storage picker and the two item
/// lists (inventory-first and slot-first), by key and by row click. One
/// owner submits each Equip command. The shared menu keeps grid and list
/// movement and the Escape that unwinds the flow; `EquipmentUiPlugin` draws
/// the screen and `EquipmentStatusPlugin` requests the stats. Without this
/// plugin the Equipment rows confirm nothing.
pub struct EquipmentMenuPlugin;

impl Plugin for EquipmentMenuPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MenuConfirmOwners>()
            .add_message::<MenuRowActivated>()
            .add_systems(
                Update,
                equipment_menu_input_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(owns_equipment_menu);
    }
}

fn owns_equipment_menu(kind: MenuKind) -> bool {
    matches!(kind, MenuKind::Equipment | MenuKind::EquipmentStorage) || kind.is_equipment_items()
}

#[allow(clippy::too_many_arguments)]
fn equipment_menu_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<MenuRowActivated>,
    bindings: Res<Bindings>,
    dynamic: Res<DynamicMenu>,
    target: Res<Target>,
    cmd_tx: Res<CommandTx>,
    item_boundary: Option<Res<super::super::slash_commands::ItemSubmissionBoundary>>,
    mut mode: ResMut<InputMode>,
    mut scene_state: ResMut<SceneState>,
    mut claims: ResMut<WorldKeyClaims>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let confirms: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .filter(|key| bindings.matches_logical(Action::NavConfirm, key))
        .collect();
    let clicked: Vec<usize> = clicks.read().map(|ev| ev.slot).collect();
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let mut submit = EquipmentSubmit {
        dynamic: &dynamic,
        scene_state: &mut scene_state,
        cmd_tx: &cmd_tx.0,
        target_id: target.id,
        item_boundary: item_boundary.as_deref(),
    };
    for key in confirms {
        if confirm_equipment(stack, &mut submit) {
            claims.claim(&key);
        }
    }
    for slot in clicked {
        let Some(level) = stack.current_mut().filter(|l| owns_equipment_menu(l.kind)) else {
            continue;
        };
        level.cursor = slot;
        confirm_equipment(stack, &mut submit);
    }
}

/// What an Equipment confirm reads and writes.
pub(super) struct EquipmentSubmit<'a> {
    pub dynamic: &'a DynamicMenu,
    pub scene_state: &'a mut SceneState,
    pub cmd_tx: &'a Sender<AgentCommand>,
    pub target_id: Option<u32>,
    pub item_boundary: Option<&'a super::super::slash_commands::ItemSubmissionBoundary>,
}

impl EquipmentSubmit<'_> {
    fn equip(&mut self, action: DynamicMenuAction) {
        let entities = self.scene_state.snapshot.entities.clone();
        let self_pos = self.scene_state.snapshot.self_pos.pos;
        dispatch_dynamic_menu_action(
            action,
            self.target_id,
            self_pos,
            &entities,
            self.cmd_tx,
            self.scene_state,
            self.item_boundary,
        );
    }
}

/// Confirm on an Equipment level. Returns whether the level was one this
/// owner handles.
pub(super) fn confirm_equipment(stack: &mut MenuStack, submit: &mut EquipmentSubmit) -> bool {
    let Some((kind, cursor)) = stack.current().map(|l| (l.kind, l.cursor)) else {
        return false;
    };
    if !owns_equipment_menu(kind) {
        return false;
    }
    // The storage picker sets the bag the item lists read, then returns.
    if kind == MenuKind::EquipmentStorage {
        if let Some(&container) = kuluu_render::hud::menu::EQUIPMENT_STORAGE_IDS.get(cursor) {
            stack.equipment_container = container;
            stack.pop();
            if let Some(level) = stack.current_mut() {
                level.cursor = 0;
            }
        }
        return true;
    }
    // Row 0 of an item list is the storage header; it opens the picker on
    // the current bag.
    if kind.is_equipment_items() && cursor == 0 {
        let cursor = kuluu_render::hud::menu::EQUIPMENT_STORAGE_IDS
            .iter()
            .position(|&id| id == stack.equipment_container)
            .unwrap_or(0);
        stack.push(MenuKind::EquipmentStorage);
        if let Some(level) = stack.current_mut() {
            level.cursor = cursor;
        }
        return true;
    }
    if kind == MenuKind::Equipment {
        let slot = (cursor as u8).min(EQUIP_SLOT_INDEX_MAX);
        // Inventory-first: a chosen item waits for its slot. The list stays
        // under the grid and the Equip request goes out only for a current
        // item that fits the slot.
        if let Some(choice) = stack.equipment_pending_item.take() {
            stack.push(MenuKind::EquipInventory);
            if choice.is_current(&submit.scene_state.snapshot)
                && ffxi_vocab::equip_info::lookup(choice.item_no)
                    .is_some_and(|info| ffxi_vocab::equip_info::fits_slot(&info, slot))
            {
                submit.equip(DynamicMenuAction::EquipItem {
                    container: choice.reference.container,
                    container_index: choice.reference.container_index,
                    equip_slot: slot,
                    item_no: choice.item_no,
                });
            }
            return true;
        }
        // Slot-first: the list opens on the bag that holds the equipped item.
        stack.equipment_container = submit.scene_state.snapshot.equipped_refs[slot as usize]
            .map(|reference| reference.container)
            .unwrap_or(0);
        stack.push(MenuKind::EquipSlot(slot));
        return true;
    }
    match kuluu_render::hud::menu::entry_action(kind, cursor, submit.dynamic) {
        Some(DynamicMenuAction::SelectEquipmentItem {
            container,
            container_index,
            item_no,
        }) if kind == MenuKind::EquipInventory => {
            let choice = kuluu_render::input_mode::EquipmentItemChoice {
                reference: kuluu_snapshot::EquippedRef {
                    container,
                    container_index,
                },
                item_no,
            };
            if let Some(slot) = choice.initial_slot(&submit.scene_state.snapshot) {
                stack.pop();
                if let Some(level) = stack.current_mut() {
                    level.cursor = slot as usize;
                }
                stack.equipment_pending_item = Some(choice);
            }
        }
        // Slot-first confirmations return to the grid on submission,
        // including rejected attempts.
        Some(action @ DynamicMenuAction::EquipItem { equip_slot, .. })
            if kind == MenuKind::EquipSlot(equip_slot) =>
        {
            submit.equip(action);
            stack.pop();
        }
        Some(_) => {}
        None => {
            let line = format!("[menu] {kind:?} list is empty");
            push_system_chat_line(submit.scene_state, line);
        }
    }
    true
}
