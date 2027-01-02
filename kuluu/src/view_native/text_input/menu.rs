use super::*;
use kuluu_render::hud::friend_list::FriendView;
use kuluu_render::input_mode::SessionExit;

#[derive(Debug, Clone, PartialEq)]
enum MenuDispatch {
    /// Log Out and Shut Down ask first; nothing starts until Yes.
    ConfirmSessionExit(SessionExit),

    OpenSubmenu(MenuKind),

    OpenMogHouse,

    NotImplemented(String),
}

fn resolve_menu_entry(kind: MenuKind, label: &str) -> MenuDispatch {
    use kuluu_render::hud::menu::{
        COMM_EMOTE_LIST, COMM_FRIEND_LIST, ROOT_LOG_OUT, ROOT_SHUT_DOWN,
    };
    match (kind, label) {
        (MenuKind::Communication, l) if l == COMM_FRIEND_LIST => {
            MenuDispatch::OpenSubmenu(MenuKind::FriendList)
        }
        (MenuKind::Communication, l) if l == COMM_EMOTE_LIST => {
            MenuDispatch::OpenSubmenu(MenuKind::EmoteList)
        }
        (MenuKind::Root, ROOT_LOG_OUT) => MenuDispatch::ConfirmSessionExit(SessionExit::LogOut),
        (MenuKind::Root, ROOT_SHUT_DOWN) => MenuDispatch::ConfirmSessionExit(SessionExit::ShutDown),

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

        // Macros shell: the lists open; book and set options
        // stay unavailable until editing and execution are specified.
        (MenuKind::Macros, "Edit Macro") => {
            MenuDispatch::OpenSubmenu(MenuKind::MacroBooks { page: 0 })
        }
        (MenuKind::Macros, "Edit Equip. Set") => {
            MenuDispatch::OpenSubmenu(MenuKind::EquipSets { page: 0 })
        }

        (MenuKind::Magic, _) => MenuDispatch::NotImplemented("Magic".into()),
        (MenuKind::Abilities, _) => MenuDispatch::NotImplemented("Abilities".into()),
        (MenuKind::Items, _) => MenuDispatch::NotImplemented("Items".into()),
        (MenuKind::Equipment, _) => MenuDispatch::NotImplemented("Equipment".into()),

        (_, other) => MenuDispatch::NotImplemented(other.to_string()),
    }
}

/// The answer to a session-exit prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionExitDecision {
    Confirmed(SessionExit),
    Cancelled,
}

/// Only the Yes row confirms; any other row cancels.
fn session_exit_decision(exit: SessionExit, label: &str) -> SessionExitDecision {
    if label == kuluu_render::hud::menu::DROP_CONFIRM_YES {
        SessionExitDecision::Confirmed(exit)
    } else {
        SessionExitDecision::Cancelled
    }
}

/// Applies the answer and closes the prompt. Either answer leaves the root
/// menu as it was; after Yes the server's countdown runs with it still open.
fn answer_session_exit(
    stack: &mut MenuStack,
    exit: SessionExit,
    label: &str,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
) {
    if let SessionExitDecision::Confirmed(exit) = session_exit_decision(exit, label) {
        submit_session_exit(exit, cmd_tx, scene_state);
    }
    stack.pop();
}

/// The main menu key ("-" or its numpad alternate) flips the Command menu's two
/// pages, keeping the row (reference: Items to View House and back). Single-list
/// submenus have no pages, and the Map screen handles "-" in its own path.
fn flip_root_page(
    stack: &mut MenuStack,
    kind: MenuKind,
    dynamic: &kuluu_render::hud::menu::DynamicMenu,
) {
    if let Some(level) = stack.current_mut().filter(|_| kind == MenuKind::Root) {
        level.cursor = dynamic.root_other_page_cursor(level.cursor);
    }
}

