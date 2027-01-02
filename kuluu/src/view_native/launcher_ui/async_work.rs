use std::sync::Arc;

use anyhow::{anyhow, Context, Result};
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::prelude::*;
use kuluu_session::auth_client::{AuthClient, AuthFlavor};
use kuluu_session::lobby_client::{
    CharCreateOutcome, CreateStep, DeleteOutcome, LobbyClient, LobbyHandle, LobbyRefusal,
    MapHandoff, SignInStep,
};
use kuluu_session::session::InitialState;
use tokio::sync::{oneshot, watch};

use crate::launcher::Selection;

use super::flow::{FlowPoll, FlowReply, LauncherFlow};
use super::lobby_reopen::{self, LobbyReopenWanted, ResumeKeptSignIn};
use super::refusal::{RefusalNotice, RefusalPath, DATA_UPDATED_CODE};
use super::{
    ChangePasswordForm, CharCreateError, CharCreateForm, CharListData, CreateAccountErrorMsg,
    CreateAccountForm, Credentials, FollowingRefusal, LauncherClients, LauncherState,
    LoginErrorHeading, LoginErrorMsg, LoginErrorReturn, LoginForm, OpenedLobby, OpenedLobbyInner,
    PendingConnect, RuntimeHandle, SelectedChar, ServerSelectForm,
};

use crate::launcher_store::{
    self, keyring_account_key, keyring_square_enix_key, SavedAccount, KEYRING_SERVICE,
};
use crate::secret_store::SecretStore;

/// What a successful sign-in is worth keeping. `username` is the identity the
/// account is keyed on, and for a PlayOnline account the Square Enix pair is
/// the second one the handshake needs.
struct Saveable<'a> {
    username: &'a str,
    password: &'a str,
    square_enix_id: &'a str,
    square_enix_password: &'a str,
    remember: bool,
}

fn save_on_success(server_name: &str, acct: &Saveable) {
    let username = acct.username;
    let key = keyring_account_key(server_name, username);
    let sqex_key = keyring_square_enix_key(server_name, username);
    let remember_password = if acct.remember {
        let stored = SecretStore::set(KEYRING_SERVICE, &key, acct.password);
        if acct.square_enix_password.is_empty() {
            SecretStore::delete(KEYRING_SERVICE, &sqex_key);
        } else {
            SecretStore::set(KEYRING_SERVICE, &sqex_key, acct.square_enix_password);
        }
        stored
    } else {
        SecretStore::delete(KEYRING_SERVICE, &key);
        SecretStore::delete(KEYRING_SERVICE, &sqex_key);
        false
    };
    if acct.remember && !remember_password {
        tracing::warn!(
            server_name,
            username,
            "password could not be saved; not remembering it"
        );
    }

    let mut store = launcher_store::load();
    store
        .accounts
        .retain(|a| !(a.server_name == server_name && a.username == username));
    store.accounts.insert(
        0,
        SavedAccount {
            server_name: server_name.to_string(),
            username: username.to_string(),
            remember_password,
            square_enix_id: acct.square_enix_id.to_string(),
        },
    );
    store.last_used = Some((server_name.to_string(), username.to_string()));
    if let Err(e) = launcher_store::save(&store) {
        tracing::warn!(error = %e, "launcher_store: save failed");
    }
}

struct AuthOk {
    chars: Vec<kuluu_session::lobby_client::CharSlot>,
    lobby: OpenedLobbyInner,
    user: String,
    pass: String,
    pol: (String, String),
}

#[derive(Resource)]
pub(super) struct AuthInFlightChan {
    reply: FlowReply<Result<AuthOk>>,
    steps: watch::Receiver<SignInStep>,
}

#[derive(Component)]
pub(super) struct AuthUiRoot;

pub(super) fn spawn_auth_task(
    mut commands: Commands,
    runtime: Res<RuntimeHandle>,
    clients: Res<LauncherClients>,
    form: Res<LoginForm>,
    mut creds: ResMut<Credentials>,
    resume: Option<Res<ResumeKeptSignIn>>,
    mut flow: ResMut<LauncherFlow>,
) {
    flow.begin();
    creds.user = form.user.clone();
    creds.pass = form.pass.clone();
    creds.pol_id = form.pol_id.clone();
    creds.pol_pass = form.pol_pass.clone();
    lobby_reopen::cancel(&mut commands);
    let resume = resume.is_some();
    commands.remove_resource::<ResumeKeptSignIn>();

    let (tx, reply) = flow.channel();
    let auth: Arc<AuthClient> = clients.auth.clone();
    let lobby: Arc<LobbyClient> = clients.lobby.clone();
    let user = form.user.clone();
    let pass = form.pass.clone();
    let pol = (form.pol_id.clone(), form.pol_pass.clone());
    lobby.restart_sign_in_steps();
    let steps = lobby.sign_in_steps();

    runtime.0.spawn(async move {
        let res = run_auth_then_open(&auth, &lobby, &user, &pass, &pol, resume).await;
        let _ = tx.send(res);
    });

    commands.insert_resource(AuthInFlightChan { reply, steps });
}

async fn run_auth_then_open(
    auth: &AuthClient,
    lobby: &LobbyClient,
    user: &str,
    pass: &str,
    pol: &(String, String),
    resume: bool,
) -> Result<AuthOk> {
    // A sign-in the player submitted is checked by the server, so it takes
    // nothing kept.
    let kept = if resume {
        lobby.resume(user).await
    } else {
        lobby.forget_login();
        None
    };
    let (session, mut handle) = match kept {
        Some(kept) => kept,
        None => {
            tracing::debug!(user, "auth task: logging in");
            let mut session = authenticate(auth, user, pass, pol)
                .await
                .map_err(|e| e.context("login"))?;
            tracing::debug!("auth task: login succeeded, opening lobby");
            // `context` keeps the typed `LobbyRefusal` in the chain, so the
            // refusal box can read its code; reformatting the error into a new
            // one drops it.
            let handle = lobby
                .open(&session)
                .await
                .map_err(|e| e.context("opening lobby"))?;
            // The lobby status request answered during the open.
            session.resolve_playonline();
            (session, handle)
        }
    };
    handle.keep_login(user);

    tracing::info!(
        char_count = handle.chars().len(),
        "auth task: lobby opened, sending result"
    );
    Ok(AuthOk {
        chars: handle.chars().to_vec(),
        lobby: OpenedLobbyInner {
            handle: Some(handle),
            auth: Some(session),
        },
        user: user.to_string(),
        pass: pass.to_string(),
        pol: pol.clone(),
    })
}

pub(super) fn poll_auth_system(
    mut commands: Commands,
    mut chan: ResMut<AuthInFlightChan>,
    mut next_state: ResMut<NextState<LauncherState>>,
    mut error_box: ErrorBox,
    mut chars: ResMut<CharListData>,
    opened: Res<OpenedLobby>,
    mut creds: ResMut<Credentials>,
    form: Res<LoginForm>,
    server_form: Res<ServerSelectForm>,
    server_info: Res<super::ServerInfo>,
    clients: Res<LauncherClients>,
    agreement: Res<super::agreement::AgreementAccepted>,
    mut notice: ResMut<super::lobby_dialog::PendingLobbyNotice>,
    route: super::SignInRoute,
    delete_return: Option<Res<super::char_list::DeleteReturn>>,
    flow: Res<LauncherFlow>,
) {
    match chan.reply.poll(*flow) {
        FlowPoll::Ready(Ok(ok)) => {
            tracing::info!(
                char_count = ok.chars.len(),
                "auth succeeded, transitioning to CharList"
            );
            chars.0 = ok.chars;
            if let Some(delete_return) = &delete_return {
                delete_return.restore_slots(&mut chars.0);
            }

            if let Ok(mut slot) = opened.0.lock() {
                *slot = ok.lobby;
            }
            let server_name = server_form
                .selected
                .clone()
                .unwrap_or_else(|| server_info.server.clone());
            let playonline = clients.auth.flavor == AuthFlavor::PlayOnline;
            let (username, password) = if playonline {
                (ok.pol.0.as_str(), ok.pol.1.as_str())
            } else {
                (ok.user.as_str(), ok.pass.as_str())
            };
            if !username.is_empty() {
                save_on_success(
                    &server_name,
                    &Saveable {
                        username,
                        password,
                        square_enix_id: if playonline { &ok.user } else { "" },
                        square_enix_password: if playonline { &ok.pass } else { "" },
                        remember: form.remember_password,
                    },
                );
            }
            if let (Some(profile_name), Some(fingerprint)) = (
                server_info.profile_name.as_deref(),
                clients.auth.verifier.fingerprint_hex(),
            ) {
                let mut store = launcher_store::load();
                if launcher_store::record_certificate_pin(&mut store, profile_name, &fingerprint) {
                    tracing::info!(profile_name, cert_sha256 = %fingerprint, "recorded server certificate pin");
                    if let Err(e) = launcher_store::save(&store) {
                        tracing::warn!(error = %e, "launcher_store: save failed");
                    }
                }
            }
            creds.user = ok.user;
            creds.pass = ok.pass;
            creds.pol_id = ok.pol.0;
            creds.pol_pass = ok.pol.1;
            commands.remove_resource::<AuthInFlightChan>();
            next_state.set(super::lobby_dialog::after_sign_in(
                *agreement,
                &notice,
                route.landing(),
            ));
        }
        FlowPoll::Ready(Err(e)) => {
            tracing::error!(error = format!("{e:#}"), "auth failed");
            // A notice waits for the roster; with no roster it is dropped.
            notice.0 = None;
            error_box.msg.0 = format!("{e:#}");
            error_box.heading.0 = None;
            *error_box.ret = LoginErrorReturn::Login;
            if let Some(notice) = RefusalNotice::of_error(RefusalPath::Login, &e) {
                tracing::warn!(?notice, diagnostic = %error_box.msg.0, "lobby refusal");
                show_refusal(
                    notice,
                    error_box.dat.as_deref(),
                    &mut error_box.msg,
                    &mut error_box.heading,
                    &mut error_box.ret,
                );
            }
            commands.remove_resource::<AuthInFlightChan>();
            next_state.set(LauncherState::LoginError);
        }
        FlowPoll::Stale => {
            commands.remove_resource::<AuthInFlightChan>();
            next_state.set(LauncherState::Login);
        }
        FlowPoll::Waiting => {}
        FlowPoll::Lost => {
            tracing::error!("auth task dropped its sender unexpectedly");
            error_box.msg.0 = "auth task dropped its sender unexpectedly".into();
            commands.remove_resource::<AuthInFlightChan>();
            next_state.set(LauncherState::LoginError);
        }
    }
}

