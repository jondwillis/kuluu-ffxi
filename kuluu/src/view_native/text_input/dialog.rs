use super::*;

use crate::view_native::client_options::ClientOptions;
use crate::view_native::command_feedback::CommandFeedbackEmitted;

use kuluu_render::audio::{SfxEvent, SystemSfxTable};
use kuluu_render::hud::dialog::{DialogChoiceActivated, DialogPresentationSet};
use kuluu_render::hud::event_item_help::{row_item, EventItemHelpPage};
use kuluu_render::mog_house_exit_hold::{release_mog_house_exit_hold, MogHouseExitHold};
use kuluu_render::mog_layout_view::LayoutControl;
use kuluu_render::zone_doors::MogHouseExitChosen;

use super::inventory_menu::is_card_page_key;
use super::view_house::{MoogleStorageOpen, MoogleStorageRequest};

mod area_picker;

/// Owns NPC dialogue and event-frame input (kuluu-next-7m8.4): mode
/// reconciliation with the session's dialog frame, per-menu cursor memory,
/// key and pointer answers, the cutscene input lock, Auto-Enter CS, and
/// logout cleanup. It also adds `WindowLockPlugin` and `QueryConfirmPlugin`. The
/// session keeps the event VM and packet state; the HUD
/// keeps presentation. Without this plugin the client never enters
/// `InputMode::Dialog`, and locked cutscene frames get no manual answers.
pub struct DialogUiPlugin;

impl Plugin for DialogUiPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::dispatch_target_change_system, AppPhase};
        app.add_plugins((
            super::WindowLockPlugin,
            super::query_confirm::QueryConfirmPlugin,
        ))
        .init_resource::<DialogCursors>()
        .init_resource::<MoogleStorageRequest>()
        .init_resource::<kuluu_render::hud::command_menu::MogHouseMenuAvailable>()
        .add_message::<DialogChoiceActivated>()
        .add_message::<CommandFeedbackEmitted>()
        // The centred panel draws the mode and cursor of this frame.
        .configure_sets(Update, DialogPresentationSet.after(dialog_mode_sync_system))
        .add_systems(
            Update,
            (
                cursor_sync_systems().before(super::bazaar_mode_sync_system),
                // After the shared dispatcher, which ignores Dialog mode and the
                // cutscene lock: a key that answers the frame must not reach
                // world or menu handling in the same frame. Before the chat
                // editor: the Enter that closes a line over a choice menu must
                // not also answer it.
                (dialog_input_system, super::auto_enter_cs_system)
                    .chain()
                    .after(super::text_input_system)
                    .before(super::chat::ChatInputDispatchSet)
                    .before(super::mouse_nav_dispatch_system),
                dialog_mouse_system
                    .after(super::mouse_nav_dispatch_system)
                    .before(dispatch_target_change_system),
            )
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            OnExit(AppPhase::InGame),
            (release_dialog_input, release_mog_house_exit_hold),
        );
    }
}

/// Reconciles the dialog mode and its cursor with the snapshot.
///
/// It runs before the event map preview, which reads that cursor. Otherwise a
/// new menu is previewed for one frame at the previous menu's cursor row.
pub(crate) fn cursor_sync_systems(
) -> bevy::ecs::schedule::ScheduleConfigs<bevy::ecs::system::ScheduleSystem> {
    (event_start_closes_menus_system, dialog_mode_sync_system)
        .chain()
        .after(kuluu_render::chase_camera_system)
        .before(kuluu_render::hud::event_map_preview::EventMapPreviewSet)
}

/// Selects the one presentation owner of event frames for `profile`.
///
/// Baseline adds the chat-log and selection-window presentation, which takes
/// message and plain selection frames from the centred panel. Enhanced adds
/// nothing, so the centred panel presents every frame. Baseline also adds the
/// Mog House root menu owner, which takes that one frame. All read the cursor
/// that [`dialog_mode_sync_system`] reconciles, so the baseline systems run
/// after it.
pub fn add_event_dialog_presentation(
    app: &mut App,
    profile: kuluu_render::hud::command_menu::CommandMenuProfile,
) {
    use kuluu_render::hud::command_menu::CommandMenuProfile;
    use kuluu_render::hud::event_query::{BaselineEventDialogPlugin, EventDialogPresentationSet};
    if profile != CommandMenuProfile::Baseline {
        return;
    }
    use kuluu_render::hud::mog_house_menu::{
        MogHouseMenuPresentationPlugin, MogHouseMenuPresentationSet,
    };
    app.add_plugins((
        BaselineEventDialogPlugin::new(OnEnter(crate::view_native::AppPhase::InGame)),
        MogHouseMenuPresentationPlugin::new(OnEnter(crate::view_native::AppPhase::InGame)),
    ))
    .configure_sets(
        Update,
        (
            EventDialogPresentationSet.after(dialog_mode_sync_system),
            MogHouseMenuPresentationSet.after(dialog_mode_sync_system),
        ),
    );
}

/// The cutscene input lock: while a VM-driven event frame is up, retail's
/// DEFCAMERA has taken the camera and disabled menu drawing
/// (research/XiEvents/OpCodes/0x0046.md), so every key belongs to the frame.
/// Partial contract: docs/reference-citation-events-dialog-contracts.json.
pub(crate) fn cutscene_input_locked(
    cutscene_mode: &kuluu_render::cutscene::CutsceneMode,
    scene_state: &SceneState,
) -> bool {
    cutscene_mode.active && scene_state.snapshot.dialog.is_some()
}

/// Whether the event dialogue frame lets the chat keys open a line over it.
///
/// A waiting message page and a choice menu both accept the chat keys
/// (`docs/event-chat-over-message-observations-20261219.json`;
/// `docs/interaction-pairs-residuals-survey-67d9-p24-20261205.json` G5). A
/// text-entry page owns its typing, and a Mog House frame keeps its own keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventChatPolicy {
    Allowed,
    Blocked,
}

/// Reads the chat policy of the event frame under `cursor`.
pub(crate) fn event_chat_policy(
    dialog: Option<&kuluu_snapshot::DialogState>,
    cursor: &DialogCursor,
) -> EventChatPolicy {
    let frame_allows = dialog.is_some_and(|dialog| !dialog.text_entry);
    if frame_allows && cursor.mog_house_origin.is_none() {
        EventChatPolicy::Allowed
    } else {
        EventChatPolicy::Blocked
    }
}

/// The chat keys open the line over an allowed event frame, which stays on
/// screen with its cursor row. `/` starts the line with the slash its key
/// would have typed.
pub(crate) fn open_chat_over_event(
    mode: &mut InputMode,
    scene_state: &SceneState,
    ev: &KeyboardInput,
    bindings: &Bindings,
) -> bool {
    let InputMode::Dialog(cursor) = &*mode else {
        return false;
    };
    if event_chat_policy(scene_state.snapshot.dialog.as_ref(), cursor) != EventChatPolicy::Allowed {
        return false;
    }
    let mut buffer = if bindings.matches_logical(Action::OpenChat, &ev.logical_key) {
        ChatBuffer::empty()
    } else if bindings.matches_keycode(Action::OpenChatCommand, ev.key_code) {
        ChatBuffer::with_prefix("/")
    } else {
        return false;
    };
    buffer.dialog_return = Some(Box::new(cursor.clone()));
    *mode = InputMode::Chat(buffer);
    true
}

/// An event start closes a menu the player opened. The reference closed the
/// map, the Commands menu and the Items window when an event began, and did
/// not restore them after it (kuluu-next-yxn4.35). The frame then takes
/// `InputMode::Dialog` through [`dialog_mode_sync_system`]. A map that the
/// event itself opened stays open.
fn event_start_closes_menus_system(
    events: Res<kuluu_render::EventLog>,
    map_state: Res<kuluu_render::hud::map_screen::MapScreenState>,
    mut seen: Local<u64>,
    mut mode: ResMut<InputMode>,
    memory: Option<ResMut<super::commands_row_memory::CommandsRowMemory>>,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let started = ((*seen).max(first_global)..total).any(|global| {
        matches!(
            events.recent[(global - first_global) as usize],
            kuluu_snapshot::ViewerEvent::CutsceneStarted { .. }
        )
    });
    *seen = total;
    if started && matches!(*mode, InputMode::Menu(_)) && !map_state.event_view {
        if let Some(mut memory) = memory {
            memory.store_forced_close(&mode);
        }
        *mode = InputMode::World;
    }
}

/// The cursor of a locked event frame answered outside `InputMode::Dialog`,
/// such as one over an event-opened map. It opens on the frame's authored
/// default row and keeps its row until another frame replaces it.
#[derive(Default)]
pub(crate) struct LockedFrameCursor {
    frame: Option<u64>,
    cursor: DialogCursor,
}

impl LockedFrameCursor {
    fn reconcile(&mut self, dialog: Option<&kuluu_snapshot::DialogState>) -> &mut DialogCursor {
        let frame = dialog.map(frame_id);
        if frame != self.frame {
            self.frame = frame;
            let first_row = dialog.and_then(default_grid_choice).unwrap_or_default();
            self.cursor = DialogCursor {
                cursor: dialog.and_then(|d| d.default_choice).unwrap_or(first_row),
                ..Default::default()
            };
        }
        &mut self.cursor
    }
}

/// The Delivery Box screen takes the input mode from the chooser. This keeps
/// the chooser's Commands parent until the session draws the chooser again.
#[derive(Default)]
pub struct ParkedMogHouseOrigin {
    on_chooser: bool,
    origin: Option<kuluu_render::input_mode::MogHouseMenuOrigin>,
}

