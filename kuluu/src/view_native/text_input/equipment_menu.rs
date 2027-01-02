use super::window_cues::LevelCues;
use super::*;

use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{CommandFeedback, MessageResource};
use kuluu_render::audio_state::MenuCue;
use kuluu_render::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use kuluu_render::hud::item_name_tone::EquipNeeds;
use kuluu_render::hud::menu::{DynamicMenu, DynamicMenuAction, MenuRowActivated};

pub(super) const SUB_SLOT: u8 = 1;
const EQUIP_SLOT_INDEX_MAX: u8 = (kuluu_render::equip_slot::EquipmentIndex::ALL.len() - 1) as u8;

/// Owns confirm on the Equipment grid, the storage picker and the two item
/// lists (inventory-first and slot-first), by key and by row click, and the
/// window key between the grid and the inventory-first list. One owner
/// submits each Equip command. The shared menu keeps grid and list
/// movement and the Escape that unwinds the flow; `EquipmentUiPlugin` draws
/// the screen and `EquipmentStatusPlugin` requests the stats. Without this
/// plugin the Equipment rows confirm nothing and the window key does nothing.
pub struct EquipmentMenuPlugin;

impl Plugin for EquipmentMenuPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MenuConfirmOwners>()
            .add_message::<MenuRowActivated>()
            .add_message::<CommandFeedbackEmitted>()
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
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut cues: LevelCues,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .filter(|key| {
            [Action::NavConfirm, Action::SelectActiveWindow]
                .into_iter()
                .any(|action| bindings.matches_logical(action, key))
        })
        .collect();
    let clicked: Vec<usize> = clicks.read().map(|ev| ev.slot).collect();
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let table = icon_cache
        .zip(dat_root)
        .and_then(|(mut cache, root)| cache.table(&root));
    let item_needs = |item_no: u16| {
        let item = table.as_ref().and_then(|table| table.lookup(item_no))?;
        Some(EquipNeeds::from_dat(&item))
    };
    let mut submit = EquipmentSubmit {
        dynamic: &dynamic,
        scene_state: &mut scene_state,
        cmd_tx: &cmd_tx.0,
        target_id: target.id,
        item_boundary: item_boundary.as_deref(),
        item_needs: &item_needs,
        refusal: None,
        slot_refused: false,
    };
    for key in keys {
        let handled = if bindings.matches_logical(Action::NavConfirm, &key) {
            confirm_equipment(stack, &mut submit)
        } else {
            let switched = switch_equipment_pane(stack);
            if switched {
                cues.report([MenuCue::Switch]);
            }
            switched
        };
        if handled {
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
    if submit.slot_refused {
        cues.report([MenuCue::Confirm, MenuCue::Refuse]);
    }
    if let Some(entry) = submit.refusal {
        feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
            MessageResource::Errors,
            entry,
        )));
    }
}

/// The window key: the keys go between the grid and the inventory-first list. A held item and an
/// open slot list keep them (docs/charts/ui-menus-equipment-window.md, "The two orders").
/// Returns whether the keys moved.
fn switch_equipment_pane(stack: &mut MenuStack) -> bool {
    match stack.current().map(|level| level.kind) {
        _ if stack.log_focus.is_some() => false,
        Some(MenuKind::Equipment) if stack.equipment_pending_item.is_none() => {
            stack.push(MenuKind::EquipInventory);
            true
        }
        Some(MenuKind::EquipInventory) => stack.pop(),
        _ => false,
    }
}

/// What an Equipment confirm reads and writes.
pub(super) struct EquipmentSubmit<'a> {
    pub dynamic: &'a DynamicMenu,
    pub scene_state: &'a mut SceneState,
    pub cmd_tx: &'a Sender<AgentCommand>,
    pub target_id: Option<u32>,
    pub item_boundary: Option<&'a super::super::slash_commands::ItemSubmissionBoundary>,
    /// An item's record from the install, or `None` without its item table.
    pub item_needs: &'a dyn Fn(u16) -> Option<EquipNeeds>,
    /// The error line of a refused confirm, for the caller to print.
    pub refusal: Option<u16>,
    /// The grid refused the slot. The grid sounds the confirm first and the refusal after it.
    pub slot_refused: bool,
}

