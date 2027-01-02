//! Input owner of the GM tell window: mode, keys, clicks and the reply command
//! over [`GmTellPlugin`]'s queue.

use super::*;

use kuluu_render::hud::gm_tell::{
    GmTellChoiceActivated, GmTellPlugin, GmTellQueue, GmTellReply, GmTellSystems,
};
use kuluu_render::hud::list_view::step_cursor;

/// Adds the prompt queue and its window, and routes their input. Without it no
/// part of the client shows or answers an s2c 0x017 kind 0x0C prompt.
pub struct GmTellUiPlugin;

impl Plugin for GmTellUiPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.add_plugins(GmTellPlugin::new(OnEnter(AppPhase::InGame)))
            .add_systems(
                Update,
                (
                    // After the event frame takes the mode: a frame that is up
                    // goes first.
                    gm_tell_mode_sync_system
                        .after(super::dialog_mode_sync_system)
                        .after(GmTellSystems::Feed)
                        .before(GmTellSystems::Present),
                    // Same slot as the dialog keys: the dispatcher ignores this
                    // mode, and the chat editor must not see an answering key.
                    gm_tell_input_system
                        .after(super::text_input_system)
                        .before(super::chat::ChatInputDispatchSet)
                        .before(super::mouse_nav_dispatch_system),
                    send_gm_tell_replies_system
                        .after(gm_tell_input_system)
                        .after(GmTellSystems::Feed),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), release_gm_tell);
    }
}

/// Opens the front prompt when the world owns input, and returns input to the
/// world when no prompt is left.
fn gm_tell_mode_sync_system(queue: Res<GmTellQueue>, mut mode: ResMut<InputMode>) {
    match (&*mode, queue.front()) {
        (InputMode::World, Some(_)) => *mode = InputMode::GmTell(0),
        (InputMode::GmTell(_), None) => *mode = InputMode::World,
        _ => {}
    }
}

fn gm_tell_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<GmTellChoiceActivated>,
    mut mode: ResMut<InputMode>,
    mut queue: ResMut<GmTellQueue>,
    bindings: Res<Bindings>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    scene_state: Res<SceneState>,
    mut replies: MessageWriter<GmTellReply>,
) {
    let pad: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<KeyboardInput> = events.keyboard.read().cloned().chain(pad).collect();
    let clicked = clicks.read().last().map(|click| click.choice);
    let InputMode::GmTell(mut cursor) = *mode else {
        return;
    };
    // The cutscene lock gives every key to DialogUiPlugin.
    if super::dialog::cutscene_input_locked(&cutscene_mode, &scene_state) {
        return;
    }
    let Some(rows) = queue.front().map(|prompt| prompt.choices.len()) else {
        return;
    };
    let mut answer = clicked.map(Some);
    for ev in keys.iter().filter(|ev| ev.state == ButtonState::Pressed) {
        if answer.is_some() {
            break;
        }
        let key = &ev.logical_key;
        if bindings.matches_logical(Action::NavUp, key) {
            cursor = step_cursor(cursor, rows, false);
        } else if bindings.matches_logical(Action::NavDown, key) {
            cursor = step_cursor(cursor, rows, true);
        } else if !ev.repeat && bindings.matches_logical(Action::NavConfirm, key) {
            answer = Some(Some(cursor));
        } else if !ev.repeat && bindings.matches_logical(Action::NavCancel, key) {
            answer = Some(None);
        }
    }
    if let Some(reply) = answer.and_then(|choice| queue.resolve(choice)) {
        replies.write(reply);
        // The next prompt opens on its first row.
        cursor = 0;
    }
    if !matches!(*mode, InputMode::GmTell(row) if row == cursor) {
        *mode = InputMode::GmTell(cursor);
    }
}

fn send_gm_tell_replies_system(mut replies: MessageReader<GmTellReply>, cmd_tx: Res<CommandTx>) {
    for reply in replies.read() {
        let _ = cmd_tx.0.try_send(AgentCommand::GmTellAnswer {
            sender: reply.sender.clone(),
            title: reply.title.clone(),
            outcome: reply.outcome.clone(),
        });
    }
}

/// Logout drops the held prompts without a reply.
fn release_gm_tell(mut queue: ResMut<GmTellQueue>, mut mode: ResMut<InputMode>) {
    queue.clear();
    if matches!(*mode, InputMode::GmTell(_)) {
        *mode = InputMode::World;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::keyboard::KeyCode;
    use kuluu_snapshot::{GmTellOutcome, GmTellPrompt};

    fn key(logical_key: Key) -> KeyboardInput {
        KeyboardInput {
            key_code: KeyCode::Enter,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        }
    }

    #[test]
    fn keys_pick_cancel_and_open_the_next_prompt() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut app = App::new();
        app.insert_resource(CommandTx(tx))
            .init_resource::<InputMode>()
            .init_resource::<GmTellQueue>()
            .init_resource::<Bindings>()
            .init_resource::<SceneState>()
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .add_message::<KeyboardInput>()
            .add_message::<crate::view_native::gamepad_input::PadKeyEvent>()
            .add_message::<GmTellChoiceActivated>()
            .add_message::<GmTellReply>()
            .add_systems(
                Update,
                (
                    gm_tell_mode_sync_system,
                    gm_tell_input_system,
                    send_gm_tell_replies_system,
                )
                    .chain(),
            );
        for title in ["Q1", "Q2"] {
            app.world_mut()
                .resource_mut::<GmTellQueue>()
                .offer(GmTellPrompt {
                    sender: "Gm".into(),
                    title: title.into(),
                    choices: vec!["Yes".into(), "No".into()],
                });
        }
        app.update();
        app.world_mut().write_message(key(Key::ArrowDown));
        app.world_mut().write_message(key(Key::Enter));
        app.update();
        app.world_mut().write_message(key(Key::Escape));
        app.update();
        app.update();

        let mut sent = Vec::new();
        while let Ok(command) = rx.try_recv() {
            let AgentCommand::GmTellAnswer { title, outcome, .. } = command else {
                panic!("unexpected command: {command:?}");
            };
            sent.push((title, outcome));
        }
        assert_eq!(
            sent,
            [
                ("Q1".to_string(), GmTellOutcome::Picked("No".into())),
                ("Q2".to_string(), GmTellOutcome::Canceled)
            ]
        );
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }
}