/// The arrow keys on a Currencies list, which pages by its drawn window.
/// Returns whether `key` was one of them.
fn currency_list_key(
    stack: &mut MenuStack,
    kind: MenuKind,
    bindings: &Bindings,
    key: &Key,
    total: usize,
) -> bool {
    if !matches!(kind, MenuKind::Currencies { .. }) {
        return false;
    }
    let rows = kuluu_render::hud::currencies::CURRENCY_VISIBLE_ROWS;
    if bindings.matches_logical(Action::NavLeft, key) {
        stack.page_currency_list(total, rows, false);
    } else if bindings.matches_logical(Action::NavRight, key) {
        stack.page_currency_list(total, rows, true);
    } else if bindings.matches_logical(Action::NavUp, key) {
        stack.step_currency_list(total, rows, false);
    } else if bindings.matches_logical(Action::NavDown, key) {
        stack.step_currency_list(total, rows, true);
    } else {
        return false;
    }
    true
}

/// One arrow on the Equipment grid. While an item waits for its slot, the cursor stays on the
/// slots that take it (docs/charts/ui-menus-equipment-window.md, "The two orders").
fn step_equipment_grid(
    stack: &mut MenuStack,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    (dx, dy): (i32, i32),
) {
    use kuluu_render::hud::equipment_screen::{grid_move, held_item_slots, step_among};
    let held = stack
        .equipment_pending_item
        .and_then(|choice| held_item_slots(snapshot, choice));
    let Some(level) = stack.current_mut() else {
        return;
    };
    let slot = level.cursor as u8;
    level.cursor = usize::from(match held {
        Some(slots) => step_among(&slots, slot, dx),
        None => grid_move(slot, dx, dy),
    });
}

/// Takes every arrow on the two-choice boxes the menu stack holds: Log out and Shut down ask in
/// the side-by-side `comyn` box, a job gesture's "Examine" in the stacked `evitem01` window.
fn move_question_box(stack: &mut MenuStack, bindings: &Bindings, key: &Key) -> bool {
    let Some(level) = stack.current_mut() else {
        return false;
    };
    let shape = match level.kind {
        MenuKind::SessionExitConfirm { .. } => ConfirmShape::SideBySide,
        MenuKind::KeyItemExamine { .. } => ConfirmShape::StackedToEnds,
        _ => return false,
    };
    if confirm_box::arrow(bindings, key).is_none() {
        return false;
    }
    level.cursor = shape.after_key(level.cursor, bindings, key);
    true
}

/// The one place the menu starts a logout or shutdown countdown.
fn submit_session_exit(
    exit: SessionExit,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
) {
    let kind = match exit {
        SessionExit::LogOut => ReqLogoutKind::LogoutOn,
        SessionExit::ShutDown => ReqLogoutKind::ShutdownOn,
    };
    if let Err(e) = cmd_tx.try_send(AgentCommand::ReqLogout { kind }) {
        push_system_chat_line(scene_state, format!("[menu] dispatch dropped: {e}"));
    }
}