/// The sign-in's progress box: the reference's line and bar fill at each step
/// (docs/lobby-progress-bar-fill-20261226.json). Its brief fills after the last
/// reply are not drawn.
pub(super) fn spawn_auth_ui(
    mut commands: Commands,
    dat: Option<Res<crate::view_native::DatRootRes>>,
) {
    let (line, fill) = sign_in_progress(SignInStep::default(), dat.as_deref());
    spawn_progress_box(
        &mut commands,
        AuthUiRoot,
        SignInStatusText,
        SignInProgressFill,
        line,
        fill,
    );
}

/// The line of the sign-in progress box.
#[derive(Component)]
pub(super) struct SignInStatusText;

/// The filled part of its bar.
#[derive(Component)]
pub(super) struct SignInProgressFill;

/// The line and the filled part of the bar while the sign-in waits on `step`.
fn sign_in_progress(
    step: SignInStep,
    dat: Option<&crate::view_native::DatRootRes>,
) -> (String, f32) {
    use ffxi_dat::xistring::lobby_text as entry;
    let (index, fallback, done) = match step {
        SignInStep::Connection => (entry::SETTING_UP_CONNECTION, "Setting up connection.", 14),
        SignInStep::PlayerData => (entry::ACQUIRING_PLAYER_DATA, "Acquiring player data.", 16),
        SignInStep::ServerData => (
            entry::ACQUIRING_SERVER_DATA,
            "Acquiring FINAL FANTASY XI server data.",
            18,
        ),
    };
    let line = super::lobby_dialog::lobby_text(dat, index, fallback);
    (line, done as f32 / SIGN_IN_STEPS)
}

/// The reference counts its sign-in bar in 21 steps.
const SIGN_IN_STEPS: f32 = 21.0;

pub(super) fn drive_auth_ui(
    chan: Option<ResMut<AuthInFlightChan>>,
    dat: Option<Res<crate::view_native::DatRootRes>>,
    mut status: Query<&mut Text, With<SignInStatusText>>,
    mut fill: Query<&mut Node, With<SignInProgressFill>>,
) {
    let Some(mut chan) = chan else {
        return;
    };
    if !chan.steps.has_changed().unwrap_or(false) {
        return;
    }
    let step = *chan.steps.borrow_and_update();
    let (line, share) = sign_in_progress(step, dat.as_deref());
    for mut text in &mut status {
        text.0.clone_from(&line);
    }
    for mut node in &mut fill {
        node.width = Val::Percent(share * 100.0);
    }
}

pub(super) fn despawn_auth_ui(mut commands: Commands, q: Query<Entity, With<AuthUiRoot>>) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

struct ConnectOk {
    handoff: MapHandoff,
    auth: kuluu_session::auth_client::AuthSession,
}

struct ConnectErr {
    msg: String,
    return_to: LoginErrorReturn,
    refusal: Option<RefusalNotice>,
}

/// The resources that make up the error box.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct ErrorBox<'w> {
    msg: ResMut<'w, LoginErrorMsg>,
    heading: ResMut<'w, LoginErrorHeading>,
    ret: ResMut<'w, LoginErrorReturn>,
    dat: Option<Res<'w, crate::view_native::DatRootRes>>,
}

impl ErrorBox<'_> {
    /// Fills the box for a failure with no lobby code.
    pub(super) fn fail(&mut self, message: String) {
        self.msg.0 = message;
        self.heading.0 = None;
        *self.ret = LoginErrorReturn::Login;
    }

    /// Fills the box with `notice`.
    pub(super) fn refuse(&mut self, notice: RefusalNotice) {
        show_refusal(
            notice,
            self.dat.as_deref(),
            &mut self.msg,
            &mut self.heading,
            &mut self.ret,
        );
    }
}

/// FFXI-3115, the box that follows a failed login right after a rename.
const AFTER_RENAME_CODE: u16 = 115;

/// Shows the box queued behind the one the player has just dismissed, and
/// leaves character select from it.
pub(super) fn show_following_refusal(
    mut commands: Commands,
    following: Option<ResMut<FollowingRefusal>>,
    mut error_box: ErrorBox,
    roots: Query<Entity, With<super::login::ErrorUiRoot>>,
) {
    let Some(notice) = following.and_then(|mut following| following.take_due()) else {
        return;
    };
    error_box.refuse(notice);
    *error_box.ret = LoginErrorReturn::Login;
    for root in &roots {
        commands.entity(root).despawn();
    }
    commands.run_system_cached(super::login::spawn_error_ui);
}

/// The refusal box for `notice`: the code line as the heading, the table
/// sentence as the body, and the screen OK leads to. With no sentence the
/// body repeats the code line, which the box then draws once. The
/// diagnostic text stays in the log.
fn show_refusal(
    notice: RefusalNotice,
    dat: Option<&crate::view_native::DatRootRes>,
    msg: &mut LoginErrorMsg,
    heading: &mut LoginErrorHeading,
    ret: &mut LoginErrorReturn,
) {
    let table = dat.and_then(|dat| dat.0.as_deref()).map(|root| {
        ffxi_dat::MenuTextTable::open_from_root(root, ffxi_dat::menu_text::ERROR_MESSAGE_FILE_ID)
    });
    let (line, sentence) = notice.box_text(table.as_ref());
    msg.0 = sentence.unwrap_or_else(|| line.clone());
    heading.0 = Some(line);
    *ret = notice.route();
}

#[derive(Resource)]
pub(super) struct ConnectInFlightChan {
    reply: FlowReply<std::result::Result<ConnectOk, ConnectErr>>,
}

#[derive(Component)]
pub(super) struct ConnectUiRoot;

pub(super) fn spawn_connect_task(
    mut commands: Commands,
    runtime: Res<RuntimeHandle>,
    clients: Res<LauncherClients>,
    creds: Res<Credentials>,
    sel: Res<SelectedChar>,
    opened: Res<OpenedLobby>,
    flow: Res<LauncherFlow>,
) {
    // This select signs in itself when the slot is empty.
    lobby_reopen::cancel(&mut commands);
    let Some(slot) = sel.0.clone() else {
        let (tx, reply) = flow.channel();
        let _ = tx.send(Err(ConnectErr {
            msg: "no character selected".into(),
            return_to: LoginErrorReturn::CharList,
            refusal: None,
        }));
        commands.insert_resource(ConnectInFlightChan { reply });
        return;
    };

    let (handle, stored_auth) = match opened.0.lock() {
        Ok(mut g) => (g.handle.take(), g.auth.take()),
        Err(_) => (None, None),
    };

    match (handle, stored_auth) {
        (Some(handle), Some(auth_session)) => {
            let (tx, reply) = flow.channel();
            runtime.0.spawn(async move {
                let res = select_with_existing_handle(handle, &slot, auth_session).await;
                let _ = tx.send(res);
            });
            commands.insert_resource(ConnectInFlightChan { reply });
        }
        _ => {
            let (tx, reply) = flow.channel();
            let auth: Arc<AuthClient> = clients.auth.clone();
            let lobby: Arc<LobbyClient> = clients.lobby.clone();
            let user = creds.user.clone();
            let pass = creds.pass.clone();
            let pol = (creds.pol_id.clone(), creds.pol_pass.clone());
            runtime.0.spawn(async move {
                let res = reopen_and_select(&auth, &lobby, &user, &pass, &pol, &slot).await;
                let _ = tx.send(res);
            });
            commands.insert_resource(ConnectInFlightChan { reply });
        }
    }
}

