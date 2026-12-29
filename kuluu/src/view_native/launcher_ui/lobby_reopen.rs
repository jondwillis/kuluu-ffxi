//! Signs the lobby session in again after a request consumed it, so the
//! screens that follow still have one. A character select takes the lobby
//! handle, and a refused one leaves the client on the title menu.

use anyhow::Result;
use bevy::prelude::*;
use kuluu_session::lobby_client::CharSlot;

use super::flow::{FlowPoll, FlowReply, LauncherFlow};
use super::{
    async_work, CharListData, Credentials, LauncherClients, OpenedLobby, OpenedLobbyInner,
    RuntimeHandle,
};

/// The lobby session was lost and is to be opened again.
#[derive(Resource)]
pub(super) struct LobbyReopenWanted;

/// The next sign-in is the return from a map session, so it takes the kept
/// sign-in when the lobby client still holds one.
#[derive(Resource)]
pub(super) struct ResumeKeptSignIn;

/// The sign-in under way.
#[derive(Resource)]
pub(super) struct LobbyReopen {
    reply: FlowReply<Result<(Vec<CharSlot>, OpenedLobbyInner)>>,
}

/// Whether a session is on its way back.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct LobbyReopening<'w> {
    wanted: Option<Res<'w, LobbyReopenWanted>>,
    pending: Option<Res<'w, LobbyReopen>>,
}

impl LobbyReopening<'_> {
    pub(super) fn under_way(&self) -> bool {
        self.wanted.is_some() || self.pending.is_some()
    }
}

/// Drops a wanted or pending reopen, before another sign-in replaces it.
pub(super) fn cancel(commands: &mut Commands) {
    commands.remove_resource::<LobbyReopenWanted>();
    commands.remove_resource::<LobbyReopen>();
}

pub(super) fn start(
    mut commands: Commands,
    wanted: Option<Res<LobbyReopenWanted>>,
    runtime: Res<RuntimeHandle>,
    clients: Res<LauncherClients>,
    creds: Res<Credentials>,
    flow: Res<LauncherFlow>,
) {
    if wanted.is_none() {
        return;
    }
    commands.remove_resource::<LobbyReopenWanted>();
    if creds.user.is_empty() && creds.pol_id.is_empty() {
        return;
    }
    let (tx, reply) = flow.channel();
    let auth = clients.auth.clone();
    let lobby = clients.lobby.clone();
    let user = creds.user.clone();
    let pass = creds.pass.clone();
    let pol = (creds.pol_id.clone(), creds.pol_pass.clone());
    runtime.0.spawn(async move {
        let answer = async {
            let session = async_work::authenticate(&auth, &user, &pass, &pol).await?;
            let mut handle = lobby.open(&session).await?;
            handle.keep_login(&user);
            anyhow::Ok((
                handle.chars().to_vec(),
                OpenedLobbyInner {
                    handle: Some(handle),
                    auth: Some(session),
                },
            ))
        }
        .await;
        let _ = tx.send(answer);
    });
    commands.insert_resource(LobbyReopen { reply });
}

/// Stores the reopened session, unless another one is already open or another flow has started.
pub(super) fn poll(
    mut commands: Commands,
    chan: Option<ResMut<LobbyReopen>>,
    opened: Res<OpenedLobby>,
    mut chars: ResMut<CharListData>,
    flow: Res<LauncherFlow>,
) {
    let Some(mut chan) = chan else {
        return;
    };
    match chan.reply.poll(*flow) {
        FlowPoll::Ready(Ok((roster, lobby))) => {
            if let Ok(mut slot) = opened.0.lock() {
                if slot.handle.is_none() {
                    chars.0 = roster;
                    *slot = lobby;
                }
            }
        }
        FlowPoll::Ready(Err(e)) => tracing::warn!(error = format!("{e:#}"), "lobby reopen failed"),
        FlowPoll::Waiting => return,
        FlowPoll::Stale => {}
        FlowPoll::Lost => {
            tracing::warn!("lobby reopen task dropped its sender");
        }
    }
    commands.remove_resource::<LobbyReopen>();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reopened(new_flow: bool) -> App {
        let mut flow = LauncherFlow::default();
        let (tx, reply) = flow.channel();
        let answer = (vec![CharSlot::default()], OpenedLobbyInner::default());
        assert!(tx.send(Ok(answer)).is_ok());
        if new_flow {
            flow.begin();
        }
        let mut app = App::new();
        app.insert_resource(flow)
            .insert_resource(LobbyReopen { reply })
            .init_resource::<OpenedLobby>()
            .init_resource::<CharListData>()
            .add_systems(Update, poll);
        app.update();
        app
    }

    /// The reopen runs behind every screen, so the player can start another sign-in meanwhile.
    #[test]
    fn a_reopened_lobby_reaches_only_the_flow_that_lost_it() {
        for (new_flow, characters) in [(false, 1), (true, 0)] {
            let app = reopened(new_flow);
            assert_eq!(
                app.world().resource::<CharListData>().0.len(),
                characters,
                "new flow: {new_flow}"
            );
            assert!(!app.world().contains_resource::<LobbyReopen>());
        }
    }
}
