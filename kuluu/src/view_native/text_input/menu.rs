use super::map_screen::handle_map_key;
use super::slash_apply::apply_keybind_update;
use super::*;

#[derive(Debug, Clone, PartialEq)]
enum MenuDispatch {
    CommandWithToast {
        cmd: AgentCommand,
        toast: String,
    },

    /// Hands a Party row's intent to the party command owner.
    PartyRequest(kuluu_render::hud::party_menu::PartyIntent),

    OpenSubmenu(MenuKind),

    OpenMogHouse,

    KeybindUpdate(KeybindUpdate),

    /// A row the reference shows that opens nothing.
    Inert,

    NotImplemented(String),
}

/// Header and action rows carry no value, so a cursor on one cycles nothing.
fn apply_settings_cycle(
    kind: MenuKind,
    cursor: usize,
    delta: i32,
    graphics: &mut kuluu_render::GraphicsSettings,
) {
    if let Some(field) =
        kuluu_render::hud::menu::settings_field_at(kind, cursor, graphics.dlss_supported)
    {
        graphics.cycle(field, delta);
    }
}

fn resolve_menu_entry(kind: MenuKind, label: &str) -> MenuDispatch {
    use kuluu_render::graphics_settings::MenuAction;
    use kuluu_render::hud::menu::{COMM_EMOTE_LIST, ROOT_LOG_OUT, ROOT_SHUT_DOWN};
    match (kind, label) {
        (MenuKind::Config, l) if l == MenuAction::Controls.label() => {
            MenuDispatch::OpenSubmenu(MenuKind::Controls)
        }
        (MenuKind::Communication, l) if l == COMM_EMOTE_LIST => {
            MenuDispatch::OpenSubmenu(MenuKind::EmoteList)
        }
        (MenuKind::Root, ROOT_LOG_OUT) => MenuDispatch::CommandWithToast {
            cmd: AgentCommand::ReqLogout {
                kind: ReqLogoutKind::LogoutToggle,
            },
            toast: "[menu] Log Out requested (~30s; instant in Mog House). \
                    Select again or `/logout off` to cancel."
                .into(),
        },

        (MenuKind::Root, ROOT_SHUT_DOWN) => MenuDispatch::CommandWithToast {
            cmd: AgentCommand::ReqLogout {
                kind: ReqLogoutKind::ShutdownToggle,
            },
            toast: "[menu] Shut Down requested (~30s; instant in Mog House). \
                    Select again or `/shutdown off` to cancel."
                .into(),
        },

        // The Map screen is a bespoke pane (no generic right-pane preview via
        // root_child_kind), so it needs its own drill arm ahead of the catch-all.
        (MenuKind::Root, "Map") => MenuDispatch::OpenSubmenu(MenuKind::Map),
        (MenuKind::Root, "Mog House") => MenuDispatch::OpenMogHouse,

        // Root categories that drill into a browsable submenu share their
        // mapping with the right-pane preview (single source of truth).
        (MenuKind::Root, label) => match kuluu_render::hud::menu::root_child_kind(label) {
            Some(submenu) => MenuDispatch::OpenSubmenu(submenu),
            None => MenuDispatch::NotImplemented(label.to_string()),
        },

        (MenuKind::Party(role), label) => {
            use kuluu_render::hud::party_menu::PartyIntent;
            match role.rows().iter().find(|row| row.label == label) {
                Some(row) if row.intent != PartyIntent::Unobserved => {
                    MenuDispatch::PartyRequest(row.intent)
                }
                // A row without an implemented result sends nothing.
                _ => MenuDispatch::NotImplemented(label.to_string()),
            }
        }
        (MenuKind::PartyDistribution, _) => MenuDispatch::PartyRequest(
            kuluu_render::hud::party_menu::PartyIntent::DistributionMethod,
        ),
        // Search queries and comment editing are unobserved (kuluu-next-cfv).
        (MenuKind::Search, label) => MenuDispatch::NotImplemented(label.to_string()),
        // The port's Advanced row holds the native settings page. Original
        // categories without a page stay inert.
        (MenuKind::ConfigCategories, "Graphics") => MenuDispatch::OpenSubmenu(MenuKind::Graphics),
        (MenuKind::ConfigCategories, kuluu_render::hud::menu::CONFIG_ADVANCED) => {
            MenuDispatch::OpenSubmenu(MenuKind::Config)
        }
        // The Gamepad page is a port addition replacing FFXiPadConfig.exe
        // (kuluu-next-g7j8.8); the in-game row opened nothing in the
        // reference trial (docs/config-page-observations.md).
        (MenuKind::ConfigCategories, "Gamepad") => MenuDispatch::Inert,
        (MenuKind::ConfigCategories, label) => MenuDispatch::NotImplemented(label.to_string()),
        // Macros shell (kuluu-next-awa): the lists open; book and set options
        // stay unavailable until editing and execution are specified.
        (MenuKind::Macros, "Edit Macro") => {
            MenuDispatch::OpenSubmenu(MenuKind::MacroBooks { page: 0 })
        }
        (MenuKind::Macros, "Edit Equip. Set") => {
            MenuDispatch::OpenSubmenu(MenuKind::EquipSets { page: 0 })
        }
        (MenuKind::MacroBookOptions { .. } | MenuKind::EquipSetOptions { .. }, label) => {
            MenuDispatch::NotImplemented(label.to_string())
        }

        (MenuKind::Magic, _) => {
            MenuDispatch::NotImplemented("Magic — pending Stage 2 (learned-spell decoder)".into())
        }
        (MenuKind::Abilities, _) => MenuDispatch::NotImplemented(
            "Abilities — pending Stage 2 (s2c 0x119 abil_recast)".into(),
        ),
        (MenuKind::Items, _) => {
            MenuDispatch::NotImplemented("Items — pending Stage 3 (inventory submenu)".into())
        }
        (MenuKind::Equipment, _) => MenuDispatch::NotImplemented(
            "Equipment — pending Stage 1 (s2c 0x050 equip_list)".into(),
        ),

        (MenuKind::Controls, "Standard") => {
            MenuDispatch::KeybindUpdate(KeybindUpdate::Preset(Preset::Standard))
        }
        (MenuKind::Controls, "Compact 1") => {
            MenuDispatch::KeybindUpdate(KeybindUpdate::Preset(Preset::Compact1))
        }
        (MenuKind::Controls, "Compact 2") => {
            MenuDispatch::KeybindUpdate(KeybindUpdate::Preset(Preset::Compact2))
        }
        (MenuKind::Controls, "Reset to defaults") => {
            MenuDispatch::KeybindUpdate(KeybindUpdate::Reset)
        }
        (MenuKind::Controls, "Show current bindings") => {
            MenuDispatch::KeybindUpdate(KeybindUpdate::List)
        }
        (_, other) => MenuDispatch::NotImplemented(other.to_string()),
    }
}

const EQUIP_SLOT_INDEX_MAX: u8 = (kuluu_render::equip_slot::EquipmentIndex::ALL.len() - 1) as u8;