pub fn dialog_mode_sync_system(
    mut parked: Local<ParkedMogHouseOrigin>,
    state: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    mut cursors: ResMut<DialogCursors>,
) {
    let dialog = state.snapshot.dialog.as_ref();
    if let InputMode::Dialog(cursor) = &mut *mode {
        if let Some(origin) = &mut cursor.mog_house_origin {
            if origin.self_char_id != state.snapshot.self_char_id
                || origin.zone_generation != state.snapshot.zone_generation
                || !state.snapshot.self_in_mog_house()
            {
                cursors.closed(cursor.cursor);
                *mode = InputMode::World;
                return;
            }
            if dialog.is_none() {
                if origin.opened {
                    if parked.on_chooser {
                        parked.origin = Some(origin.clone());
                    }
                    let parent = origin.parent.clone();
                    cursors.closed(cursor.cursor);
                    *mode = InputMode::Menu(*parent);
                }
                return;
            }
            origin.opened = true;
        }
    }
    let on_chooser = dialog.is_some_and(|dialog| dialog.is_delivery_chooser());
    if dialog.is_some() {
        parked.on_chooser = on_chooser;
    }
    match (&*mode, dialog.is_some()) {
        (InputMode::World, true) => {
            let mog_house_origin = parked.origin.take().filter(|origin| {
                on_chooser
                    && origin.self_char_id == state.snapshot.self_char_id
                    && origin.zone_generation == state.snapshot.zone_generation
            });
            *mode = InputMode::Dialog(DialogCursor {
                mog_house_origin,
                ..Default::default()
            });
        }
        (InputMode::Dialog(c), false) => {
            cursors.closed(c.cursor);
            *mode = InputMode::World;
        }
        _ => {}
    }
    let InputMode::Dialog(cursor) = &mut *mode else {
        return;
    };
    let first_row = dialog.and_then(default_grid_choice).unwrap_or_default();
    // A list window opens on its header row each time
    // (docs/linkshell-concierge-pick-paired-observation-implement-084c-w294-20261225.json).
    let authored = dialog.and_then(|d| {
        if d.concierge_list {
            Some(0)
        } else {
            d.default_choice
        }
    });
    if let Some(row) = cursors.switch(dialog.map(frame_id), cursor.cursor, first_row, authored) {
        cursor.cursor = row;
    }
}

/// Routes keys to the dialog handler in Dialog mode and, under the cutscene
/// input lock, in any mode: Enter advances the event even with the map open
/// in Menu(Map) mode, and ESC respects cancel_armed instead of closing
/// whatever window is up. Keys after the one that hands input elsewhere are
/// dropped for that frame. In World mode during an event with no frame shown,
/// a cancel input press goes to the session; see [`is_event_cancel_key`].
pub(crate) fn dialog_input_system(
    mut events: KeyEventStreams,
    mut mode: ResMut<InputMode>,
    mut lock_cursor: Local<LockedFrameCursor>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    bindings: Res<Bindings>,
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut moogle_storage: Option<ResMut<MoogleStorageRequest>>,
    pad_pressed: Option<Res<crate::view_native::gamepad_input::PadPressed>>,
    mut layout: Option<ResMut<kuluu_render::mog_layout::MogLayoutCursor>>,
    layout_view: Option<Res<kuluu_render::mog_layout_view::MogLayoutView>>,
    mut cues: DialogCues,
    exit_hold: Option<Res<MogHouseExitHold>>,
    mut area_window: area_picker::AreaWindow,
    mut help_page: Option<ResMut<EventItemHelpPage>>,
    options: Option<Res<ClientOptions>>,
) {
    // The door menu stays drawn into the exit fade and takes no input, so one
    // confirm sends one exit request.
    if exit_hold.is_some_and(|hold| hold.holds_player()) {
        events.keyboard.clear();
        events.pad.clear();
        return;
    }
    let mut unowned = MoogleStorageRequest::default();
    let event_without_frame = matches!(*mode, InputMode::World)
        && cutscene_mode.active
        && scene_state.snapshot.dialog.is_none();
    let mut cancel_input = event_without_frame
        && pad_pressed
            .as_deref()
            .is_some_and(|pad| pad.cancel_just_pressed());
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    for ev in events.keyboard.read().chain(pad_synth.iter()) {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if scene_state.snapshot.fish_ranking.is_some()
            && !matches!(*mode, InputMode::Chat(_))
            && ranking_window_key(ev, events.held.as_deref(), &bindings, &mut cancel_input)
        {
            continue;
        }
        let locked = cutscene_input_locked(&cutscene_mode, &scene_state);
        let cursor = match &mut *mode {
            InputMode::Chat(_) => continue,
            InputMode::Dialog(cursor) => cursor,
            _ if locked => lock_cursor.reconcile(scene_state.snapshot.dialog.as_ref()),
            _ => {
                cancel_input |= event_without_frame
                    && is_event_cancel_key(ev, events.held.as_deref(), &bindings);
                continue;
            }
        };
        if ev.repeat && repeat_is_ignored(&ev.logical_key, &bindings, &scene_state) {
            continue;
        }
        let on_item_row = choice_list(scene_state.snapshot.dialog.as_ref())
            .is_some_and(|dialog| row_item(dialog, cursor.cursor as usize).is_some());
        if on_item_row && is_card_page_key(ev, events.held.as_deref(), &bindings) {
            if let Some(page) = help_page.as_deref_mut() {
                page.request_turn();
            }
            continue;
        }
        if let Some(layout) = layout.as_deref_mut() {
            if layout_turn_key(
                ev,
                ctrl_or_alt_held(events.held.as_deref()),
                &scene_state,
                layout,
            ) {
                continue;
            }
            let view = layout_view.as_deref().copied().unwrap_or_default();
            let before = layout_spot(layout);
            if layout_placing_key(
                &ev.logical_key,
                ctrl_or_alt_held(events.held.as_deref()),
                &bindings,
                &scene_state,
                layout,
                view,
                options
                    .as_deref()
                    .map_or_else(Default::default, ClientOptions::layout_control),
                &cmd_tx.0,
            ) {
                if let Some(cue) = layout_cue(
                    &scene_state,
                    before != layout_spot(layout),
                    bindings.matches_logical(Action::NavConfirm, &ev.logical_key),
                    layout.target().is_some(),
                ) {
                    cues.play(cue);
                }
                continue;
            }
        }
        if is_window_key(&bindings, ev, events.held.as_deref())
            && mannequin_window_key(scene_state.snapshot.dialog.as_ref())
        {
            if !ev.repeat {
                let cursor = cursor.cursor;
                let _ = cmd_tx
                    .0
                    .try_send(AgentCommand::SwitchMannequinPane { cursor });
                cues.play(|t| t.ui_window_switch);
            }
            continue;
        }
        match area_picker::area_picker_key(
            ev,
            events.held.as_deref(),
            &bindings,
            cursor,
            &scene_state.snapshot,
            &mut area_window,
            &cmd_tx.0,
        ) {
            area_picker::AreaKey::Ignored => {}
            area_picker::AreaKey::Used => continue,
            area_picker::AreaKey::Switched => {
                cues.play(|t| t.ui_window_switch);
                continue;
            }
            area_picker::AreaKey::Moved => {
                cues.play(|t| t.ui_menu_move);
                continue;
            }
            area_picker::AreaKey::Confirmed => {
                cues.play(|t| t.ui_menu_confirm);
                continue;
            }
            area_picker::AreaKey::Cancelled => {
                cues.play(|t| t.ui_menu_cancel);
                continue;
            }
        }
        let row_before = cursor.cursor;
        let filter_row_before = cursor.list.filter_cursor;
        let list = sounding_rows(scene_state.snapshot.dialog.as_ref()).cloned();
        let answer = event_answer_cue(
            scene_state.snapshot.dialog.as_ref(),
            bindings.matches_logical(Action::NavConfirm, &ev.logical_key),
            bindings.matches_logical(Action::NavCancel, &ev.logical_key),
        );
        let listing = scene_state
            .snapshot
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.concierge_list && !dialog.text_entry);
        let next = handle_dialog_key(
            &ev.logical_key,
            &bindings,
            cursor,
            &mut scene_state,
            &cmd_tx.0,
            moogle_storage.as_deref_mut().unwrap_or(&mut unowned),
        );
        if let Some(cue) = answer {
            cues.play(cue);
        }
        if listing {
            if let Some(cue) = list_window_cue(
                cursor.cursor != row_before || cursor.list.filter_cursor != filter_row_before,
                bindings.matches_logical(Action::NavConfirm, &ev.logical_key),
                bindings.matches_logical(Action::NavCancel, &ev.logical_key),
            ) {
                cues.play(cue);
            }
        }
        if let Some(list) = &list {
            if cursor.cursor != row_before {
                cues.play(|t| t.ui_menu_move);
            } else if bindings.matches_logical(Action::NavConfirm, &ev.logical_key) {
                let last = (list.choices.len() as u32).saturating_sub(1);
                cues.confirmed(Some(list), cursor.cursor.min(last));
            }
        }
        if let Some(next) = next {
            *mode = next;
        }
    }
    warn_unowned_storage_request(&unowned);
    if cancel_input {
        let _ = cmd_tx.0.try_send(AgentCommand::EventCancelInput);
    }
}

/// Keys while the Fish Ranking list is up. Cancel closes the list; confirm and
/// the arrows do not reach the event behind it. Returns whether the list took
/// the key.
fn ranking_window_key(
    ev: &KeyboardInput,
    held: Option<&ButtonInput<KeyCode>>,
    bindings: &Bindings,
    cancel_input: &mut bool,
) -> bool {
    if is_event_cancel_key(ev, held, bindings) {
        *cancel_input = true;
        return true;
    }
    [
        Action::NavCancel,
        Action::NavConfirm,
        Action::NavUp,
        Action::NavDown,
        Action::NavLeft,
        Action::NavRight,
    ]
    .into_iter()
    .any(|action| bindings.matches_logical(action, &ev.logical_key))
}

/// Numpad minus without Ctrl or Alt, while a furnishing is placed or
/// rearranged, lowers its rotation by one quarter turn, once per press. No
/// default key raises it
/// (docs/mog-house-layout-rotate-observations-implement-ae58-w60-20270102.json).
/// Returns whether the key was taken here.
fn layout_turn_key(
    ev: &KeyboardInput,
    ctrl_or_alt: bool,
    scene_state: &SceneState,
    layout: &mut kuluu_render::mog_layout::MogLayoutCursor,
) -> bool {
    let placing = scene_state
        .snapshot
        .dialog
        .as_ref()
        .and_then(|dialog| dialog.mog_house_menu_level())
        == Some(kuluu_snapshot::MogHouseMenuLevel::LayoutPlacing);
    if !placing || ctrl_or_alt || ev.key_code != KeyCode::NumpadSubtract {
        return false;
    }
    if !ev.repeat {
        layout.turn(-1);
    }
    true
}