async fn select_with_existing_handle(
    handle: LobbyHandle,
    slot: &kuluu_session::lobby_client::CharSlot,
    auth_session: kuluu_session::auth_client::AuthSession,
) -> std::result::Result<ConnectOk, ConnectErr> {
    let handoff = handle
        .select(slot.char_id, &slot.name)
        .await
        .map_err(|e| ConnectErr {
            refusal: RefusalNotice::of_error(RefusalPath::Select, &e),
            msg: format!("lobby select: {e}"),
            return_to: LoginErrorReturn::CharList,
        })?;
    if let Some(pol) = &auth_session.playonline {
        pol.character_selected(slot.char_id);
    }
    Ok(ConnectOk {
        handoff,
        auth: auth_session,
    })
}

/// A PlayOnline profile authenticates two identities, so its sign-in takes a
/// path `login` has no room for.
pub(super) async fn authenticate(
    auth: &AuthClient,
    user: &str,
    pass: &str,
    pol: &(String, String),
) -> anyhow::Result<kuluu_session::auth_client::AuthSession> {
    if auth.flavor == AuthFlavor::PlayOnline {
        return auth
            .login_playonline(kuluu_session::pol_inhouse::Credentials {
                playonline_id: pol.0.clone(),
                playonline_password: pol.1.clone(),
                square_enix_id: user.to_string(),
                square_enix_password: pass.to_string(),
                otp: None,
            })
            .await;
    }
    auth.login(user, pass).await
}

async fn reopen_and_select(
    auth: &AuthClient,
    lobby: &LobbyClient,
    user: &str,
    pass: &str,
    pol: &(String, String),
    slot: &kuluu_session::lobby_client::CharSlot,
) -> std::result::Result<ConnectOk, ConnectErr> {
    let mut session = authenticate(auth, user, pass, pol)
        .await
        .map_err(|e| ConnectErr {
            refusal: None,
            msg: format!("re-login: {e}"),
            return_to: LoginErrorReturn::Login,
        })?;
    let mut handle = lobby.open(&session).await.map_err(|e| ConnectErr {
        refusal: RefusalNotice::of_error(RefusalPath::Select, &e),
        msg: format!("reopening lobby: {e}"),
        return_to: LoginErrorReturn::CharList,
    })?;
    session.resolve_playonline();
    handle.keep_login(user);
    let handoff = handle
        .select(slot.char_id, &slot.name)
        .await
        .map_err(|e| ConnectErr {
            refusal: RefusalNotice::of_error(RefusalPath::Select, &e),
            msg: format!("lobby select: {e}"),
            return_to: LoginErrorReturn::CharList,
        })?;
    if let Some(pol) = &session.playonline {
        pol.character_selected(slot.char_id);
    }
    Ok(ConnectOk {
        handoff,
        auth: session,
    })
}

pub(super) fn poll_connect_system(
    mut commands: Commands,
    chan: Option<ResMut<ConnectInFlightChan>>,
    mut next_state: ResMut<NextState<LauncherState>>,
    mut err: ResMut<LoginErrorMsg>,
    mut err_return: ResMut<LoginErrorReturn>,
    mut err_heading: ResMut<LoginErrorHeading>,
    dat: Option<Res<crate::view_native::DatRootRes>>,
    sel: Res<SelectedChar>,
    creds: Res<Credentials>,
    mut pending: ResMut<PendingConnect>,
    mut entry: Option<ResMut<super::lobby::WorldEntryHold>>,
    renamed: Option<Res<super::lobby::SubmittedAfterRename>>,
    flow: Res<LauncherFlow>,
) {
    // A successful login drops the channel while a screen plugin still holds
    // this state.
    let Some(mut chan) = chan else { return };
    match chan.reply.poll(*flow) {
        FlowPoll::Ready(Ok(ok)) => {
            let slot = sel
                .0
                .clone()
                .expect("SelectedChar must be set when ConnectInFlight succeeds");
            pending.0 = Some(Selection {
                user: creds.user.clone(),
                password: creds.pass.clone(),
                char_id: slot.char_id,
                char_name: slot.name,
                initial_state: InitialState {
                    auth: ok.auth,
                    handoff: ok.handoff,
                },
            });
            commands.remove_resource::<ConnectInFlightChan>();
            commands.remove_resource::<super::lobby::SubmittedAfterRename>();
            match entry.as_deref_mut() {
                Some(entry) => entry.connected = true,
                None => next_state.set(LauncherState::Done),
            }
        }
        FlowPoll::Ready(Err(e)) => {
            err.0 = e.msg;
            err_heading.0 = None;
            match e.refusal {
                Some(notice) => {
                    tracing::warn!(?notice, diagnostic = %err.0, "lobby refusal");
                    show_refusal(
                        notice,
                        dat.as_deref(),
                        &mut err,
                        &mut err_heading,
                        &mut err_return,
                    );
                }
                None => *err_return = e.return_to,
            }
            if renamed.is_some() {
                commands.remove_resource::<super::lobby::SubmittedAfterRename>();
                commands.insert_resource(FollowingRefusal::new(RefusalNotice {
                    path: RefusalPath::Select,
                    code: Some(AFTER_RENAME_CODE),
                }));
            } else if *err_return != LoginErrorReturn::Login {
                // The select consumed the lobby session, and only the login
                // form opens another by itself.
                commands.insert_resource(LobbyReopenWanted);
            }
            commands.remove_resource::<ConnectInFlightChan>();
            next_state.set(LauncherState::LoginError);
        }
        FlowPoll::Stale => {
            commands.remove_resource::<ConnectInFlightChan>();
            next_state.set(LauncherState::Login);
        }
        FlowPoll::Waiting => {}
        FlowPoll::Lost => {
            err.0 = "connect task dropped its sender unexpectedly".into();
            *err_return = LoginErrorReturn::CharList;
            commands.insert_resource(LobbyReopenWanted);
            // A later login's failure is not one right after a rename.
            commands.remove_resource::<super::lobby::SubmittedAfterRename>();
            commands.remove_resource::<ConnectInFlightChan>();
            next_state.set(LauncherState::LoginError);
        }
    }
}

pub(super) fn spawn_connect_ui(mut commands: Commands, sel: Res<SelectedChar>) {
    let name = sel.0.as_ref().map(|s| s.name.as_str()).unwrap_or("...");
    commands
        .spawn((
            ConnectUiRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(20.0),
                ..default()
            },
            BackgroundColor(crate::view_native::widgets::SCREEN_BG),
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new(format!("Selecting {name}...")),
                TextFont {
                    font_size: 20.0.into(),
                    ..default()
                },
                TextColor(crate::view_native::widgets::ACCENT_CYAN),
            ));
            parent.spawn((
                Text::new("Lobby select + map handoff in progress."),
                TextFont {
                    font_size: 12.0.into(),
                    ..default()
                },
                TextColor(Color::srgb(0.6, 0.6, 0.6)),
            ));
        });
}

pub(super) fn despawn_connect_ui(mut commands: Commands, q: Query<Entity, With<ConnectUiRoot>>) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

enum CharCreateOk {
    Created {
        handle: LobbyHandle,
        created_name: String,
    },
    /// The server refused the name. The handle and auth go back into
    /// `OpenedLobby` so another name can be submitted on the same session.
    NameRefused {
        handle: LobbyHandle,
        auth: kuluu_session::auth_client::AuthSession,
        refusal: LobbyRefusal,
    },
}

#[derive(Resource)]
pub(super) struct CharCreateInFlightChan {
    reply: FlowReply<Result<CharCreateOk>>,
    steps: watch::Receiver<CreateStep>,
}

#[derive(Component)]
pub(super) struct CharCreateUiRoot;

/// The name the 0x22 check passed on this lobby session, so the confirm
/// sends only the 0x21 register.
#[derive(Resource)]
pub(super) struct NameChecked(pub String);

/// The creation the form describes.
pub(super) fn char_create_spec(
    form: &CharCreateForm,
) -> kuluu_session::lobby_client::CharCreateSpec {
    kuluu_session::lobby_client::CharCreateSpec {
        name: form.name.clone(),
        race: form.race,
        job: form.job,
        nation: form.nation,
        size: form.size,
        face: form.face,
        world_name: form.world_name.clone(),
        gold_world_pass: form.gold_world_pass.clone(),
        skip_intro_cs: u8::from(form.skip_intro_cs),
    }
}