/// Confirm the entry under the cursor. Retail lists Use for every item and
/// refuses an unusable or cooling-down one silently: no sub-target cursor, no
/// chat line, the submenu stays put. The item drop confirm unwinds both the
/// confirm and the Item submenu back to the list on either answer.
pub(super) fn confirm_menu_at_cursor(
    bindings: &mut Bindings,
    stack: &mut MenuStack,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    keybinds_state: &mut KeybindsStateRes,
    graphics: &mut kuluu_render::GraphicsSettings,
    status_page: &mut kuluu_render::hud::status_panel::StatusPageOpen,
    hud_panels: &mut kuluu_render::hud::HudPanels,
    net_status: &mut kuluu_render::hud::network_status::NetStatusVisible,
    audio_mute: &mut kuluu_render::audio::AudioMuteState,
    vana_clock: &mut kuluu_render::vana_time::VanaClock,
    vana_clock_visible: &mut kuluu_render::hud::vana_clock::VanaClockVisible,
    dynamic: &kuluu_render::hud::menu::DynamicMenu,
    target_id: Option<u32>,
    self_pos: kuluu_snapshot::Vec3,
) -> Option<InputMode> {
    let (kind, cursor) = {
        let level = stack.current()?;
        (level.kind, level.cursor)
    };

    if matches!(kind, MenuKind::Debug) {
        let label = kuluu_render::hud::menu::entry_label(kind, cursor, dynamic);
        // Volume is a 0..=100 number row adjusted with Left/Right, not a toggle.
        // Pressing the confirm key on it should do nothing rather than fall
        // through to toggle_debug_panel's unknown-entry branch.
        if label == kuluu_render::hud::menu::DEBUG_VOLUME {
            return None;
        }
        if handle_retail_plus_row(label, graphics, scene_state) {
            return None;
        }
        toggle_debug_panel(
            label,
            hud_panels,
            net_status,
            audio_mute,
            vana_clock,
            self_pos,
            scene_state,
        );
        return None;
    }

    if kind == MenuKind::Root && dynamic.root_entry_disabled_at(cursor) {
        return None;
    }

    if matches!(kind, MenuKind::Root)
        && kuluu_render::hud::menu::entry_label(kind, cursor, dynamic)
            == kuluu_render::hud::menu::ROOT_CURRENT_TIME
    {
        activate_current_time(vana_clock, vana_clock_visible, scene_state);
        // Mirrors the Debug toggles: the menu stays open (provisional pending
        // retail capture, bead kuluu-y5hq retail_unknowns).
        return None;
    }

    // Currency rows are read-only (zdd92 frames c000-c105).
    if matches!(kind, MenuKind::Currencies { .. }) {
        return None;
    }

    if matches!(kind, MenuKind::Status) {
        use kuluu_render::hud::status_panel::{
            status_entry_dimmed, StatusEntryKind, STATUS_ENTRIES,
        };
        let entry = STATUS_ENTRIES.get(cursor)?;
        // Enter on a dim row does nothing and logs nothing; the cursor stays
        // (kuluu-next-zdd.9, artifacts/zdd9-status-20261030 frames 29-31).
        if status_entry_dimmed(entry, &scene_state.snapshot) {
            return None;
        }
        match entry.kind {
            StatusEntryKind::Profile => {
                *status_page = kuluu_render::hud::status_panel::StatusPageOpen::Profile;
            }
            // The panel opens beside the list; Status keeps the cursor
            // (kuluu-next-vgn, artifacts/vgn-status-20261030 frames 07-11).
            StatusEntryKind::JobLevels => {
                *status_page = kuluu_render::hud::status_panel::StatusPageOpen::JobLevels;
            }
            // zdd9 frames 02-03, 12-13: the skill panels open like Job Levels.
            StatusEntryKind::CombatSkill => {
                *status_page = kuluu_render::hud::status_panel::StatusPageOpen::CombatSkills;
            }
            StatusEntryKind::CraftSkill => {
                *status_page = kuluu_render::hud::status_panel::StatusPageOpen::CraftSkills;
            }
            // zdd92 frames c000, d000: the lists open over the left panel; any
            // Status page closes (zdd9 frame 15).
            StatusEntryKind::Currencies | StatusEntryKind::Currencies2 => {
                let page = if entry.kind == StatusEntryKind::Currencies2 {
                    2
                } else {
                    1
                };
                *status_page = kuluu_render::hud::status_panel::StatusPageOpen::None;
                stack.push(MenuKind::Currencies { page });
            }
            StatusEntryKind::PlayTime => {
                let line =
                    kuluu_render::hud::status_panel::play_time_chat_line(&scene_state.snapshot);
                push_system_chat_line(scene_state, line);
            }

            // Always dim; handled above.
            StatusEntryKind::MasterLevels
            | StatusEntryKind::MeritPoints
            | StatusEntryKind::JobPoints
            | StatusEntryKind::AlterEgoPoints => {}

            StatusEntryKind::MagicSkill | StatusEntryKind::Unity => {
                push_system_chat_line(
                    scene_state,
                    format!("[menu] {} — not yet decoded", entry.label),
                );
            }
        }
        return None;
    }
    if matches!(
        kind,
        MenuKind::Config | MenuKind::Graphics | MenuKind::GraphicsDlss
    ) {
        use kuluu_render::graphics_settings::{MenuAction, MenuRow};
        match kuluu_render::hud::menu::settings_row_at(kind, cursor, graphics.dlss_supported) {
            Some(MenuRow::Action(MenuAction::ResetToMinimum)) => {
                graphics.reset_to_minimum();
                push_system_chat_line(scene_state, "[menu] Graphics reset to Minimum".into());
            }
            Some(MenuRow::Action(MenuAction::ResetDlssConfig)) => {
                graphics.reset_dlss_config();
                push_system_chat_line(scene_state, "[menu] DLSS config reset to defaults".into());
            }
            Some(MenuRow::Action(MenuAction::DlssConfig)) => stack.push(MenuKind::GraphicsDlss),
            Some(MenuRow::Action(MenuAction::Controls)) => stack.push(MenuKind::Controls),
            _ => apply_settings_cycle(kind, cursor, 1, graphics),
        }
        return None;
    }

    // Book Options Confirm replaces Options with the editor grid, so Escape
    // returns to the book list (zdd8-macros frames 07, 57). The editor sync
    // picks the active set and the remembered slot.
    if let MenuKind::MacroBookOptions { book } = kind {
        if cursor == 0 {
            if let Some(level) = stack.current_mut() {
                level.kind = MenuKind::MacroEditor { book, set: 0 };
                level.cursor = 0;
            }
            return None;
        }
    }

    // A book or set row opens its Options for that zero-based index.
    match kind {
        MenuKind::MacroBooks { page } => {
            let book = kuluu_render::hud::macro_menu::list_index(page, cursor);
            stack.push(MenuKind::MacroBookOptions { book });
            return None;
        }
        MenuKind::EquipSets { page } => {
            let set = kuluu_render::hud::macro_menu::list_index(page, cursor);
            stack.push(MenuKind::EquipSetOptions { set });
            return None;
        }
        _ => {}
    }

    if kind == MenuKind::EquipmentStorage {
        if let Some(&container) = kuluu_render::hud::menu::EQUIPMENT_STORAGE_IDS.get(cursor) {
            stack.equipment_container = container;
            stack.pop();
            if let Some(level) = stack.current_mut() {
                level.cursor = 0;
            }
        }
        return None;
    }
    if kind.is_equipment_items() && cursor == 0 {
        let cursor = kuluu_render::hud::menu::EQUIPMENT_STORAGE_IDS
            .iter()
            .position(|&id| id == stack.equipment_container)
            .unwrap_or(0);
        stack.push(MenuKind::EquipmentStorage);
        if let Some(level) = stack.current_mut() {
            level.cursor = cursor;
        }
        return None;
    }

    if matches!(kind, MenuKind::Equipment) {
        let slot = (cursor as u8).min(EQUIP_SLOT_INDEX_MAX);
        if let Some(choice) = stack.equipment_pending_item.take() {
            stack.push(MenuKind::EquipInventory);
            if choice.is_current(&scene_state.snapshot)
                && ffxi_vocab::equip_info::lookup(choice.item_no)
                    .is_some_and(|info| ffxi_vocab::equip_info::fits_slot(&info, slot))
            {
                let entities = scene_state.snapshot.entities.clone();
                dispatch_dynamic_menu_action(
                    kuluu_render::hud::menu::DynamicMenuAction::EquipItem {
                        container: choice.reference.container,
                        container_index: choice.reference.container_index,
                        equip_slot: slot,
                        item_no: choice.item_no,
                    },
                    target_id,
                    self_pos,
                    &entities,
                    cmd_tx,
                    scene_state,
                );
            }
            return None;
        }
        stack.equipment_container = scene_state.snapshot.equipped_refs[slot as usize]
            .map(|reference| reference.container)
            .unwrap_or(0);
        stack.push(MenuKind::EquipSlot(slot));
        return None;
    }

    if kuluu_render::hud::menu::is_dynamic(kind) {
        if let Some(action) = kuluu_render::hud::menu::entry_action(kind, cursor, dynamic) {
            use kuluu_render::hud::menu::DynamicMenuAction as A;
            if kind.is_equipment_items()
                && !matches!(
                    (kind, action),
                    (MenuKind::EquipInventory, A::SelectEquipmentItem { .. })
                        | (MenuKind::EquipSlot(_), A::EquipItem { .. })
                )
            {
                return None;
            }
            if let (MenuKind::EquipSlot(expected), A::EquipItem { equip_slot, .. }) = (kind, action)
            {
                if expected != equip_slot {
                    return None;
                }
            }
            if let A::SelectEquipmentItem {
                container,
                container_index,
                item_no,
            } = action
            {
                let choice = kuluu_render::input_mode::EquipmentItemChoice {
                    reference: kuluu_snapshot::EquippedRef {
                        container,
                        container_index,
                    },
                    item_no,
                };
                if let Some(slot) = choice.initial_slot(&scene_state.snapshot) {
                    stack.pop();
                    if let Some(level) = stack.current_mut() {
                        level.cursor = slot as usize;
                    }
                    stack.equipment_pending_item = Some(choice);
                }
                return None;
            }
            if let A::OpenItemAction {
                container,
                index,
                item_no,
            } = action
            {
                stack.push(MenuKind::ItemAction {
                    container,
                    index,
                    item_no,
                });
                return None;
            }
            if let A::DropItem {
                container,
                index,
                item_no,
                quantity,
            } = action
            {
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
            if let A::UseItem {
                container, index, ..
            } = action
            {
                let snap = &scene_state.snapshot;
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
            // An unseen item asks "Examine <name>?" with the cursor on Yes;
            // a seen one opens its detail directly (kuluu-next-zdd.3/zdd.5,
            // artifacts/zdd-menus-20261029 frame 40, dif-root-20261030 20/26).
            if let A::KeyItem { id } = action {
                let seen = scene_state
                    .snapshot
                    .key_items_seen
                    .binary_search(&id)
                    .is_ok();
                stack.push(if seen {
                    MenuKind::KeyItemDetail { id }
                } else {
                    MenuKind::KeyItemExamine { id }
                });
                return None;
            }
            if let A::TreasureSlot { slot, item_no } = action {
                stack.push(MenuKind::TreasureAction { slot, item_no });
                return None;
            }
            if let A::KeyItemCategory { section } = action {
                stack.push(MenuKind::KeyItems { section });
                return None;
            }
            if let Some(sub_action) = sub_target_action_for(action) {
                // Retail's sub-target confirm step: the cursor always shows,
                // seeded on the current target when it passes the mask, else
                // self, else the nearest candidate (initial_candidate). Esc
                // restores this menu with its cursor intact.
                let return_to = InputMode::Menu(stack.clone());
                return open_sub_target(sub_action, target_id, scene_state, return_to);
            }
            let moved = matches!(action, A::MoveItem { .. });
            let entities = scene_state.snapshot.entities.clone();
            dispatch_dynamic_menu_action(
                action,
                target_id,
                self_pos,
                &entities,
                cmd_tx,
                scene_state,
            );
            // Slot-first confirmations return to the grid on submission, including
            // rejected attempts. Item moves retain the bag; one-shot actions close it.
            return if matches!(kind, MenuKind::EquipSlot(_)) || moved {
                stack.pop();
                None
            } else {
                Some(InputMode::World)
            };
        }

        push_system_chat_line(scene_state, format!("[menu] {kind:?} list is empty"));
        return None;
    }
    let label = kuluu_render::hud::menu::entry_label(kind, cursor, dynamic);
    // Yes replaces the confirm with the detail pane, so Escape from the detail
    // lands on the list with its cursor kept; No returns to the list.
    if let MenuKind::KeyItemExamine { id } = kind {
        stack.pop();
        if label == kuluu_render::hud::menu::DROP_CONFIRM_YES {
            stack.push(MenuKind::KeyItemDetail { id });
        }
        return None;
    }
    if let MenuKind::KeyItemDetail { .. } = kind {
        return None;
    }
    if let MenuKind::TreasureAction { slot, item_no } = kind {
        treasure_decision(slot, item_no, label, cmd_tx, scene_state);
        // Each decision, refused or sent, closes the decision window.
        stack.pop();
        return None;
    }
    if let MenuKind::ItemDropConfirm {
        container,
        index,
        quantity,
        ..
    } = kind
    {
        if label == kuluu_render::hud::menu::DROP_CONFIRM_YES {
            if let Err(e) = cmd_tx.try_send(AgentCommand::DropItem {
                container,
                index,
                quantity,
            }) {
                push_system_chat_line(scene_state, format!("[menu] drop dropped: {e}"));
            }
        }
        stack.pop();
        stack.pop();
        return None;
    }
    // ConfigPagesPlugin owns the page's keys once it is open.
    if let Some(page) = (kind == MenuKind::ConfigCategories)
        .then(|| dynamic.config_page_for(label))
        .flatten()
    {
        stack.push(MenuKind::ConfigPage(page));
        return None;
    }
    match resolve_menu_entry(kind, label) {
        MenuDispatch::OpenMogHouse => {
            if !scene_state.snapshot.self_in_mog_house()
                || cmd_tx.try_send(AgentCommand::OpenMogMenu).is_err()
            {
                return None;
            }
            Some(InputMode::Dialog(DialogCursor {
                mog_house_origin: Some(kuluu_render::input_mode::MogHouseMenuOrigin {
                    parent: Box::new(stack.clone()),
                    self_char_id: scene_state.snapshot.self_char_id,
                    zone_generation: scene_state.snapshot.zone_generation,
                    opened: false,
                }),
                ..Default::default()
            }))
        }
        MenuDispatch::CommandWithToast { cmd, toast } => {
            if let Err(e) = cmd_tx.try_send(cmd) {
                push_system_chat_line(scene_state, format!("[menu] dispatch dropped: {e}"));
            } else {
                push_system_chat_line(scene_state, toast);
            }
            Some(InputMode::World)
        }
        MenuDispatch::PartyRequest(intent) => {
            stack.party_request = Some(intent);
            None
        }
        MenuDispatch::OpenSubmenu(submenu) => {
            // The Party rows depend on the role at the time the menu opens.
            let submenu = match submenu {
                MenuKind::Party(_) => MenuKind::Party(
                    kuluu_render::hud::party_menu::PartyRole::of(&scene_state.snapshot),
                ),
                other => other,
            };
            // Refresh the job-emote/chair unlock bits whenever the Emote List
            // opens (c2s 0x119 → s2c 0x11A gates the Job row).
            if submenu == MenuKind::EmoteList {
                let _ = cmd_tx.try_send(AgentCommand::RequestEmoteList);
            }
            // The Map screen opens on its command submenu; the wide-scan request
            // (0x0F4) fires only when the player selects "Wide Scan", not on open.
            // `reset_map_screen_on_open` clears the submode as the screen appears.
            stack.push(submenu);
            None
        }
        MenuDispatch::KeybindUpdate(update) => {
            let stay = matches!(update, KeybindUpdate::List);
            apply_keybind_update(update, bindings, keybinds_state, scene_state);
            if stay {
                None
            } else {
                Some(InputMode::World)
            }
        }
        MenuDispatch::Inert => None,
        MenuDispatch::NotImplemented(label) => {
            push_system_chat_line(scene_state, format!("[menu] {label} — not implemented"));
            None
        }
    }
}

fn activate_current_time(
    vana_clock: &kuluu_render::vana_time::VanaClock,
    vana_clock_visible: &mut kuluu_render::hud::vana_clock::VanaClockVisible,
    scene_state: &mut SceneState,
) {
    vana_clock_visible.0 = !vana_clock_visible.0;
    for line in kuluu_render::hud::vana_clock::current_time_chat_lines(vana_clock) {
        push_system_chat_line(scene_state, line);
    }
}

/// Retail+ section rows (dev-only Debug menu). Returns true when the label is
/// one of them and it was handled here — the caller must not fall through to
/// `toggle_debug_panel`. The live toggles flip GraphicsSettings fields, so
/// `persist_graphics_on_change` writes graphics.json automatically. Mob HP
/// Under / Job Display only exist in enhanced builds (their rows are absent
/// from DEBUG_ENTRIES without their feature). The section-chrome rows
/// (separator + label) carry no state and answer with no banner. The DLSS
/// row reads N/A and its toggle is inert when this build can't run DLSS at
/// all (no dlss feature, or no RTX/Vulkan/DLLs), so the persisted gate does
/// not flip.
fn handle_retail_plus_row(
    label: &str,
    graphics: &mut kuluu_render::GraphicsSettings,
    scene_state: &mut SceneState,
) -> bool {
    #[cfg(feature = "enhanced-job-display")]
    use kuluu_render::hud::menu::RETAIL_JOB_DISPLAY;
    #[cfg(feature = "enhanced-ignore-knockback-self")]
    use kuluu_render::hud::menu::RETAIL_KNOCKBACK;
    #[cfg(feature = "enhanced-mob-hp-under")]
    use kuluu_render::hud::menu::RETAIL_MOB_HP_UNDER;
    use kuluu_render::hud::menu::{
        DEBUG_RETAIL_LABEL, DEBUG_RETAIL_SEPARATOR, RETAIL_CAMERA_LEASH, RETAIL_DLSS_MENU,
    };
    match label {
        DEBUG_RETAIL_SEPARATOR | DEBUG_RETAIL_LABEL => true,
        // Number row: the value moves with Left/Right, so confirm does
        // nothing rather than fall through to toggle_debug_panel.
        RETAIL_CAMERA_LEASH => true,
        RETAIL_DLSS_MENU => {
            if !graphics.dlss_supported {
                push_system_chat_line(
                    scene_state,
                    format!("[menu] {label}: N/A (this build can't run DLSS)"),
                );
                true
            } else {
                graphics.dlss_menu_enabled = !graphics.dlss_menu_enabled;
                push_system_chat_line(
                    scene_state,
                    format!(
                        "[menu] {label}: {}",
                        if graphics.dlss_menu_enabled {
                            "on"
                        } else {
                            "off"
                        }
                    ),
                );
                true
            }
        }
        #[cfg(feature = "enhanced-mob-hp-under")]
        RETAIL_MOB_HP_UNDER => {
            graphics.mob_hp_under = !graphics.mob_hp_under;
            push_system_chat_line(
                scene_state,
                format!(
                    "[menu] {label}: {}",
                    if graphics.mob_hp_under { "on" } else { "off" }
                ),
            );
            true
        }
        #[cfg(feature = "enhanced-job-display")]
        RETAIL_JOB_DISPLAY => {
            graphics.job_display = !graphics.job_display;
            push_system_chat_line(
                scene_state,
                format!(
                    "[menu] {label}: {}",
                    if graphics.job_display { "on" } else { "off" }
                ),
            );
            true
        }
        #[cfg(feature = "enhanced-ignore-knockback-self")]
        RETAIL_KNOCKBACK => {
            // [on] reports the feature live: knockback applied (the default).
            graphics.ignore_knockback_self = !graphics.ignore_knockback_self;
            push_system_chat_line(
                scene_state,
                format!(
                    "[menu] {label}: {}",
                    if graphics.ignore_knockback_self {
                        "off"
                    } else {
                        "on"
                    }
                ),
            );
            true
        }
        _ => false,
    }
}

/// Flip a Debug-menu toggle and report it. The weather/fog rows report the
/// feature's live state, so they invert the off flags: Weather [on] = weather
/// effects applied.
fn toggle_debug_panel(
    label: &str,
    hud_panels: &mut kuluu_render::hud::HudPanels,
    net_status: &mut kuluu_render::hud::network_status::NetStatusVisible,
    audio_mute: &mut kuluu_render::audio::AudioMuteState,
    vana_clock: &mut kuluu_render::vana_time::VanaClock,
    self_pos: kuluu_snapshot::Vec3,
    scene_state: &mut SceneState,
) {
    #[cfg(feature = "enhanced-engage-move-lock-off")]
    use kuluu_render::hud::menu::DEBUG_ENGAGE_ANIM_LOCK;
    use kuluu_render::hud::menu::{
        DEBUG_AUTO_ENTER_CS, DEBUG_ENTITY_LIST, DEBUG_FOG, DEBUG_FORCE_18, DEBUG_GRAPHICS_DEBUG,
        DEBUG_MESH, DEBUG_NAMEPLATES, DEBUG_NET_STATUS, DEBUG_NOCLIP, DEBUG_PERF,
        DEBUG_POSITION_LOG, DEBUG_PRINT_POS, DEBUG_SOUND, DEBUG_STAIR_DRAW, DEBUG_STAIR_STATUS,
        DEBUG_TARGET_CYCLE, DEBUG_UI_SETTINGS, DEBUG_WEATHER,
    };

    // Print Pos is a button, not a toggle: fire and return before the
    // on/off banner below. Prints self wire coords to the system chat.
    if label == DEBUG_PRINT_POS {
        push_system_chat_line(
            scene_state,
            format!(
                "[debug] pos: x={:.3} y={:.3} z={:.3}",
                self_pos.x, self_pos.y, self_pos.z,
            ),
        );
        return;
    }

    let on = match label {
        DEBUG_PERF => {
            hud_panels.perf = !hud_panels.perf;
            hud_panels.perf
        }
        DEBUG_TARGET_CYCLE => {
            hud_panels.target_cycle = !hud_panels.target_cycle;
            hud_panels.target_cycle
        }
        DEBUG_MESH => {
            hud_panels.mesh_debug = !hud_panels.mesh_debug;
            hud_panels.mesh_debug
        }
        DEBUG_NOCLIP => {
            hud_panels.noclip = !hud_panels.noclip;
            hud_panels.noclip
        }
        #[cfg(feature = "enhanced-engage-move-lock-off")]
        DEBUG_ENGAGE_ANIM_LOCK => {
            hud_panels.engage_anim_lock = !hud_panels.engage_anim_lock;
            hud_panels.engage_anim_lock
        }
        DEBUG_AUTO_ENTER_CS => {
            hud_panels.auto_enter_cs = !hud_panels.auto_enter_cs;
            hud_panels.auto_enter_cs
        }
        DEBUG_WEATHER => {
            hud_panels.weather_off = !hud_panels.weather_off;
            !hud_panels.weather_off
        }
        DEBUG_FOG => {
            hud_panels.fog_off = !hud_panels.fog_off;
            !hud_panels.fog_off
        }
        DEBUG_FORCE_18 => {
            // Activation takes over another owner's hold; deactivation thaws
            // whatever the row froze.
            if vana_clock.debug_hold_active() {
                vana_clock.thaw();
                false
            } else {
                const FORCE_VANA_HOUR: u32 = 18;
                vana_clock.freeze_at_hour_minute(
                    FORCE_VANA_HOUR,
                    0,
                    kuluu_render::vana_time::ClockHoldOrigin::DebugRow,
                );
                true
            }
        }
        DEBUG_ENTITY_LIST => {
            hud_panels.entity_list = !hud_panels.entity_list;
            hud_panels.entity_list
        }
        DEBUG_STAIR_DRAW => {
            hud_panels.stair_draw = !hud_panels.stair_draw;
            hud_panels.stair_draw
        }
        DEBUG_STAIR_STATUS => {
            hud_panels.stair_debug = !hud_panels.stair_debug;
            hud_panels.stair_debug
        }
        DEBUG_GRAPHICS_DEBUG => {
            hud_panels.graphics_debug = !hud_panels.graphics_debug;
            hud_panels.graphics_debug
        }
        DEBUG_POSITION_LOG => {
            hud_panels.position_log = !hud_panels.position_log;
            hud_panels.position_log
        }
        DEBUG_NAMEPLATES => {
            hud_panels.nameplate_debug = !hud_panels.nameplate_debug;
            hud_panels.nameplate_debug
        }
        DEBUG_UI_SETTINGS => {
            hud_panels.ui_settings = !hud_panels.ui_settings;
            hud_panels.ui_settings
        }
        DEBUG_NET_STATUS => {
            net_status.0 = !net_status.0;
            net_status.0
        }
        DEBUG_SOUND => {
            // Toggle master: if either category is currently unmuted,
            // sound reads as ON, so a click MUTES both. Otherwise UNMUTE.
            let was_on = !(audio_mute.bgm && audio_mute.sfx);
            audio_mute.bgm = was_on;
            audio_mute.sfx = was_on;
            !was_on
        }
        other => {
            push_system_chat_line(scene_state, format!("[menu] Debug: unknown `{other}`"));
            return;
        }
    };
    push_system_chat_line(
        scene_state,
        format!("[menu] {label}: {}", if on { "on" } else { "off" }),
    );
}

/// Route one keypress in the open menu. In the sort pane, any key the pane
/// does not own maps to SortPaneKey::Other so it can't leak into list
/// navigation. Commands > Items opens on the inventory; only the Mog Menu
/// storage rows open the window on another bag.
pub(super) fn handle_menu_key(
    key: &Key,
    key_code: KeyCode,
    bindings: &mut Bindings,
    stack: &mut MenuStack,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    keybinds_state: &mut KeybindsStateRes,
    graphics: &mut kuluu_render::GraphicsSettings,
    status_page: &mut kuluu_render::hud::status_panel::StatusPageOpen,
    hud_panels: &mut kuluu_render::hud::HudPanels,
    net_status: &mut kuluu_render::hud::network_status::NetStatusVisible,
    audio_mute: &mut kuluu_render::audio::AudioMuteState,
    vana_clock: &mut kuluu_render::vana_time::VanaClock,
    vana_clock_visible: &mut kuluu_render::hud::vana_clock::VanaClockVisible,
    sort_options: &mut kuluu_render::hud::item_detail::SortOptions,
    item_menu_focus: &mut kuluu_render::hud::item_detail::ItemMenuFocus,
    item_bag: &mut kuluu_render::hud::item_screen::ItemScreenContainer,
    item_viewport: &mut kuluu_render::hud::item_screen::ItemListViewport,
    dynamic: &kuluu_render::hud::menu::DynamicMenu,
    target_id: Option<u32>,
    self_pos: kuluu_snapshot::Vec3,
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
    // `Mut` (not `&mut` off a call-site `ResMut` deref, which flags the
    // resource changed on every menu key): dropped untouched on non-Map paths,
    // change detection fires only when the Map screen mutates a marker
    // (kuluu-df0x).
    map_markers: Mut<kuluu_render::hud::map_screen::MapMarkers>,
    map_view: &kuluu_render::hud::map_screen::MapView,
    change_map_catalog: &kuluu_render::hud::map_screen::ChangeMapCatalog,
) -> Option<InputMode> {
    let top_kind = stack.current()?.kind;

    // The very key that opened this menu (Action::OpenMenu on "-", handled by the
    // input system chained just before this one) also arrives here on the same
    // frame; absorb it once so it doesn't immediately flip Root to page 2
    // (kuluu-bi1s.2). Clear the one-shot flag on the first menu key regardless.
    if stack.take_absorb_open_minus() && key_code == KeyCode::Minus {
        return None;
    }

    // The Map screen is a bespoke full-screen surface (full-screen map + a
    // top-right command submenu drilling into Markers/Wide Scan/Change Map),
    // with its own submode navigation, so it intercepts before generic routing.
    if top_kind == MenuKind::Map {
        return handle_map_key(
            key,
            key_code,
            bindings,
            stack,
            scene_state,
            cmd_tx,
            map_state,
            map_markers,
            map_view,
            change_map_catalog,
        );
    }
    let (kind, cursor) = {
        let level = stack.current()?;
        (level.kind, level.cursor)
    };
    let entry_count = kuluu_render::hud::menu::entry_count(kind, dynamic, graphics.dlss_supported);

    // Menu context (not text input), so reading the raw keycode is correct.
    // "-" flips the Command menu's two pages (retail HorizonXI); single-list
    // submenus have no pages, and the Map screen handles "-" in its own path.
    if key_code == KeyCode::Minus {
        if kind == MenuKind::Root {
            if let Some(level) = stack.current_mut() {
                level.cursor = dynamic.root_other_page_cursor(level.cursor);
            }
        }
        return None;
    }

    // Root Command menu paging: Left/Right flip pages (like "-"); Up/Down wrap
    // within the current page so navigation never crosses a page boundary.
    if kind == MenuKind::Root {
        let (start, end) = dynamic.root_page_bounds(cursor);
        if bindings.matches_logical(Action::NavLeft, key)
            || bindings.matches_logical(Action::NavRight, key)
        {
            if let Some(level) = stack.current_mut() {
                level.cursor = dynamic.root_other_page_cursor(level.cursor);
            }
            return None;
        }
        if bindings.matches_logical(Action::NavUp, key) {
            let level = stack.current_mut()?;
            level.cursor = if cursor <= start { end - 1 } else { cursor - 1 };
            return None;
        }
        if bindings.matches_logical(Action::NavDown, key) {
            let level = stack.current_mut()?;
            let next = cursor + 1;
            level.cursor = if next >= end { start } else { next };
            return None;
        }
    }

    // Macro editor grid (zdd8-macros frames 09-20): arrows move the slot and
    // page sets; PageUp/PageDown do nothing; Escape falls through to the
    // generic pop.
    if let MenuKind::MacroEditor { book, set } = kind {
        use kuluu_render::hud::macro_editor::{editor_step, GridKey};
        let grid_key = [
            (Action::NavUp, GridKey::Up),
            (Action::NavDown, GridKey::Down),
            (Action::NavLeft, GridKey::Left),
            (Action::NavRight, GridKey::Right),
        ]
        .into_iter()
        .find(|(action, _)| bindings.matches_logical(*action, key))
        .map(|(_, grid_key)| grid_key);
        if let Some(grid_key) = grid_key {
            let (set, cursor) = editor_step(set, cursor, grid_key);
            let level = stack.current_mut()?;
            level.kind = MenuKind::MacroEditor { book, set };
            level.cursor = cursor;
            return None;
        }
        // Enter opens the slot's edit window on Prev (frames 21-22);
        // MacroInputPlugin owns its keys.
        if bindings.matches_logical(Action::NavConfirm, key) {
            stack.push(MenuKind::MacroEdit {
                book,
                set,
                slot: cursor as u8,
            });
            return None;
        }
        if !bindings.matches_logical(Action::NavCancel, key) {
            return None;
        }
    }

    // Macro books and equipment sets: Left/Right turn the page, keep the row,
    // and wrap; Up/Down wrap inside the page below (kuluu-next-awa).
    let page_turn = if bindings.matches_logical(Action::NavLeft, key) {
        kuluu_render::hud::macro_menu::turn_page(kind, false)
    } else if bindings.matches_logical(Action::NavRight, key) {
        kuluu_render::hud::macro_menu::turn_page(kind, true)
    } else {
        None
    };
    if let Some(turned) = page_turn {
        stack.current_mut()?.kind = turned;
        return None;
    }

    // The Items window is a stack of panes: one per accessible bag plus the
    // Options box. Retail's "Select active window" key (Numpad + on the full
    // keyboard) steps focus through them; Up/Down clamp at both ends and
    // Left/Right shift cursor and page together by a full row count
    // (.agents/skills/retail-observe/references/2026-09-11-items-window.md).
    if matches!(kind, MenuKind::Items | MenuKind::UsableItems) {
        use kuluu_render::hud::item_detail::{
            sort_pane_key, ItemMenuFocus, SortOptionId, SortPaneKey,
        };
        use kuluu_render::hud::item_screen::{page_cursor, step_cursor};
        if kind == MenuKind::Items {
            if bindings.matches_logical(Action::SelectActiveWindow, key) {
                if kuluu_render::hud::item_screen::select_active_window(
                    &scene_state.snapshot,
                    item_bag,
                    item_menu_focus,
                    sort_options,
                )
                .is_some()
                {
                    if let Some(level) = stack.current_mut() {
                        level.cursor = 0;
                    }
                }
                return None;
            }
            if item_menu_focus.sort_focused() {
                let pane_key = if bindings.matches_logical(Action::NavUp, key) {
                    SortPaneKey::Up
                } else if bindings.matches_logical(Action::NavDown, key) {
                    SortPaneKey::Down
                } else if bindings.matches_logical(Action::NavConfirm, key) {
                    SortPaneKey::Confirm
                } else if bindings.matches_logical(Action::NavLeft, key)
                    || bindings.matches_logical(Action::NavCancel, key)
                {
                    SortPaneKey::Exit
                } else {
                    SortPaneKey::Other
                };
                match sort_pane_key(item_menu_focus, sort_options, pane_key) {
                    Some(SortOptionId::RecycleBin) => {
                        if kuluu_render::hud::item_screen::open_recycle_bin(
                            &scene_state.snapshot,
                            item_bag,
                            item_menu_focus,
                        ) {
                            if let Some(level) = stack.current_mut() {
                                level.cursor = 0;
                            }
                        }
                    }
                    // Move mode starts on row 1 (zdd16-sort frame 36).
                    Some(SortOptionId::Manual) => {
                        if let Some(level) = stack.current_mut() {
                            level.cursor = 0;
                        }
                    }
                    // Auto answered Yes: rewrite the display order and send
                    // ITEM_STACK as the reference does (zdd19-items).
                    Some(SortOptionId::Auto) => {
                        sort_options.order =
                            kuluu_render::hud::menu::items_auto_order(&scene_state.snapshot);
                        if let Err(e) = cmd_tx.try_send(AgentCommand::StackInventory {
                            container: ffxi_proto::map::container::LOC_INVENTORY,
                        }) {
                            push_system_chat_line(
                                scene_state,
                                format!("sort dropped (channel): {e}"),
                            );
                        }
                    }
                    None => {}
                }
                return None;
            }
            // Manual move mode (zdd19-items frames 12-18): Enter picks the
            // row's item, Enter again inserts it at the cursor row and keeps
            // move mode. Escape returns to Options on Manual; with an item
            // picked that is unobserved and drops the pick too.
            if let ItemMenuFocus::Move { picked } = *item_menu_focus {
                if bindings.matches_logical(Action::NavCancel, key) {
                    item_menu_focus.enter_sort(SortOptionId::Manual);
                    return None;
                }
                if bindings.matches_logical(Action::NavConfirm, key) {
                    let rows = &dynamic.rows;
                    let picked = match (picked, rows.get(cursor)) {
                        (None, Some(row)) => kuluu_render::hud::menu::item_row_slot(row),
                        (Some(slot), Some(_)) => {
                            sort_options.order =
                                kuluu_render::hud::menu::items_moved_order(rows, slot, cursor);
                            None
                        }
                        (_, None) => None,
                    };
                    *item_menu_focus = ItemMenuFocus::Move { picked };
                    return None;
                }
            }
        }
        let page = if bindings.matches_logical(Action::NavLeft, key) {
            Some(false)
        } else if bindings.matches_logical(Action::NavRight, key) {
            Some(true)
        } else {
            None
        };
        if let Some(forward) = page {
            item_viewport.page(forward, entry_count);
            if let Some(level) = stack.current_mut() {
                level.cursor = page_cursor(level.cursor, entry_count, forward);
            }
            return None;
        }
        let step = if bindings.matches_logical(Action::NavUp, key) {
            Some(false)
        } else if bindings.matches_logical(Action::NavDown, key) {
            Some(true)
        } else {
            None
        };
        if let Some(down) = step {
            if let Some(level) = stack.current_mut() {
                level.cursor = step_cursor(level.cursor, entry_count, down);
            }
            return None;
        }
    }

    if matches!(
        kind,
        MenuKind::Config | MenuKind::Graphics | MenuKind::GraphicsDlss
    ) {
        if bindings.matches_logical(Action::NavLeft, key) {
            apply_settings_cycle(kind, cursor, -1, graphics);
            return None;
        }
        if bindings.matches_logical(Action::NavRight, key) {
            apply_settings_cycle(kind, cursor, 1, graphics);
            return None;
        }
    }

    // Debug menu: the Volume and Camera_leash rows are numbers adjusted with
    // Left/Right. Every other Debug row is a toggle handled on the confirm
    // key, so only those two rows consume arrows here; anything else falls
    // through to normal list navigation.
    if matches!(kind, MenuKind::Debug) {
        let label = kuluu_render::hud::menu::entry_label(kind, cursor, dynamic);
        if label == kuluu_render::hud::menu::DEBUG_VOLUME {
            if bindings.matches_logical(Action::NavLeft, key) {
                audio_mute.cycle_master(-1);
                return None;
            }
            if bindings.matches_logical(Action::NavRight, key) {
                audio_mute.cycle_master(1);
                return None;
            }
        }
        if label == kuluu_render::hud::menu::RETAIL_CAMERA_LEASH {
            let dir = if bindings.matches_logical(Action::NavLeft, key) {
                -1
            } else if bindings.matches_logical(Action::NavRight, key) {
                1
            } else {
                return None;
            };
            let units = (graphics.camera_leash_yalms
                / kuluu_render::graphics_settings::CAMERA_LEASH_STEP_YALMS)
                .round() as i32
                + dir;
            graphics.camera_leash_yalms = (units.max(0) as f32
                * kuluu_render::graphics_settings::CAMERA_LEASH_STEP_YALMS)
                .min(kuluu_render::graphics_settings::CAMERA_LEASH_MAX_YALMS);
            return None;
        }
    }

    // The Equipment screen is a 2D retail icon grid: arrows move between grid
    // cells (cursor stays an internal slot index), not down a linear list.
    if matches!(kind, MenuKind::Equipment) {
        let delta = if bindings.matches_logical(Action::NavLeft, key) {
            Some((-1, 0))
        } else if bindings.matches_logical(Action::NavRight, key) {
            Some((1, 0))
        } else if bindings.matches_logical(Action::NavUp, key) {
            Some((0, -1))
        } else if bindings.matches_logical(Action::NavDown, key) {
            Some((0, 1))
        } else {
            None
        };
        if let Some((dx, dy)) = delta {
            let level = stack.current_mut()?;
            level.cursor =
                kuluu_render::hud::equipment_screen::grid_move(level.cursor as u8, dx, dy) as usize;
            return None;
        }
    }

    if kind.is_equipment_items() {
        let slot = match kind {
            MenuKind::EquipSlot(slot) => Some(slot),
            _ => None,
        };
        let total = kuluu_render::hud::menu::equipment_item_rows(
            &scene_state.snapshot,
            stack.equipment_container,
            slot,
            None,
        )
        .len()
            + 1;
        if bindings.matches_logical(Action::NavLeft, key) {
            stack.page_equipment_items(total, false);
            return None;
        }
        if bindings.matches_logical(Action::NavRight, key) {
            stack.page_equipment_items(total, true);
            return None;
        }
        if bindings.matches_logical(Action::NavUp, key) {
            stack.step_equipment_items(total, false);
            return None;
        }
        if bindings.matches_logical(Action::NavDown, key) {
            stack.step_equipment_items(total, true);
            return None;
        }
    }

    // Other dynamic menus retain their existing page-sized cursor jumps.
    if kuluu_render::hud::menu::is_dynamic(kind) {
        let page = if bindings.matches_logical(Action::NavLeft, key) {
            Some(false)
        } else if bindings.matches_logical(Action::NavRight, key) {
            Some(true)
        } else {
            None
        };
        if let Some(forward) = page {
            let rows = kuluu_render::hud::menu::list_page_rows(kind);
            let level = stack.current_mut()?;
            level.cursor =
                kuluu_render::hud::menu::page_cursor(level.cursor, entry_count, rows, forward);
            return None;
        }
    }

    if bindings.matches_logical(Action::NavUp, key) {
        if kind.is_equipment_items() && cursor == 0 {
            return None;
        }
        let level = stack.current_mut()?;
        let up = if cursor == 0 {
            entry_count.saturating_sub(1)
        } else {
            cursor - 1
        };
        level.cursor =
            kuluu_render::hud::menu::settle_cursor(kind, graphics.dlss_supported, up, false);
        return None;
    }
    if bindings.matches_logical(Action::NavDown, key) {
        let level = stack.current_mut()?;
        let next = cursor + 1;
        let down = if next >= entry_count { 0 } else { next };
        level.cursor =
            kuluu_render::hud::menu::settle_cursor(kind, graphics.dlss_supported, down, true);
        return None;
    }
    if bindings.matches_logical(Action::NavConfirm, key) {
        let next = confirm_menu_at_cursor(
            bindings,
            stack,
            scene_state,
            cmd_tx,
            keybinds_state,
            graphics,
            status_page,
            hud_panels,
            net_status,
            audio_mute,
            vana_clock,
            vana_clock_visible,
            dynamic,
            target_id,
            self_pos,
        );
        if kind == MenuKind::Root && stack.current().is_some_and(|l| l.kind == MenuKind::Items) {
            item_bag.0 = ffxi_proto::map::container::LOC_INVENTORY;
        }
        return next;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        if stack.cancel_equipment_flow() {
            return None;
        }
        if matches!(kind, MenuKind::Status) {
            use kuluu_render::hud::status_panel::StatusPageOpen;
            // Escape closes only the open page; the Status list keeps the
            // cursor (docs/status-sidebar-observations.json).
            if std::mem::take(status_page) != StatusPageOpen::None {
                return None;
            }
        }
        // Cancel pops one level; from Root it closes back to the world.
        return if !stack.pop() {
            Some(InputMode::World)
        } else {
            None
        };
    }
    None
}

/// Sends the Cast Lot or Pass request for pool `slot`, unless the slot no
/// longer holds `item_no`. A refused lot prints its reason and sends nothing.
fn treasure_decision(
    slot: u8,
    item_no: u16,
    label: &str,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
) {
    use kuluu_render::hud::menu::{treasure_lot_slot, TREASURE_CAST_LOT, TREASURE_PASS};
    let snap = &scene_state.snapshot;
    let current = snap
        .treasure_pool
        .iter()
        .any(|s| s.slot == slot && s.item_id == item_no);
    if !current {
        return;
    }
    let cmd = match label {
        TREASURE_CAST_LOT => match treasure_lot_slot(snap, item_no) {
            Ok(inventory_slot) => AgentCommand::TreasureLot {
                slot,
                inventory_slot,
            },
            Err(refusal) => {
                push_system_chat_line(scene_state, refusal.text().to_string());
                return;
            }
        },
        TREASURE_PASS => AgentCommand::TreasurePass { slot },
        _ => return,
    };
    if let Err(e) = cmd_tx.try_send(cmd) {
        push_system_chat_line(
            scene_state,
            format!("[menu] treasure dispatch dropped: {e}"),
        );
    }
}

#[cfg(test)]
mod menu_key_tests {
    use super::*;
    use crate::keybinds_store::KeybindsStore;
    use bevy::ecs::world::World;
    use kuluu_render::hud::map_screen::{
        ChangeMapCatalog, MapMarkers, MapScreenState, MapSubMode, MapView,
    };
    use kuluu_render::input_mode::Pane;
    use kuluu_render::minimap::MinimapAabb;

    struct Harness {
        bindings: Bindings,
        scene_state: SceneState,
        keybinds_state: KeybindsStateRes,
        graphics: kuluu_render::GraphicsSettings,
        status_page: kuluu_render::hud::status_panel::StatusPageOpen,
        hud_panels: kuluu_render::hud::HudPanels,
        net_status: kuluu_render::hud::network_status::NetStatusVisible,
        audio_mute: kuluu_render::audio::AudioMuteState,
        vana_clock: kuluu_render::vana_time::VanaClock,
        vana_clock_visible: kuluu_render::hud::vana_clock::VanaClockVisible,
        sort_options: kuluu_render::hud::item_detail::SortOptions,
        item_menu_focus: kuluu_render::hud::item_detail::ItemMenuFocus,
        item_bag: kuluu_render::hud::item_screen::ItemScreenContainer,
        item_viewport: kuluu_render::hud::item_screen::ItemListViewport,
        dynamic: kuluu_render::hud::menu::DynamicMenu,
        map_state: MapScreenState,
        map_view: MapView,
        change_map_catalog: ChangeMapCatalog,
        cmd_tx: Sender<AgentCommand>,
        _cmd_rx: tokio::sync::mpsc::Receiver<AgentCommand>,
    }

    impl Harness {
        fn new() -> Self {
            let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel(8);
            Self {
                bindings: Bindings::default(),
                scene_state: SceneState::default(),
                keybinds_state: KeybindsStateRes {
                    store: KeybindsStore::new(
                        std::env::temp_dir().join("kuluu-menu-key-tests-unused.json"),
                    ),
                    persisted: Default::default(),
                },
                graphics: Default::default(),
                status_page: Default::default(),
                hud_panels: Default::default(),
                net_status: Default::default(),
                audio_mute: Default::default(),
                vana_clock: kuluu_render::vana_time::VanaClock::anchored_at_hour(12.0),
                vana_clock_visible: Default::default(),
                sort_options: Default::default(),
                item_menu_focus: Default::default(),
                item_bag: Default::default(),
                item_viewport: Default::default(),
                dynamic: Default::default(),
                map_state: MapScreenState::default(),
                map_view: MapView::default(),
                change_map_catalog: ChangeMapCatalog::default(),
                cmd_tx,
                _cmd_rx,
            }
        }

        fn key(
            &mut self,
            key: &Key,
            key_code: KeyCode,
            stack: &mut MenuStack,
            map_markers: Mut<MapMarkers>,
        ) -> Option<InputMode> {
            handle_menu_key(
                key,
                key_code,
                &mut self.bindings,
                stack,
                &mut self.scene_state,
                &self.cmd_tx,
                &mut self.keybinds_state,
                &mut self.graphics,
                &mut self.status_page,
                &mut self.hud_panels,
                &mut self.net_status,
                &mut self.audio_mute,
                &mut self.vana_clock,
                &mut self.vana_clock_visible,
                &mut self.sort_options,
                &mut self.item_menu_focus,
                &mut self.item_bag,
                &mut self.item_viewport,
                &self.dynamic,
                None,
                kuluu_snapshot::Vec3::default(),
                &mut self.map_state,
                map_markers,
                &self.map_view,
                &self.change_map_catalog,
            )
        }
    }

    #[test]
    fn equipment_keys_use_the_observed_viewport_page_and_boundary_contract() {
        let mut harness = Harness::new();
        harness.scene_state.snapshot.containers = vec![kuluu_snapshot::ContainerView {
            id: 0,
            capacity: 30,
            items: (1..=20)
                .map(|index| {
                    serde_json::from_value(serde_json::json!({
                        "container": 0, "index": index, "item_no": 13454, "quantity": 1
                    }))
                    .unwrap()
                })
                .collect(),
        }];
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.push(MenuKind::EquipInventory);
        let mut world = marker_world();
        for expected in [(10, 10), (11, 11), (20, 11)] {
            harness.key(
                &Key::ArrowRight,
                KeyCode::ArrowRight,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(
                (
                    stack.current().unwrap().cursor,
                    stack.equipment_viewport.start
                ),
                expected
            );
        }
        harness.key(
            &Key::ArrowDown,
            KeyCode::ArrowDown,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().cursor, 20);
        for expected in [(10, 1), (9, 0), (0, 0)] {
            harness.key(
                &Key::ArrowLeft,
                KeyCode::ArrowLeft,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(
                (
                    stack.current().unwrap().cursor,
                    stack.equipment_viewport.start
                ),
                expected
            );
        }
        assert!(harness._cmd_rx.try_recv().is_err());
    }

    fn inventory_first_harness() -> (Harness, MenuStack) {
        use kuluu_render::hud::menu::{DynamicMenuAction, DynamicMenuRow};
        let mut harness = Harness::new();
        harness.scene_state.snapshot.containers = vec![kuluu_snapshot::ContainerView {
            id: 0,
            capacity: 30,
            items: vec![serde_json::from_value(serde_json::json!({
                "container": 0, "index": 10, "item_no": 13454, "quantity": 1,
            }))
            .unwrap()],
        }];
        harness.dynamic.rows = vec![DynamicMenuRow {
            label: "Copper Ring".into(),
            action: DynamicMenuAction::SelectEquipmentItem {
                container: 0,
                container_index: 10,
                item_no: 13454,
            },
        }];
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.push(MenuKind::EquipInventory);
        stack.current_mut().unwrap().cursor = 1;
        (harness, stack)
    }

    #[test]
    fn equipment_inventory_first_selection_and_confirmation_share_one_command_owner() {
        let (mut harness, mut stack) = inventory_first_harness();
        let mut world = marker_world();
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::Equipment);
        assert_eq!(stack.current().unwrap().cursor, 13);
        assert!(stack.equipment_pending_item.is_some());
        assert!(harness._cmd_rx.try_recv().is_err());
        stack.current_mut().unwrap().cursor = 14;
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
        assert_eq!(stack.current().unwrap().cursor, 1);
        assert!(stack.equipment_pending_item.is_none());
        assert!(matches!(
            harness._cmd_rx.try_recv().unwrap(),
            AgentCommand::Equip {
                container: 0,
                container_index: 10,
                equip_slot: 14,
            }
        ));
        assert!(harness._cmd_rx.try_recv().is_err());
        assert_eq!(harness.scene_state.snapshot.equipped[14], None);

        harness.scene_state.snapshot.equipped[14] = Some(13454);
        harness.scene_state.snapshot.equipped_refs[14] = Some(kuluu_snapshot::EquippedRef {
            container: 0,
            container_index: 10,
        });
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().cursor, 14);
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
        assert!(matches!(
            harness._cmd_rx.try_recv().unwrap(),
            AgentCommand::Equip {
                container: 0,
                container_index: 0,
                equip_slot: 14,
            }
        ));
        assert!(harness._cmd_rx.try_recv().is_err());
    }

    #[test]
    fn equipment_inventory_first_rejects_incompatible_and_stale_choices() {
        for stale in [false, true] {
            let (mut harness, mut stack) = inventory_first_harness();
            let mut world = marker_world();
            harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            if stale {
                harness.scene_state.snapshot.containers[0].items[0].item_no = 13492;
            } else {
                stack.current_mut().unwrap().cursor = 5;
            }
            harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
            assert!(stack.equipment_pending_item.is_none());
            assert!(harness._cmd_rx.try_recv().is_err());
        }
    }

    #[test]
    fn equipment_stale_rows_cannot_cross_selection_workflows() {
        use kuluu_render::hud::menu::DynamicMenuAction;
        let (mut harness, mut stack) = inventory_first_harness();
        let mut world = marker_world();
        stack.current_mut().unwrap().kind = MenuKind::EquipSlot(14);
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert!(stack.equipment_pending_item.is_none());
        assert!(harness._cmd_rx.try_recv().is_err());
        stack.current_mut().unwrap().kind = MenuKind::EquipInventory;
        harness.dynamic.rows[0].action = DynamicMenuAction::EquipItem {
            container: 0,
            container_index: 10,
            item_no: 13454,
            equip_slot: 14,
        };
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
        assert!(harness._cmd_rx.try_recv().is_err());
        stack.current_mut().unwrap().kind = MenuKind::EquipSlot(13);
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert!(harness._cmd_rx.try_recv().is_err());
    }

    #[test]
    fn equipment_inventory_first_auto_focus_uses_the_exact_instance() {
        let (mut harness, mut stack) = inventory_first_harness();
        let mut world = marker_world();
        harness.scene_state.snapshot.equipped[14] = Some(13454);
        harness.scene_state.snapshot.equipped_refs[14] = Some(kuluu_snapshot::EquippedRef {
            container: 0,
            container_index: 11,
        });
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().cursor, 13);
        assert!(harness._cmd_rx.try_recv().is_err());
    }

    #[test]
    fn equipment_inventory_first_cancel_returns_list_then_closes_equipment() {
        let (mut harness, mut stack) = inventory_first_harness();
        let mut world = marker_world();
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        harness.key(
            &Key::Escape,
            KeyCode::Escape,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
        assert!(stack.equipment_pending_item.is_none());
        harness.key(
            &Key::Escape,
            KeyCode::Escape,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
        assert_eq!(stack.equipment_cursor, 0);
        assert!(harness._cmd_rx.try_recv().is_err());
    }

    #[test]
    fn equipment_confirm_returns_grid_before_ack_and_retains_cancel_cursor() {
        use kuluu_render::hud::menu::{DynamicMenuAction, DynamicMenuRow};
        let mut harness = Harness::new();
        harness.dynamic.rows = [16448, 16534, 16535]
            .into_iter()
            .zip([11, 5, 10])
            .map(|(item_no, container_index)| DynamicMenuRow {
                label: item_no.to_string(),
                action: DynamicMenuAction::EquipItem {
                    container: 0,
                    container_index,
                    equip_slot: 0,
                    item_no,
                },
            })
            .collect();
        harness.scene_state.snapshot.containers = vec![kuluu_snapshot::ContainerView {
            id: 0,
            capacity: 30,
            items: [(11, 16448), (5, 16534), (10, 16535)]
                .into_iter()
                .map(|(index, item_no)| {
                    serde_json::from_value(serde_json::json!({
                        "container": 0, "index": index, "item_no": item_no, "quantity": 1
                    }))
                    .unwrap()
                })
                .collect(),
        }];
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        let mut press = |harness: &mut Harness, stack: &mut MenuStack, key, code| {
            harness.key(&key, code, stack, world.resource_mut::<MapMarkers>())
        };
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        for _ in 0..3 {
            press(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
        }
        assert!(press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter).is_none());
        assert_eq!(stack.current().unwrap().kind, MenuKind::Equipment);
        assert_eq!(stack.current().unwrap().cursor, 0);
        assert!(matches!(
            harness._cmd_rx.try_recv().unwrap(),
            AgentCommand::Equip {
                container: 0,
                container_index: 10,
                equip_slot: 0
            }
        ));
        assert!(harness._cmd_rx.try_recv().is_err());
        assert_eq!(harness.scene_state.snapshot.equipped[0], None);
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(stack.current().unwrap().cursor, 3);
        for _ in 0..2 {
            press(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
        }
        press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        press(
            &mut harness,
            &mut stack,
            Key::ArrowRight,
            KeyCode::ArrowRight,
        );
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipSlot(1));
        assert_eq!(stack.current().unwrap().cursor, 1);
        press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        stack.push(MenuKind::Equipment);
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(stack.current().unwrap().cursor, 0);
        assert!(harness._cmd_rx.try_recv().is_err());
    }

    #[test]
    fn equipment_entry_uses_equipped_source_and_confirmation_keeps_chosen_bag() {
        use kuluu_render::hud::menu::{DynamicMenuAction, DynamicMenuRow};
        use kuluu_snapshot::EquippedRef;
        for reference in [
            None,
            Some(EquippedRef {
                container: 0,
                container_index: 5,
            }),
            Some(EquippedRef {
                container: 8,
                container_index: 1,
            }),
        ] {
            let mut harness = Harness::new();
            harness.scene_state.snapshot.equipped[0] = reference.map(|_| 16535);
            harness.scene_state.snapshot.equipped_refs[0] = reference;
            let mut world = marker_world();
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Equipment);
            stack.equipment_container = 16;
            harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(
                stack.equipment_container,
                reference.map(|r| r.container).unwrap_or(0)
            );
            stack.equipment_container = 8;
            stack.current_mut().unwrap().cursor = 1;
            harness.dynamic.rows = vec![DynamicMenuRow {
                label: "Bronze Sword".into(),
                action: DynamicMenuAction::EquipItem {
                    container: 8,
                    container_index: 1,
                    equip_slot: 0,
                    item_no: 16535,
                },
            }];
            harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(stack.current().unwrap().kind, MenuKind::Equipment);
            assert_eq!(stack.current().unwrap().cursor, 0);
            assert_eq!(stack.equipment_container, 8);
            let unequipped = reference
                == Some(EquippedRef {
                    container: 8,
                    container_index: 1,
                });
            assert!(matches!(
                harness._cmd_rx.try_recv().unwrap(),
                AgentCommand::Equip { container, container_index, equip_slot: 0 }
                    if (container, container_index) == if unequipped { (0,0) } else { (8,1) }
            ));
            assert!(harness._cmd_rx.try_recv().is_err());
            harness.scene_state.snapshot.equipped[0] = (!unequipped).then_some(16535);
            harness.scene_state.snapshot.equipped_refs[0] = (!unequipped).then_some(EquippedRef {
                container: 8,
                container_index: 1,
            });
            harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(stack.equipment_container, if unequipped { 0 } else { 8 });
            assert_eq!(stack.current().unwrap().cursor, 1);
            assert!(harness._cmd_rx.try_recv().is_err());
        }
    }

    #[test]
    fn equipment_storage_keys_preserve_cancel_and_reset_on_exit() {
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        let mut press = |harness: &mut Harness, stack: &mut MenuStack, key, code| {
            harness.key(&key, code, stack, world.resource_mut::<MapMarkers>())
        };
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipSlot(0));
        press(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
        assert_eq!(stack.current().unwrap().cursor, 0);
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipmentStorage);
        press(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
        assert_eq!(stack.current().unwrap().cursor, 8);
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(stack.equipment_container, 16);
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipSlot(0));
        assert_eq!(stack.current().unwrap().cursor, 0);
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(stack.current().unwrap().cursor, 8);
        press(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
        press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(stack.equipment_container, 16);
        press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(stack.equipment_container, 16);
        press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(stack.equipment_container, 0);
        assert!(harness._cmd_rx.try_recv().is_err());
    }

    fn marker_world() -> World {
        let mut world = World::new();
        world.insert_resource(MapMarkers::default());
        world.clear_trackers();
        world
    }

    /// zdd19-items frames 12-18: Manual move picks with Enter, drops at the
    /// cursor row with Enter, stays in move mode and sends nothing.
    #[test]
    fn items_manual_move_picks_and_inserts_at_the_cursor_row() {
        use kuluu_render::hud::item_detail::{ItemMenuFocus, SortOptionId};
        use kuluu_render::hud::menu::{DynamicMenuAction, DynamicMenuRow};
        let mut harness = Harness::new();
        harness.dynamic.rows = [5u8, 3, 4, 2]
            .into_iter()
            .map(|index| DynamicMenuRow {
                label: format!("#{index}"),
                action: DynamicMenuAction::OpenItemAction {
                    container: 0,
                    index,
                    item_no: 4096,
                },
            })
            .collect();
        harness.item_menu_focus = ItemMenuFocus::Move { picked: None };
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        let mut press = |harness: &mut Harness, stack: &mut MenuStack, key: Key, code| {
            harness.key(&key, code, stack, world.resource_mut::<MapMarkers>())
        };

        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(
            harness.item_menu_focus,
            ItemMenuFocus::Move { picked: Some(5) }
        );
        press(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
        press(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(harness.sort_options.order, [3, 4, 5, 2]);
        assert_eq!(
            harness.item_menu_focus,
            ItemMenuFocus::Move { picked: None }
        );
        assert_eq!(stack.current().unwrap().cursor, 2);
        assert!(harness._cmd_rx.try_recv().is_err(), "a move sends nothing");

        press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(
            harness.item_menu_focus,
            ItemMenuFocus::Sort(SortOptionId::Manual)
        );
    }

    /// Reference frames 40-47: Enter -> Examine (cursor on Yes); Yes replaces
    /// the confirm with the detail; Escape and No return to the list cursor.
    #[test]
    fn key_item_examine_flow_keeps_the_list_cursor() {
        use kuluu_render::hud::menu::{DynamicMenuAction, DynamicMenuRow};
        let mut harness = Harness::new();
        harness.dynamic.rows = [1736u16, 1738]
            .into_iter()
            .map(|id| DynamicMenuRow {
                label: format!("#{id}"),
                action: DynamicMenuAction::KeyItem { id },
            })
            .collect();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::KeyItems { section: Some(1) });
        stack.current_mut().unwrap().cursor = 1;
        let mut press = |harness: &mut Harness, stack: &mut MenuStack, key: Key, code| {
            harness.key(&key, code, stack, world.resource_mut::<MapMarkers>())
        };
        let kinds = |stack: &MenuStack| stack.levels.iter().map(|l| l.kind).collect::<Vec<_>>();

        assert!(press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter).is_none());
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::KeyItemExamine { id: 1738 }
        );
        assert_eq!(stack.current().unwrap().cursor, 0, "cursor opens on Yes");

        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(
            kinds(&stack),
            [
                MenuKind::Root,
                MenuKind::KeyItems { section: Some(1) },
                MenuKind::KeyItemDetail { id: 1738 }
            ]
        );
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::KeyItemDetail { id: 1738 }
        );

        press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(
            kinds(&stack),
            [MenuKind::Root, MenuKind::KeyItems { section: Some(1) }]
        );
        assert_eq!(stack.current().unwrap().cursor, 1, "list cursor kept");

        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        press(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(
            kinds(&stack),
            [MenuKind::Root, MenuKind::KeyItems { section: Some(1) }],
            "No returns"
        );
        assert_eq!(stack.current().unwrap().cursor, 1);
        assert!(
            harness._cmd_rx.try_recv().is_err(),
            "the router sends nothing"
        );
        assert!(harness.scene_state.local_toasts.is_empty(), "no chat echo");

        harness.scene_state.snapshot.key_items_seen = vec![1738];
        press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::KeyItemDetail { id: 1738 },
            "a seen item skips the confirm"
        );
        press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(stack.current().unwrap().cursor, 1);
    }

    #[test]
    fn the_solo_party_rows_send_nothing() {
        use kuluu_render::hud::party_menu::PartyRole;
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 6;
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Party(PartyRole::Solo)
        );
        assert_eq!(stack.current().unwrap().cursor, 0, "opens on Seek Party");
        for _ in 0..PartyRole::Solo.rows().len() {
            harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(
                stack.current().unwrap().kind,
                MenuKind::Party(PartyRole::Solo),
                "rows stay inert"
            );
            harness.key(
                &Key::ArrowDown,
                KeyCode::ArrowDown,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
        }
        assert_eq!(
            stack.current().unwrap().cursor,
            0,
            "Down wraps to Seek Party"
        );
        assert!(
            harness._cmd_rx.try_recv().is_err(),
            "no party command is sent"
        );
        harness.key(
            &Key::Escape,
            KeyCode::Escape,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
        assert_eq!(stack.current().unwrap().cursor, 6, "back on Party");
    }

    #[test]
    fn a_members_disband_row_asks_the_party_owner_to_leave() {
        use kuluu_render::hud::party_menu::PartyRole;
        let mut harness = Harness::new();
        let mut world = marker_world();
        let member = |id, leader| kuluu_snapshot::PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: leader,
            is_alliance_leader: false,
            party_no: 0,
            in_mog_house: false,
        };
        harness.scene_state.snapshot.self_char_id = Some(2);
        harness.scene_state.snapshot.party = vec![member(1, true), member(2, false)];
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 6;
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Party(PartyRole::Member)
        );
        harness.key(
            &Key::ArrowUp,
            KeyCode::ArrowUp,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().cursor, 6, "Up wraps to Disband");
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            stack.party_request,
            Some(kuluu_render::hud::party_menu::PartyIntent::Leave)
        );
        assert!(
            harness._cmd_rx.try_recv().is_err(),
            "the party owner sends the command"
        );
    }

    #[test]
    fn search_opens_the_observed_rows_and_sends_nothing() {
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 8;
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::Search);
        harness.key(
            &Key::ArrowUp,
            KeyCode::ArrowUp,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            stack.current().unwrap().cursor,
            16,
            "Up wraps to Edit Comment"
        );
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Search,
            "rows stay inert"
        );
        assert!(
            harness._cmd_rx.try_recv().is_err(),
            "no search request is sent"
        );
        harness.key(
            &Key::Escape,
            KeyCode::Escape,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().cursor, 8, "back on Search");
    }

    /// kuluu-next-vgn (artifacts/vgn-status-20261030 07-13): Job Levels opens
    /// a panel while Status keeps the cursor; Escape closes only the panel.
    #[test]
    fn job_levels_panel_stays_with_status_and_escape_closes_it_first() {
        use kuluu_render::hud::status_panel::StatusPageOpen;
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        stack.current_mut().unwrap().cursor = 1;
        let mut key = |harness: &mut Harness, stack: &mut MenuStack, k: Key, code: KeyCode| {
            harness.key(&k, code, stack, world.resource_mut::<MapMarkers>());
        };
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(harness.status_page, StatusPageOpen::JobLevels);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Status);
        key(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
        key(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(harness.status_page, StatusPageOpen::JobLevels, "no toggle");
        key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(harness.status_page, StatusPageOpen::None);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Status);
        assert_eq!(stack.current().unwrap().cursor, 1, "cursor kept");
        key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
        assert!(harness._cmd_rx.try_recv().is_err(), "nothing is sent");
    }

    #[test]
    fn escape_from_the_profile_page_returns_to_the_status_list() {
        use kuluu_render::hud::status_panel::StatusPageOpen;
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        let mut key = |harness: &mut Harness, stack: &mut MenuStack, k: Key, code: KeyCode| {
            harness.key(&k, code, stack, world.resource_mut::<MapMarkers>());
        };
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(harness.status_page, StatusPageOpen::Profile);
        key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(harness.status_page, StatusPageOpen::None);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Status);
        assert_eq!(stack.current().unwrap().cursor, 0);
        key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
    }

    /// kuluu-next-zdd.9.1 (zdd9 frames 02-03, 12-13): Combat Skl. and Craft
    /// Skl. open their panels beside the list; Escape closes the panel first.
    #[test]
    fn skill_rows_open_their_panels_and_escape_closes_them_first() {
        use kuluu_render::hud::status_panel::{StatusEntryKind, StatusPageOpen, STATUS_ENTRIES};
        let mut harness = Harness::new();
        let mut world = marker_world();
        for (kind, page) in [
            (StatusEntryKind::CombatSkill, StatusPageOpen::CombatSkills),
            (StatusEntryKind::CraftSkill, StatusPageOpen::CraftSkills),
        ] {
            let row = STATUS_ENTRIES.iter().position(|e| e.kind == kind).unwrap();
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Status);
            stack.current_mut().unwrap().cursor = row;
            harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(harness.status_page, page);
            assert_eq!(stack.current().unwrap().kind, MenuKind::Status);
            harness.key(
                &Key::Escape,
                KeyCode::Escape,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(harness.status_page, StatusPageOpen::None);
            assert_eq!(
                stack.current().unwrap().kind,
                MenuKind::Status,
                "list stays"
            );
        }
        assert!(harness.scene_state.local_toasts.is_empty(), "no chat line");
    }

    /// kuluu-next-zdd.9.2 (zdd92 frames c000-c105, d000): Currencies and
    /// Currencies 2 open their lists; Down wraps; Enter is inert; Escape
    /// returns to Status on the opened row.
    #[test]
    fn currency_rows_open_their_lists_and_escape_returns_to_status() {
        use kuluu_render::hud::status_panel::{StatusEntryKind, STATUS_ENTRIES};
        let mut harness = Harness::new();
        let mut world = marker_world();
        for (kind, page, rows) in [
            (StatusEntryKind::Currencies, 1, 99),
            (StatusEntryKind::Currencies2, 2, 97),
        ] {
            let row = STATUS_ENTRIES.iter().position(|e| e.kind == kind).unwrap();
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Status);
            stack.current_mut().unwrap().cursor = row;
            harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(stack.current().unwrap().kind, MenuKind::Currencies { page });
            assert_eq!(stack.current().unwrap().cursor, 0);
            harness.key(
                &Key::ArrowUp,
                KeyCode::ArrowUp,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(
                stack.current().unwrap().cursor,
                rows - 1,
                "Up wraps to the last row"
            );
            harness.key(
                &Key::ArrowDown,
                KeyCode::ArrowDown,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(stack.current().unwrap().cursor, 0, "Down wraps to the top");
            harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(
                stack.current().unwrap().kind,
                MenuKind::Currencies { page },
                "inert"
            );
            harness.key(
                &Key::Escape,
                KeyCode::Escape,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(stack.current().unwrap().kind, MenuKind::Status);
            assert_eq!(stack.current().unwrap().cursor, row);
        }
        assert!(harness.scene_state.local_toasts.is_empty(), "no chat line");
    }

    /// kuluu-next-zdd.9 (artifacts/zdd9-status-20261030 29-31): Enter on a
    /// dim Status row does nothing; no panel, chat line, or command.
    #[test]
    fn dim_status_rows_are_inert_on_enter() {
        use kuluu_render::hud::status_panel::{StatusEntryKind, StatusPageOpen, STATUS_ENTRIES};
        let mut harness = Harness::new();
        let mut world = marker_world();
        for kind in [
            StatusEntryKind::MasterLevels,
            StatusEntryKind::MeritPoints,
            StatusEntryKind::JobPoints,
            StatusEntryKind::AlterEgoPoints,
        ] {
            let row = STATUS_ENTRIES.iter().position(|e| e.kind == kind).unwrap();
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Status);
            stack.current_mut().unwrap().cursor = row;
            harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(stack.current().unwrap().kind, MenuKind::Status, "{kind:?}");
            assert_eq!(stack.current().unwrap().cursor, row, "{kind:?}");
            assert_eq!(harness.status_page, StatusPageOpen::None, "{kind:?}");
        }
        assert!(harness.scene_state.local_toasts.is_empty(), "no chat line");
        assert!(harness._cmd_rx.try_recv().is_err(), "nothing is sent");
    }

    /// kuluu-next-rmo.1: root Config opens the observed category list, which
    /// wraps; original categories stay inert, Advanced opens the native
    /// settings page, and Escape walks back to root on Config.
    #[test]
    fn config_opens_the_observed_categories_and_advanced_holds_settings() {
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        let dynamic = kuluu_render::hud::menu::DynamicMenu::default();
        let config_row = (0..kuluu_render::hud::menu::entry_count(MenuKind::Root, &dynamic, false))
            .find(|&i| {
                kuluu_render::hud::menu::entry_label(MenuKind::Root, i, &dynamic) == "Config"
            })
            .unwrap();
        stack.current_mut().unwrap().cursor = config_row;
        let mut key = |harness: &mut Harness, stack: &mut MenuStack, k: Key, code: KeyCode| {
            harness.key(&k, code, stack, world.resource_mut::<MapMarkers>());
        };
        let top = |stack: &MenuStack| {
            let level = stack.current().unwrap();
            (level.kind, level.cursor)
        };
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(top(&stack), (MenuKind::ConfigCategories, 0));
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(
            top(&stack),
            (MenuKind::ConfigCategories, 0),
            "Gameplay is inert"
        );
        key(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
        assert_eq!(
            top(&stack),
            (MenuKind::ConfigCategories, 13),
            "Up wraps to Advanced"
        );
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(top(&stack).0, MenuKind::Config);
        key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(top(&stack), (MenuKind::ConfigCategories, 13));
        key(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
        assert_eq!(
            top(&stack),
            (MenuKind::ConfigCategories, 0),
            "Down wraps to Gameplay"
        );
        key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(top(&stack), (MenuKind::Root, config_row));
    }

    /// kuluu-next-awa (artifacts/awa-macros-20261030): Macros opens the
    /// shell, the book list pages and wraps, a book opens its inert Options,
    /// and Escape walks back one level at a time.
    #[test]
    fn macros_open_the_observed_book_shell_and_send_nothing() {
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 17;
        let mut key = |harness: &mut Harness, stack: &mut MenuStack, k: Key, code: KeyCode| {
            harness.key(&k, code, stack, world.resource_mut::<MapMarkers>());
        };
        let top = |stack: &MenuStack| {
            let level = stack.current().unwrap();
            (level.kind, level.cursor)
        };
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(top(&stack), (MenuKind::Macros, 0));
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(top(&stack), (MenuKind::MacroBooks { page: 0 }, 0));
        key(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
        assert_eq!(
            top(&stack),
            (MenuKind::MacroBooks { page: 0 }, 19),
            "Up wraps in the page"
        );
        key(
            &mut harness,
            &mut stack,
            Key::ArrowRight,
            KeyCode::ArrowRight,
        );
        assert_eq!(
            top(&stack),
            (MenuKind::MacroBooks { page: 1 }, 19),
            "Right keeps the row"
        );
        key(
            &mut harness,
            &mut stack,
            Key::ArrowRight,
            KeyCode::ArrowRight,
        );
        assert_eq!(
            top(&stack),
            (MenuKind::MacroBooks { page: 0 }, 19),
            "pages wrap"
        );
        key(&mut harness, &mut stack, Key::ArrowLeft, KeyCode::ArrowLeft);
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(top(&stack), (MenuKind::MacroBookOptions { book: 39 }, 0));
        key(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
        for _ in 1..5 {
            key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
            assert_eq!(
                top(&stack).0,
                MenuKind::MacroBookOptions { book: 39 },
                "inert"
            );
            key(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
        }
        assert_eq!(top(&stack).1, 0, "five options wrap");
        // Confirm opens the editor in place of Options (zdd8-macros 07, 09-20).
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(top(&stack), (MenuKind::MacroEditor { book: 39, set: 0 }, 0));
        key(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
        assert_eq!(
            top(&stack),
            (MenuKind::MacroEditor { book: 39, set: 9 }, 10)
        );
        key(&mut harness, &mut stack, Key::ArrowLeft, KeyCode::ArrowLeft);
        assert_eq!(
            top(&stack),
            (MenuKind::MacroEditor { book: 39, set: 9 }, 19)
        );
        key(&mut harness, &mut stack, Key::PageDown, KeyCode::PageDown);
        assert_eq!(
            top(&stack),
            (MenuKind::MacroEditor { book: 39, set: 9 }, 19)
        );
        // Enter opens the slot's edit window on Prev (frames 21-22).
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(
            top(&stack),
            (
                MenuKind::MacroEdit {
                    book: 39,
                    set: 9,
                    slot: 19
                },
                0
            )
        );
        stack.pop();
        assert!(harness._cmd_rx.try_recv().is_err(), "nothing is sent");
        key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(top(&stack), (MenuKind::MacroBooks { page: 1 }, 19));
        key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(top(&stack), (MenuKind::Macros, 0));
        key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
        assert_eq!(top(&stack), (MenuKind::Root, 17), "back on Macros");
    }

    /// Edit Equip. Set: ten pages wrap both ways; a set opens its Options.
    #[test]
    fn equip_sets_page_through_ten_pages_and_stay_inert() {
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Macros);
        stack.current_mut().unwrap().cursor = 1;
        let mut key = |harness: &mut Harness, stack: &mut MenuStack, k: Key, code: KeyCode| {
            harness.key(&k, code, stack, world.resource_mut::<MapMarkers>());
        };
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::EquipSets { page: 0 }
        );
        key(&mut harness, &mut stack, Key::ArrowLeft, KeyCode::ArrowLeft);
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::EquipSets { page: 9 }
        );
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::EquipSetOptions { set: 180 }
        );
        key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
        assert!(harness._cmd_rx.try_recv().is_err(), "Edit sends nothing");
    }

    /// kuluu-next-zdd.4: a category row opens its section; Escape returns to
    /// the categories with the cursor kept.
    #[test]
    fn key_item_category_opens_its_section() {
        use kuluu_render::hud::menu::{DynamicMenuAction, DynamicMenuRow};
        let mut harness = Harness::new();
        harness.dynamic.rows = ["Temporary Key Items", "Permanent Key Items"]
            .into_iter()
            .enumerate()
            .map(|(i, label)| DynamicMenuRow {
                label: label.into(),
                action: DynamicMenuAction::KeyItemCategory {
                    section: Some(i as u8),
                },
            })
            .collect();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::KeyItemCategories);
        stack.current_mut().unwrap().cursor = 1;
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::KeyItems { section: Some(1) }
        );
        harness.key(
            &Key::Escape,
            KeyCode::Escape,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::KeyItemCategories);
        assert_eq!(stack.current().unwrap().cursor, 1);
    }

    #[test]
    fn root_input_uses_selected_model_for_paging_and_enhanced_activation() {
        use kuluu_render::hud::command_menu::{
            CommandMenuModelPlugin, CommandMenuPlugins, CommandMenuProfile,
        };
        for profile in [CommandMenuProfile::Baseline, CommandMenuProfile::Enhanced] {
            let mut app = App::new();
            app.add_plugins(
                CommandMenuPlugins
                    .build()
                    .set(CommandMenuModelPlugin { profile }),
            );
            let mut harness = Harness::new();
            harness.dynamic = app
                .world()
                .resource::<kuluu_render::hud::menu::DynamicMenu>()
                .clone();
            let mut world = marker_world();
            let mut stack = MenuStack::root();
            stack.current_mut().unwrap().cursor = 8;
            harness.key(
                &Key::ArrowRight,
                KeyCode::ArrowRight,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(stack.current().unwrap().cursor, 20);
            assert_eq!(
                kuluu_render::hud::menu::entry_label(MenuKind::Root, 20, &harness.dynamic),
                "Current Time"
            );
            harness.key(
                &Key::ArrowLeft,
                KeyCode::ArrowLeft,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(stack.current().unwrap().cursor, 8);
            if profile == CommandMenuProfile::Enhanced {
                stack.push(MenuKind::ConfigCategories);
                stack.current_mut().unwrap().cursor = kuluu_render::hud::menu::entries_for(
                    MenuKind::ConfigCategories,
                    false,
                    &harness.dynamic,
                )
                .iter()
                .position(|label| *label == "Graphics")
                .unwrap();
                harness.key(
                    &Key::Enter,
                    KeyCode::Enter,
                    &mut stack,
                    world.resource_mut::<MapMarkers>(),
                );
                assert_eq!(stack.current().unwrap().kind, MenuKind::Graphics);
            } else {
                assert_eq!(
                    kuluu_render::hud::menu::entry_count(MenuKind::Root, &harness.dynamic, false),
                    24
                );
            }
            assert!(harness._cmd_rx.try_recv().is_err());
        }
    }

    #[test]
    fn disabled_root_entries_leave_menu_and_commands_unchanged() {
        use kuluu_render::hud::menu::{root_entries, root_entry_disabled};
        for (cursor, label) in root_entries().iter().enumerate() {
            if !root_entry_disabled(label) {
                continue;
            }
            let mut harness = Harness::new();
            let mut world = marker_world();
            let mut stack = MenuStack::root();
            stack.current_mut().unwrap().cursor = cursor;
            let result = harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert!(result.is_none(), "{label}");
            assert_eq!(stack.levels.len(), 1, "{label}");
            assert_eq!(stack.current().unwrap().cursor, cursor, "{label}");
            assert!(harness._cmd_rx.try_recv().is_err(), "{label}");
        }
    }

    /// Row 0 of Config is the "Interface" section header, so the cursor
    /// settles onto the first selectable row below it.
    #[test]
    fn config_keys_cycle_radar_and_open_controls_without_changing_bindings() {
        use kuluu_render::graphics_settings::config_rows;
        use kuluu_render::graphics_settings::{MenuAction, MenuRow};
        use kuluu_render::hud::menu::settle_cursor;
        use kuluu_render::MinimapRadar;
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Config);
        let minimap_slot = settle_cursor(MenuKind::Config, false, 0, true);
        stack.current_mut().unwrap().cursor = minimap_slot;
        for (key, code, expected) in [
            (Key::ArrowRight, KeyCode::ArrowRight, MinimapRadar::Enhanced),
            (Key::ArrowLeft, KeyCode::ArrowLeft, MinimapRadar::Vanilla),
            (Key::Enter, KeyCode::Enter, MinimapRadar::Enhanced),
        ] {
            harness.key(&key, code, &mut stack, world.resource_mut::<MapMarkers>());
            assert_eq!(harness.graphics.minimap_radar, expected);
            assert_eq!(stack.current().unwrap().cursor, minimap_slot);
            assert_eq!(stack.current().unwrap().kind, MenuKind::Config);
        }
        let controls_slot = config_rows()
            .iter()
            .position(|r| *r == MenuRow::Action(MenuAction::Controls))
            .expect("Controls row");
        stack.current_mut().unwrap().cursor = controls_slot;
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::Controls);
        assert_eq!(
            resolve_menu_entry(MenuKind::Controls, "Compact 1"),
            MenuDispatch::KeybindUpdate(KeybindUpdate::Preset(Preset::Compact1))
        );
    }

    #[test]
    fn the_gamepad_config_row_opens_nothing_and_prints_nothing() {
        assert_eq!(
            resolve_menu_entry(MenuKind::ConfigCategories, "Gamepad"),
            MenuDispatch::Inert
        );
    }

    /// kuluu-ce6z: the cursor is read from `stack.current()`, so writes must go
    /// to `current_mut()` too. With `active_pane = Pane::Left` on a depth-2
    /// stack, `active_level_mut()` resolves to the PARENT level and a NavDown
    /// computed from the top level's state would corrupt the parent's cursor.
    #[test]
    fn nav_down_writes_the_level_it_read_even_with_left_pane_active() {
        const PARENT_CURSOR_SENTINEL: usize = 3;
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Config);
        stack.levels[0].cursor = PARENT_CURSOR_SENTINEL;
        stack.active_pane = Pane::Left;

        let markers = world.resource_mut::<MapMarkers>();
        harness.key(&Key::ArrowDown, KeyCode::ArrowDown, &mut stack, markers);

        assert_eq!(stack.levels[1].cursor, 1, "top level cursor advances");
        assert_eq!(
            stack.levels[0].cursor, PARENT_CURSOR_SENTINEL,
            "parent level cursor is untouched"
        );
        assert_eq!(stack.active_pane, Pane::Left, "pane not altered by nav");
    }

    /// kuluu-df0x: navigating a non-Map menu must not flag MapMarkers changed
    /// (marker_store::sync_markers rewrites markers.json on is_changed).
    #[test]
    fn non_map_menu_key_does_not_flag_markers_changed() {
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();

        let markers = world.resource_mut::<MapMarkers>();
        harness.key(&Key::ArrowDown, KeyCode::ArrowDown, &mut stack, markers);

        assert!(
            !world.is_resource_changed::<MapMarkers>(),
            "menu navigation must not dirty MapMarkers"
        );
    }

    /// The clock is the only truth for the Force_18 row: activation freezes
    /// with a debug-row origin (taking over another owner's hold), deactivation
    /// thaws, and `VanaClock::debug_hold_active` alone drives the row.
    #[test]
    fn force_18_row_reads_and_writes_only_the_clock() {
        use kuluu_render::hud::menu::DEBUG_FORCE_18;
        use kuluu_render::vana_time::{ClockHoldOrigin, VanaClock};
        let mut hud_panels = kuluu_render::hud::HudPanels::default();
        let mut net_status = kuluu_render::hud::network_status::NetStatusVisible(false);
        let mut audio_mute = kuluu_render::audio::AudioMuteState::default();
        let mut scene_state = SceneState::default();
        let self_pos = kuluu_snapshot::Vec3::default();
        let mut clock = VanaClock::default();

        toggle_debug_panel(
            DEBUG_FORCE_18,
            &mut hud_panels,
            &mut net_status,
            &mut audio_mute,
            &mut clock,
            self_pos,
            &mut scene_state,
        );
        assert!(clock.is_frozen());
        assert_eq!(clock.hold_origin(), Some(ClockHoldOrigin::DebugRow));

        toggle_debug_panel(
            DEBUG_FORCE_18,
            &mut hud_panels,
            &mut net_status,
            &mut audio_mute,
            &mut clock,
            self_pos,
            &mut scene_state,
        );
        assert!(!clock.is_frozen());
        assert_eq!(clock.hold_origin(), None);

        // A foreign hold reads as off and is taken over; toggling then thaws.
        clock.freeze(ClockHoldOrigin::Cutscene);
        assert!(!clock.debug_hold_active());
        toggle_debug_panel(
            DEBUG_FORCE_18,
            &mut hud_panels,
            &mut net_status,
            &mut audio_mute,
            &mut clock,
            self_pos,
            &mut scene_state,
        );
        assert_eq!(clock.hold_origin(), Some(ClockHoldOrigin::DebugRow));
        toggle_debug_panel(
            DEBUG_FORCE_18,
            &mut hud_panels,
            &mut net_status,
            &mut audio_mute,
            &mut clock,
            self_pos,
            &mut scene_state,
        );
        assert!(!clock.is_frozen());
    }

    #[test]
    fn placing_a_marker_flags_markers_changed() {
        const ZONE: u16 = 231;
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        stack.take_absorb_open_minus();

        harness.scene_state.snapshot.zone_id = Some(ZONE);
        harness.map_state.mode = MapSubMode::Markers;
        harness.map_state.map_cursor = Some(bevy::math::Vec2::splat(0.5));
        harness.map_state.marker_entry = Some("Camp".into());
        harness.map_view.visible_aabb = Some(MinimapAabb {
            min: bevy::math::Vec2::new(-100.0, -100.0),
            max: bevy::math::Vec2::new(100.0, 100.0),
        });

        let markers = world.resource_mut::<MapMarkers>();
        harness.key(&Key::Enter, KeyCode::Enter, &mut stack, markers);

        assert!(
            world.is_resource_changed::<MapMarkers>(),
            "confirming a named marker must dirty MapMarkers so it persists"
        );
        let markers = world.resource::<MapMarkers>();
        assert_eq!(markers.for_zone(ZONE).len(), 1);
        assert_eq!(markers.for_zone(ZONE)[0].label, "Camp");
    }

    /// kuluu-u8p1: the Change Map list the key handler indexes and the one the
    /// panel draws must be the same list, and it must only offer floors the
    /// zone's DLL records describe -- POLUtils lists a third Windurst Waters map
    /// that the loader cannot resolve. Gated on a retail install (self-skips).
    #[test]
    fn change_map_confirm_selects_a_floor_the_dll_describes() {
        const WINDURST_WATERS: u16 = 238;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
            return;
        };

        let mut harness = Harness::new();
        harness.change_map_catalog = ChangeMapCatalog::from_dll(&dll);
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        stack.take_absorb_open_minus();

        harness.scene_state.snapshot.zone_id = Some(WINDURST_WATERS);
        harness.map_state.mode = MapSubMode::ChangeMap;

        for _ in 0..2 {
            let markers = world.resource_mut::<MapMarkers>();
            harness.key(&Key::ArrowDown, KeyCode::ArrowDown, &mut stack, markers);
        }
        let markers = world.resource_mut::<MapMarkers>();
        harness.key(&Key::Enter, KeyCode::Enter, &mut stack, markers);

        // POLUtils counts three Windurst Waters maps and the DLL two, so under
        // the old roster the third row was this zone's phantom third floor.
        let viewed = harness.map_state.viewed.expect("a row was confirmed");
        assert_ne!(viewed, (WINDURST_WATERS, 2));
        assert_eq!(
            viewed.1, 0,
            "past the zone's floors the list moves on to other zones at map 0"
        );
        assert!(
            !dll.zone_maps(viewed.0).is_empty(),
            "and that zone has a DLL record to preview"
        );
    }

    #[test]
    fn a_marker_label_takes_the_zoom_keys_as_text() {
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        stack.take_absorb_open_minus();
        harness.map_state.mode = MapSubMode::Markers;
        harness.map_state.marker_entry = Some("E-8".to_string());

        let markers = world.resource_mut::<MapMarkers>();
        harness.key(
            &Key::Character(",".into()),
            KeyCode::Comma,
            &mut stack,
            markers,
        );
        let markers = world.resource_mut::<MapMarkers>();
        harness.key(
            &Key::Character(".".into()),
            KeyCode::Period,
            &mut stack,
            markers,
        );
        assert_eq!(harness.map_state.marker_entry.as_deref(), Some("E-8,."));
    }
}