/// Keys of the Mog House Layout placement grid and of the view with no menu
/// (docs/mog-layout-reference-observations-20261216.json). On the grid an arrow
/// moves the furnishing one cell: Right is east and Up is north. Enter places
/// it unless the cell is blocked, and then does nothing. In the view with no
/// menu an arrow moves the object cursor the way it points on the screen in
/// `view`, and Enter opens that furnishing's menu. Other keys, Escape among
/// them, go to the dialog handler. An arrow with Ctrl or Alt held moves nothing
/// while placing
/// (docs/shared-server-leftovers-paired-observations-survey-b64a-w36-20261227.json).
/// Returns whether the key was taken here.
fn layout_placing_key(
    key: &Key,
    ctrl_or_alt: bool,
    bindings: &Bindings,
    scene_state: &SceneState,
    layout: &mut kuluu_render::mog_layout::MogLayoutCursor,
    view: kuluu_render::mog_layout_view::MogLayoutView,
    control: LayoutControl,
    cmd_tx: &Sender<AgentCommand>,
) -> bool {
    let level = scene_state
        .snapshot
        .dialog
        .as_ref()
        .and_then(|dialog| dialog.mog_house_menu_level());
    let selecting = match level {
        Some(kuluu_snapshot::MogHouseMenuLevel::LayoutPlacing) => false,
        Some(kuluu_snapshot::MogHouseMenuLevel::LayoutPlace) => true,
        _ => return false,
    };
    let step = [
        (Action::NavUp, (0, 1)),
        (Action::NavDown, (0, -1)),
        (Action::NavLeft, (-1, 0)),
        (Action::NavRight, (1, 0)),
    ]
    .into_iter()
    .find(|(action, _)| bindings.matches_logical(*action, key));
    if let Some((_, (columns, rows))) = step {
        if selecting {
            let (east, north) = view.mode.screen_arrow(columns, rows);
            layout.step_object(east, north);
        } else if !ctrl_or_alt {
            let (east, north) = view.placement_arrow(control, columns, rows);
            layout.step(east, north);
        }
        return true;
    }
    if !bindings.matches_logical(Action::NavConfirm, key) {
        return false;
    }
    if selecting {
        let Some((container, slot)) = layout.selected() else {
            return false;
        };
        let carrying = layout.carries(container, slot);
        let _ = cmd_tx.try_send(AgentCommand::SelectFurniture {
            container,
            slot,
            carrying,
        });
        return true;
    }
    if let Some(cell) = layout.target() {
        layout.confirmed = layout.edit.map(|edit| (edit.container, edit.slot));
        let _ = cmd_tx.try_send(AgentCommand::PlaceFurniture {
            column: cell.column,
            row: cell.row,
            rotation: cell.rotation,
            level: layout.level(),
            riders: layout.rider_ids(),
        });
    }
    true
}

/// Whether a key press is the keyboard event cancel input, logical binding 15.
///
/// That binding is a fresh Escape press with neither Ctrl nor Alt held. Shift is
/// not checked. Layout remaps and the binding setters keep Escape. It differs
/// from window cancel, which also accepts Ctrl+Escape. Its second slot, N with
/// Ctrl or Alt held, is shared with window cancel through the logical chords.
/// Spec: `docs/event-cancel-input-implement-0013-w43-20261212.json`.
fn is_event_cancel_key(
    ev: &KeyboardInput,
    held: Option<&ButtonInput<KeyCode>>,
    bindings: &Bindings,
) -> bool {
    if ev.repeat {
        return false;
    }
    let Some(held) = held else {
        return ev.key_code == KeyCode::Escape;
    };
    (ev.key_code == KeyCode::Escape && !ctrl_or_alt_held(Some(held)))
        || bindings.logical_chord_action(ev.key_code, held) == Some(Action::NavCancel)
}

fn ctrl_or_alt_held(held: Option<&ButtonInput<KeyCode>>) -> bool {
    held.is_some_and(|held| {
        held.any_pressed([
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
        ])
    })
}

/// The sound and door outputs of the choice list's inputs. Both are absent
/// without their owning plugins.
#[derive(SystemParam)]
pub(crate) struct DialogCues<'w> {
    table: Option<Res<'w, SystemSfxTable>>,
    sfx: Option<ResMut<'w, Messages<SfxEvent>>>,
    exits: Option<ResMut<'w, Messages<MogHouseExitChosen>>>,
}

impl DialogCues<'_> {
    fn play(&mut self, pick: fn(&SystemSfxTable) -> Option<u32>) {
        let (Some(sfx), Some(se_id)) = (
            self.sfx.as_deref_mut(),
            self.table.as_deref().and_then(pick),
        ) else {
            return;
        };
        sfx.write(SfxEvent::new(se_id));
    }

    /// The row `choice` of `dialog` was confirmed.
    fn confirmed(&mut self, dialog: Option<&kuluu_snapshot::DialogState>, choice: u32) {
        let Some(rows) = sounding_rows(dialog) else {
            return;
        };
        if refuses_held_item(rows, choice) || refuses_floor_change(rows, choice) {
            self.play(|table| table.ui_menu_confirm);
        }
        self.play(row_confirm_cue(rows, choice));
        if dialog.is_some_and(|d| leaves_through_mog_house_door(d, choice)) {
            if let Some(exits) = self.exits.as_deref_mut() {
                exits.write(MogHouseExitChosen);
            }
        }
    }
}

type CuePick = fn(&SystemSfxTable) -> Option<u32>;

/// The cue of a key that answers an event frame, apart from the row cues of a choice list.
///
/// A confirm turns a message page that waits for a key; a timed page turns by itself and is
/// silent. A cancel sounds while the event allows it. While the event refuses it, a choice list
/// plays the error cue and a message page is silent
/// (docs/charts/audio-system-sound-triggers.md).
fn event_answer_cue(
    dialog: Option<&kuluu_snapshot::DialogState>,
    confirm: bool,
    cancel: bool,
) -> Option<CuePick> {
    let dialog = dialog.filter(|d| !d.text_entry && !d.concierge_list && !silent_grid(d))?;
    let rows = !dialog.choices.is_empty();
    if confirm {
        let waits =
            !rows && dialog.auto_advance.is_none() && dialog.mog_house_menu_level().is_none();
        return waits.then_some(|table| table.event_page);
    }
    if !cancel {
        return None;
    }
    if dialog.cancel_armed {
        return Some(|table| table.ui_menu_cancel);
    }
    rows.then_some(|table| table.ui_menu_error)
}

/// The cue of a key in an event's list window or its filter box. A confirm sounds on the header
/// row too, and a cancel while the event refuses it
/// (docs/charts/ui-menus-window-key-panes.md, "Filter box of an event list").
fn list_window_cue(moved: bool, confirm: bool, cancel: bool) -> Option<CuePick> {
    if confirm {
        Some(|table| table.ui_menu_confirm)
    } else if cancel {
        Some(|table| table.ui_menu_cancel)
    } else {
        moved.then_some(|table| table.ui_menu_move)
    }
}

/// What a placement arrow moves: the footprint's cell or the wall slot.
fn layout_spot(
    layout: &kuluu_render::mog_layout::MogLayoutCursor,
) -> (Option<kuluu_render::mog_layout::Footprint>, Option<u8>) {
    (layout.footprint, layout.wall.as_ref().map(|wall| wall.slot))
}

/// The cue of a key that the Layout grid or the view with no menu took. `fits` tells whether
/// Enter had a free cell. The view sounds for each arrow, also when the cursor finds no other
/// furnishing (docs/charts/audio-system-sound-triggers.md).
fn layout_cue(scene_state: &SceneState, moved: bool, confirm: bool, fits: bool) -> Option<CuePick> {
    let level = scene_state
        .snapshot
        .dialog
        .as_ref()
        .and_then(|dialog| dialog.mog_house_menu_level());
    match level {
        Some(kuluu_snapshot::MogHouseMenuLevel::LayoutPlacing) => {}
        Some(kuluu_snapshot::MogHouseMenuLevel::LayoutPlace) => {
            return Some(if confirm {
                |table| table.ui_menu_confirm
            } else {
                |table| table.ui_menu_move
            });
        }
        _ => return None,
    }
    if confirm {
        return Some(if fits {
            |table| table.layout_place
        } else {
            |table| table.ui_menu_error
        });
    }
    moved.then_some(|table| table.layout_step)
}

/// Whether the window key moves the keys to the other pane of a mannequin's Equip window. It does
/// nothing in the list of one slot and while an item waits
/// (docs/charts/mog-house-mannequin-equip.md, "The two orders").
fn mannequin_window_key(dialog: Option<&kuluu_snapshot::DialogState>) -> bool {
    use kuluu_snapshot::MogHouseMenuLevel::{MannequinEquip, MannequinList};
    matches!(
        dialog.and_then(|dialog| dialog.mog_house_menu_level()),
        Some(MannequinEquip | MannequinList)
    )
}

/// Whether `choice` is a slot that does not take the item waiting for it. The confirm cue plays
/// before the error cue then.
fn refuses_held_item(dialog: &kuluu_snapshot::DialogState, choice: u32) -> bool {
    dialog.mog_house_menu_level() == Some(kuluu_snapshot::MogHouseMenuLevel::MannequinPlace)
        && dialog.refuses_choice(choice as usize)
}

/// Whether `choice` is the dim "Change floors." of the Mog House door. The confirm cue plays
/// before the error cue then (docs/charts/slash-commands-mog-house-words.md, "The exit list").
fn refuses_floor_change(dialog: &kuluu_snapshot::DialogState, choice: u32) -> bool {
    use kuluu_session::local_menu::{CHANGE_FLOORS_ROW, MH_DOOR_NAME};
    let row = choice as usize;
    dialog.npc_name.as_deref() == Some(MH_DOOR_NAME)
        && dialog
            .choices
            .get(row)
            .is_some_and(|label| label == CHANGE_FLOORS_ROW)
        && dialog.choice_unavailable(row)
}