pub(super) fn spawn_char_create_task(
    mut commands: Commands,
    runtime: Res<RuntimeHandle>,
    clients: Res<LauncherClients>,
    form: Res<CharCreateForm>,
    opened: Res<OpenedLobby>,
    checked: Option<Res<NameChecked>>,
    flow: Res<LauncherFlow>,
) {
    let (tx, reply) = flow.channel();

    let (handle, auth) = match opened.0.lock() {
        Ok(mut g) => (g.handle.take(), g.auth.take()),
        Err(_) => (None, None),
    };

    let spec = char_create_spec(&form);
    let checked = checked.is_some_and(|checked| checked.0 == spec.name);
    commands.remove_resource::<NameChecked>();
    let lobby = clients.lobby.clone();
    lobby.restart_create_steps();
    let steps = lobby.create_steps();

    let (Some(handle), Some(auth)) = (handle, auth) else {
        runtime.0.spawn(async move {
            let _ = tx.send(Err(anyhow!(
                "no live lobby session available - please log in again"
            )));
        });
        commands.insert_resource(CharCreateInFlightChan { reply, steps });
        return;
    };

    runtime.0.spawn(async move {
        let res = run_char_create(handle, auth, spec, checked).await;
        let _ = tx.send(res);
    });
    commands.insert_resource(CharCreateInFlightChan { reply, steps });
}

async fn run_char_create(
    handle: LobbyHandle,
    auth: kuluu_session::auth_client::AuthSession,
    spec: kuluu_session::lobby_client::CharCreateSpec,
    checked: bool,
) -> Result<CharCreateOk> {
    let name = spec.name.clone();
    tracing::info!(name = %name, race = spec.race, job = spec.job, "char-create: sending");
    let outcome = Context::context(
        if checked {
            handle
                .register_character(&auth, &spec)
                .await
                .map(CharCreateOutcome::Created)
        } else {
            handle.create_character(&auth, &spec).await
        },
        "character creation",
    )?;
    let refreshed = match outcome {
        CharCreateOutcome::Created(handle) => handle,
        CharCreateOutcome::NameRefused { handle, refusal } => {
            return Ok(CharCreateOk::NameRefused {
                handle,
                auth,
                refusal,
            });
        }
    };
    tracing::info!(
        name = %name,
        char_count = refreshed.chars().len(),
        "char-create: succeeded, lobby refreshed in-place"
    );

    Ok(CharCreateOk::Created {
        handle: refreshed,
        created_name: name,
    })
}

/// The line of the creation progress box.
#[derive(Component)]
pub(super) struct CharCreateStatusText;

/// Seconds the name-check line shows at least, so a fast server still
/// draws the box before its answer (the reference draws it before the
/// refusal box).
pub(super) const CHECK_HOLD_SECS: f64 = 0.6;

/// When the creation request went out; the answer waits `CHECK_HOLD_SECS`.
#[derive(Resource)]
pub(super) struct CharCreateCheckStart(f64);

/// Seconds the full bar shows after the last register stage, held for 10
/// reference frames at 30 FPS before the box closes
/// (docs/charts/lobby-progress-bar.md).
const COMPLETE_HOLD_SECS: f64 = 10.0 / 30.0;

/// The server accepted the character: the box shows the full bar until
/// `ends_at`.
#[derive(Resource)]
pub(super) struct CharCreateAcquiring {
    ends_at: f64,
    created_name: String,
}

/// The line and fill of the register progress box while it waits on `step`.
fn register_progress(step: CreateStep) -> (usize, &'static str, f32) {
    use ffxi_dat::xistring::lobby_text as entry;
    match step {
        CreateStep::Registering => (
            entry::REGISTERING_CHARACTER,
            "Registering character data onto the lobby server.",
            REGISTER_BAR_FILL,
        ),
        CreateStep::AcquiringList => (
            entry::ACQUIRING_CHARACTER_LIST,
            "Acquiring character list.",
            ACQUIRE_LIST_BAR_FILL,
        ),
    }
}

/// Follows the register request's steps and moves the line and bar fill.
pub(super) fn drive_char_create_ui(
    mut chan: Option<ResMut<CharCreateInFlightChan>>,
    dat: Option<Res<crate::view_native::DatRootRes>>,
    mut status: Query<&mut Text, With<CharCreateStatusText>>,
    mut fill: Query<&mut Node, With<CharCreateProgressFill>>,
) {
    let Some(chan) = chan.as_deref_mut() else {
        return;
    };
    if !chan.steps.has_changed().unwrap_or(false) {
        return;
    }
    let step = *chan.steps.borrow_and_update();
    let (entry, fallback, share) = register_progress(step);
    let line = super::lobby_dialog::lobby_text(dat.as_deref(), entry, fallback);
    for mut text in &mut status {
        text.0.clone_from(&line);
    }
    for mut node in &mut fill {
        node.width = Val::Percent(share * 100.0);
    }
}

pub(super) fn poll_char_create_system(
    mut commands: Commands,
    mut chan: ResMut<CharCreateInFlightChan>,
    acquiring: Option<Res<CharCreateAcquiring>>,
    check_start: Option<Res<CharCreateCheckStart>>,
    time: Res<Time<Real>>,
    mut status: Query<&mut Text, With<CharCreateStatusText>>,
    mut fill: Query<&mut Node, With<CharCreateProgressFill>>,
    mut next_state: ResMut<NextState<LauncherState>>,
    mut err: ResMut<CharCreateError>,
    creds: Res<Credentials>,
    mut form: ResMut<LoginForm>,
    opened: Res<OpenedLobby>,
    mut notice: ResMut<super::lobby_dialog::PendingLobbyNotice>,
    dat: Option<Res<crate::view_native::DatRootRes>>,
    flow: Res<LauncherFlow>,
) {
    if let Some(hold) = acquiring {
        if time.elapsed_secs_f64() < hold.ends_at {
            return;
        }
        let created_name = hold.created_name.clone();
        commands.remove_resource::<CharCreateAcquiring>();
        if let Ok(mut slot) = opened.0.lock() {
            slot.handle = None;
            slot.auth = None;
        }
        notice.0 = Some(super::lobby_dialog::PendingLobbyNotice::registered(
            dat.as_deref(),
            created_name,
        ));
        form.user = creds.user.clone();
        form.pass = creds.pass.clone();
        err.0.clear();
        commands.remove_resource::<CharCreateInFlightChan>();
        next_state.set(LauncherState::AuthInFlight);
        return;
    }
    if check_start.is_some_and(|start| time.elapsed_secs_f64() < start.0 + CHECK_HOLD_SECS) {
        return;
    }
    match chan.reply.poll(*flow) {
        FlowPoll::Ready(Ok(CharCreateOk::NameRefused {
            handle,
            auth,
            refusal,
        })) => {
            tracing::info!(
                code = refusal.code,
                "char-create: name refused, lobby session kept"
            );
            if let Ok(mut slot) = opened.0.lock() {
                slot.handle = Some(handle);
                slot.auth = Some(auth);
            }
            notice.0 = Some(super::lobby_dialog::PendingLobbyNotice::name_refused(
                dat.as_deref(),
                refusal.code,
            ));
            err.0.clear();
            commands.remove_resource::<CharCreateInFlightChan>();
            next_state.set(LauncherState::LobbyNotice);
        }
        FlowPoll::Ready(Ok(CharCreateOk::Created {
            handle,
            created_name,
        })) => {
            tracing::info!(
                name = %created_name,
                char_count = handle.chars().len(),
                "char-create: success - bouncing through AuthInFlight to clear server's justCreatedNewChar flag"
            );

            let line = super::lobby_dialog::lobby_text(
                dat.as_deref(),
                ffxi_dat::xistring::lobby_text::ACQUIRING_CHARACTER_LIST,
                "Acquiring character list.",
            );
            for mut text in &mut status {
                text.0 = line.clone();
            }
            for mut node in &mut fill {
                node.width = Val::Percent(100.0);
            }
            commands.insert_resource(CharCreateAcquiring {
                ends_at: time.elapsed_secs_f64() + COMPLETE_HOLD_SECS,
                created_name,
            });
        }
        FlowPoll::Ready(Err(e)) => {
            tracing::error!(error = format!("{e:#}"), "char-create failed");
            err.0 = format!("{e:#}");
            commands.remove_resource::<CharCreateInFlightChan>();
            next_state.set(LauncherState::CharCreateError);
        }
        FlowPoll::Stale => {
            commands.remove_resource::<CharCreateInFlightChan>();
            next_state.set(LauncherState::Login);
        }
        FlowPoll::Waiting => {}
        FlowPoll::Lost => {
            err.0 = "char-create task dropped its sender unexpectedly".into();
            commands.remove_resource::<CharCreateInFlightChan>();
            next_state.set(LauncherState::CharCreateError);
        }
    }
}