#[cfg(test)]
mod menu_dispatch_tests {
    use super::*;

    #[test]
    fn log_out_dispatches_reqlogout_with_toast() {
        use kuluu_render::hud::menu::ROOT_LOG_OUT;
        match resolve_menu_entry(MenuKind::Root, ROOT_LOG_OUT) {
            MenuDispatch::CommandWithToast { cmd, toast } => {
                assert_eq!(
                    cmd,
                    AgentCommand::ReqLogout {
                        kind: ReqLogoutKind::LogoutToggle,
                    }
                );
                assert!(
                    toast.to_lowercase().contains("log out"),
                    "toast should mention log out, got {toast:?}"
                );
            }
            other => panic!("expected CommandWithToast for Log Out, got {other:?}"),
        }
    }

    #[test]
    fn shut_down_dispatches_shutdown_reqlogout_with_toast() {
        use kuluu_render::hud::menu::ROOT_SHUT_DOWN;
        match resolve_menu_entry(MenuKind::Root, ROOT_SHUT_DOWN) {
            MenuDispatch::CommandWithToast { cmd, toast } => {
                assert_eq!(
                    cmd,
                    AgentCommand::ReqLogout {
                        kind: ReqLogoutKind::ShutdownToggle,
                    }
                );
                assert!(
                    toast.to_lowercase().contains("shut down"),
                    "toast should mention shut down, got {toast:?}"
                );
            }
            other => panic!("expected CommandWithToast for Shut Down, got {other:?}"),
        }
    }

