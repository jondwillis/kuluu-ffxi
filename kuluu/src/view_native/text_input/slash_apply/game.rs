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
    attack_on: Option<u32>,
    receipt: &mut SlashApplyReceipt,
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
            } else if let Err(err) = cmd_tx.try_send(AgentCommand::Fish) {
                push_system_chat_line(
                    scene_state,
                    format!("command dropped (channel issue): {err}"),
                );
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
            mirror_heal_stance(&cmd, &mut slash_writers.rest_stance);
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
                receipt.attack_on_submitted = attack_on;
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
                mirror_heal_stance(&cmd, &mut slash_writers.rest_stance);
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
        SlashOutcome::SetSitStance(toggle) => {
            use crate::view_native::slash_commands::SitToggle;
            use kuluu_render::combat_stance::RestKind;
            use kuluu_session::state::HealMode;
            // The reference refuses to sit from a rest and keeps resting. A
            // sit or a stand prints nothing.
            if slash_writers.rest_stance.kind == RestKind::Heal {
                slash_writers.feedback.write(CommandFeedbackEmitted(
                    CommandFeedback::game_message(
                        MessageResource::Errors,
                        error_message::WHILE_HEALING,
                    ),
                ));
                return None;
            }
            let (kind, mode) = match toggle {
                SitToggle::On => (RestKind::Sit, HealMode::On),
                SitToggle::Off => (RestKind::None, HealMode::Off),
                SitToggle::Toggle => match slash_writers.rest_stance.kind {
                    RestKind::Sit => (RestKind::None, HealMode::Toggle),
                    RestKind::Heal | RestKind::None => (RestKind::Sit, HealMode::Toggle),
                },
            };
            // The server owns the pose that other players see. The reference
            // sends the request for each command, also when the pose is the same.
            if let Err(err) = cmd_tx.try_send(AgentCommand::Sit { mode }) {
                push_system_chat_line(
                    scene_state,
                    format!("command dropped (channel issue): {err}"),
                );
            }
            slash_writers.rest_stance.kind = kind;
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
    fn typed_sit_submits_a_sit_command_and_mirrors_the_stance() {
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
            kuluu_render::combat_stance::RestKind::Sit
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
