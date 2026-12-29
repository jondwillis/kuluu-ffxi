//! Outcomes that send a game command or change the stance the client mirrors.

use super::*;
use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};

/// Apply the outcomes that submit an `AgentCommand`. Returns the outcome
/// unchanged when it is not one of them.
pub(super) fn apply_game_outcome(
    outcome: SlashOutcome,
    target: &mut Target,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
    slash_writers: &mut SlashWriters,
) -> Option<SlashOutcome> {
    match outcome {
        SlashOutcome::FishingAttempt(gate) => {
            if gate.clears_target() {
                target.id = None;
            }
            if let (Some(message), Some(log_mode)) = (gate.refusal(), gate.refusal_mode()) {
                slash_writers
                    .feedback
                    .write(CommandFeedbackEmitted(CommandFeedback::ModeLine {
                        log_mode,
                        text: message.to_string(),
                    }));
            } else if let Some(message) = gate.refusal() {
                push_system_chat_line(scene_state, message.to_string());
            } else if matches!(
                gate,
                kuluu_render::fishing_spot::FishingGate::Ready
                    | kuluu_render::fishing_spot::FishingGate::NoRod
                    | kuluu_render::fishing_spot::FishingGate::NoBait
            ) {
                if let Err(err) = cmd_tx.try_send(AgentCommand::Fish) {
                    push_system_chat_line(
                        scene_state,
                        format!("command dropped (channel issue): {err}"),
                    );
                }
            }
        }
        // The reference refuses to rest from a sit and stays seated.
        SlashOutcome::Command(AgentCommand::Heal { .. })
            if slash_writers.rest_stance.kind == kuluu_render::combat_stance::RestKind::Sit =>
        {
            slash_writers
                .feedback
                .write(CommandFeedbackEmitted(CommandFeedback::game_message(
                    MessageResource::Errors,
                    error_message::WHILE_SITTING,
                )));
        }
        // The reference's handler asks this after the sitting refusal, and sends nothing.
        SlashOutcome::Command(AgentCommand::Heal { .. })
            if scene_state.snapshot.self_wears_costume() =>
        {
            slash_writers
                .feedback
                .write(CommandFeedbackEmitted(CommandFeedback::game_message(
                    MessageResource::Errors,
                    error_message::WHILE_IN_COSTUME,
                )));
        }
        SlashOutcome::Command(AgentCommand::StyleLock { mode }) => {
            match admit_style_lock(slash_writers, mode) {
                Some(mode) => {
                    if let Err(e) = cmd_tx.try_send(AgentCommand::StyleLock { mode }) {
                        push_system_chat_line(
                            scene_state,
                            format!("command dropped (channel issue): {e}"),
                        );
                    }
                }
                None => {
                    slash_writers.feedback.write(CommandFeedbackEmitted(
                        CommandFeedback::game_message(
                            MessageResource::Errors,
                            error_message::WAIT_BEFORE_REPEATING,
                        ),
                    ));
                }
            }
        }
        SlashOutcome::Command(cmd) => {
            if let Some(request) = logout_request(&cmd) {
                slash_writers.logout_requested.write(request);
            }
            if matches!(cmd, AgentCommand::Cancel) {
                slash_writers.lock_on.target_id = None;
            }
            let arms_assist_lock = matches!(
                cmd,
                AgentCommand::Action {
                    kind: kuluu_session::state::ActionKind::Assist,
                    ..
                }
            );
            let told = match &cmd {
                AgentCommand::Tell { to, .. } => Some(to.clone()),
                _ => None,
            };
            let send_result = crate::view_native::slash_commands::submit_action(
                slash_writers.item_submission.as_deref(),
                cmd_tx,
                cmd,
                |_| {},
            );
            if let Err(e) = send_result {
                push_system_chat_line(scene_state, format!("command dropped (channel issue): {e}"));
            } else {
                if let (true, Some(request), Some(time)) = (
                    arms_assist_lock,
                    slash_writers.assist_lock.as_deref_mut(),
                    slash_writers.real_time.as_deref(),
                ) {
                    request.arm(time.elapsed_secs());
                }
                if let (Some(to), Some(tells)) = (told, slash_writers.recent_tells.as_deref_mut()) {
                    tells.record(&to);
                }
            }
        }
        SlashOutcome::CommandWithFeedback { command, feedback } => {
            if let Err(e) = cmd_tx.try_send(command) {
                push_system_chat_line(scene_state, format!("command dropped (channel issue): {e}"));
            } else {
                slash_writers
                    .feedback
                    .write(CommandFeedbackEmitted(feedback));
            }
        }
        SlashOutcome::Commands(cmds) => {
            for cmd in cmds {
                if let Some(request) = logout_request(&cmd) {
                    slash_writers.logout_requested.write(request);
                }
                if let Err(e) = cmd_tx.try_send(cmd) {
                    push_system_chat_line(
                        scene_state,
                        format!("command dropped (channel issue): {e}"),
                    );
                }
            }
        }
        other => return Some(other),
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::{text_input::ChatInputPlugin, AppPhase};

    fn submit(line: &str) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let mut app = super::super::super::cs_input_lock_tests::gate_app(tx);
        app.insert_resource(InputMode::World)
            .add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .add_plugins(ChatInputPlugin);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix(line)));
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: KeyCode::Enter,
                logical_key: Key::Enter,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        app.update();
        (app, rx)
    }

    #[test]
    fn typed_sit_submits_a_sit_command_and_leaves_the_pose_to_the_server() {
        let (app, mut rx) = submit("/sit");
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::Sit {
                mode: kuluu_session::state::HealMode::Toggle
            })
        ));
        assert_eq!(
            app.world()
                .resource::<kuluu_render::combat_stance::RestStance>()
                .kind,
            kuluu_render::combat_stance::RestKind::None
        );
    }

    /// The receipt keeps the editor text when the chat route is unavailable.
    #[test]
    fn unavailable_chat_route_retains_the_editor_line() {
        let (app, mut rx) = submit("/linkshell hello");
        assert!(rx.try_recv().is_err());
        let mode = app.world().resource::<InputMode>();
        assert!(
            matches!(mode, InputMode::Chat(b) if b.text.contains("hello")),
            "{mode:?}"
        );
    }
}