/// Whether `dialog` draws a grid that cues none of its keys. The job grid and
/// the mannequin's slot grid cue them as a row list does.
fn silent_grid(dialog: &kuluu_snapshot::DialogState) -> bool {
    use kuluu_snapshot::MogHouseMenuLevel::{JobGrid, MannequinEquip, MannequinPlace};
    dialog.grid.is_some()
        && !matches!(
            dialog.mog_house_menu_level(),
            Some(JobGrid | MannequinEquip | MannequinPlace)
        )
}

/// `dialog` when it draws a list of choice rows. The grid, text entry and
/// concierge windows are other widgets.
fn choice_list(
    dialog: Option<&kuluu_snapshot::DialogState>,
) -> Option<&kuluu_snapshot::DialogState> {
    dialog
        .filter(|d| !d.text_entry && !d.concierge_list && d.grid.is_none() && !d.choices.is_empty())
}

/// `dialog` when its rows play the menu cues: a choice list, or a grid that is not [`silent_grid`].
fn sounding_rows(
    dialog: Option<&kuluu_snapshot::DialogState>,
) -> Option<&kuluu_snapshot::DialogState> {
    choice_list(dialog).or_else(|| dialog.filter(|d| d.grid.is_some() && !silent_grid(d)))
}

/// The cue of a confirm on row `choice`. A dim row of a Mog House menu plays the error cue. The
/// job menus have a dim mark of their own: a job that is not unlocked and the locked Support Job.
/// No changes of the Remodel list plays the cancel cue
/// (docs/charts/slash-commands-mog-house-words.md).
fn row_confirm_cue(dialog: &kuluu_snapshot::DialogState, choice: u32) -> CuePick {
    use kuluu_snapshot::{MogHouseMenuLevel, JOB_RUN_DIM};
    let row = choice as usize;
    let keeps_style = dialog.mog_house_menu_level() == Some(MogHouseMenuLevel::RemodelStyles)
        && dialog
            .choices
            .get(row)
            .is_some_and(|label| label == kuluu_session::local_menu::NO_CHANGES_ROW);
    if keeps_style {
        return |table| table.ui_menu_cancel;
    }
    let dim = match dialog.mog_house_menu_level() {
        Some(MogHouseMenuLevel::JobGrid) => dialog
            .choices
            .get(row)
            .is_some_and(|cell| cell == kuluu_session::local_menu::LOCKED_JOB_CELL),
        Some(MogHouseMenuLevel::JobType) => dialog
            .choice_colors
            .get(row)
            .is_some_and(|runs| runs.iter().any(|run| run.code == JOB_RUN_DIM)),
        _ => dialog.refuses_choice(row) || refuses_floor_change(dialog, choice),
    };
    if dim {
        |table| table.ui_menu_error
    } else {
        |table| table.ui_menu_confirm
    }
}

/// Whether `choice` leaves through the Mog House door to the entry town or to
/// the other floor. Only an owner's list was observed, so a visitor's rows,
/// which have no home row, do not count.
fn leaves_through_mog_house_door(dialog: &kuluu_snapshot::DialogState, choice: u32) -> bool {
    use kuluu_session::local_menu::{CHANGE_FLOORS_ROW, HOME_ROW, MH_DOOR_NAME};
    let row = dialog.choices.get(choice as usize).map(String::as_str);
    dialog.npc_name.as_deref() == Some(MH_DOOR_NAME)
        && dialog.choices.iter().any(|c| c == HOME_ROW)
        && matches!(row, Some(HOME_ROW | CHANGE_FLOORS_ROW))
        && !refuses_floor_change(dialog, choice)
}

/// Whether a key-repeat event is dropped before it reaches a choice frame.
///
/// The reference confirms and cancels an event window on a fresh press only.
/// A held key repeats cursor moves, not answers.
/// A text-entry frame keeps its own key handling, so repeats still type there.
/// Spec: `docs/event-cancel-input-implement-0013-w43-20261212.json`, `window_cancel_input`.
fn repeat_is_ignored(key: &Key, bindings: &Bindings, scene_state: &SceneState) -> bool {
    let text_entry = scene_state
        .snapshot
        .dialog
        .as_ref()
        .is_some_and(|d| d.text_entry);
    !text_entry
        && (bindings.matches_logical(Action::NavConfirm, key)
            || bindings.matches_logical(Action::NavCancel, key))
}

/// The Storage row closed the Mog Menu, but no plugin draws the Moogle's
/// Storage list in this composition.
fn warn_unowned_storage_request(request: &MoogleStorageRequest) {
    if request.0.is_some() {
        tracing::warn!("moogle storage: no Storage list owner for the Mog Menu row");
    }
}

/// A click on a dialog choice moves the cursor there and confirms it, the
/// same as pressing Enter on that row.
pub(crate) fn dialog_mouse_system(
    mut clicks: MessageReader<DialogChoiceActivated>,
    mut mode: ResMut<InputMode>,
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut moogle_storage: Option<ResMut<MoogleStorageRequest>>,
    mut cues: DialogCues,
    exit_hold: Option<Res<MogHouseExitHold>>,
) {
    if exit_hold.is_some_and(|hold| hold.holds_player()) {
        clicks.clear();
        return;
    }
    for ev in clicks.read() {
        let InputMode::Dialog(cursor) = &mut *mode else {
            continue;
        };
        // Text-entry frames have no clickable choices; typing owns the frame.
        if scene_state
            .snapshot
            .dialog
            .as_ref()
            .is_some_and(|d| d.text_entry)
        {
            continue;
        }
        cursor.cursor = ev.choice;
        cues.confirmed(scene_state.snapshot.dialog.as_ref(), ev.choice);
        if confirm_dialog_choice(ev.choice, &mut scene_state, &cmd_tx.0) {
            let open = MoogleStorageOpen {
                origin: cursor.mog_house_origin.clone(),
            };
            match moogle_storage.as_deref_mut() {
                Some(request) => request.0 = Some(open),
                None => warn_unowned_storage_request(&MoogleStorageRequest(Some(open))),
            }
        }
    }
}

/// A frame open at logout does not keep input; its row is remembered as on
/// any other close.
fn release_dialog_input(mut mode: ResMut<InputMode>, mut cursors: ResMut<DialogCursors>) {
    if let InputMode::Dialog(c) = &*mode {
        cursors.closed(c.cursor);
        *mode = InputMode::World;
    }
}

#[cfg(test)]
mod plugin_tests {
    use super::*;
    use crate::view_native::AppPhase;
    use kuluu_snapshot::{ConciergeListingRow, DialogState};

