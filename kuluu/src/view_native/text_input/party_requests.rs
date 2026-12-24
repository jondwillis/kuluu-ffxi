//! The Options rows of a search result, the View Request list and the Party
//! Member List. The key owners record the confirmed row on the menu stack;
//! this owner carries it out. The received requests themselves belong to the
//! session (`SessionState::party_requests`).
//!
//! Reference behaviour:
//! docs/search-result-options-observations-20261223.json.

use super::player_search::{PlayerSearchSubmit, RequestRows, SearchList, SearchOrigin};
use super::*;

use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{CommandFeedback, ERROR_MESSAGE_CHAT_MODE};
use kuluu_render::hud::row_options::RowAction;
use kuluu_render::input_mode::ChatPrompt;
use kuluu_snapshot::{PlayerSearchScope, SceneSnapshot};

/// Carries out the Options rows. Without it those rows close their box and do
/// nothing; `/join`, `/decline` and invites do not depend on it.
pub struct PartyRequestsPlugin;

impl Plugin for PartyRequestsPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.add_message::<PlayerSearchSubmit>().add_systems(
            Update,
            apply_row_action
                .after(super::player_search::player_search_input_system)
                .after(super::text_input_system)
                .after(super::mouse_nav_dispatch_system)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

/// What one confirmed row asks for.
#[derive(Debug, Default)]
struct Outcome {
    command: Option<AgentCommand>,
    /// Fill the request list again, without the removed requests.
    reopen: Option<RequestRows>,
    /// The chat line to open over the menus.
    chat: Option<ChatBuffer>,
    /// Close the list window: the list it showed is gone.
    close: bool,
}

/// The answer to the question the open chat line asks: `None` for an ordinary
/// line, `Some(None)` for an empty answer, which prints nothing.
///
/// Send Message has no PlayOnline service to reach, so it prints the line the
/// reference prints when that service refuses the message.
pub(super) fn prompt_answer(mode: &InputMode) -> Option<Option<CommandFeedbackEmitted>> {
    let InputMode::Chat(buffer) = mode else {
        return None;
    };
    let text = match buffer.prompt? {
        ChatPrompt::FriendName => "Failed to send. (19)",
    };
    Some((!buffer.text.trim().is_empty()).then(|| {
        CommandFeedbackEmitted(CommandFeedback::ModeLine {
            log_mode: ERROR_MESSAGE_CHAT_MODE,
            text: text.to_owned(),
        })
    }))
}

/// The character id of a listed player.
fn listed_id(scene: &SceneSnapshot, name: &str) -> Option<u32> {
    let searched = scene.player_search.rows.iter().map(|r| (&r.name, r.id));
    let members = scene.party_member_list.rows.iter().map(|r| (&r.name, r.id));
    searched
        .chain(members)
        .find(|(listed, _)| *listed == name)?
        .1
}

fn outcome(action: RowAction, name: &str, scene: &SceneSnapshot) -> Outcome {
    let requester = || {
        scene
            .party_requests
            .iter()
            .find(|request| request.name == name)
            .map(|request| request.id)
    };
    let mut out = Outcome::default();
    match action {
        RowAction::Tell => out.chat = Some(ChatBuffer::with_prefix(&format!("/tell {name} "))),
        RowAction::Invite => {
            out.command = Some(AgentCommand::PartyInvite { name: name.into() });
        }
        RowAction::Request => {
            out.command = Some(AgentCommand::PartyRequest { name: name.into() });
        }
        RowAction::CancelRequest => {
            out.command = listed_id(scene, name)
                .map(|target_id| AgentCommand::LinkRequestCancel { target_id });
        }
        RowAction::DeleteRequest => {
            if let Some(id) = requester() {
                out.command = Some(AgentCommand::PartyRequestDelete { id: Some(id) });
                out.reopen = Some(RequestRows::Without(id));
            }
        }
        RowAction::ClearHistory => {
            out.command = Some(AgentCommand::PartyRequestDelete { id: None });
            out.close = true;
        }
        RowAction::SendMessage => {
            let mut chat = ChatBuffer::with_prefix(name);
            chat.prompt = Some(ChatPrompt::FriendName);
            out.chat = Some(chat);
        }
    }
    out
}

fn apply_row_action(
    mode: Option<ResMut<InputMode>>,
    scene: Res<SceneState>,
    cmd_tx: Option<Res<CommandTx>>,
    mut searches: MessageWriter<PlayerSearchSubmit>,
) {
    let Some(mut mode) = mode else {
        return;
    };
    if !matches!(&*mode, InputMode::Menu(stack) if stack.row_action.is_some()) {
        return;
    }
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let Some((action, name)) = stack.row_action.take().map(|row| *row) else {
        return;
    };
    let origin = if stack
        .current()
        .is_some_and(|level| matches!(level.kind, MenuKind::Party(_)))
    {
        SearchOrigin::PartyMenu
    } else {
        SearchOrigin::Command
    };
    let out = outcome(action, &name, &scene.snapshot);
    if let Some(command) = out.command {
        if !cmd_tx
            .as_ref()
            .is_some_and(|tx| tx.0.try_send(command).is_ok())
        {
            tracing::warn!(?action, "party request row: the session took no command");
            return;
        }
    }
    if let Some(rows) = out.reopen {
        // The refilled list starts on its title row. A window opened by
        // `/recruitlist` can stay up across the refill.
        if let Some(focus) = stack.search_results.as_mut() {
            focus.cursor = 0;
        }
        searches.write(PlayerSearchSubmit {
            scope: PlayerSearchScope::World,
            origin,
            filter: Default::default(),
            zone: None,
            name: None,
            list: SearchList::Requests(rows),
        });
    }
    if out.close {
        super::player_search::close_results(&mut mode);
    }
    if let Some(mut line) = out.chat {
        line.under_menu = Some(Box::new(mode.clone()));
        *mode = InputMode::Chat(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::PartyRequestRow;

    fn scene() -> SceneSnapshot {
        SceneSnapshot {
            party_requests: vec![PartyRequestRow {
                id: 7,
                index: 0x401,
                name: "Shadecheck".into(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn delete_request_drops_the_entry_and_refills_the_list_without_it() {
        let out = outcome(RowAction::DeleteRequest, "Shadecheck", &scene());
        assert!(matches!(
            out.command,
            Some(AgentCommand::PartyRequestDelete { id: Some(7) })
        ));
        assert_eq!(out.reopen, Some(RequestRows::Without(7)));
        let out = outcome(RowAction::ClearHistory, "", &scene());
        assert!(matches!(
            out.command,
            Some(AgentCommand::PartyRequestDelete { id: None })
        ));
        assert_eq!(out.reopen, None);
        assert!(out.close);
    }

    #[test]
    fn invite_and_tell_go_to_their_owners() {
        assert!(matches!(
            outcome(RowAction::Invite, "Shadecheck", &scene()).command,
            Some(AgentCommand::PartyInvite { name }) if name == "Shadecheck"
        ));
        assert_eq!(
            outcome(RowAction::Tell, "Shadecheck", &scene())
                .chat
                .map(|line| line.text),
            Some("/tell Shadecheck ".to_owned())
        );
        let line = outcome(RowAction::SendMessage, "Shadecheck", &scene())
            .chat
            .expect("the friend prompt");
        assert_eq!(line.prompt, Some(ChatPrompt::FriendName));
        assert_eq!(line.text, "Shadecheck");
    }
}
