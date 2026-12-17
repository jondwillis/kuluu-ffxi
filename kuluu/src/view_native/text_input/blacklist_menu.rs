use super::*;

use kuluu_render::hud::menu::MenuRowActivated;

use crate::view_native::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use crate::view_native::command_surface::CommandFeedback;
use crate::view_native::slash_commands::BLACKLIST_COMMANDS;
use kuluu_snapshot::BlacklistReply;

/// The log mode of the Blacklist answer lines.
const REPLY_MODE: u8 = 121;

/// Owns confirm in the Blacklist window and its Options menu, the `/blacklist`
/// words, and the lines that answer an edit. A row opens Options; Delete
/// removes the entry at once, prints nothing and returns to the list. The
/// shared menu keeps cursor movement and Escape, and Escape from Options
/// returns to the list unchanged
/// (docs/blacklist-mutelist-reference-observations-implement-ad37-w55-20261216.json).
pub struct BlacklistMenuPlugin;

impl Plugin for BlacklistMenuPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MenuConfirmOwners>()
            .init_resource::<SilentBlacklistReplies>()
            .add_message::<MenuRowActivated>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(
                Update,
                (
                    blacklist_input_system
                        .after(handle_input_system)
                        .before(super::text_input_system)
                        .before(super::mouse_nav_dispatch_system),
                    blacklist_reply_system.before(CommandFeedbackSet),
                )
                    .run_if(in_state(AppPhase::InGame)),
            );
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(|kind| matches!(kind, MenuKind::Blacklist | MenuKind::BlacklistOptions));
        app.init_resource::<crate::view_native::slash_commands::SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<crate::view_native::slash_commands::SlashCommandRegistry>()
            .register("Blacklist", BLACKLIST_COMMANDS)
            .unwrap_or_else(|e| panic!("BlacklistMenuPlugin: {e}"));
    }
}

/// Answers still to arrive for a Delete from the window, which prints no line.
#[derive(Resource, Default)]
struct SilentBlacklistReplies(u32);

fn blacklist_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<MenuRowActivated>,
    bindings: Res<Bindings>,
    mut mode: ResMut<InputMode>,
    mut claims: ResMut<WorldKeyClaims>,
    scene_state: Res<SceneState>,
    mut silent: ResMut<SilentBlacklistReplies>,
    cmd_tx: Res<CommandTx>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let pressed: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    let clicked: Vec<usize> = clicks.read().map(|ev| ev.slot).collect();
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let owns = |stack: &MenuStack| {
        stack
            .current()
            .is_some_and(|l| matches!(l.kind, MenuKind::Blacklist | MenuKind::BlacklistOptions))
    };
    for key in pressed {
        if owns(stack) && bindings.matches_logical(Action::NavConfirm, &key) {
            claims.claim(&key);
            confirm(stack, &scene_state.snapshot, &mut silent, &cmd_tx.0);
        }
    }
    for slot in clicked {
        if owns(stack) {
            if let Some(level) = stack.current_mut() {
                level.cursor = slot;
            }
            confirm(stack, &scene_state.snapshot, &mut silent, &cmd_tx.0);
        }
    }
}

/// An entry opens Options. Delete sends the request, returns to the list on
/// its first row and waits on the answer without printing it.
fn confirm(
    stack: &mut MenuStack,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    silent: &mut SilentBlacklistReplies,
    cmd_tx: &Sender<AgentCommand>,
) {
    let Some(level) = stack.current() else {
        return;
    };
    match level.kind {
        MenuKind::Blacklist => {
            if level.cursor < snapshot.blacklist.len() {
                stack.push(MenuKind::BlacklistOptions);
            }
        }
        MenuKind::BlacklistOptions => {
            let entry = stack
                .levels
                .iter()
                .rev()
                .find(|l| l.kind == MenuKind::Blacklist)
                .and_then(|l| snapshot.blacklist.get(l.cursor));
            if let Some(entry) = entry {
                let sent = cmd_tx.try_send(AgentCommand::BlacklistEdit {
                    op: ffxi_proto::blacklist::BlacklistOp::Delete,
                    name: entry.name.clone(),
                    account_id: entry.id,
                });
                if sent.is_ok() {
                    silent.0 += 1;
                }
            }
            stack.pop();
            if let Some(list) = stack.current_mut() {
                list.cursor = 0;
            }
        }
        _ => {}
    }
}

/// The mode-121 line for the newest answer, once.
fn reply_line(reply: BlacklistReply) -> &'static str {
    match reply {
        BlacklistReply::Added => "Added to blacklist.",
        BlacklistReply::Removed => "Removed from blacklist.",
        BlacklistReply::FailedAdd => "Failed to add to blacklist.",
        BlacklistReply::FailedRemove => "Failed to remove from blacklist.",
    }
}

fn blacklist_reply_system(
    scene_state: Res<SceneState>,
    mut seen: Local<u32>,
    mut silent: ResMut<SilentBlacklistReplies>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    let Some((seq, reply)) = scene_state.snapshot.blacklist_reply else {
        return;
    };
    if seq == *seen {
        return;
    }
    *seen = seq;
    // Only a delete answer is silent, so a lost delete answer never hides a
    // later add answer.
    let delete_answer = matches!(
        reply,
        BlacklistReply::Removed | BlacklistReply::FailedRemove
    );
    if silent.0 > 0 && delete_answer {
        silent.0 -= 1;
        return;
    }
    feedback.write(CommandFeedbackEmitted(CommandFeedback::ModeLine {
        log_mode: REPLY_MODE,
        text: reply_line(reply).into(),
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{BlacklistEntryView, SceneSnapshot};

    fn listed() -> SceneSnapshot {
        SceneSnapshot {
            blacklist: vec![BlacklistEntryView {
                id: 1005,
                name: "Shadenative".into(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn a_row_opens_options_and_escape_returns_unchanged() {
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let mut silent = SilentBlacklistReplies::default();
        let mut stack = MenuStack::direct(MenuKind::Blacklist);
        confirm(&mut stack, &listed(), &mut silent, &tx);
        assert_eq!(stack.current().unwrap().kind, MenuKind::BlacklistOptions);
        assert!(stack.pop());
        assert_eq!(stack.current().unwrap().kind, MenuKind::Blacklist);
    }

    #[test]
    fn an_empty_list_opens_nothing() {
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let mut silent = SilentBlacklistReplies::default();
        let mut stack = MenuStack::direct(MenuKind::Blacklist);
        confirm(&mut stack, &SceneSnapshot::default(), &mut silent, &tx);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Blacklist);
    }

    #[test]
    fn delete_sends_the_listed_id_returns_to_the_list_and_stays_silent() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut silent = SilentBlacklistReplies::default();
        let mut stack = MenuStack::direct(MenuKind::Blacklist);
        confirm(&mut stack, &listed(), &mut silent, &tx);
        confirm(&mut stack, &listed(), &mut silent, &tx);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Blacklist);
        assert_eq!(silent.0, 1);
        match rx.try_recv() {
            Ok(AgentCommand::BlacklistEdit {
                op,
                name,
                account_id,
            }) => {
                assert_eq!(op, ffxi_proto::blacklist::BlacklistOp::Delete);
                assert_eq!((name.as_str(), account_id), ("Shadenative", 1005));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_answers_print_their_observed_lines() {
        assert_eq!(reply_line(BlacklistReply::Added), "Added to blacklist.");
        assert_eq!(
            reply_line(BlacklistReply::FailedRemove),
            "Failed to remove from blacklist."
        );
    }
}
