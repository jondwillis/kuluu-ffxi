use super::*;

use kuluu_render::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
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
    dat_root: Option<Res<ItemDatRoot>>,
    icon_cache: Option<ResMut<ItemIconCache>>,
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
    let table = icon_cache
        .zip(dat_root)
        .and_then(|(mut cache, root)| cache.table(&root));
    let item_races = |item_no: u16| {
        table
            .as_ref()
            .and_then(|table| table.lookup(item_no))
            .map(|item| item.races_mask)
    };
    let mut submit = EquipmentSubmit {
        dynamic: &dynamic,
        scene_state: &mut scene_state,
        cmd_tx: &cmd_tx.0,
        target_id: target.id,
        item_boundary: item_boundary.as_deref(),
        item_races: &item_races,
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
    /// An item's race mask from the install, or `None` without its item table.
    pub item_races: &'a dyn Fn(u16) -> Option<u16>,
}

impl EquipmentSubmit<'_> {
    fn equip(&mut self, action: DynamicMenuAction) {
        let entities = self.scene_state.snapshot.entities.clone();
        dispatch_dynamic_menu_action(
            action,
            self.target_id,
            kuluu_snapshot::Vec3::default(),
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
        // A row the job or level cannot equip, or the race cannot wear, keeps
        // the list and submits nothing (kuluu-next-da43,
        // kuluu-next-1yjl.118).
        Some(DynamicMenuAction::EquipItem { item_no, .. })
            if ffxi_vocab::equip_info::lookup(item_no).is_some_and(|info| {
                !kuluu_render::hud::menu::equipment_job_fits(&submit.scene_state.snapshot, &info)
            }) || (submit.item_races)(item_no).is_some_and(|races_mask| {
                !kuluu_render::hud::menu::equipment_race_fits(
                    &submit.scene_state.snapshot,
                    races_mask,
                )
            }) => {}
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Confirm on a greyed row keeps the list open and sends nothing
    /// (reference observation, kuluu-next-da43).
    #[test]
    fn confirm_on_an_unequippable_row_keeps_the_list_and_sends_nothing() {
        let mut scene_state = SceneState::default();
        scene_state.snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 1,
            main_level: 21,
            sub_job: 3,
            sub_level: 10,
        });
        let mut dynamic = DynamicMenu::default();
        dynamic.rows = vec![kuluu_render::hud::menu::DynamicMenuRow {
            label: "Condemners".to_string(),
            action: DynamicMenuAction::EquipItem {
                container: 0,
                container_index: 1,
                equip_slot: 0,
                item_no: 20505,
            },
        }];
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel(4);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::EquipSlot(0));
        stack.current_mut().unwrap().cursor = 1;
        let mut submit = EquipmentSubmit {
            dynamic: &dynamic,
            scene_state: &mut scene_state,
            cmd_tx: &cmd_tx,
            target_id: None,
            item_boundary: None,
            item_races: &|_| None,
        };

        assert!(confirm_equipment(&mut stack, &mut submit));
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipSlot(0));
        assert!(cmd_rx.try_recv().is_err());
    }

    /// Confirm on a row the race cannot wear keeps the list and sends
    /// nothing; a row it can wear is submitted (kuluu-next-1yjl.118).
    #[test]
    fn confirm_on_a_race_unfit_row_keeps_the_list_and_sends_nothing() {
        const HUME_MALE: u8 = 1;
        const ELVAAN_MALE: u8 = 3;
        const BODY: u8 = 5;
        const ELVAAN_JERKIN: u16 = 12633;

        for (wearer, sends) in [(HUME_MALE, false), (ELVAAN_MALE, true)] {
            let mut scene_state = SceneState::default();
            scene_state.snapshot.self_char_id = Some(1);
            let mut me = super::super::text_tokens::tests::named_entity(1, "Self");
            me.look = Some(kuluu_snapshot::EntityLook::Equipped {
                face: 0,
                race: wearer,
                head: 0,
                body: 0,
                hands: 0,
                legs: 0,
                feet: 0,
                main: 0,
                sub: 0,
                ranged: 0,
            });
            scene_state.snapshot.entities = vec![me];
            let mut dynamic = DynamicMenu::default();
            dynamic.rows = vec![kuluu_render::hud::menu::DynamicMenuRow {
                label: "Elvaan Jerkin".to_string(),
                action: DynamicMenuAction::EquipItem {
                    container: 0,
                    container_index: 1,
                    equip_slot: BODY,
                    item_no: ELVAAN_JERKIN,
                },
            }];
            let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel(4);
            let mut stack = MenuStack::root();
            stack.push(MenuKind::EquipSlot(BODY));
            stack.current_mut().unwrap().cursor = 1;
            let mut submit = EquipmentSubmit {
                dynamic: &dynamic,
                scene_state: &mut scene_state,
                cmd_tx: &cmd_tx,
                target_id: None,
                item_boundary: None,
                item_races: &|_| Some(1 << ELVAAN_MALE),
            };

            assert!(confirm_equipment(&mut stack, &mut submit));
            assert_eq!(cmd_rx.try_recv().is_ok(), sends, "race {wearer}");
            assert_eq!(
                stack.current().unwrap().kind == MenuKind::EquipSlot(BODY),
                !sends,
                "race {wearer}"
            );
        }
    }
}