pub(super) fn spawn_char_create_ui(
    mut commands: Commands,
    time: Res<Time<Real>>,
    dat: Option<Res<crate::view_native::DatRootRes>>,
    checked: Option<Res<NameChecked>>,
) {
    commands.insert_resource(CharCreateCheckStart(time.elapsed_secs_f64()));
    let (entry, fallback, fill) = if checked.is_some() {
        register_progress(CreateStep::Registering)
    } else {
        (
            ffxi_dat::xistring::lobby_text::CHECKING_NAME_AND_PASS,
            "Checking name and Gold World Pass.",
            CHECK_BAR_FILL,
        )
    };
    let progress = super::lobby_dialog::lobby_text(dat.as_deref(), entry, fallback);
    spawn_progress_box(
        &mut commands,
        CharCreateUiRoot,
        CharCreateStatusText,
        CharCreateProgressFill,
        progress,
        fill,
    );
}

/// The lobby's framed box of one progress line and its bar, over the scene.
fn spawn_progress_box(
    commands: &mut Commands,
    root: impl Component,
    line_marker: impl Component,
    fill_marker: impl Component,
    line: String,
    fill: f32,
) {
    commands
        .spawn((root, super::common::screen_root()))
        .with_children(|root| {
            super::common::spawn_static_panel(root, PROGRESS_BOX_WIDTH_PX, |panel| {
                spawn_progress_content(panel, line_marker, fill_marker, line, fill);
            });
        });
}

/// One centered progress line and its 256 px bar, inside a panel.
pub(super) fn spawn_progress_content(
    panel: &mut ChildSpawnerCommands,
    line_marker: impl Component,
    fill_marker: impl Component,
    line: String,
    fill: f32,
) {
    panel.spawn((
        line_marker,
        Text::new(line),
        TextLayout {
            justify: Justify::Center,
            ..default()
        },
        TextFont {
            font_size: 15.0.into(),
            ..default()
        },
        bevy::feathers::theme::ThemedText,
    ));
    panel
        .spawn((
            Node {
                width: px(PROGRESS_BAR_WIDTH_PX),
                height: px(PROGRESS_BAR_HEIGHT_PX),
                align_self: AlignSelf::Center,
                ..default()
            },
            BackgroundColor(PROGRESS_FILL.with_alpha(PROGRESS_TRACK_ALPHA)),
        ))
        .with_children(|bar| {
            bar.spawn((
                fill_marker,
                Node {
                    width: Val::Percent(fill * 100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(PROGRESS_FILL),
            ));
        });
}

/// The filled part of the progress bar under the line.
#[derive(Component)]
pub(super) struct CharCreateProgressFill;

/// The reference's track on a 1280 x 720 frame, centred under the line, in both
/// the sign-in and the name check (docs/lobby-progress-bar-fill-20261226.json).
pub(super) const PROGRESS_BAR_WIDTH_PX: f32 = 256.0;
pub(super) const PROGRESS_BAR_HEIGHT_PX: f32 = 16.0;
pub(super) const PROGRESS_FILL: Color = crate::view_native::widgets::BODY_TEXT;
pub(super) const PROGRESS_TRACK_ALPHA: f32 = 0.25;

/// Fill of the bar while the name check waits for the server: 24 of the
/// reference's 31 steps (type 4: 21 finished + 3 inside state 20). The fill
/// follows protocol steps, not time, so it stays put for as long as the reply
/// takes (docs/lobby-progress-bar-fill-20261226.json).
pub(super) const CHECK_BAR_FILL: f32 = 24.0 / 31.0;

/// Fill while Register waits for the 0x21 reply: 24 of the reference's 39
/// steps (type 3 without state 20: 21 finished + 3 inside state 4).
/// Observed at 157.54 px of 256 (docs/lobby-progress-bar-register-observation-20261228.json).
const REGISTER_BAR_FILL: f32 = 24.0 / 39.0;

/// Fill while the character list is fetched after Register: 36 of 39 steps
/// (states 1, 4 and 19 finished, plus 1 inside state 2). Observed at
/// 236.31 px of 256 (docs/lobby-progress-bar-register-observation-20261228.json).
const ACQUIRE_LIST_BAR_FILL: f32 = 36.0 / 39.0;

/// Width of the framed progress box, the same as the lobby notice box
/// (the reference's box spans about 40% of a 1280 px frame).
pub(super) const PROGRESS_BOX_WIDTH_PX: f32 = 540.0;

pub(super) fn despawn_char_create_ui(
    mut commands: Commands,
    q: Query<Entity, With<CharCreateUiRoot>>,
) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

struct AccountCreateOk {
    user: String,
    pass: String,
}

#[derive(Resource)]
pub(super) struct AccountCreateInFlightChan {
    reply: FlowReply<Result<AccountCreateOk>>,
}

#[derive(Component)]
pub(super) struct AccountCreateUiRoot;

pub(super) fn spawn_account_create_task(
    mut commands: Commands,
    runtime: Res<RuntimeHandle>,
    clients: Res<LauncherClients>,
    form: Res<CreateAccountForm>,
    flow: Res<LauncherFlow>,
) {
    let (tx, reply) = flow.channel();
    let auth: Arc<AuthClient> = clients.auth.clone();
    let user = form.user.clone();
    let pass = form.pass.clone();

    runtime.0.spawn(async move {
        tracing::info!(user = %user, "account-create: ensure_account starting");
        let res = match auth.ensure_account(&user, &pass).await {
            Ok(()) => {
                tracing::info!(user = %user, "account-create: ensure_account ok");
                Ok(AccountCreateOk { user, pass })
            }
            Err(e) => Err(anyhow!("ensure_account: {e}")),
        };
        let _ = tx.send(res);
    });
    commands.insert_resource(AccountCreateInFlightChan { reply });
}

pub(super) fn poll_account_create_system(
    mut commands: Commands,
    mut chan: ResMut<AccountCreateInFlightChan>,
    mut next_state: ResMut<NextState<LauncherState>>,
    mut err: ResMut<CreateAccountErrorMsg>,
    mut login_form: ResMut<LoginForm>,
    mut create_form: ResMut<CreateAccountForm>,
    flow: Res<LauncherFlow>,
) {
    match chan.reply.poll(*flow) {
        FlowPoll::Ready(Ok(ok)) => {
            tracing::info!(user = %ok.user, "account-create: returning to Login with prefilled creds");

            login_form.user = ok.user.clone();
            login_form.pass = ok.pass.clone();

            create_form.user.clear();
            create_form.pass.clear();
            create_form.pass_confirm.clear();
            err.0.clear();
            commands.remove_resource::<AccountCreateInFlightChan>();
            next_state.set(LauncherState::Login);
        }
        FlowPoll::Ready(Err(e)) => {
            tracing::error!(error = %e, "account-create failed");
            err.0 = format!("{e:#}");
            commands.remove_resource::<AccountCreateInFlightChan>();
            next_state.set(LauncherState::CreateAccountError);
        }
        FlowPoll::Stale => {
            commands.remove_resource::<AccountCreateInFlightChan>();
            next_state.set(LauncherState::Login);
        }
        FlowPoll::Waiting => {}
        FlowPoll::Lost => {
            err.0 = "account-create task dropped its sender unexpectedly".into();
            commands.remove_resource::<AccountCreateInFlightChan>();
            next_state.set(LauncherState::CreateAccountError);
        }
    }
}

pub(super) fn spawn_account_create_ui(mut commands: Commands, form: Res<CreateAccountForm>) {
    let user = form.user.clone();
    commands
        .spawn((
            AccountCreateUiRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(20.0),
                ..default()
            },
            BackgroundColor(crate::view_native::widgets::SCREEN_BG),
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new(format!("Creating account '{user}'...")),
                TextFont {
                    font_size: 20.0.into(),
                    ..default()
                },
                TextColor(Color::srgb(0.30, 1.0, 0.65)),
            ));
            parent.spawn((
                Text::new("Contacting connect-server."),
                TextFont {
                    font_size: 12.0.into(),
                    ..default()
                },
                TextColor(Color::srgb(0.6, 0.6, 0.6)),
            ));
        });
}

pub(super) fn despawn_account_create_ui(
    mut commands: Commands,
    q: Query<Entity, With<AccountCreateUiRoot>>,
) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

#[derive(Resource)]
pub(super) struct ChangePasswordChan {
    reply: FlowReply<Result<()>>,
}

#[derive(Component)]
pub(super) struct ChangePasswordUiRoot;

