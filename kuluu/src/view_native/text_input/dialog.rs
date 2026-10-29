use super::*;

use kuluu_render::hud::dialog::DialogChoiceActivated;
use kuluu_render::hud::item_screen::ItemScreenContainer;

/// Owns NPC dialogue and event-frame input (kuluu-next-7m8.4): mode
/// reconciliation with the session's dialog frame, per-menu cursor memory,
/// key and pointer answers, the cutscene input lock, Auto-Enter CS, and
/// logout cleanup. The session keeps the event VM and packet state; the HUD
/// keeps presentation. Without this plugin the client never enters
/// `InputMode::Dialog`, and locked cutscene frames get no manual answers.
pub struct DialogUiPlugin;

impl Plugin for DialogUiPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::dispatch_target_change_system, AppPhase};
        app.init_resource::<DialogCursors>()
            .add_message::<DialogChoiceActivated>()
            .add_systems(
                Update,
                (
                    dialog_mode_sync_system
                        .after(kuluu_render::chase_camera_system)
                        .before(super::bazaar_mode_sync_system),
                    // After the shared dispatcher, which ignores Dialog mode and the
                    // cutscene lock: a key that answers the frame must not reach
                    // world or menu handling in the same frame.
                    (dialog_input_system, super::auto_enter_cs_system)
                        .chain()
                        .after(super::text_input_system)
                        .before(super::mouse_nav_dispatch_system),
                    dialog_mouse_system
                        .after(super::mouse_nav_dispatch_system)
                        .before(dispatch_target_change_system),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), release_dialog_input);
    }
}

/// The cutscene input lock: while a VM-driven event frame is up, retail's
/// DEFCAMERA has taken the camera and disabled menu drawing
/// (research/XiEvents/OpCodes/0x0046.md), so every key belongs to the frame.
pub(crate) fn cutscene_input_locked(
    cutscene_mode: &kuluu_render::cutscene::CutsceneMode,
    scene_state: &SceneState,
) -> bool {
    cutscene_mode.active && scene_state.snapshot.dialog.is_some()
}

pub fn dialog_mode_sync_system(
    state: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    mut cursors: ResMut<DialogCursors>,
) {
    let dialog = state.snapshot.dialog.as_ref();
    match (&*mode, dialog.is_some()) {
        (InputMode::World, true) => *mode = InputMode::Dialog(DialogCursor::default()),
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
    if let Some(row) = cursors.switch(dialog.map(frame_id), cursor.cursor, first_row) {
        cursor.cursor = row;
    }
}

/// Routes keys to the dialog handler in Dialog mode and, under the cutscene
/// input lock, in any mode: Enter advances the event even with the map open
/// in Menu(Map) mode, and ESC respects cancel_armed instead of closing
/// whatever window is up. Keys after the one that hands input elsewhere are
/// dropped for that frame.
pub(crate) fn dialog_input_system(
    mut events: KeyEventStreams,
    mut mode: ResMut<InputMode>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    bindings: Res<Bindings>,
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut item_bag: ResMut<ItemScreenContainer>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    for ev in events.keyboard.read().chain(pad_synth.iter()) {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        let locked = cutscene_input_locked(&cutscene_mode, &scene_state);
        let mut lock_cursor = DialogCursor::default();
        let cursor = match &mut *mode {
            InputMode::Dialog(cursor) => cursor,
            _ if locked => &mut lock_cursor,
            _ => return,
        };
        if let Some(next) = handle_dialog_key(
            &ev.logical_key,
            &bindings,
            cursor,
            &mut scene_state,
            &cmd_tx.0,
            &mut item_bag,
        ) {
            *mode = next;
        }
    }
}

/// A click on a dialog choice moves the cursor there and confirms it, the
/// same as pressing Enter on that row.
fn dialog_mouse_system(
    mut clicks: MessageReader<DialogChoiceActivated>,
    mut mode: ResMut<InputMode>,
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut item_bag: ResMut<ItemScreenContainer>,
) {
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
        if let Some(container) = confirm_dialog_choice(ev.choice, &mut scene_state, &cmd_tx.0) {
            *mode = open_items_on_bag(container, &mut item_bag);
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
    use kuluu_snapshot::DialogState;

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
}
