//! The Options rows of the View Request list and of the Party Member List.
//! The key owners record the confirmed row on the menu stack; this owner
//! carries it out. The received requests themselves belong to the session
//! (`SessionState::party_requests`).
//!
//! Reference behaviour:
//! docs/two-client-social-paired-observations-20261201.json
//! (`party_request_receiver`) and
//! docs/two-client-party-filter-paired-observations-20261128.json
//! (`member-list-options`).

use super::player_search::{PlayerSearchSubmit, RequestRows, SearchList, SearchOrigin};
use super::*;

use kuluu_render::hud::row_options::RowAction;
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
    /// Text to prefill in the chat input, which closes the menus.
    chat: Option<String>,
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
        RowAction::Tell => out.chat = Some(format!("/tell {name} ")),
        RowAction::Invite => {
            out.command = Some(AgentCommand::PartyInvite { name: name.into() });
        }
        RowAction::Request => {
            out.command = Some(AgentCommand::PartyRequest { name: name.into() });
        }
        RowAction::CancelRequest => {
            out.command = scene
                .party
                .iter()
                .find(|member| member.name.as_deref() == Some(name))
                .map(|member| AgentCommand::LinkRequestCancel {
                    target_id: member.id,
                });
        }
        RowAction::DeleteRequest => {
            if let Some(id) = requester() {
                out.command = Some(AgentCommand::PartyRequestDelete { id: Some(id) });
                out.reopen = Some(RequestRows::Without(id));
            }
        }
        RowAction::ClearHistory => {
            out.command = Some(AgentCommand::PartyRequestDelete { id: None });
            out.reopen = Some(RequestRows::Cleared);
        }
        RowAction::SendMessage => {
            kuluu_session::unimplemented::note("Send Message");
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
    if let Some(text) = out.chat {
        *mode = InputMode::Chat(ChatBuffer::with_prefix(&text));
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
        assert_eq!(out.reopen, Some(RequestRows::Cleared));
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
                .as_deref(),
            Some("/tell Shadecheck ")
        );
    }
}