pub(super) fn spawn_change_password_task(
    mut commands: Commands,
    runtime: Res<RuntimeHandle>,
    clients: Res<LauncherClients>,
    form: Res<ChangePasswordForm>,
    login: Res<LoginForm>,
    flow: Res<LauncherFlow>,
) {
    let (tx, reply) = flow.channel();
    let auth: Arc<AuthClient> = clients.auth.clone();
    let user = login.user.clone();
    let old = form.old.clone();
    let new_pw = form.new_pw.clone();
    runtime.0.spawn(async move {
        let res = auth
            .change_password(&user, &old, &new_pw)
            .await
            .map_err(|e| anyhow!("change_password: {e}"));
        let _ = tx.send(res);
    });
    commands.insert_resource(ChangePasswordChan { reply });
}

pub(super) fn poll_change_password_system(
    mut commands: Commands,
    mut chan: ResMut<ChangePasswordChan>,
    mut next_state: ResMut<NextState<LauncherState>>,
    mut err: ResMut<LoginErrorMsg>,
    mut form: ResMut<ChangePasswordForm>,
    mut login: ResMut<LoginForm>,
    flow: Res<LauncherFlow>,
) {
    match chan.reply.poll(*flow) {
        FlowPoll::Ready(Ok(())) => {
            login.pass = form.new_pw.clone();
            form.old.clear();
            form.new_pw.clear();
            form.confirm.clear();
            form.error.clear();
            commands.remove_resource::<ChangePasswordChan>();
            next_state.set(LauncherState::Login);
        }
        FlowPoll::Ready(Err(e)) => {
            err.0 = format!("{e:#}");
            commands.remove_resource::<ChangePasswordChan>();
            next_state.set(LauncherState::LoginError);
        }
        FlowPoll::Stale => {
            commands.remove_resource::<ChangePasswordChan>();
            next_state.set(LauncherState::Login);
        }
        FlowPoll::Waiting => {}
        FlowPoll::Lost => {
            err.0 = "change-password task dropped its sender unexpectedly".into();
            commands.remove_resource::<ChangePasswordChan>();
            next_state.set(LauncherState::LoginError);
        }
    }
}

pub(super) fn spawn_change_password_ui(mut commands: Commands) {
    commands
        .spawn((
            ChangePasswordUiRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(20.0),
                ..default()
            },
            BackgroundColor(crate::view_native::widgets::SCREEN_BG),
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new("Changing password..."),
                TextFont {
                    font_size: 20.0.into(),
                    ..default()
                },
                TextColor(crate::view_native::widgets::ACCENT_CYAN),
            ));
        });
}

pub(super) fn despawn_change_password_ui(
    mut commands: Commands,
    q: Query<Entity, With<ChangePasswordUiRoot>>,
) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

struct CharDeleteOk {
    outcome: DeleteOutcome,
    auth: kuluu_session::auth_client::AuthSession,
}

#[derive(Resource)]
pub(super) struct CharDeleteChan {
    reply: FlowReply<Result<CharDeleteOk>>,
}

#[derive(Component)]
pub(super) struct CharDeleteUiRoot;

pub(super) fn spawn_char_delete_task(
    mut commands: Commands,
    runtime: Res<RuntimeHandle>,
    sel: Res<SelectedChar>,
    opened: Res<OpenedLobby>,
    flow: Res<LauncherFlow>,
) {
    let (tx, reply) = flow.channel();
    let Some(slot) = sel.0.clone() else {
        runtime.0.spawn(async move {
            let _ = tx.send(Err(anyhow!("no character selected for delete")));
        });
        commands.insert_resource(CharDeleteChan { reply });
        return;
    };
    let (handle, auth) = match opened.0.lock() {
        Ok(mut g) => (g.handle.take(), g.auth.take()),
        Err(_) => (None, None),
    };
    let (Some(handle), Some(auth)) = (handle, auth) else {
        runtime.0.spawn(async move {
            let _ = tx.send(Err(anyhow!(
                "no live lobby session available - please log in again"
            )));
        });
        commands.insert_resource(CharDeleteChan { reply });
        return;
    };
    runtime.0.spawn(async move {
        let res = handle
            .delete_character(&auth, slot.char_id)
            .await
            .map(|outcome| CharDeleteOk { outcome, auth })
            .map_err(|e| anyhow!("delete_character: {e}"));
        let _ = tx.send(res);
    });
    commands.insert_resource(CharDeleteChan { reply });
}

pub(super) fn poll_char_delete_system(
    mut commands: Commands,
    mut chan: ResMut<CharDeleteChan>,
    mut next_state: ResMut<NextState<LauncherState>>,
    mut chars: ResMut<CharListData>,
    opened: Res<OpenedLobby>,
    creds: Res<Credentials>,
    mut form: ResMut<LoginForm>,
    mut notice: ResMut<super::lobby_dialog::PendingLobbyNotice>,
    dat: Option<Res<crate::view_native::DatRootRes>>,
    flow: Res<LauncherFlow>,
    mut error_box: ErrorBox,
) {
    match chan.reply.poll(*flow) {
        FlowPoll::Ready(Ok(CharDeleteOk {
            outcome: DeleteOutcome::Refused { handle, refusal },
            auth,
        })) => {
            commands.remove_resource::<CharDeleteChan>();
            if refusal.code == DATA_UPDATED_CODE {
                error_box.refuse(RefusalNotice {
                    path: RefusalPath::Select,
                    code: Some(refusal.code),
                });
                next_state.set(LauncherState::LoginError);
                return;
            }
            // The roster stays drawn behind the box, and OK returns to it.
            commands.insert_resource(super::char_list::DeleteReturn::of(&chars.0));
            notice.0 = Some(super::lobby_dialog::PendingLobbyNotice::delete_refused(
                dat.as_deref(),
                refusal.code,
            ));
            if let Ok(mut slot) = opened.0.lock() {
                slot.handle = Some(handle);
                slot.auth = Some(auth);
            }
            next_state.set(LauncherState::LobbyNotice);
        }
        FlowPoll::Ready(Ok(CharDeleteOk {
            outcome: DeleteOutcome::Deleted(handle),
            ..
        })) => {
            let delete_return = super::char_list::DeleteReturn::of(&chars.0);
            chars.0 = handle.chars().to_vec();
            delete_return.restore_slots(&mut chars.0);
            commands.insert_resource(delete_return);
            if handle.unused_content_ids() > 0 {
                notice.0 = Some(super::lobby_dialog::PendingLobbyNotice::unused_content_ids(
                    dat.as_deref(),
                ));
            }

            if let Ok(mut slot) = opened.0.lock() {
                slot.handle = None;
                slot.auth = None;
            }
            form.user = creds.user.clone();
            form.pass = creds.pass.clone();
            commands.remove_resource::<CharDeleteChan>();
            next_state.set(LauncherState::AuthInFlight);
        }
        FlowPoll::Ready(Err(e)) => {
            error_box.fail(format!("{e:#}"));
            commands.remove_resource::<CharDeleteChan>();
            next_state.set(LauncherState::LoginError);
        }
        FlowPoll::Stale => {
            commands.remove_resource::<CharDeleteChan>();
            next_state.set(LauncherState::Login);
        }
        FlowPoll::Waiting => {}
        FlowPoll::Lost => {
            error_box.fail("char-delete task dropped its sender unexpectedly".to_owned());
            commands.remove_resource::<CharDeleteChan>();
            next_state.set(LauncherState::LoginError);
        }
    }
}

pub(super) fn spawn_char_delete_ui(mut commands: Commands, sel: Res<SelectedChar>) {
    let name = sel
        .0
        .as_ref()
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "?".into());
    commands
        .spawn((
            CharDeleteUiRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(20.0),
                ..default()
            },
            BackgroundColor(crate::view_native::widgets::SCREEN_BG),
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new(format!("Deleting {name}...")),
                TextFont {
                    font_size: 20.0.into(),
                    ..default()
                },
                TextColor(kuluu_render::hud::style::theme::HEALTH_LOW),
            ));
        });
}

pub(super) fn despawn_char_delete_ui(
    mut commands: Commands,
    q: Query<Entity, With<CharDeleteUiRoot>>,
) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

/// A saved account's secret-store entries: its own, and the Square Enix one
/// that only a PlayOnline account has.
type StoredPasswords = (Option<String>, Option<String>);

#[derive(Resource)]
pub(super) struct KeyringPrefillChan {
    /// The saved account the passwords belong to.
    username: String,
    playonline: bool,
    rx: oneshot::Receiver<StoredPasswords>,
}

// Keychain reads block for seconds on macOS (measured ~2.4s per call,
// kuluu-7r9q), so the OnEnter(Login) prefill must not call SecretStore::get
// inline on the main thread.
pub(super) fn spawn_keyring_prefill(
    commands: &mut Commands,
    rt: &RuntimeHandle,
    server_name: String,
    username: String,
    playonline: bool,
) {
    let (tx, rx) = oneshot::channel();
    let account = username.clone();
    rt.0.spawn_blocking(move || {
        let read = |key: String| SecretStore::get(KEYRING_SERVICE, &key);
        let own = read(keyring_account_key(&server_name, &username));
        let square_enix = playonline
            .then(|| read(keyring_square_enix_key(&server_name, &username)))
            .flatten();
        let _ = tx.send((own, square_enix));
    });
    commands.insert_resource(KeyringPrefillChan {
        username: account,
        playonline,
        rx,
    });
}