/// Confirm the entry under the cursor. Use is listed for every item, and an
/// unusable or cooling-down one is refused silently: no sub-target cursor, no
/// chat line, the submenu stays put. The item drop confirm unwinds both the
/// confirm and the Item submenu back to the list on either answer. Unverified
/// lead: does the reference refuse the same way?
pub(super) fn confirm_menu_at_cursor(
    stack: &mut MenuStack,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    settings: &mut kuluu_render::SettingsEdit,
    hud_panels: &mut kuluu_render::hud::HudPanels,
    net_status: &mut kuluu_render::hud::network_status::NetStatusVisible,
    audio_mute: &mut kuluu_render::audio::AudioMuteState,
    vana_clock: &mut kuluu_render::vana_time::VanaClock,
    vana_clock_visible: &mut kuluu_render::hud::vana_clock::VanaClockVisible,
    host_clock: &kuluu_render::vana_time::HostClock,
    dynamic: &kuluu_render::hud::menu::DynamicMenu,
    target_id: Option<u32>,
    self_pos: kuluu_snapshot::Vec3,
    item_boundary: Option<&super::super::slash_commands::ItemSubmissionBoundary>,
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
        if handle_retail_plus_row(label, settings, scene_state) {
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

    if let MenuKind::SessionExitConfirm { exit } = kind {
        let label = kuluu_render::hud::menu::entry_label(kind, cursor, dynamic);
        answer_session_exit(stack, exit, label, cmd_tx, scene_state);
        return None;
    }

    if kind == MenuKind::Root && dynamic.root_entry_disabled_at(cursor) {
        return None;
    }

    if matches!(kind, MenuKind::Root)
        && kuluu_render::hud::menu::entry_label(kind, cursor, dynamic)
            == kuluu_render::hud::menu::ROOT_CURRENT_TIME
    {
        activate_current_time(vana_clock, host_clock, vana_clock_visible, scene_state);
        // Mirrors the Debug toggles: the menu stays open (provisional pending
        // retail capture, unverified; bead kuluu-y5hq retail_unknowns).
        return None;
    }

    if kuluu_render::hud::menu::is_dynamic(kind) {
        if let Some(action) = kuluu_render::hud::menu::entry_action(kind, cursor, dynamic) {
            use kuluu_render::hud::menu::DynamicMenuAction as A;
            if let A::TreasureSlot { slot, item_no } = action {
                stack.push(MenuKind::TreasureAction { slot, item_no });
                return None;
            }
            if let Some(sub_action) = sub_target_action_for(action) {
                // Retail's sub-target confirm step: the cursor always shows,
                // seeded on the current target when it passes the mask, else
                // self, else the nearest candidate (initial_candidate). Esc
                // restores this menu with its cursor intact.
                // The retail confirm step is unverified here.
                let return_to = InputMode::Menu(stack.clone());
                let mut next = open_sub_target(sub_action, target_id, scene_state, return_to);
                if let Some(InputMode::SubTarget(state)) = next.as_mut() {
                    state.item_origin = items_list_origin(stack, &scene_state.snapshot);
                }
                return next;
            }
            let moved = matches!(action, A::MoveItem { .. });
            let entities = scene_state.snapshot.entities.clone();
            dispatch_dynamic_menu_action(
                action,
                target_id,
                kuluu_snapshot::Vec3::default(),
                &entities,
                cmd_tx,
                scene_state,
                item_boundary,
            );
            // Item moves retain the bag; one-shot actions close it.
            return if moved {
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
    if let MenuKind::TreasureAction { slot, item_no } = kind {
        treasure_decision(slot, item_no, label, cmd_tx, scene_state);
        // Each decision, refused or sent, closes the decision window.
        stack.pop();
        return None;
    }
    // The Config plugins own the keys of the pages and lists this opens.
    if let Some(next) = dynamic.config_row_opens(kind, label) {
        stack.push(next);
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
        MenuDispatch::ConfirmSessionExit(exit) => {
            stack.push(MenuKind::SessionExitConfirm { exit });
            if let Some(level) = stack.current_mut() {
                level.cursor = kuluu_render::hud::session_exit_prompt::DEFAULT_CURSOR;
            }
            None
        }
        MenuDispatch::OpenSubmenu(submenu) => {
            // The Party rows depend on the role at the time the menu opens, and
            // a pending invitation opens its question instead.
            let submenu = match submenu {
                MenuKind::Party(_) => {
                    kuluu_render::hud::party_menu::party_row_menu(&scene_state.snapshot)
                }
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
        MenuDispatch::NotImplemented(label) => {
            kuluu_session::unimplemented::note(&label);
            None
        }
    }
}

fn activate_current_time(
    vana_clock: &kuluu_render::vana_time::VanaClock,
    host_clock: &kuluu_render::vana_time::HostClock,
    vana_clock_visible: &mut kuluu_render::hud::vana_clock::VanaClockVisible,
    scene_state: &mut SceneState,
) {
    use kuluu_render::hud::vana_clock::{current_time_chat_lines, CURRENT_TIME_LOG_MODE};
    vana_clock_visible.0 = !vana_clock_visible.0;
    // The reference prints both records in log mode 140, the same mode `/clock`
    // answers in; the chat filter treats them as system messages.
    for text in current_time_chat_lines(vana_clock, host_clock) {
        scene_state.push_local_toast(kuluu_snapshot::ChatLine {
            channel: kuluu_snapshot::ChatChannel::GameMessage {
                log_mode: Some(CURRENT_TIME_LOG_MODE),
            },
            text,
            ..Default::default()
        });
    }
}

/// Retail+ section rows (dev-only Debug menu). Returns true when the label is
/// one of them and it was handled here — the caller must not fall through to
/// `toggle_debug_panel`. The live toggles flip fields of the setting domains,
/// so `persist_graphics_on_change` writes graphics.json automatically. Mob HP
/// Under / Job Display only exist in enhanced builds (their rows are absent
/// from DEBUG_ENTRIES without their feature). The section-chrome rows
/// (separator + label) carry no state and answer with no banner. The DLSS
/// row reads N/A and its toggle is inert when this build can't run DLSS at
/// all (no dlss feature, or no RTX/Vulkan/DLLs), so the persisted gate does
/// not flip.
fn handle_retail_plus_row(
    label: &str,
    settings: &mut kuluu_render::SettingsEdit,
    scene_state: &mut SceneState,
) -> bool {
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
            if !settings.graphics.dlss_supported {
                push_system_chat_line(
                    scene_state,
                    format!("[menu] {label}: N/A (this build can't run DLSS)"),
                );
                true
            } else {
                settings.graphics.dlss_menu_enabled = !settings.graphics.dlss_menu_enabled;
                push_system_chat_line(
                    scene_state,
                    format!(
                        "[menu] {label}: {}",
                        if settings.graphics.dlss_menu_enabled {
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
            settings.hud.mob_hp_under = !settings.hud.mob_hp_under;
            push_system_chat_line(
                scene_state,
                format!(
                    "[menu] {label}: {}",
                    if settings.hud.mob_hp_under {
                        "on"
                    } else {
                        "off"
                    }
                ),
            );
            true
        }
        #[cfg(feature = "enhanced-ignore-knockback-self")]
        RETAIL_KNOCKBACK => {
            // [on] reports the feature live: knockback applied (the default).
            settings.feedback.ignore_knockback_self = !settings.feedback.ignore_knockback_self;
            push_system_chat_line(
                scene_state,
                format!(
                    "[menu] {label}: {}",
                    if settings.feedback.ignore_knockback_self {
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
        DEBUG_TARGET_CYCLE, DEBUG_WEATHER,
    };

    // Print Pos is a button, not a toggle: fire and return before the
    // on/off banner below. Prints self wire coords to the Debug chat.
    if label == DEBUG_PRINT_POS {
        push_debug_chat_line(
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

/// One key press on the open menu and what it is read against.
pub(super) struct MenuKeyPress<'a> {
    pub key: &'a Key,
    pub key_code: KeyCode,
    pub dynamic: &'a kuluu_render::hud::menu::DynamicMenu,
    pub current_target: Option<u32>,
    pub self_pos: kuluu_snapshot::Vec3,
}

/// Routes a menu key: the Emote List takes its own keys first, and every other
/// key takes the generic menu path. Returns the mode to switch to, if any.
pub(super) fn dispatch_menu_key(
    pressed: MenuKeyPress,
    bindings: &mut Bindings,
    stack: &mut MenuStack,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    slash_writers: &mut SlashWriters,
) -> Option<InputMode> {
    let emote_key = super::emote_list::EmoteKey {
        key: pressed.key,
        bindings,
        dynamic: pressed.dynamic,
        scene_state,
        current_target: pressed.current_target,
    };
    if let Some(next) =
        super::emote_list::handle_emote_list_key(emote_key, stack, cmd_tx, slash_writers)
    {
        return next;
    }
    handle_menu_key(
        pressed.key,
        pressed.key_code,
        bindings,
        stack,
        scene_state,
        cmd_tx,
        &mut slash_writers.settings.edit(),
        &mut slash_writers.hud_panels,
        &mut slash_writers.net_status_visible,
        &mut slash_writers.audio_mute,
        &mut slash_writers.vana_clock,
        &mut slash_writers.vana_clock_visible,
        &slash_writers.host_clock,
        &mut slash_writers.item_screen_container,
        pressed.dynamic,
        pressed.current_target,
        pressed.self_pos,
        &mut slash_writers.map_screen_state,
        slash_writers.map_markers.reborrow(),
        &slash_writers.map_view,
        &slash_writers.change_map_catalog,
        slash_writers.widescan_input.is_some(),
        slash_writers.map_keys.as_deref().copied(),
        slash_writers.item_submission.as_deref(),
    )
}

/// Lists whose cursor stays on the first and last row. Every other menu read here wraps
/// (docs/charts/ui-menus-cursor-ends.md).
fn stops_at_ends(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::Blacklist | MenuKind::FriendView(FriendView::ToList | FriendView::Messages)
    )
}

/// The row one Up or Down leads to on a plain list of `count` rows.
fn row_step(kind: MenuKind, cursor: usize, count: usize, down: bool) -> usize {
    let last = count.saturating_sub(1);
    match (down, stops_at_ends(kind)) {
        (true, true) => (cursor + 1).min(last),
        (true, false) if cursor >= last => 0,
        (true, false) => cursor + 1,
        (false, true) => cursor.saturating_sub(1),
        (false, false) => cursor.checked_sub(1).unwrap_or(last),
    }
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
    settings: &mut kuluu_render::SettingsEdit,
    hud_panels: &mut kuluu_render::hud::HudPanels,
    net_status: &mut kuluu_render::hud::network_status::NetStatusVisible,
    audio_mute: &mut kuluu_render::audio::AudioMuteState,
    vana_clock: &mut kuluu_render::vana_time::VanaClock,
    vana_clock_visible: &mut kuluu_render::hud::vana_clock::VanaClockVisible,
    host_clock: &kuluu_render::vana_time::HostClock,
    item_bag: &mut kuluu_render::hud::item_screen::ItemScreenContainer,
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
    widescan_input: bool,
    map_keys: Option<MapScreenKeys>,
    item_boundary: Option<&super::super::slash_commands::ItemSubmissionBoundary>,
) -> Option<InputMode> {
    let top_kind = stack.current()?.kind;
    let dlss_supported = settings.graphics.dlss_supported;

    // The very key that opened this menu (Action::OpenMenu on "-", handled by the
    // input system chained just before this one) also arrives here on the same
    // frame; absorb it once so it doesn't immediately flip Root to page 2
    // (kuluu-bi1s.2). Clear the one-shot flag on the first menu key regardless.
    let menu_key =
        key_code == KeyCode::Minus || bindings.matches_keycode(Action::OpenMenu, key_code);
    if stack.take_absorb_open_minus() && menu_key {
        return None;
    }

    // PartyMenuInputPlugin owns the keys while the member picker or the
    // member list is open, and PlayerSearchUiPlugin while the Search area
    // list or results window is; without them they stay inert.
    if stack.party_window_open() || stack.search_flow_open() {
        return None;
    }

    // The Map screen is a bespoke full-screen surface (full-screen map + a
    // top-right command submenu drilling into Markers/Wide Scan/Change Map),
    // with its own submode navigation, so it intercepts before generic routing.
    if top_kind == MenuKind::Map {
        if let Some(MapScreenKeys(handle_map_key)) = map_keys {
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
                widescan_input,
            );
        }
        // Without the Map input owner only Cancel acts, so the screen can close.
        if !bindings.matches_logical(Action::NavCancel, key) {
            return None;
        }
    }
    let (kind, cursor) = {
        let level = stack.current()?;
        (level.kind, level.cursor)
    };
    let entry_count = kuluu_render::hud::menu::entry_count(kind, dynamic, dlss_supported);

    // Menu context (not text input), so reading the raw keycode is correct.
    if menu_key {
        flip_root_page(stack, kind, dynamic);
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

    // MacroEditingPlugin moves the editor grid cursor and opens slots. Other
    // keys stay inert there, except Escape, which takes the generic pop.
    if matches!(kind, MenuKind::MacroEditor { .. })
        && !bindings.matches_logical(Action::NavCancel, key)
    {
        return None;
    }

    // Macro books and equipment sets: Left/Right turn the page, keep the row,
    // and wrap; Up/Down wrap inside the page below.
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
            settings.camera.step_leash(dir);
            return None;
        }
    }

    // The Equipment screen is a 2D retail icon grid: arrows move between grid
    // cells (cursor stays an internal slot index), not down a linear list.
    // The retail grid navigation is unverified.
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
            step_equipment_grid(stack, &scene_state.snapshot, (dx, dy));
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

    if currency_list_key(stack, kind, bindings, key, entry_count) {
        return None;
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
            let rows = dynamic.page_rows(kind);
            let level = stack.current_mut()?;
            level.cursor =
                kuluu_render::hud::menu::page_cursor(level.cursor, entry_count, rows, forward);
            return None;
        }
    }

    if move_question_box(stack, bindings, key) {
        return None;
    }

    if bindings.matches_logical(Action::NavUp, key) {
        if kind.is_equipment_items() && cursor == 0 {
            return None;
        }
        let level = stack.current_mut()?;
        let up = row_step(kind, cursor, entry_count, false);
        level.cursor = kuluu_render::hud::menu::settle_cursor(kind, dlss_supported, up, false);
        return None;
    }
    if bindings.matches_logical(Action::NavDown, key) {
        let level = stack.current_mut()?;
        let down = row_step(kind, cursor, entry_count, true);
        level.cursor = kuluu_render::hud::menu::settle_cursor(kind, dlss_supported, down, true);
        return None;
    }
    if bindings.matches_logical(Action::NavConfirm, key) {
        let next = confirm_menu_at_cursor(
            stack,
            scene_state,
            cmd_tx,
            settings,
            hud_panels,
            net_status,
            audio_mute,
            vana_clock,
            vana_clock_visible,
            host_clock,
            dynamic,
            target_id,
            self_pos,
            item_boundary,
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
        // Cancel pops one level; from Root it closes back to the world.
        return if !stack.pop() {
            Some(InputMode::World)
        } else {
            None
        };
    }
    None
}

/// Prints a refused lot's reason in the log mode the reference uses for it.
fn push_lot_refusal(scene_state: &mut SceneState, refusal: kuluu_render::hud::menu::LotRefusal) {
    let text = refusal.text().to_string();
    match refusal.log_mode() {
        Some(log_mode) => scene_state.push_local_toast(kuluu_snapshot::ChatLine {
            channel: kuluu_snapshot::ChatChannel::GameMessage {
                log_mode: Some(log_mode),
            },
            text,
            ..Default::default()
        }),
        None => push_system_chat_line(scene_state, text),
    }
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
                push_lot_refusal(scene_state, refusal);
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

/// The Items list under a Use row, without its item submenus. The usable
/// list of the target menu has its own observed return and gets no origin.
pub(super) fn items_list_origin(
    stack: &MenuStack,
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> Option<Box<kuluu_render::input_mode::ItemListOrigin>> {
    let mut list = stack.clone();
    while list
        .current()
        .is_some_and(|level| kuluu_render::hud::item_screen::is_item_submenu(level.kind))
        && list.pop()
    {}
    if list.current()?.kind != MenuKind::Items {
        return None;
    }
    kuluu_render::input_mode::ItemListOrigin::new(list, snapshot)
}

#[cfg(test)]
mod menu_key_tests;

#[cfg(test)]
mod menu_dispatch_tests {
    use super::*;

    #[test]
    fn log_out_and_shut_down_open_their_own_prompt_without_a_command() {
        use kuluu_render::hud::menu::{ROOT_LOG_OUT, ROOT_SHUT_DOWN};
        assert_eq!(
            resolve_menu_entry(MenuKind::Root, ROOT_LOG_OUT),
            MenuDispatch::ConfirmSessionExit(SessionExit::LogOut)
        );
        assert_eq!(
            resolve_menu_entry(MenuKind::Root, ROOT_SHUT_DOWN),
            MenuDispatch::ConfirmSessionExit(SessionExit::ShutDown)
        );
    }

    #[test]
    fn only_the_yes_row_confirms_an_exit() {
        for exit in [SessionExit::LogOut, SessionExit::ShutDown] {
            assert_eq!(
                session_exit_decision(exit, "Yes"),
                SessionExitDecision::Confirmed(exit)
            );
            assert_eq!(
                session_exit_decision(exit, "No"),
                SessionExitDecision::Cancelled
            );
        }
    }

    #[test]
    fn confirmed_exits_send_the_arming_request_of_their_own_kind() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut scene = SceneState::default();
        for (exit, kind) in [
            (SessionExit::LogOut, ReqLogoutKind::LogoutOn),
            (SessionExit::ShutDown, ReqLogoutKind::ShutdownOn),
        ] {
            submit_session_exit(exit, &tx, &mut scene);
            assert_eq!(rx.try_recv().unwrap(), AgentCommand::ReqLogout { kind });
        }
    }

    fn root_with_prompt(exit: SessionExit) -> MenuStack {
        let mut stack = MenuStack::default();
        stack.push(MenuKind::Root);
        stack.current_mut().unwrap().cursor = 22;
        assert!(matches!(
            resolve_menu_entry(MenuKind::Root, "Log Out"),
            MenuDispatch::ConfirmSessionExit(_)
        ));
        stack.push(MenuKind::SessionExitConfirm { exit });
        stack.current_mut().unwrap().cursor =
            kuluu_render::hud::session_exit_prompt::DEFAULT_CURSOR;
        stack
    }

    #[test]
    fn the_default_row_is_no_and_answers_nothing() {
        for exit in [SessionExit::LogOut, SessionExit::ShutDown] {
            let (tx, mut rx) = tokio::sync::mpsc::channel(4);
            let mut scene = SceneState::default();
            let mut stack = root_with_prompt(exit);
            let dynamic = kuluu_render::hud::menu::DynamicMenu::default();
            let level = stack.current().unwrap();
            let label = kuluu_render::hud::menu::entry_label(level.kind, level.cursor, &dynamic);
            assert_eq!(label, "No");
            answer_session_exit(&mut stack, exit, label, &tx, &mut scene);
            assert!(rx.try_recv().is_err(), "No must not send a request");
            assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
            assert_eq!(stack.current().unwrap().cursor, 22);
        }
    }

    #[test]
    fn only_the_player_lists_stop_at_their_ends() {
        for kind in [
            MenuKind::Blacklist,
            MenuKind::FriendView(FriendView::ToList),
            MenuKind::FriendView(FriendView::Messages),
        ] {
            assert!(stops_at_ends(kind), "{kind:?}");
        }
        for kind in [
            MenuKind::BlacklistOptions,
            MenuKind::FriendList,
            MenuKind::Root,
        ] {
            assert!(!stops_at_ends(kind), "{kind:?}");
        }
        let step = |kind, cursor, down| row_step(kind, cursor, 3, down);
        assert_eq!(step(MenuKind::Blacklist, 0, false), 0);
        assert_eq!(step(MenuKind::Blacklist, 1, true), 2);
        assert_eq!(step(MenuKind::Blacklist, 2, true), 2);
        assert_eq!(step(MenuKind::FriendList, 0, false), 2);
        assert_eq!(step(MenuKind::FriendList, 2, true), 0);
    }

    #[test]
    fn a_menu_question_moves_along_its_box_only() {
        let bindings = Bindings::default();
        let mut stack = root_with_prompt(SessionExit::LogOut);
        let rows = |stack: &mut MenuStack, keys: &[Key]| {
            keys.iter()
                .map(|key| {
                    assert!(move_question_box(stack, &bindings, key));
                    stack.current().unwrap().cursor
                })
                .collect::<Vec<_>>()
        };
        let keys = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowLeft];
        assert_eq!(rows(&mut stack, &keys), [1, 1, 0, 1]);

        stack.push(MenuKind::KeyItemExamine { id: 9 });
        let keys = [
            Key::ArrowUp,
            Key::ArrowLeft,
            Key::ArrowDown,
            Key::ArrowDown,
            Key::ArrowRight,
            Key::ArrowUp,
        ];
        assert_eq!(rows(&mut stack, &keys), [0, 0, 1, 1, 1, 0]);
    }

    #[test]
    fn yes_sends_one_request_and_returns_to_the_unchanged_root() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut scene = SceneState::default();
        let mut stack = root_with_prompt(SessionExit::ShutDown);
        answer_session_exit(&mut stack, SessionExit::ShutDown, "Yes", &tx, &mut scene);
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::ReqLogout {
                kind: ReqLogoutKind::ShutdownOn
            }
        );
        assert!(rx.try_recv().is_err());
        assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
        assert_eq!(stack.current().unwrap().cursor, 22);
    }

    #[test]
    fn unwired_root_entries_stay_not_implemented() {
        assert_eq!(
            resolve_menu_entry(MenuKind::Root, "Trade"),
            MenuDispatch::NotImplemented("Trade".into()),
            "Trade should still be a stub"
        );
    }

    /// Confirming a Root row Kuluu has not built shows the player nothing in
    /// chat, and the diagnostics log names the row once.
    #[test]
    fn an_unbuilt_root_row_prints_no_status_text_and_is_logged_once() {
        let trade = kuluu_render::hud::menu::root_entries()
            .iter()
            .position(|label| *label == "Trade")
            .expect("Trade is a Root row");
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut scene = SceneState::default();
        let mut stack = MenuStack::default();
        stack.push(MenuKind::Root);
        stack.current_mut().unwrap().cursor = trade;
        let mut app = App::new();
        app.add_plugins(kuluu_render::client_settings::ClientSettingsPlugin);
        let mut state =
            bevy::ecs::system::SystemState::<kuluu_render::SettingsWriter>::new(app.world_mut());
        let mut confirm = |stack: &mut MenuStack, scene: &mut SceneState| {
            confirm_menu_at_cursor(
                stack,
                scene,
                &tx,
                &mut state.get_mut(app.world_mut()).unwrap().edit(),
                &mut kuluu_render::hud::HudPanels::default(),
                &mut kuluu_render::hud::network_status::NetStatusVisible::default(),
                &mut kuluu_render::audio::AudioMuteState::default(),
                &mut kuluu_render::vana_time::VanaClock::anchored_at_hour(12.0),
                &mut kuluu_render::hud::vana_clock::VanaClockVisible::default(),
                &kuluu_render::vana_time::HostClock::pinned(1_800_000_000),
                &kuluu_render::hud::menu::DynamicMenu::default(),
                None,
                kuluu_snapshot::Vec3::default(),
                None,
            )
        };
        assert!(confirm(&mut stack, &mut scene).is_none());
        assert_eq!(scene.local_toasts_pushed, 0);
        assert!(scene.local_toasts.is_empty());
        assert!(rx.try_recv().is_err());
        assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
        assert!(
            !kuluu_session::unimplemented::note("Trade"),
            "the first confirm already logged the row"
        );
        assert!(confirm(&mut stack, &mut scene).is_none());
        assert!(scene.local_toasts.is_empty());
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
            VanaClockVisible, CURRENT_TIME_LOG_MODE, EARTH_TIME_LINE_PREFIX, VANA_TIME_LINE_PREFIX,
        };
        let clock = kuluu_render::vana_time::VanaClock::anchored_at_hour(12.0);
        let host = kuluu_render::vana_time::HostClock::pinned(1_800_000_000);
        let mut visible = VanaClockVisible::default();
        let mut scene_state = SceneState::default();

        activate_current_time(&clock, &host, &mut visible, &mut scene_state);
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
        for toast in &scene_state.local_toasts {
            assert_eq!(
                toast.channel,
                kuluu_snapshot::ChatChannel::GameMessage {
                    log_mode: Some(CURRENT_TIME_LOG_MODE)
                }
            );
        }

        activate_current_time(&clock, &host, &mut visible, &mut scene_state);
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
    #[test]
    fn a_full_bag_refuses_the_lot_in_the_refusal_log_mode() {
        use kuluu_render::hud::menu::TREASURE_CAST_LOT;
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut scene = SceneState::default();
        scene
            .snapshot
            .containers
            .push(kuluu_snapshot::ContainerView {
                id: ffxi_proto::map::container::LOC_INVENTORY,
                capacity: 0,
                ..Default::default()
            });
        scene
            .snapshot
            .treasure_pool
            .push(kuluu_snapshot::TreasurePoolSlot {
                slot: 0,
                item_id: 12448,
                ..Default::default()
            });

        treasure_decision(0, 12448, TREASURE_CAST_LOT, &tx, &mut scene);

        assert!(rx.try_recv().is_err(), "a refused lot sends nothing");
        let lines: Vec<_> = scene
            .local_toasts
            .iter()
            .map(|l| (l.text.as_str(), l.channel))
            .collect();
        assert_eq!(
            lines,
            [(
                "You cannot cast lots. Your inventory is full.",
                kuluu_snapshot::ChatChannel::GameMessage {
                    log_mode: Some(123)
                }
            )]
        );
    }
}
