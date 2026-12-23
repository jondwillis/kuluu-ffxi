//! Session side of the Link character menu. `LinkMenuPlugin` carries out the
//! rows that stay in the client and writes a message for each row that
//! leaves it; this owner sends the Cancel Request packet and starts the
//! Search query.
//!
//! The reference sends c2s 0x11C for Cancel Request. Its Search runs on the
//! search connection, which the packet tap does not show. The Winsock trace
//! showed a name query for the speaker; Search sends it and opens the results
//! window as a command does.

use super::*;

use kuluu_render::hud::link_menu::{LinkCancelRequest, LinkSearchRequest};
use kuluu_snapshot::PlayerSearchScope;

/// Sends Cancel Request and Search for the Link menu. Without it those rows
/// have no effect beyond closing the menu.
pub struct LinkMenuSessionPlugin;

impl Plugin for LinkMenuSessionPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.add_message::<LinkCancelRequest>()
            .add_message::<LinkSearchRequest>()
            .add_message::<PlayerSearchSubmit>()
            .add_systems(
                Update,
                (send_cancel_requests, start_searches).run_if(in_state(AppPhase::InGame)),
            );
    }
}

fn send_cancel_requests(
    mut cancels: MessageReader<LinkCancelRequest>,
    cmd_tx: Option<Res<CommandTx>>,
) {
    for cancel in cancels.read() {
        let command = AgentCommand::LinkRequestCancel {
            target_id: cancel.target_id,
        };
        if !cmd_tx
            .as_ref()
            .is_some_and(|tx| tx.0.try_send(command).is_ok())
        {
            tracing::warn!(?cancel, "link request cancel: the session took no command");
        }
    }
}

fn start_searches(
    mut searches: MessageReader<LinkSearchRequest>,
    mut submits: MessageWriter<PlayerSearchSubmit>,
) {
    for search in searches.read() {
        submits.write(PlayerSearchSubmit {
            scope: PlayerSearchScope::World,
            origin: SearchOrigin::Command,
            filter: SearchFilter::default(),
            list: crate::view_native::text_input::SearchList::Query,
            zone: None,
            name: Some(search.name.clone()),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_sends_the_command_and_search_submits_a_world_query() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.add_message::<LinkCancelRequest>()
            .add_message::<LinkSearchRequest>()
            .add_message::<PlayerSearchSubmit>()
            .insert_resource(CommandTx(tx))
            .add_systems(Update, (send_cancel_requests, start_searches));
        app.world_mut()
            .write_message(LinkCancelRequest { target_id: 10 });
        app.world_mut().write_message(LinkSearchRequest {
            name: "Surveynat".into(),
        });
        app.update();
        match rx.try_recv() {
            Ok(AgentCommand::LinkRequestCancel { target_id }) => assert_eq!(target_id, 10),
            other => panic!("expected the cancel command, got {other:?}"),
        }
        let submits = app.world().resource::<Messages<PlayerSearchSubmit>>();
        let sent: Vec<_> = submits.iter_current_update_messages().collect();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].scope, PlayerSearchScope::World);
        assert_eq!(sent[0].name.as_deref(), Some("Surveynat"));
        assert_eq!(sent[0].origin, SearchOrigin::Command);
    }
}