    #[test]
    fn unwired_root_entries_stay_not_implemented() {
        assert_eq!(
            resolve_menu_entry(MenuKind::Root, "Trade"),
            MenuDispatch::NotImplemented("Trade".into()),
            "Trade should still be a stub"
        );
    }

    /// The right-pane preview (`menu::root_child_kind`) and the drill dispatch
    /// share one Root → submenu mapping; pin that they can't drift apart.
    #[test]
    fn root_drill_matches_preview_child_kind() {
        use kuluu_render::hud::menu::{self, ROOT_LOG_OUT, ROOT_SHUT_DOWN};
        for &label in menu::root_entries() {
            // Log Out / Shut Down fire commands, not a browsable submenu.
            if label == ROOT_LOG_OUT || label == ROOT_SHUT_DOWN {
                continue;
            }
            match (
                resolve_menu_entry(MenuKind::Root, label),
                menu::root_child_kind(label),
            ) {
                (MenuDispatch::OpenSubmenu(dispatched), Some(preview)) => {
                    assert_eq!(dispatched, preview, "{label} drill vs preview drift");
                }
                // A drill with no right-pane preview is only legal when it opens
                // a bespoke full-screen menu (e.g. Map), which renders its own
                // panes instead of the generic preview.
                (MenuDispatch::OpenSubmenu(dispatched), None) => {
                    assert!(
                        menu::renders_bespoke_screen(dispatched),
                        "{label}: preview-less drill into non-bespoke {dispatched:?}"
                    );
                }
                (MenuDispatch::NotImplemented(_), None) => {}
                (dispatch, preview) => {
                    panic!("{label}: dispatch {dispatch:?} disagrees with preview {preview:?}")
                }
            }
        }
    }