    fn app(with_plugin: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(InputMode::World)
            .init_resource::<Time>()
            .add_message::<DialogChoiceActivated>();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        if with_plugin {
            app.add_plugins(DialogUiPlugin);
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        (app, cmd_rx)
    }

    #[test]
    fn menu_profile_selects_the_event_presentation_owner() {
        use kuluu_render::hud::command_menu::CommandMenuProfile;
        use kuluu_render::hud::dialog::CentredDialogScope;
        use kuluu_render::hud::event_query::EventQueryWindow;
        for (profile, scope, windows) in [
            (
                CommandMenuProfile::Baseline,
                Some(CentredDialogScope::UnobservedKinds),
                1,
            ),
            (CommandMenuProfile::Enhanced, None, 0),
        ] {
            let (mut app, _commands) = app(true);
            // The event windows build their item icons in the image store.
            app.init_resource::<Assets<Image>>();
            add_event_dialog_presentation(&mut app, profile);
            // Re-enter the game so the selected owner spawns its window.
            for phase in [AppPhase::Launcher, AppPhase::InGame] {
                app.world_mut()
                    .resource_mut::<NextState<AppPhase>>()
                    .set(phase);
                app.update();
            }
            assert_eq!(
                app.world().get_resource::<CentredDialogScope>().copied(),
                scope,
                "{profile:?}: scope left to the centred panel"
            );
            let world = app.world_mut();
            assert_eq!(
                world.query::<&EventQueryWindow>().iter(world).count(),
                windows,
                "{profile:?}: selection windows"
            );
            // Either owner leaves dialog input with the dialog input plugin.
            open_frame(&mut app);
            app.update();
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::Dialog(_)
            ));
        }
    }

    /// Enter on the Mog Menu's Storage row asks for the Moogle's Storage
    /// list and leaves the mode to its owner; the other rows do not.
    #[test]
    fn the_mog_menu_storage_row_requests_the_moogle_storage_list() {
        for (row, held, requested) in [(0, false, true), (1, false, false), (0, true, false)] {
            let (mut app, _commands) = app(true);
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .moogle_menu_held = held;
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
                npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
                prompt: Some(kuluu_snapshot::MOG_MENU_ROOT_PROMPT.into()),
                choices: vec!["Storage".into(), "Delivery Box".into()],
                ..Default::default()
            });
            app.update();
            let InputMode::Dialog(cursor) = &mut *app.world_mut().resource_mut::<InputMode>()
            else {
                panic!("the frame takes input");
            };
            cursor.cursor = row;
            press(&mut app, Key::Enter);
            assert!(matches!(mode(&app), InputMode::Dialog(_)), "row {row}");
            assert_eq!(
                app.world().resource::<MoogleStorageRequest>().0.is_some(),
                requested,
                "row {row}, held {held}"
            );
        }
    }

    /// Enter on the Mog Menu's Gardening row answers the menu only where the
    /// Gardening plugin is composed.
    #[test]
    fn the_mog_menu_gardening_row_does_nothing_without_its_plugin() {
        use kuluu_render::mog_house::GardeningPlugin;
        for composed in [false, true] {
            let (mut app, mut commands) = app(true);
            if composed {
                app.add_plugins(GardeningPlugin);
            }
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
                npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
                prompt: Some(kuluu_snapshot::MOG_MENU_ROOT_PROMPT.into()),
                choices: vec![kuluu_session::local_menu::GARDENING_ROW.into()],
                ..Default::default()
            });
            app.update();
            sent(&mut commands);
            press(&mut app, Key::Enter);
            let answered = sent(&mut commands)
                .iter()
                .any(|c| matches!(c, AgentCommand::EndEventChoice { .. }));
            assert_eq!(answered, composed);
            assert!(matches!(mode(&app), InputMode::Dialog(_)));
        }
    }

    fn open_frame(app: &mut App) {
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            npc_id: 17,
            prompt: Some("Choose".into()),
            choices: vec!["Yes".into(), "No".into()],
            ..Default::default()
        });
        app.update();
    }

    fn press(app: &mut App, key: Key) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: bevy::input::keyboard::KeyCode::Enter,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        app.update();
    }

    /// Enter on the Mog House door's rows: a row move asks for the cursor cue,
    /// a confirm for the confirm cue, and leaving also runs the door.
    #[test]
    fn a_choice_list_cues_row_moves_and_confirms_and_the_door_runs() {
        use kuluu_session::local_menu::{HOME_ROW, MH_DOOR_NAME, STAY_ROW};
        let (mut app, _commands) = app(true);
        app.insert_resource(SystemSfxTable::reference_baseline())
            .add_message::<MogHouseExitChosen>();
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            npc_id: kuluu_snapshot::MH_DOOR_NPC_ID,
            npc_name: Some(MH_DOOR_NAME.into()),
            prompt: Some("Where to?".into()),
            choices: vec![STAY_ROW.into(), HOME_ROW.into()],
            ..Default::default()
        });
        app.update();
        app.update();
        let mut heard = Vec::new();
        let mut exits = 0;
        for key in [Key::ArrowDown, Key::ArrowDown, Key::Enter] {
            press(&mut app, key);
            let world = app.world_mut();
            heard.extend(
                world
                    .resource_mut::<Messages<SfxEvent>>()
                    .drain()
                    .map(|e| e.se_id),
            );
            exits += world
                .resource_mut::<Messages<MogHouseExitChosen>>()
                .drain()
                .count();
        }
        assert_eq!(heard, [1, 2], "a press past the last row is silent");
        assert_eq!(exits, 1);
    }

    /// The door menu stays drawn into the exit fade. A confirm on it then
    /// sends no second answer, which would send a second exit request.
    #[test]
    fn the_door_menu_takes_no_input_during_the_exit_fade() {
        use kuluu_session::local_menu::{HOME_ROW, MH_DOOR_NAME, STAY_ROW};
        let (mut app, mut commands) = app(true);
        app.add_message::<MogHouseExitChosen>();
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            npc_id: kuluu_snapshot::MH_DOOR_NPC_ID,
            npc_name: Some(MH_DOOR_NAME.into()),
            prompt: Some("Where to?".into()),
            choices: vec![STAY_ROW.into(), HOME_ROW.into()],
            ..Default::default()
        });
        app.update();
        app.update();
        let mut hold = MogHouseExitHold::default();
        hold.begin(0);
        app.insert_resource(hold);
        sent(&mut commands);
        for key in [Key::ArrowDown, Key::Enter, Key::Escape] {
            press(&mut app, key);
        }
        assert!(sent(&mut commands).is_empty());
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<MogHouseExitChosen>>()
                .drain()
                .count(),
            0
        );
        assert!(matches!(mode(&app), InputMode::Dialog(_)), "still drawn");
    }

    fn sent(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    fn answer(choice: u32) -> AgentCommand {
        AgentCommand::EndEventChoice {
            event_id: 17,
            act_index: 0,
            event_num: 0,
            choice,
        }
    }

    fn mode(app: &App) -> InputMode {
        app.world().resource::<InputMode>().clone()
    }

    fn open_house_from_root(app: &mut App, with_model: bool) {
        use kuluu_render::hud::command_menu::{CommandMenuContextSet, CommandMenuModelPlugin};
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(3);
            scene.snapshot.zone_generation = 7;
            scene.snapshot.myroom = Some(kuluu_snapshot::MyRoom {
                model: 1,
                sub_map: 0,
            });
        }
        // Arrive before the menu opens: a zone change closes open windows.
        app.update();
        if with_model {
            app.add_plugins(CommandMenuModelPlugin::default());
            app.configure_sets(
                Update,
                CommandMenuContextSet.before(super::super::text_input_system),
            );
        }
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 11;
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        press(app, Key::Enter);
    }

    #[test]
    fn the_chooser_keeps_its_commands_parent_across_the_delivery_screen() {
        let (mut app, _rx) = app(true);
        open_house_from_root(&mut app, true);
        app.update();
        open_frame(&mut app);
        let chooser = kuluu_snapshot::DialogState {
            npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
            prompt: Some(kuluu_snapshot::DELIVERY_CHOOSER_PROMPT.into()),
            ..Default::default()
        };
        let show = |app: &mut App, dialog| {
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog = dialog;
            app.update();
        };
        show(&mut app, Some(chooser.clone()));
        show(&mut app, None);
        app.insert_resource(InputMode::World);
        show(&mut app, Some(chooser));
        assert!(matches!(mode(&app), InputMode::Dialog(ref c) if c.mog_house_origin.is_some()));
    }

    #[test]
    fn house_command_waits_for_one_open_then_cancel_restores_the_root_parent() {
        let (mut app, mut rx) = app(true);
        open_house_from_root(&mut app, true);
        assert_eq!(sent(&mut rx), [AgentCommand::OpenMogMenu]);
        app.update();
        assert!(
            matches!(mode(&app), InputMode::Dialog(ref c) if !c.mog_house_origin.as_ref().unwrap().opened)
        );
        open_frame(&mut app);
        assert!(
            matches!(mode(&app), InputMode::Dialog(ref c) if c.mog_house_origin.as_ref().unwrap().opened)
        );
        assert!(sent(&mut rx).is_empty());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .dialog
            .as_mut()
            .unwrap()
            .cancel_armed = true;
        press(&mut app, Key::Escape);
        assert_eq!(sent(&mut rx), [AgentCommand::EndEventBack]);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        app.update();
        assert!(
            matches!(mode(&app), InputMode::Menu(ref s) if s.levels.len() == 1 && s.current().unwrap().cursor == 11)
        );
        press(&mut app, Key::Escape);
        assert!(matches!(mode(&app), InputMode::World));
    }

    #[test]
    fn house_parent_is_discarded_on_zone_identity_house_or_session_exit() {
        for boundary in 0..4 {
            let (mut app, mut rx) = app(true);
            open_house_from_root(&mut app, true);
            assert_eq!(sent(&mut rx), [AgentCommand::OpenMogMenu]);
            open_frame(&mut app);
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
                        .self_char_id = Some(6)
                }
                2 => app.world_mut().resource_mut::<SceneState>().snapshot.myroom = None,
                _ => app
                    .world_mut()
                    .resource_mut::<NextState<AppPhase>>()
                    .set(AppPhase::Launcher),
            }
            app.update();
            assert!(matches!(mode(&app), InputMode::World));
            assert!(sent(&mut rx).is_empty());
        }
    }

    #[test]
    fn omitting_model_or_dialog_provider_keeps_the_map_route() {
        for (dialog, model) in [(true, false), (false, true)] {
            let (mut app, mut rx) = app(dialog);
            open_house_from_root(&mut app, model);
            assert!(
                matches!(mode(&app), InputMode::Menu(ref s) if s.current().unwrap().kind == MenuKind::Map)
            );
            assert!(sent(&mut rx).is_empty());
        }
    }

    /// Left and Right page an event selection by its three rows and clamp at
    /// the ends without answering.
    #[test]
    fn left_and_right_page_an_event_selection() {
        let (mut app, mut rx) = app(true);
        open_frame(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .dialog
            .as_mut()
            .unwrap()
            .choices = (0..8).map(|i| format!("row {i}")).collect();
        app.update();
        for (key, row) in [
            (Key::ArrowRight, 3),
            (Key::ArrowRight, 6),
            (Key::ArrowRight, 7),
            (Key::ArrowLeft, 4),
            (Key::ArrowLeft, 1),
            (Key::ArrowLeft, 0),
        ] {
            press(&mut app, key);
            assert!(matches!(mode(&app), InputMode::Dialog(ref c) if c.cursor == row));
        }
        assert!(sent(&mut rx).is_empty());
    }

    /// Arrival takes input, one Enter sends one answer, and dismissal returns
    /// input to the world.
    #[test]
    fn plugin_owns_the_frame_from_arrival_to_dismissal() {
        let (mut app, mut rx) = app(true);
        open_frame(&mut app);
        assert!(matches!(mode(&app), InputMode::Dialog(_)));
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), [answer(1)]);

        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        app.update();
        assert!(matches!(mode(&app), InputMode::World));
    }

    fn press_escape(app: &mut App, repeat: bool) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: KeyCode::Escape,
                logical_key: Key::Escape,
                state: ButtonState::Pressed,
                text: None,
                repeat,
                window: Entity::PLACEHOLDER,
            });
        app.update();
    }

    fn event_without_frame() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (mut app, rx) = app(true);
        app.insert_resource(InputMode::World);
        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = true;
        app.update();
        (app, rx)
    }

    /// With an event running and no frame shown, a fresh Escape is the event
    /// cancel input. A repeat, Ctrl or Alt held, or no event sends nothing.
    /// Shift does not block it.
    #[test]
    fn fresh_escape_without_ctrl_or_alt_is_the_event_cancel_input() {
        let (mut event, mut rx) = event_without_frame();
        press_escape(&mut event, false);
        assert_eq!(sent(&mut rx), [AgentCommand::EventCancelInput]);
        press_escape(&mut event, true);
        assert!(sent(&mut rx).is_empty(), "a repeat is not a fresh press");

        for (held, sends) in [
            (KeyCode::ControlLeft, false),
            (KeyCode::ControlRight, false),
            (KeyCode::AltLeft, false),
            (KeyCode::AltRight, false),
            (KeyCode::ShiftLeft, true),
        ] {
            let (mut event, mut rx) = event_without_frame();
            let mut keys = ButtonInput::<KeyCode>::default();
            keys.press(held);
            event.insert_resource(keys);
            press_escape(&mut event, false);
            let expected: &[AgentCommand] = if sends {
                &[AgentCommand::EventCancelInput]
            } else {
                &[]
            };
            assert_eq!(sent(&mut rx), expected, "{held:?}");
        }

        let (mut world, mut rx) = app(true);
        press_escape(&mut world, false);
        assert!(sent(&mut rx).is_empty(), "no event, no cancel input");
    }

    /// The idle cancel binding shares its second slot with window cancel:
    /// N with Ctrl or Alt held cancels, bare N does not.
    #[test]
    fn ctrl_or_alt_n_is_the_event_cancel_input_and_bare_n_is_not() {
        for (held, sends) in [
            (Some(KeyCode::ControlLeft), true),
            (Some(KeyCode::AltRight), true),
            (None, false),
        ] {
            let (mut event, mut rx) = event_without_frame();
            let mut keys = ButtonInput::<KeyCode>::default();
            if let Some(held) = held {
                keys.press(held);
            }
            event.insert_resource(keys);
            event
                .world_mut()
                .resource_mut::<Messages<KeyboardInput>>()
                .write(KeyboardInput {
                    key_code: KeyCode::KeyN,
                    logical_key: Key::Character("n".into()),
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window: Entity::PLACEHOLDER,
                });
            event.update();
            let expected: &[AgentCommand] = if sends {
                &[AgentCommand::EventCancelInput]
            } else {
                &[]
            };
            assert_eq!(sent(&mut rx), expected, "{held:?}");
        }
    }

    /// A shown frame keeps Escape as its window cancel.
    #[test]
    fn a_shown_frame_keeps_escape_as_window_cancel() {
        let (mut app, mut rx) = event_without_frame();
        open_frame(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .dialog
            .as_mut()
            .unwrap()
            .cancel_armed = true;
        press_escape(&mut app, false);
        assert_eq!(sent(&mut rx), [AgentCommand::EndEventBack]);
    }

    #[test]
    fn pad_cancel_is_the_event_cancel_input() {
        let (mut app, mut rx) = event_without_frame();
        app.insert_resource(crate::view_native::gamepad_input::PadPressed::cancel_pressed());
        app.update();
        assert_eq!(sent(&mut rx), [AgentCommand::EventCancelInput]);
    }

    fn press_repeat(app: &mut App, key: Key) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: bevy::input::keyboard::KeyCode::Escape,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: true,
                window: Entity::PLACEHOLDER,
            });
        app.update();
    }

    /// A held key repeats cursor moves but never answers or cancels the
    /// frame. Only a fresh press of Enter or Escape does.
    #[test]
    fn key_repeat_moves_the_cursor_but_never_answers_or_cancels() {
        let (mut app, mut rx) = app(true);
        open_frame(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .dialog
            .as_mut()
            .unwrap()
            .cancel_armed = true;
        press_repeat(&mut app, Key::Escape);
        press_repeat(&mut app, Key::Enter);
        assert!(sent(&mut rx).is_empty());
        press_repeat(&mut app, Key::ArrowDown);
        assert!(matches!(mode(&app), InputMode::Dialog(ref c) if c.cursor == 1));
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), [answer(1)]);
        press(&mut app, Key::Escape);
        assert_eq!(sent(&mut rx), [AgentCommand::EndEventBack]);
    }

    /// The page key answers nothing. It turns the help card of an item row, on a fresh press.
    #[test]
    fn the_page_key_turns_the_help_card_of_an_item_row_only() {
        let (mut app, mut rx) = app(true);
        app.insert_resource(kuluu_render::keybinds::Preset::Standard.bindings())
            .init_resource::<EventItemHelpPage>();
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            choices: vec!["Sword".into(), "Cancel".into()],
            item_rows: vec![Some(16535), None],
            ..Default::default()
        });
        app.update();
        let mut turned = |repeat, row| {
            if let InputMode::Dialog(cursor) = &mut *app.world_mut().resource_mut::<InputMode>() {
                cursor.cursor = row;
            }
            app.world_mut()
                .insert_resource(EventItemHelpPage::default());
            app.world_mut()
                .resource_mut::<Messages<KeyboardInput>>()
                .write(KeyboardInput {
                    key_code: KeyCode::NumpadSubtract,
                    logical_key: Key::Character("-".into()),
                    state: ButtonState::Pressed,
                    text: None,
                    repeat,
                    window: Entity::PLACEHOLDER,
                });
            app.update();
            app.world().resource::<EventItemHelpPage>().turn_requested()
        };
        assert!(turned(false, 0));
        assert!(!turned(true, 0), "a held key");
        assert!(!turned(false, 1), "a row without an item");
        assert!(sent(&mut rx).is_empty());
    }

    /// A text-entry frame keeps repeated characters.
    #[test]
    fn key_repeat_still_types_in_a_text_entry_frame() {
        let (mut app, _rx) = app(true);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            npc_id: 17,
            text_entry: true,
            ..Default::default()
        });
        app.update();
        press_repeat(&mut app, Key::Character("a".into()));
        press_repeat(&mut app, Key::Character("a".into()));
        assert!(matches!(mode(&app), InputMode::Dialog(ref c) if c.entry.as_deref() == Some("aa")));
    }

    /// An event text-entry frame's Escape follows the event cancel enable:
    /// armed cancels the input through the event path, disarmed keeps the
    /// typed line and sends nothing.
    #[test]
    fn event_text_entry_escape_follows_the_cancel_enable() {
        for (armed, expected) in [(true, vec![AgentCommand::EndEventBack]), (false, vec![])] {
            let (mut app, mut rx) = app(true);
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
                npc_id: 17,
                prompt: Some("Password:".into()),
                text_entry: true,
                text_max_len: Some(16),
                cancel_armed: armed,
                ..Default::default()
            });
            app.update();
            press(&mut app, Key::Character("a".into()));
            press(&mut app, Key::Escape);
            assert_eq!(sent(&mut rx), expected, "armed {armed}");
            let typed = match mode(&app) {
                InputMode::Dialog(cursor) => cursor.entry,
                other => panic!("unexpected mode {other:?}"),
            };
            if armed {
                assert_eq!(typed, None);
            } else {
                assert_eq!(typed.as_deref(), Some("a"));
            }
        }
    }

    /// The list window's Escape is its own: it goes out while the event cancel
    /// enable is off, and only after the language filter box is closed.
    #[test]
    fn list_window_escape_sends_cancel_while_the_event_cancel_is_off() {
        let (mut app, mut rx) = app(true);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            npc_id: 17,
            concierge_list: true,
            cancel_armed: false,
            ..Default::default()
        });
        app.update();
        match &mut *app.world_mut().resource_mut::<InputMode>() {
            InputMode::Dialog(cursor) => cursor.list.in_filter = true,
            other => panic!("unexpected mode {other:?}"),
        }
        press(&mut app, Key::Escape);
        assert_eq!(sent(&mut rx), []);
        press(&mut app, Key::Escape);
        assert_eq!(sent(&mut rx), [AgentCommand::EndEventBack]);
    }

    fn concierge_list(rows: &[(u8, u32)]) -> (DialogState, Vec<ConciergeListingRow>) {
        let dialog = DialogState {
            npc_id: 17,
            concierge_list: true,
            ..Default::default()
        };
        let listing = rows
            .iter()
            .map(|&(slot, group_id)| ConciergeListingRow {
                slot,
                group_id,
                name: format!("Shell{slot}"),
                color: 0,
                language: None,
                members_left: 1,
            })
            .collect();
        (dialog, listing)
    }

    /// The cue of the window key belongs to `pane_switch_sound`, which does not run here.
    #[test]
    fn the_list_window_and_its_filter_box_cue_moves_confirms_and_cancels() {
        let (dialog, _) = concierge_list(&[]);
        let window = Key::Character("f".into());
        let boxed = [
            window,
            Key::ArrowUp,
            Key::ArrowDown,
            Key::Enter,
            Key::Enter,
            Key::Escape,
        ];
        assert_eq!(
            cues_of(dialog, &boxed),
            [1, 1, 2, 2, 3],
            "the box: wrap, wrap back, confirm; the list: header confirm, cancel"
        );
    }

    /// The pick answers with the row's list slot, which the script stores.
    #[test]
    fn a_list_window_pick_answers_with_the_list_slot() {
        let (mut app, mut rx) = app(true);
        let (dialog, listing) = concierge_list(&[(1, 101), (4, 102)]);
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.dialog = Some(dialog);
        scene.snapshot.concierge_listing = listing;
        app.update();
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), [], "the header row is no pick");
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), [answer(4)]);
    }

    /// Reference observation: the list opens on its header row each time, also
    /// after a pick and Back
    /// (docs/linkshell-concierge-pick-paired-observation-implement-084c-w294-20261225.json).
    #[test]
    fn the_list_window_opens_on_its_header_after_a_pick() {
        let (mut app, _rx) = app(true);
        let (list, listing) = concierge_list(&[(1, 101), (4, 102)]);
        let confirm = DialogState {
            npc_id: 17,
            prompt: Some("AlphaShell, correct?".into()),
            ..Default::default()
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .concierge_listing = listing;
        let mut show = |dialog: DialogState, keys: &[Key]| {
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(dialog);
            app.update();
            let opened = mode(&app).dialog_cursor().map(|cursor| cursor.cursor);
            for key in keys {
                press(&mut app, key.clone());
            }
            opened
        };
        assert_eq!(show(list.clone(), &[Key::ArrowDown]), Some(0));
        show(confirm, &[]);
        assert_eq!(show(list, &[]), Some(0));
    }

    /// The 0x71 window limit caps the typed line.
    #[test]
    fn event_text_entry_stops_at_the_window_length_limit() {
        let (mut app, _rx) = app(true);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            npc_id: 17,
            prompt: Some("Password:".into()),
            text_entry: true,
            text_max_len: Some(4),
            ..Default::default()
        });
        app.update();
        for c in ["a", "b", "c", "d", "e", "f"] {
            press(&mut app, Key::Character(c.into()));
        }
        assert!(
            matches!(mode(&app), InputMode::Dialog(ref c) if c.entry.as_deref() == Some("abcd"))
        );
        press(&mut app, Key::Backspace);
        press(&mut app, Key::Character("z".into()));
        assert!(
            matches!(mode(&app), InputMode::Dialog(ref c) if c.entry.as_deref() == Some("abcz"))
        );
    }

    #[test]
    fn a_click_answers_the_clicked_choice_once() {
        let (mut app, mut rx) = app(true);
        open_frame(&mut app);
        app.world_mut()
            .resource_mut::<Messages<DialogChoiceActivated>>()
            .write(DialogChoiceActivated { choice: 1 });
        app.update();
        assert_eq!(sent(&mut rx), [answer(1)]);
    }

    /// Logout with a frame open leaves no Dialog mode behind, and the next
    /// session's frame opens on the row the old one was left on.
    #[test]
    fn logout_releases_the_frame() {
        let (mut app, _rx) = app(true);
        open_frame(&mut app);
        press(&mut app, Key::ArrowDown);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(matches!(mode(&app), InputMode::World));

        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        app.update();
        let InputMode::Dialog(cursor) = mode(&app) else {
            panic!("the next session's frame takes input");
        };
        assert_eq!(cursor.cursor, 1);
    }

    #[test]
    fn omitting_the_plugin_never_enters_dialog_mode() {
        let (mut app, mut rx) = app(false);
        open_frame(&mut app);
        assert!(matches!(mode(&app), InputMode::World));
        press(&mut app, Key::Enter);
        assert!(!sent(&mut rx)
            .iter()
            .any(|c| matches!(c, AgentCommand::EndEventChoice { .. })));
    }

    /// Starts a locked event over `stack` and opens a two-row query whose
    /// authored default is "No" (row 1), as event 324's "Maybe later." is.
    fn start_locked_query(app: &mut App, stack: MenuStack) {
        app.insert_resource(InputMode::Menu(stack));
        app.insert_resource(kuluu_render::cutscene::CutsceneMode::active_locked());
        app.world_mut()
            .resource_mut::<kuluu_render::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 17 });
        app.update();
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            npc_id: 17,
            prompt: Some("Choose".into()),
            choices: vec!["Yes".into(), "No".into()],
            default_choice: Some(1),
            ..Default::default()
        });
        app.update();
    }

    fn map_stack() -> MenuStack {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        stack
    }

    /// Reference, kuluu-next-yxn4.35: an event that starts over the player's map
    /// closes it. The query takes input on its default row, Up and Down move
    /// the one cursor, and Enter answers the drawn row.
    #[test]
    fn an_event_start_closes_the_player_menu_and_the_frame_keeps_one_cursor() {
        for stack in [MenuStack::root(), map_stack()] {
            let (mut app, mut rx) = app(true);
            start_locked_query(&mut app, stack);
            let InputMode::Dialog(cursor) = mode(&app) else {
                panic!("the frame takes input, got {:?}", mode(&app));
            };
            assert_eq!(cursor.cursor, 1, "the authored default row");
            press(&mut app, Key::ArrowUp);
            assert!(matches!(mode(&app), InputMode::Dialog(ref c) if c.cursor == 0));
            press(&mut app, Key::ArrowDown);
            press(&mut app, Key::Enter);
            assert_eq!(sent(&mut rx), vec![answer(1)]);
        }
    }

    /// A map that the event opened stays open under its frame. Keys reach the
    /// frame through the lock, on one cursor that opens on the authored row.
    #[test]
    fn an_event_map_stays_and_its_locked_frame_keeps_one_cursor() {
        let (mut app, mut rx) = app(true);
        app.world_mut()
            .resource_mut::<kuluu_render::hud::map_screen::MapScreenState>()
            .event_view = true;
        start_locked_query(&mut app, map_stack());
        assert!(
            matches!(mode(&app), InputMode::Menu(_)),
            "the event map stays"
        );
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), vec![answer(1)], "Enter answers the default");

        press(&mut app, Key::ArrowUp);
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), vec![answer(0)], "Up moves the kept row");
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), vec![answer(1)], "Down moves it back");
        assert!(matches!(mode(&app), InputMode::Menu(_)));
    }

    /// Without an event start, a menu opened over a frame stays open.
    #[test]
    fn a_menu_without_an_event_start_stays_open() {
        let (mut app, _rx) = app(true);
        open_frame(&mut app);
        app.insert_resource(InputMode::Menu(map_stack()));
        app.update();
        assert!(matches!(mode(&app), InputMode::Menu(_)));
    }

    /// A menu opened after one whose cursor sat on row 1 starts on its own
    /// default row. The map preview must not read row 1 of the new menu for
    /// the frame that opens it, or it prints the missing-map line early.
    #[test]
    fn a_new_menu_is_not_previewed_at_the_previous_cursor_row() {
        use kuluu_render::hud::event_map_preview::{
            follow_dialog_cursor, EventMapPreview, EventMapPreviewSet,
        };
        use kuluu_snapshot::EventMapMarker;
        let (mut app, _commands) = app(true);
        app.init_resource::<EventMapPreview>()
            .add_systems(Update, follow_dialog_cursor.in_set(EventMapPreviewSet));
        let menu = |serial: u32, map_rows| DialogState {
            prompt: Some("Teleport where?".into()),
            choices: vec!["Never mind.".into(), "Bastok Markets.".into()],
            default_choice: Some(0),
            query_serial: serial,
            map_rows,
            ..Default::default()
        };
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(menu(1, Vec::new()));
        app.update();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Dialog(DialogCursor {
            cursor: 1,
            ..Default::default()
        });
        app.update();
        let marker = EventMapMarker { category: 0, id: 3 };
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            Some(menu(2, vec![None, Some(marker)]));
        app.update();
        assert_eq!(app.world().resource::<EventMapPreview>().marker(), None);
    }

    fn door_list(choices: &[&str]) -> DialogState {
        DialogState {
            npc_name: Some(kuluu_session::local_menu::MH_DOOR_NAME.to_string()),
            choices: choices.iter().map(|c| c.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn only_the_door_rows_that_leave_or_change_floors_run_the_door() {
        use kuluu_session::local_menu::{
            CHANGE_FLOORS_ROW, HOME_ROW, LEAVE_ROW, SELECT_AREA_ROW, STAY_ROW,
        };
        let owner = door_list(&[STAY_ROW, HOME_ROW, CHANGE_FLOORS_ROW, SELECT_AREA_ROW]);
        let leaves: Vec<bool> = (0..4)
            .map(|row| leaves_through_mog_house_door(&owner, row))
            .collect();
        assert_eq!(leaves, [false, true, true, false]);
        let mut locked = owner.clone();
        locked.choice_colors = vec![Vec::new(); 3];
        locked.choice_colors[2].push(kuluu_snapshot::ChoiceColorRun {
            start: 0,
            end: CHANGE_FLOORS_ROW.len() as u32,
            code: kuluu_snapshot::CHOICE_RUN_UNAVAILABLE,
        });
        assert!(!leaves_through_mog_house_door(&locked, 2));
        locked.default_choice = Some(2);
        assert_eq!(cues_of(locked, &[Key::Enter]), [2, 4]);
        let visitor = door_list(&[STAY_ROW, LEAVE_ROW, CHANGE_FLOORS_ROW]);
        assert!((0..3).all(|row| !leaves_through_mog_house_door(&visitor, row)));
        let mut other = owner;
        other.npc_name = Some("Moogle".into());
        assert!(!leaves_through_mog_house_door(&other, 1));
    }

    #[test]
    fn event_answers_cue_the_page_turn_and_the_cancel() {
        let table = SystemSfxTable::reference_baseline();
        let cue = |dialog: &DialogState, confirm: bool| {
            event_answer_cue(Some(dialog), confirm, !confirm).and_then(|pick| pick(&table))
        };
        let page = DialogState {
            prompt: Some("Welcome.".into()),
            ..Default::default()
        };
        let armed = |dialog: &DialogState, cancel_armed| DialogState {
            cancel_armed,
            ..dialog.clone()
        };
        assert_eq!(cue(&page, true), Some(15));
        let timed = DialogState {
            auto_advance: Some(3),
            ..page.clone()
        };
        assert_eq!(cue(&timed, true), None);
        assert_eq!(cue(&armed(&page, true), false), Some(3));
        assert_eq!(cue(&armed(&page, false), false), None);
        let rows = door_list(&["a", "b"]);
        assert_eq!(
            cue(&rows, true),
            None,
            "the row list has its own confirm cue"
        );
        assert_eq!(cue(&armed(&rows, true), false), Some(3));
        assert_eq!(cue(&armed(&rows, false), false), Some(4));
    }

    #[test]
    fn job_menu_rows_cue_the_confirm_and_a_dim_row_the_error() {
        use kuluu_snapshot::{ChoiceColorRun, MogHouseMenuLevel, JOB_RUN_DIM, MOG_MENU_NPC_ID};
        let table = SystemSfxTable::reference_baseline();
        let menu = |level: MogHouseMenuLevel, rows: [&str; 2]| DialogState {
            npc_id: MOG_MENU_NPC_ID,
            prompt: Some(level.prompt().into()),
            choices: rows.map(String::from).into(),
            cancel_armed: true,
            ..Default::default()
        };
        let mut grid = menu(MogHouseMenuLevel::JobGrid, ["Warrior L.75", "???"]);
        grid.grid = Some(Default::default());
        let mut chooser = menu(MogHouseMenuLevel::JobType, ["Main Job", "Support Job"]);
        chooser.choice_colors = vec![
            Vec::new(),
            vec![ChoiceColorRun {
                start: 0,
                end: 11,
                code: JOB_RUN_DIM,
            }],
        ];
        for dialog in [grid, chooser] {
            assert!(sounding_rows(Some(&dialog)).is_some());
            let cues = [0, 1].map(|row| row_confirm_cue(&dialog, row)(&table));
            assert_eq!(cues, [Some(2), Some(4)]);
            let cancel = event_answer_cue(Some(&dialog), false, true);
            assert_eq!(cancel.and_then(|pick| pick(&table)), Some(3));
        }
    }

    #[test]
    fn placement_cues_the_step_the_placing_and_the_refusal() {
        use kuluu_snapshot::{MogHouseMenuLevel, MOG_MENU_NPC_ID};
        let table = SystemSfxTable::reference_baseline();
        let at = |level: MogHouseMenuLevel, moved, confirm, fits| {
            let mut scene = SceneState::default();
            scene.snapshot.dialog = Some(DialogState {
                npc_id: MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                ..Default::default()
            });
            layout_cue(&scene, moved, confirm, fits).and_then(|pick| pick(&table))
        };
        let placing = MogHouseMenuLevel::LayoutPlacing;
        assert_eq!(at(placing, true, false, true), Some(8058));
        assert_eq!(at(placing, false, false, true), None);
        assert_eq!(at(placing, false, true, true), Some(8060));
        assert_eq!(at(placing, false, true, false), Some(4));
        let view = MogHouseMenuLevel::LayoutPlace;
        assert_eq!(at(view, false, false, false), Some(1));
        assert_eq!(at(view, false, true, false), Some(2));
        assert_eq!(at(MogHouseMenuLevel::LayoutList, true, true, true), None);
    }

    #[test]
    fn choice_cues_cover_row_lists_and_not_plain_speech_or_text_entry() {
        assert!(choice_list(Some(&door_list(&["a"]))).is_some());
        assert!(choice_list(Some(&door_list(&[]))).is_none());
        let mut entry = door_list(&["a"]);
        entry.text_entry = true;
        assert!(choice_list(Some(&entry)).is_none());
        assert!(choice_list(None).is_none());
    }

    /// The sounds of `keys` on `dialog`, in order.
    fn cues_of(dialog: DialogState, keys: &[Key]) -> Vec<u32> {
        let (mut app, _rx) = app(true);
        app.insert_resource(SystemSfxTable::reference_baseline())
            .add_message::<SfxEvent>();
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(dialog);
        app.update();
        app.update();
        let mut heard = app.world().resource::<Messages<SfxEvent>>().get_cursor();
        let mut sounds = Vec::new();
        for key in keys {
            press(&mut app, key.clone());
            let messages = app.world().resource::<Messages<SfxEvent>>();
            sounds.extend(heard.read(messages).map(|event| event.se_id));
        }
        sounds
    }

    fn mannequin_dialog(
        level: kuluu_snapshot::MogHouseMenuLevel,
        worn_main: Option<u16>,
        cursor: u32,
    ) -> DialogState {
        use kuluu_snapshot::{
            DialogGrid, DialogGridCell, MannequinFrame, MannequinRow, MannequinRowState,
            MogHouseMenuLevel, MANNEQUIN_CELLS, MOG_MENU_NPC_ID,
        };
        let place = level == MogHouseMenuLevel::MannequinPlace;
        let grid = place || level == MogHouseMenuLevel::MannequinEquip;
        let mut worn = [None; 8];
        worn[0] = worn_main;
        let rows = [
            (16806, MannequinRowState::Unavailable),
            (17024, MannequinRowState::Free),
        ];
        let cells = MANNEQUIN_CELLS.iter().map(|(label, _)| label.to_string());
        DialogState {
            npc_id: MOG_MENU_NPC_ID,
            prompt: Some(level.prompt().into()),
            choices: if grid {
                cells.chain(["Unequip All".to_string()]).collect()
            } else {
                vec!["Bronze Sword".into(), "Ash Club".into()]
            },
            grid: grid.then(|| DialogGrid {
                cols: 4,
                rows: 4,
                cells: (0..16)
                    .map(|cell| DialogGridCell {
                        // The item that waits goes in Main or Sub.
                        choice: (!place || cell < 2).then_some(cell),
                        item_no: None,
                        quantity: 0,
                        sent: false,
                    })
                    .collect(),
            }),
            nums: MannequinFrame {
                container: 1,
                slot: 11,
                item: 256,
                focus: (level == MogHouseMenuLevel::MannequinPick).then_some(0),
                held: place.then_some(1),
                worn,
                rows: rows
                    .map(|(item, state)| MannequinRow { item, state })
                    .to_vec(),
            }
            .to_nums(),
            default_choice: Some(cursor),
            cancel_armed: true,
            ..Default::default()
        }
    }

    #[test]
    fn mannequin_confirms_sound_and_the_dim_rows_play_the_error_sound() {
        use kuluu_snapshot::MogHouseMenuLevel::{MannequinEquip, MannequinPick};
        let confirm = |dialog| cues_of(dialog, &[Key::Enter]);
        assert_eq!(confirm(mannequin_dialog(MannequinEquip, None, 0)), [2]);
        assert_eq!(
            confirm(mannequin_dialog(MannequinEquip, None, 3)),
            [4],
            "a cell that is no mannequin slot"
        );
        assert_eq!(
            confirm(mannequin_dialog(MannequinEquip, None, 16)),
            [4],
            "Unequip All with nothing worn"
        );
        assert_eq!(
            confirm(mannequin_dialog(MannequinEquip, Some(17024), 16)),
            [2]
        );
        assert_eq!(confirm(mannequin_dialog(MannequinPick, None, 0)), [4]);
        assert_eq!(confirm(mannequin_dialog(MannequinPick, None, 1)), [2]);
        assert_eq!(
            cues_of(
                mannequin_dialog(MannequinEquip, None, 0),
                &[Key::ArrowRight, Key::Escape]
            ),
            [1, 3]
        );
    }

    #[test]
    fn no_changes_of_the_remodel_list_plays_the_cancel_cue_alone() {
        let list = |cursor| DialogState {
            npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
            prompt: Some(
                kuluu_snapshot::MogHouseMenuLevel::RemodelStyles
                    .prompt()
                    .into(),
            ),
            choices: vec![
                kuluu_session::local_menu::NO_CHANGES_ROW.into(),
                "Bastokan style".into(),
            ],
            default_choice: Some(cursor),
            cancel_armed: true,
            ..Default::default()
        };
        assert_eq!(cues_of(list(0), &[Key::Enter]), [3]);
        assert_eq!(cues_of(list(1), &[Key::Enter]), [2]);
        assert_eq!(cues_of(list(1), &[Key::Escape]), [3]);
    }

    #[test]
    fn the_mannequin_window_key_sounds_on_the_two_panes_only() {
        use kuluu_snapshot::MogHouseMenuLevel::{
            MannequinEquip, MannequinList, MannequinPick, MannequinPlace,
        };
        let key = || Key::Character("f".into());
        for (level, sounds) in [
            (MannequinEquip, vec![13]),
            (MannequinList, vec![13]),
            (MannequinPick, vec![]),
            (MannequinPlace, vec![]),
        ] {
            assert_eq!(
                cues_of(mannequin_dialog(level, None, 0), &[key()]),
                sounds,
                "{level:?}"
            );
        }
    }

    #[test]
    fn a_held_item_steps_among_its_slots_and_a_refused_one_sounds_twice() {
        use kuluu_snapshot::MogHouseMenuLevel::MannequinPlace;
        let place = || mannequin_dialog(MannequinPlace, None, 0);
        assert!(cues_of(place(), &[Key::ArrowDown, Key::ArrowUp]).is_empty());
        assert_eq!(
            cues_of(place(), &[Key::ArrowRight, Key::ArrowRight, Key::Enter]),
            [1, 1, 2],
            "it wraps from Sub to Main"
        );
        assert_eq!(
            cues_of(mannequin_dialog(MannequinPlace, None, 4), &[Key::Enter]),
            [2, 4]
        );
        assert_eq!(cues_of(place(), &[Key::Escape]), [3]);
    }

    #[test]
    fn numpad_minus_turns_the_furnishing_only_while_placing() {
        use kuluu_snapshot::{MogHouseMenuLevel, MOG_MENU_NPC_ID};
        let scene = |level: MogHouseMenuLevel| {
            let mut scene = SceneState::default();
            scene.snapshot.dialog = Some(DialogState {
                npc_id: MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                ..Default::default()
            });
            scene
        };
        let press = |key_code, repeat| KeyboardInput {
            key_code,
            logical_key: Key::Character("-".into()),
            state: ButtonState::Pressed,
            text: None,
            repeat,
            window: Entity::PLACEHOLDER,
        };
        let mut layout = kuluu_render::mog_layout::MogLayoutCursor {
            footprint: Some(kuluu_render::mog_layout::Footprint {
                column: 0,
                row: 0,
                width: 4,
                depth: 6,
            }),
            ..Default::default()
        };
        let placing = scene(MogHouseMenuLevel::LayoutPlacing);
        let minus = press(KeyCode::NumpadSubtract, false);
        let selecting = scene(MogHouseMenuLevel::LayoutPlace);
        assert!(!layout_turn_key(&minus, false, &selecting, &mut layout));
        assert!(!layout_turn_key(&minus, true, &placing, &mut layout));
        let dash = press(KeyCode::Minus, false);
        assert!(!layout_turn_key(&dash, false, &placing, &mut layout));
        assert_eq!(layout.rotation(), 0);
        assert!(layout_turn_key(&minus, false, &placing, &mut layout));
        assert_eq!(layout.rotation(), 3);
        let held = press(KeyCode::NumpadSubtract, true);
        assert!(layout_turn_key(&held, false, &placing, &mut layout));
        assert_eq!(layout.rotation(), 3);
    }

    #[test]
    fn a_wall_placement_arrow_with_ctrl_or_alt_moves_nothing() {
        use kuluu_snapshot::{MogHouseMenuLevel, MOG_MENU_NPC_ID};
        let mut scene = SceneState::default();
        scene.snapshot.dialog = Some(kuluu_snapshot::DialogState {
            npc_id: MOG_MENU_NPC_ID,
            prompt: Some(MogHouseMenuLevel::LayoutPlacing.prompt().into()),
            ..Default::default()
        });
        let bindings = kuluu_render::keybinds::Preset::Standard.bindings();
        let (cmd_tx, _commands) = tokio::sync::mpsc::channel(1);
        let start = kuluu_render::mog_layout::WallCursor::default();
        let mut layout = kuluu_render::mog_layout::MogLayoutCursor {
            wall: Some(start.clone()),
            ..Default::default()
        };
        let arrows = [
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
        ];
        let mut press = |key: &Key, ctrl_or_alt| {
            layout.wall = Some(start.clone());
            let view = Default::default();
            let taken = layout_placing_key(
                key,
                ctrl_or_alt,
                &bindings,
                &scene,
                &mut layout,
                view,
                LayoutControl::default(),
                &cmd_tx,
            );
            assert!(taken);
            layout.wall != Some(start.clone())
        };
        assert!(arrows.iter().any(|key| press(key, false)));
        assert!(!arrows.iter().any(|key| press(key, true)));
    }
}