pub(super) fn poll_keyring_prefill(
    mut commands: Commands,
    chan: Option<ResMut<KeyringPrefillChan>>,
    mut form: ResMut<LoginForm>,
    mut dirty: ResMut<super::login::LoginUiDirty>,
) {
    let Some(mut chan) = chan else {
        return;
    };
    match chan.rx.try_recv() {
        Ok((own, square_enix)) => {
            // The player can pick another saved account, or type, while the
            // read runs.
            if (own.is_some() || square_enix.is_some())
                && form.pass.is_empty()
                && form.pol_pass.is_empty()
                && form.account_key(chan.playonline) == chan.username
            {
                form.fill_passwords(chan.playonline, own, square_enix);
                dirty.0 = true;
            }
            commands.remove_resource::<KeyringPrefillChan>();
        }
        Err(oneshot::error::TryRecvError::Empty) => {}
        Err(oneshot::error::TryRecvError::Closed) => {
            commands.remove_resource::<KeyringPrefillChan>();
        }
    }
}

pub(super) fn drop_keyring_prefill(mut commands: Commands) {
    commands.remove_resource::<KeyringPrefillChan>();
}

#[cfg(test)]
mod char_create_hold_tests {
    use super::*;

    fn app_with_hold(ends_at: f64) -> App {
        let (_tx, reply) = LauncherFlow::default().channel();
        let (_step_tx, steps) = watch::channel(CreateStep::Registering);
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .init_resource::<LauncherFlow>()
            .init_resource::<CharCreateError>()
            .init_resource::<LoginForm>()
            .init_resource::<OpenedLobby>()
            .init_resource::<Credentials>()
            .init_resource::<super::super::lobby_dialog::PendingLobbyNotice>()
            .init_resource::<Time<Real>>()
            .insert_resource(CharCreateInFlightChan { reply, steps })
            .insert_resource(CharCreateAcquiring {
                ends_at,
                created_name: "Holdname".into(),
            })
            .add_systems(
                Update,
                poll_char_create_system.run_if(in_state(LauncherState::CharCreateInFlight)),
            );
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::CharCreateInFlight);
        app.update();
        app
    }

    #[test]
    fn the_full_bar_holds_then_the_registered_notice_follows() {
        let mut app = app_with_hold(0.5);
        app.update();
        app.update();
        assert_eq!(
            *app.world().resource::<State<LauncherState>>().get(),
            LauncherState::CharCreateInFlight
        );
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(std::time::Duration::from_secs(1));
        app.update();
        app.update();
        assert_eq!(
            *app.world().resource::<State<LauncherState>>().get(),
            LauncherState::AuthInFlight
        );
        let notice = &app
            .world()
            .resource::<super::super::lobby_dialog::PendingLobbyNotice>()
            .0;
        assert_eq!(
            notice.as_ref().and_then(|n| n.enter.as_deref()),
            Some("Holdname")
        );
    }

    #[test]
    fn the_full_bar_is_held_for_ten_reference_frames() {
        assert!((COMPLETE_HOLD_SECS - 10.0 / 30.0).abs() < 1.0e-9);
    }

    #[test]
    fn a_fast_refusal_still_shows_the_name_check_line_first() {
        let (tx, reply) = LauncherFlow::default().channel();
        drop(tx);
        let (_step_tx, steps) = watch::channel(CreateStep::Registering);
        let mut app = app_with_hold(1.0e9);
        app.world_mut().remove_resource::<CharCreateAcquiring>();
        app.insert_resource(CharCreateInFlightChan { reply, steps });
        app.insert_resource(CharCreateCheckStart(0.0));
        app.update();
        assert_eq!(
            *app.world().resource::<State<LauncherState>>().get(),
            LauncherState::CharCreateInFlight,
            "the answer waits while the check line shows"
        );
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(std::time::Duration::from_secs(1));
        app.update();
        app.update();
        assert_eq!(
            *app.world().resource::<State<LauncherState>>().get(),
            LauncherState::CharCreateError
        );
    }

    #[test]
    fn each_sign_in_step_shows_the_reference_line_and_fill() {
        let shown = |step| sign_in_progress(step, None);
        let (line, fill) = shown(SignInStep::Connection);
        assert_eq!(line, "Setting up connection.");
        assert!((fill - 2.0 / 3.0).abs() < 1.0e-6);
        let (line, fill) = shown(SignInStep::PlayerData);
        assert_eq!(line, "Acquiring player data.");
        assert!((fill - 16.0 / 21.0).abs() < 1.0e-6);
        let (line, fill) = shown(SignInStep::ServerData);
        assert_eq!(line, "Acquiring FINAL FANTASY XI server data.");
        assert!((fill - 18.0 / 21.0).abs() < 1.0e-6);
    }

    #[test]
    fn the_progress_line_sits_in_the_lobby_panel_over_the_scene() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .add_systems(Update, spawn_char_create_ui);
        app.update();
        let world = app.world_mut();
        let text = world
            .query_filtered::<Entity, With<CharCreateStatusText>>()
            .single(world)
            .expect("one status line");
        let root = world
            .query_filtered::<Entity, With<CharCreateUiRoot>>()
            .single(world)
            .expect("one root");
        assert!(
            world
                .get::<BackgroundColor>(root)
                .is_none_or(|bg| bg.0.alpha() == 0.0),
            "the scene stays visible behind the box"
        );
        let mut depth = 0;
        let mut at = text;
        while let Some(parent) = world.get::<ChildOf>(at) {
            depth += 1;
            at = parent.parent();
        }
        assert!(depth >= 2, "the line is inside a panel, not on the root");
        assert_eq!(at, root);
        assert_eq!(
            world.get::<TextLayout>(text).map(|l| l.justify),
            Some(Justify::Center)
        );
        let fill = world
            .query_filtered::<&Node, With<CharCreateProgressFill>>()
            .single(world)
            .expect("one bar fill");
        let Val::Percent(percent) = fill.width else {
            panic!("the fill width is a share of the track");
        };
        assert!(
            (percent - 77.42).abs() < 0.01,
            "the name check waits at 24 of 31 steps, not {percent}%"
        );
    }

    #[test]
    fn register_and_list_fetch_show_the_observed_fractions() {
        let (_, _, registering) = register_progress(CreateStep::Registering);
        assert!((registering - 24.0 / 39.0).abs() < 1.0e-6);
        let (_, _, acquiring) = register_progress(CreateStep::AcquiringList);
        assert!((acquiring - 36.0 / 39.0).abs() < 1.0e-6);
    }

    #[test]
    fn the_register_box_moves_from_registering_to_acquiring_list() {
        let (_tx, reply) = LauncherFlow::default().channel();
        let (step_tx, steps) = watch::channel(CreateStep::Registering);
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .init_resource::<Time<Real>>()
            .insert_resource(NameChecked("Newname".into()))
            .insert_resource(CharCreateInFlightChan { reply, steps })
            .add_systems(
                OnEnter(LauncherState::CharCreateInFlight),
                spawn_char_create_ui,
            )
            .add_systems(Update, drive_char_create_ui);
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::CharCreateInFlight);
        app.update();
        let world = app.world_mut();
        let line = |world: &mut World| {
            world
                .query_filtered::<&Text, With<CharCreateStatusText>>()
                .single(world)
                .map(|text| text.0.clone())
                .expect("one status line")
        };
        let percent = |world: &mut World| {
            let fill = world
                .query_filtered::<&Node, With<CharCreateProgressFill>>()
                .single(world)
                .expect("one bar fill");
            match fill.width {
                Val::Percent(percent) => percent,
                other => panic!("the fill width is a share of the track: {other:?}"),
            }
        };
        assert_eq!(
            line(world),
            "Registering character data onto the lobby server."
        );
        assert!((percent(world) - 24.0 / 39.0 * 100.0).abs() < 0.01);
        step_tx.send_replace(CreateStep::AcquiringList);
        app.update();
        let world = app.world_mut();
        assert_eq!(line(world), "Acquiring character list.");
        assert!((percent(world) - 36.0 / 39.0 * 100.0).abs() < 0.01);
    }
}

#[cfg(test)]
mod select_refusal_tests {
    use super::*;

    fn after_a_refused_select(code: u16) -> App {
        polled_a_refused_select(code, false)
    }

