//! Movement and status-menu outcomes, applied from typed messages.

use super::*;
use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
use crate::view_native::slash_commands::{MovementOutcome, StatusMenuOutcome};

/// Writes the outcome to its feature's message stream. Returns it unchanged
/// when no feature plugin applies it.
pub(super) fn route_feature_outcome(
    outcome: SlashOutcome,
    outcomes: &mut FeatureOutcomes,
) -> Option<SlashOutcome> {
    match outcome {
        SlashOutcome::NavInfo | SlashOutcome::AutoMove => {
            outcomes.movement.write(MovementOutcome(outcome));
        }
        #[cfg(debug_assertions)]
        SlashOutcome::Widescan => {
            outcomes.status_menus.write(StatusMenuOutcome(outcome));
        }
        SlashOutcome::SetSitStance(_) => {
            outcomes.status_menus.write(StatusMenuOutcome(outcome));
        }
        other => return Some(other),
    }
    None
}

/// Applies `/navinfo`, after the chat editor has parsed its line.
pub(crate) fn apply_movement_outcomes(
    mut messages: ResMut<Messages<MovementOutcome>>,
    navmesh: NavmeshOverlay,
    mut scene_state: ResMut<SceneState>,
    mut automove: MessageWriter<crate::view_native::input::AutoMoveRequested>,
) {
    for MovementOutcome(outcome) in messages.drain() {
        match outcome {
            SlashOutcome::NavInfo => {
                let self_pos = scene_state.snapshot.self_pos.pos;
                super::report_nav_info(&navmesh.state, self_pos, &mut scene_state);
            }
            SlashOutcome::AutoMove => {
                automove.write(crate::view_native::input::AutoMoveRequested);
            }
            _ => {}
        }
    }
}

/// Applies the sit stance and debug widescan outcomes.
pub(crate) fn apply_status_menu_outcomes(
    mut messages: ResMut<Messages<StatusMenuOutcome>>,
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut slash_writers: SlashWriters,
) {
    let cmd_tx = &cmd_tx.0;
    let scene_state = &mut *scene_state;
    for StatusMenuOutcome(outcome) in messages.drain() {
        match outcome {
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
                    continue;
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
            #[cfg(debug_assertions)]
            SlashOutcome::Widescan => {
                let _ = cmd_tx.try_send(AgentCommand::WidescanRequest);
                let rows = kuluu_render::hud::map_screen::widescan_rows(&scene_state.snapshot);
                if rows.is_empty() {
                    push_system_chat_line(
                        scene_state,
                        "[widescan] no targets (requesting refresh…)".into(),
                    );
                } else {
                    push_system_chat_line(
                        scene_state,
                        format!("[widescan] {} target(s):", rows.len()),
                    );
                    for row in rows {
                        push_system_chat_line(scene_state, format!("  {}", row.label));
                    }
                }
            }
            _ => {}
        }
    }
}
