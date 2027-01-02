//! The keys of the Emote List window. Cursor movement stays with the generic
//! menu; this handles the emote pick, Manual Sort and its cancel steps.

use bevy::input::keyboard::Key;
use kuluu_render::hud::emote_list::{row_emote, EmoteLock, EmoteSort};
use kuluu_render::hud::menu::DynamicMenu;
use kuluu_render::input_mode::{InputMode, MenuKind, MenuStack, SubTargetAction};
use kuluu_render::SceneState;

use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
use kuluu_session::state::AgentCommand;
use tokio::sync::mpsc::Sender;

use super::{open_sub_target, Action, Bindings, SlashWriters};

/// One key press and what it is read against.
pub(super) struct EmoteKey<'a> {
    pub key: &'a Key,
    pub bindings: &'a Bindings,
    pub dynamic: &'a DynamicMenu,
    pub scene_state: &'a mut SceneState,
    pub current_target: std::option::Option<u32>,
}

/// Handles a key while the Emote List is the open window. `None` leaves the key
/// to the generic menu; `Some` consumes it, with the mode to switch to if any.
///
/// A locked chair answers with a line, and a locked Job emote is sent at once
/// without the target cursor
/// (docs/charts/chat-client-side-lines.md#refusals-of-other-menus).
pub(super) fn handle_emote_list_key(
    pressed: EmoteKey,
    stack: &mut MenuStack,
    cmd_tx: &Sender<AgentCommand>,
    slash_writers: &mut SlashWriters,
) -> Option<Option<InputMode>> {
    let EmoteKey {
        key,
        bindings,
        dynamic,
        scene_state,
        current_target,
    } = pressed;
    let state = slash_writers.emote_list.as_deref_mut()?;
    let level = stack.current()?;
    if level.kind != MenuKind::EmoteList {
        return None;
    }
    let cursor = level.cursor;
    let row = dynamic.rows.get(cursor);
    if bindings.matches_logical(Action::SelectActiveWindow, key) {
        state.sort = match state.sort {
            EmoteSort::Browse => EmoteSort::Option,
            EmoteSort::Option => EmoteSort::Browse,
            moving => moving,
        };
        return Some(None);
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        state.sort = match state.sort {
            EmoteSort::Browse => {
                let cursor = state.close_list(cursor)?;
                stack.current_mut()?.cursor = cursor;
                return Some(None);
            }
            EmoteSort::Option => EmoteSort::Browse,
            EmoteSort::Source => EmoteSort::Option,
            // The reference returned to the Manual box from a reorder.
            EmoteSort::Destination(_) => EmoteSort::Option,
        };
        return Some(None);
    }
    if !bindings.matches_logical(Action::NavConfirm, key) {
        // The Option box holds the cursor, so the rows do not move.
        return (state.sort == EmoteSort::Option).then_some(None);
    }
    match state.sort {
        EmoteSort::Option => state.sort = EmoteSort::Source,
        EmoteSort::Source => {
            if let Some(id) = row.and_then(row_emote) {
                state.sort = EmoteSort::Destination(id);
            }
        }
        EmoteSort::Destination(picked) => {
            state.move_to(&dynamic.rows, picked, cursor);
            state.sort = EmoteSort::Browse;
        }
        EmoteSort::Browse => {
            let entry = row.and_then(|row| state.entry(row)).cloned();
            if let Some(entry) = entry.as_ref().filter(|entry| entry.opens) {
                let cursor = state.open_list(entry.emote_id, cursor);
                stack.current_mut()?.cursor = cursor;
                return Some(None);
            }
            let locked = entry
                .and_then(|entry| entry.lock)
                .filter(|lock| lock.locked(&scene_state.snapshot));
            match locked {
                Some(EmoteLock::Chair(_)) => {
                    slash_writers.feedback.write(CommandFeedbackEmitted(
                        CommandFeedback::game_message(
                            MessageResource::Errors,
                            error_message::CHAIR_NOT_POSSESSED,
                        ),
                    ));
                    return Some(None);
                }
                Some(EmoteLock::Job(bit)) => {
                    let target = current_target
                        .and_then(|id| scene_state.snapshot.entities.iter().find(|e| e.id == id));
                    let command = AgentCommand::Emote {
                        emote_id: ffxi_proto::map::emote::JOB,
                        mode: ffxi_proto::map::emote::mode::ALL,
                        param: ffxi_proto::map::emote::JOB_PARAM_BASE + u16::from(bit),
                        target_id: target.map(|e| e.id),
                        target_index: target.map(|e| e.act_index),
                    };
                    if cmd_tx.try_send(command).is_err() {
                        bevy::log::warn!("emote list: command channel full; emote dropped");
                    }
                    return Some(None);
                }
                None => {}
            }
            // The pick is the same held line a typed `/bow <st>` makes, and it
            // returns to this window.
            let (Some(row), Some(tokens)) = (row, slash_writers.text_tokens.as_deref_mut()) else {
                return Some(None);
            };
            let next = open_sub_target(
                SubTargetAction::HeldLine,
                current_target,
                scene_state,
                InputMode::Menu(stack.clone()),
            );
            if next.is_some() {
                tokens.hold_menu_line(held_line(&row.label));
            }
            return Some(next);
        }
    }
    Some(None)
}

/// The line that a pick runs once the target cursor closes. The commands that
/// take no target would read `<st>` as their own argument.
fn held_line(name: &str) -> String {
    let word = name.split_whitespace().next().unwrap_or_default();
    if ["/sit", "/sitchair", "/jump"].contains(&word) {
        name.to_string()
    } else {
        format!("{name} <st>")
    }
}

#[cfg(test)]
mod tests {
    use super::held_line;

    #[test]
    fn only_emotes_hold_the_target_token() {
        for (name, line) in [
            ("/bow", "/bow <st>"),
            ("/bell C3", "/bell C3 <st>"),
            ("/jobemote war", "/jobemote war <st>"),
            ("/sitchair 12", "/sitchair 12"),
            ("/sit", "/sit"),
            ("/jump", "/jump"),
        ] {
            assert_eq!(held_line(name), line);
        }
    }
}