impl EquipmentSubmit<'_> {
    /// Refuses a second weapon that the Sub slot cannot take now, as
    /// `/equip sub` does, and records its line.
    fn refuses_sub_weapon(&mut self, item_no: u16, slot: u8) -> bool {
        if slot != SUB_SLOT {
            return false;
        }
        let snapshot = &self.scene_state.snapshot;
        self.refusal = ffxi_vocab::equip_info::lookup(item_no).and_then(|info| {
            crate::view_native::slash_commands::sub_weapon_refusal(
                &info,
                snapshot.job_traits_known.as_deref(),
                &snapshot.equipped_refs,
                snapshot.inventory_main(),
            )
        });
        self.refusal.is_some()
    }

    /// Whether the server locked the slot, which then takes no item.
    fn slot_locked(&self, slot: u8) -> bool {
        self.scene_state.snapshot.equip_lock_slots & (1 << slot) != 0
    }

    /// Whether the list draws the item bright.
    fn item_open(&self, container: u8, container_index: u8, item_no: u16) -> bool {
        let reference = kuluu_snapshot::EquippedRef {
            container,
            container_index,
        };
        kuluu_render::hud::menu::equipment_item_open(
            &self.scene_state.snapshot,
            reference,
            item_no,
            (self.item_needs)(item_no),
        )
    }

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
                && !submit.slot_locked(slot)
                && !submit.refuses_sub_weapon(choice.item_no, slot)
            {
                submit.equip(DynamicMenuAction::EquipItem {
                    container: choice.reference.container,
                    container_index: choice.reference.container_index,
                    equip_slot: slot,
                    item_no: choice.item_no,
                });
            } else {
                submit.slot_refused = true;
            }
            return true;
        }
        if submit.slot_locked(slot) {
            submit.slot_refused = true;
            return true;
        }
        // Slot-first: the list opens on the bag that holds the equipped item.
        stack.equipment_container = submit.scene_state.snapshot.equipped_refs[slot as usize]
            .map(|reference| reference.container)
            .unwrap_or(0);
        stack.top_equipment_items();
        stack.push(MenuKind::EquipSlot(slot));
        return true;
    }
    match kuluu_render::hud::menu::entry_action(kind, cursor, submit.dynamic) {
        // A dim row keeps the list and submits nothing (kuluu-next-da43, kuluu-next-1yjl.118).
        Some(
            DynamicMenuAction::SelectEquipmentItem {
                container,
                container_index,
                item_no,
            }
            | DynamicMenuAction::EquipItem {
                container,
                container_index,
                item_no,
                ..
            },
        ) if !submit.item_open(container, container_index, item_no) => {}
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
        Some(
            action @ DynamicMenuAction::EquipItem {
                equip_slot,
                item_no,
                ..
            },
        ) if kind == MenuKind::EquipSlot(equip_slot) => {
            if !submit.refuses_sub_weapon(item_no, equip_slot) {
                submit.equip(action);
                stack.pop();
            }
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

    /// The reference goes from the twelfth row, two rows down the list, to the tenth row of the
    /// first page (docs/charts/ui-menus-equipment-window.md, The two orders).
    #[test]
    fn a_slot_list_opens_at_the_top_with_the_cursor_on_its_line() {
        let mut scene_state = SceneState::default();
        let dynamic = DynamicMenu::default();
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel(4);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.equipment_cursor = 11;
        stack.equipment_viewport.start = 2;
        let mut submit = EquipmentSubmit {
            dynamic: &dynamic,
            scene_state: &mut scene_state,
            cmd_tx: &cmd_tx,
            target_id: None,
            item_boundary: None,
            item_needs: &|_| None,
            refusal: None,
            slot_refused: false,
        };

        assert!(confirm_equipment(&mut stack, &mut submit));
        let level = stack.current().unwrap();
        assert_eq!((level.kind, level.cursor), (MenuKind::EquipSlot(0), 9));
        assert_eq!(stack.equipment_viewport.start, 0);
    }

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
            item_needs: &|_| None,
            refusal: None,
            slot_refused: false,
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
                item_needs: &|_| {
                    Some(EquipNeeds {
                        races_mask: 1 << ELVAAN_MALE,
                        ..Default::default()
                    })
                },
                refusal: None,
                slot_refused: false,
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

    #[test]
    fn confirm_on_a_row_above_the_superior_level_keeps_the_list() {
        const BODY: u8 = 5;
        const ELVAAN_JERKIN: u16 = 12633;
        for (own, sends) in [(1, false), (2, true)] {
            let mut scene_state = SceneState::default();
            scene_state.snapshot.stats = Some(kuluu_snapshot::CharStats {
                su_level: own,
                ..Default::default()
            });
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
                item_needs: &|_| {
                    Some(EquipNeeds {
                        superior_level: 2,
                        ..Default::default()
                    })
                },
                refusal: None,
                slot_refused: false,
            };

            assert!(confirm_equipment(&mut stack, &mut submit));
            assert_eq!(cmd_rx.try_recv().is_ok(), sends, "superior level {own}");
        }
    }

    #[test]
    fn the_window_key_goes_between_the_grid_and_the_item_list_and_keeps_both_cursors() {
        const HANDS: usize = 6;
        const ROW: usize = 3;
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.current_mut().unwrap().cursor = HANDS;
        assert!(switch_equipment_pane(&mut stack));
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
        stack.current_mut().unwrap().cursor = ROW;
        assert!(switch_equipment_pane(&mut stack));
        let grid = stack.current().unwrap();
        assert_eq!((grid.kind, grid.cursor), (MenuKind::Equipment, HANDS));
        assert!(switch_equipment_pane(&mut stack));
        assert_eq!(stack.current().unwrap().cursor, ROW);
    }

    #[test]
    fn the_window_key_leaves_a_slot_list_and_a_held_item() {
        let mut stack = MenuStack::root();
        assert!(!switch_equipment_pane(&mut stack));
        stack.push(MenuKind::Equipment);
        stack.push(MenuKind::EquipSlot(0));
        assert!(!switch_equipment_pane(&mut stack));
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipSlot(0));
        stack.pop();
        stack.equipment_pending_item = Some(kuluu_render::input_mode::EquipmentItemChoice {
            reference: kuluu_snapshot::EquippedRef {
                container: 0,
                container_index: 1,
            },
            item_no: 16448,
        });
        assert!(!switch_equipment_pane(&mut stack));
        assert_eq!(stack.current().unwrap().kind, MenuKind::Equipment);
        assert!(stack.equipment_pending_item.is_some());
    }

    /// The grid refuses a slot that the server locked, with a held item and without one, and the
    /// lists refuse an item that needs the slot.
    #[test]
    fn a_locked_slot_opens_no_list_and_takes_no_held_item() {
        const BRONZE_KNIFE: u16 = 16448;
        const MAIN: u8 = 0;
        let reference = kuluu_snapshot::EquippedRef {
            container: 0,
            container_index: 1,
        };
        let mut scene_state = SceneState::default();
        scene_state.snapshot.equip_lock_slots = 1 << MAIN;
        let mut dynamic = DynamicMenu::default();
        dynamic.rows = vec![kuluu_render::hud::menu::DynamicMenuRow {
            label: "Bronze Knife".to_string(),
            action: DynamicMenuAction::SelectEquipmentItem {
                container: reference.container,
                container_index: reference.container_index,
                item_no: BRONZE_KNIFE,
            },
        }];
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel(4);
        let mut confirm = |stack: &mut MenuStack| {
            let mut submit = EquipmentSubmit {
                dynamic: &dynamic,
                scene_state: &mut scene_state,
                cmd_tx: &cmd_tx,
                target_id: None,
                item_boundary: None,
                item_needs: &|_| None,
                refusal: None,
                slot_refused: false,
            };
            assert!(confirm_equipment(stack, &mut submit));
            submit.slot_refused
        };

        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        assert!(confirm(&mut stack));
        assert_eq!(stack.current().unwrap().kind, MenuKind::Equipment);

        stack.equipment_pending_item = Some(kuluu_render::input_mode::EquipmentItemChoice {
            reference,
            item_no: BRONZE_KNIFE,
        });
        assert!(confirm(&mut stack));
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
        assert!(stack.equipment_pending_item.is_none());

        stack.current_mut().unwrap().cursor = 1;
        assert!(!confirm(&mut stack), "a dim list row sounds from its row");
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
        assert!(stack.equipment_pending_item.is_none());
        assert!(cmd_rx.try_recv().is_err());
    }

    #[test]
    fn a_second_weapon_without_a_main_weapon_keeps_the_list_and_names_the_line() {
        const BRONZE_KNIFE: u16 = 16448;
        let mut scene_state = SceneState::default();
        scene_state.snapshot.equipped_refs[0] = None;
        let mut dynamic = DynamicMenu::default();
        dynamic.rows = vec![kuluu_render::hud::menu::DynamicMenuRow {
            label: "Bronze Knife".to_string(),
            action: DynamicMenuAction::EquipItem {
                container: 0,
                container_index: 1,
                equip_slot: SUB_SLOT,
                item_no: BRONZE_KNIFE,
            },
        }];
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel(4);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::EquipSlot(SUB_SLOT));
        stack.current_mut().unwrap().cursor = 1;
        let mut submit = EquipmentSubmit {
            dynamic: &dynamic,
            scene_state: &mut scene_state,
            cmd_tx: &cmd_tx,
            target_id: None,
            item_boundary: None,
            item_needs: &|_| None,
            refusal: None,
            slot_refused: false,
        };

        assert!(confirm_equipment(&mut stack, &mut submit));
        assert_eq!(
            submit.refusal,
            Some(crate::view_native::command_surface::error_message::SUB_WEAPON_NEEDS_MAIN)
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipSlot(SUB_SLOT));
        assert!(cmd_rx.try_recv().is_err());
    }
}
