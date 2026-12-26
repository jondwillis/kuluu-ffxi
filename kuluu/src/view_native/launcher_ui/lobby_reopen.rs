//! Signs the lobby session in again after a request consumed it, so the
//! screens that follow still have one. A character select takes the lobby
//! handle, and a refused one leaves the client on the title menu.

use anyhow::Result;
use bevy::prelude::*;
use kuluu_session::auth_client::AuthSession;
use kuluu_session::lobby_client::LobbyHandle;
use tokio::sync::oneshot;

use super::{async_work, CharListData, Credentials, LauncherClients, OpenedLobby, RuntimeHandle};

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
    rx: oneshot::Receiver<Result<(LobbyHandle, AuthSession)>>,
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
) {
    if wanted.is_none() {
        return;
    }
    commands.remove_resource::<LobbyReopenWanted>();
    if creds.user.is_empty() && creds.pol_id.is_empty() {
        return;
    }
    let (tx, rx) = oneshot::channel();
    let auth = clients.auth.clone();
    let lobby = clients.lobby.clone();
    let user = creds.user.clone();
    let pass = creds.pass.clone();
    let pol = (creds.pol_id.clone(), creds.pol_pass.clone());
    runtime.0.spawn(async move {
        let reply = async {
            let session = async_work::authenticate(&auth, &user, &pass, &pol).await?;
            let mut handle = lobby.open(&session).await?;
            handle.keep_login(&user);
            anyhow::Ok((handle, session))
        }
        .await;
        let _ = tx.send(reply);
    });
    commands.insert_resource(LobbyReopen { rx });
}

/// Stores the reopened session, unless another one is already open.
pub(super) fn poll(
    mut commands: Commands,
    chan: Option<ResMut<LobbyReopen>>,
    opened: Res<OpenedLobby>,
    mut chars: ResMut<CharListData>,
) {
    let Some(mut chan) = chan else {
        return;
    };
    match chan.rx.try_recv() {
        Ok(Ok((handle, auth))) => {
            if let Ok(mut slot) = opened.0.lock() {
                if slot.handle.is_none() {
                    chars.0 = handle.chars().to_vec();
                    slot.handle = Some(handle);
                    slot.auth = Some(auth);
                }
            }
        }
        Ok(Err(e)) => tracing::warn!(error = format!("{e:#}"), "lobby reopen failed"),
        Err(oneshot::error::TryRecvError::Empty) => return,
        Err(oneshot::error::TryRecvError::Closed) => {
            tracing::warn!("lobby reopen task dropped its sender");
        }
    }
    commands.remove_resource::<LobbyReopen>();
}