    fn polled_a_refused_select(code: u16, after_rename: bool) -> App {
        let (tx, reply) = LauncherFlow::default().channel();
        let notice = RefusalNotice {
            path: RefusalPath::Select,
            code: Some(code),
        };
        assert!(tx
            .send(Err(ConnectErr {
                msg: "lobby select".into(),
                return_to: LoginErrorReturn::CharList,
                refusal: Some(notice),
            }))
            .is_ok());
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .init_resource::<LauncherFlow>()
            .init_resource::<LoginErrorMsg>()
            .init_resource::<LoginErrorReturn>()
            .init_resource::<LoginErrorHeading>()
            .init_resource::<SelectedChar>()
            .init_resource::<Credentials>()
            .init_resource::<PendingConnect>()
            .insert_resource(ConnectInFlightChan { reply })
            .add_systems(Update, poll_connect_system);
        if after_rename {
            app.insert_resource(super::super::lobby::SubmittedAfterRename);
        }
        app.update();
        app
    }

    #[test]
    fn a_failed_login_after_a_rename_queues_3115_behind_its_box() {
        let mut app = polled_a_refused_select(305, true);
        let heading = app.world().resource::<LoginErrorHeading>().0.clone();
        assert!(heading.is_some_and(|line| line.contains("3305")));
        assert!(!app
            .world()
            .contains_resource::<super::super::lobby::SubmittedAfterRename>());
        assert!(!app.world().contains_resource::<LobbyReopenWanted>());

        let mut following = app.world_mut().resource_mut::<FollowingRefusal>();
        assert!(following.dismiss(), "OK on 3305 asks for the next box");
        let next = following.take_due().expect("the queued box");
        assert_eq!(next.path, RefusalPath::Select);
        assert_eq!(next.code, Some(AFTER_RENAME_CODE));
    }

    #[test]
    fn a_failed_login_without_a_rename_queues_no_second_box() {
        let app = after_a_refused_select(305);
        assert!(!app.world().contains_resource::<FollowingRefusal>());
    }

    #[test]
    fn a_select_refusal_to_the_title_menu_opens_the_lobby_again() {
        let app = after_a_refused_select(208);
        assert_eq!(
            *app.world().resource::<LoginErrorReturn>(),
            LoginErrorReturn::TitleMenu
        );
        assert!(app.world().contains_resource::<LobbyReopenWanted>());
    }

    #[test]
    fn a_select_refusal_to_the_login_form_opens_nothing() {
        let app = after_a_refused_select(331);
        assert_eq!(
            *app.world().resource::<LoginErrorReturn>(),
            LoginErrorReturn::Login
        );
        assert!(!app.world().contains_resource::<LobbyReopenWanted>());
    }
}

/// The login server's answers, for tests that run the launcher without a server. The sign-in has
/// no user name, so the launcher saves nothing on the machine that runs the test.
#[cfg(test)]
pub(super) mod mock_replies {
    use super::*;
    use kuluu_session::auth_client::{AuthSession, LobbyAuthCode, SESSION_HASH_LEN};
    use kuluu_session::lobby_client::{CharSlot, LoginMasks};

    fn answered<T>(flow: LauncherFlow, answer: T) -> FlowReply<T> {
        let (tx, reply) = flow.channel();
        assert!(tx.send(answer).is_ok());
        reply
    }

    pub(in crate::view_native::launcher_ui) fn sign_in(
        flow: LauncherFlow,
        chars: Vec<CharSlot>,
    ) -> AuthInFlightChan {
        let (_, steps) = watch::channel(SignInStep::Connection);
        let answer = AuthOk {
            chars,
            lobby: OpenedLobbyInner::default(),
            user: String::new(),
            pass: String::new(),
            pol: Default::default(),
        };
        AuthInFlightChan {
            reply: answered(flow, Ok(answer)),
            steps,
        }
    }

    pub(in crate::view_native::launcher_ui) fn select(
        flow: LauncherFlow,
        slot: &CharSlot,
    ) -> ConnectInFlightChan {
        let answer = ConnectOk {
            handoff: MapHandoff {
                char_id: slot.char_id,
                character_name: slot.name.clone(),
                world_name: String::new(),
                server_ip: 0,
                server_port: 0,
                session_key_seed: [0; 20],
                login: LoginMasks::default(),
            },
            auth: AuthSession {
                account_id: 1,
                session_hash: [0; SESSION_HASH_LEN],
                auth_code: LobbyAuthCode::NONE,
                playonline: None,
            },
        };
        ConnectInFlightChan {
            reply: answered(flow, Ok(answer)),
        }
    }
}

/// Replies that arrive after the profile or the account they were asked for has changed.
#[cfg(test)]
mod stale_reply_tests {
    use super::super::login::LoginUiDirty;
    use super::super::{agreement::AgreementAccepted, apply_server_profile, SignInLanding};
    use super::*;
    use kuluu_session::lobby_client::CharSlot;

    /// An app that switches to another server profile before its first `Update`.
    fn switched_app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .init_resource::<LauncherFlow>()
            .init_resource::<LoginErrorMsg>()
            .init_resource::<LoginErrorReturn>()
            .init_resource::<LoginErrorHeading>()
            .init_resource::<CharListData>()
            .init_resource::<Credentials>()
            .init_resource::<LoginForm>()
            .init_resource::<ServerSelectForm>()
            .init_resource::<CreateAccountForm>()
            .init_resource::<CreateAccountErrorMsg>()
            .init_resource::<SignInLanding>()
            .init_resource::<super::super::lobby_dialog::PendingLobbyNotice>()
            .insert_resource(AgreementAccepted(true))
            .add_systems(Startup, |mut commands: Commands| {
                let other = launcher_store::ServerProfile::lsb_defaults("other", "127.0.0.1");
                apply_server_profile(&mut commands, &other);
            });
        app
    }

    fn reply_of_the_last_profile<T>(answer: T) -> FlowReply<T> {
        let (tx, reply) = LauncherFlow::default().channel();
        assert!(tx.send(answer).is_ok());
        reply
    }

    #[test]
    fn a_sign_in_to_the_last_profile_does_not_sign_in_to_the_new_one() {
        let (_step_tx, steps) = watch::channel(SignInStep::Connection);
        let mut app = switched_app();
        app.insert_resource(AuthInFlightChan {
            reply: reply_of_the_last_profile(Ok(AuthOk {
                chars: vec![CharSlot::default()],
                lobby: OpenedLobbyInner::default(),
                user: String::new(),
                pass: String::new(),
                pol: Default::default(),
            })),
            steps,
        })
        .add_systems(Update, poll_auth_system);
        app.update();

        let world = app.world();
        assert!(world.resource::<CharListData>().0.is_empty());
        assert!(!world.contains_resource::<AuthInFlightChan>());
        assert!(matches!(
            world.resource::<NextState<LauncherState>>(),
            NextState::Pending(LauncherState::Login)
        ));
    }

    #[test]
    fn an_account_created_on_the_last_profile_does_not_fill_the_new_form() {
        let mut app = switched_app();
        app.insert_resource(AccountCreateInFlightChan {
            reply: reply_of_the_last_profile(Ok(AccountCreateOk {
                user: "earlier".into(),
                pass: String::new(),
            })),
        })
        .add_systems(Update, poll_account_create_system);
        app.update();

        let world = app.world();
        assert!(world.resource::<LoginForm>().user.is_empty());
        assert!(!world.contains_resource::<AccountCreateInFlightChan>());
    }

    #[test]
    fn a_saved_password_fills_only_the_account_it_belongs_to() {
        for (shown, filled) in [("first", true), ("second", false)] {
            let (tx, rx) = oneshot::channel();
            assert!(tx.send((Some("x".to_owned()), None)).is_ok());
            let mut app = App::new();
            app.init_resource::<LoginUiDirty>()
                .insert_resource(LoginForm {
                    user: shown.into(),
                    ..default()
                })
                .insert_resource(KeyringPrefillChan {
                    username: "first".into(),
                    playonline: false,
                    rx,
                })
                .add_systems(Update, poll_keyring_prefill);
            app.update();
            assert_eq!(
                !app.world().resource::<LoginForm>().pass.is_empty(),
                filled,
                "{shown}"
            );
            assert!(!app.world().contains_resource::<KeyringPrefillChan>());
        }
    }

    #[test]
    fn saved_playonline_passwords_fill_their_own_fields() {
        let (tx, rx) = oneshot::channel();
        assert!(tx
            .send((Some("account".to_owned()), Some("member".to_owned())))
            .is_ok());
        let mut app = App::new();
        app.init_resource::<LoginUiDirty>()
            .insert_resource(LoginForm {
                pol_id: "first".into(),
                user: "examplemember".into(),
                ..default()
            })
            .insert_resource(KeyringPrefillChan {
                username: "first".into(),
                playonline: true,
                rx,
            })
            .add_systems(Update, poll_keyring_prefill);
        app.update();
        let form = app.world().resource::<LoginForm>();
        assert_eq!(form.pol_pass, "account");
        assert_eq!(form.pass, "member");
    }
}