    #[test]
    fn current_time_toggles_widget_and_prints_both_time_lines() {
        use kuluu_render::hud::vana_clock::{
            VanaClockVisible, EARTH_TIME_LINE_PREFIX, VANA_TIME_LINE_PREFIX,
        };
        let clock = kuluu_render::vana_time::VanaClock::anchored_at_hour(12.0);
        let mut visible = VanaClockVisible::default();
        let mut scene_state = SceneState::default();

        activate_current_time(&clock, &mut visible, &mut scene_state);
        assert!(
            !visible.0,
            "default-visible widget hides on first activation"
        );
        let lines: Vec<&str> = scene_state
            .local_toasts
            .iter()
            .map(|l| l.text.as_str())
            .collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].starts_with(VANA_TIME_LINE_PREFIX), "{lines:?}");
        assert!(lines[1].starts_with(EARTH_TIME_LINE_PREFIX), "{lines:?}");

        activate_current_time(&clock, &mut visible, &mut scene_state);
        assert!(visible.0, "second activation shows the widget again");
    }

    #[test]
    fn current_time_never_reaches_resolve_wired() {
        // confirm_menu_at_cursor intercepts ROOT_CURRENT_TIME (a
        // resource-touching entry) before resolve_menu_entry; this pins the
        // fallback so a lost wiring degrades to a visible "not implemented"
        // chat line rather than silently dispatching something else.
        use kuluu_render::hud::menu::ROOT_CURRENT_TIME;
        assert_eq!(
            resolve_menu_entry(MenuKind::Root, ROOT_CURRENT_TIME),
            MenuDispatch::NotImplemented(ROOT_CURRENT_TIME.into()),
        );
    }

    /// Send-panel shape: choice 0 = recipient row (above the grid), choices
    /// 1..=8 = the 2x4 slot grid, choice 9 = Cancel (below the grid).
    fn send_panel_grid() -> kuluu_snapshot::DialogGrid {
        kuluu_snapshot::DialogGrid {
            cols: 4,
            rows: 2,
            cells: (0..8u32)
                .map(|i| kuluu_snapshot::DialogGridCell {
                    choice: Some(i + 1),
                    ..Default::default()
                })
                .collect(),
        }
    }

    #[test]
    fn grid_nav_walks_cells_spatially() {
        let g = send_panel_grid();
        // Right along the top row; clamped at the edge.
        assert_eq!(grid_nav_choice(&g, 9, 1, 1, 0), 2);
        assert_eq!(grid_nav_choice(&g, 9, 4, 1, 0), 4);
        // Down keeps the column; up returns.
        assert_eq!(grid_nav_choice(&g, 9, 2, 0, 1), 6);
        assert_eq!(grid_nav_choice(&g, 9, 6, 0, -1), 2);
    }

    #[test]
    fn grid_nav_bridges_flat_rows_above_and_below() {
        let g = send_panel_grid();
        // Up off the top row lands on the recipient row (choice 0)…
        assert_eq!(grid_nav_choice(&g, 9, 3, 0, -1), 0);
        // …and down from it re-enters the grid.
        assert_eq!(grid_nav_choice(&g, 9, 0, 0, 1), 1);
        // Down off the bottom row lands on Cancel (choice 9)…
        assert_eq!(grid_nav_choice(&g, 9, 7, 0, 1), 9);
        // …and up from Cancel re-enters the grid's bottom row.
        assert_eq!(grid_nav_choice(&g, 9, 9, 0, -1), 5);
        // Left/right on flat rows do nothing.
        assert_eq!(grid_nav_choice(&g, 9, 0, 1, 0), 0);
        assert_eq!(grid_nav_choice(&g, 9, 9, -1, 0), 9);
    }

    #[test]
    fn grid_nav_skips_inert_cells() {
        // Incoming-box shape: only slots 0 and 6 occupied, no flat rows
        // besides the trailing Cancel (choice 2).
        let mut g = send_panel_grid();
        for (i, cell) in g.cells.iter_mut().enumerate() {
            cell.choice = match i {
                0 => Some(0),
                6 => Some(1),
                _ => None,
            };
        }
        // Down from (0,0) reaches (2,1) — nearest selectable on the next row.
        assert_eq!(grid_nav_choice(&g, 2, 0, 0, 1), 1);
        // Right from (0,0) has no selectable neighbor on that row.
        assert_eq!(grid_nav_choice(&g, 2, 0, 1, 0), 0);
        // Down off the bottom row hits Cancel; up from Cancel returns.
        assert_eq!(grid_nav_choice(&g, 2, 1, 0, 1), 2);
        assert_eq!(grid_nav_choice(&g, 2, 2, 0, -1), 1);
    }

    #[test]
    fn every_menu_action_takes_the_sub_target_confirm() {
        use kuluu_render::hud::menu::DynamicMenuAction as A;
        use kuluu_render::input_mode::SubTargetAction as S;
        // Boost (39) and Mighty Strikes (16) are validTarget SELF and still prompt.
        assert_eq!(
            sub_target_action_for(A::JobAbility { ability_id: 39 }),
            Some(S::Ability(39))
        );
        assert_eq!(
            sub_target_action_for(A::JobAbility { ability_id: 16 }),
            Some(S::Ability(16))
        );
        assert_eq!(
            sub_target_action_for(A::JobAbility { ability_id: 35 }),
            Some(S::Ability(35))
        );
        assert_eq!(
            sub_target_action_for(A::CastSpell { spell_id: 1 }),
            Some(S::Spell(1))
        );
        assert_eq!(sub_target_action_for(A::Dismount), None);
    }
}

#[cfg(test)]
mod config_graphics_tests {
    use super::*;

    #[test]
    fn graphics_and_advanced_keep_distinct_config_routes() {
        assert_eq!(
            resolve_menu_entry(MenuKind::ConfigCategories, "Graphics"),
            MenuDispatch::OpenSubmenu(MenuKind::Graphics)
        );
        assert_eq!(
            resolve_menu_entry(
                MenuKind::ConfigCategories,
                kuluu_render::hud::menu::CONFIG_ADVANCED
            ),
            MenuDispatch::OpenSubmenu(MenuKind::Config)
        );
    }
}
