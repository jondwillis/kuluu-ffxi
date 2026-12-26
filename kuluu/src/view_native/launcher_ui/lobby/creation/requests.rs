//! The two lobby requests a creation makes before the confirm: the world
//! list (0x24) when the world stage opens and the name check (0x22) when the
//! pass stage ends.

use bevy::prelude::*;
use kuluu_session::auth_client::AuthSession;
use kuluu_session::lobby_client::{LobbyHandle, LobbyRefusal, LobbyWorld, NameCheckOutcome};
use tokio::sync::oneshot;

use super::model::CreationStage;
use crate::view_native::launcher_ui::async_work::{char_create_spec, NameChecked, CHECK_HOLD_SECS};
use crate::view_native::launcher_ui::lobby_dialog::PendingLobbyNotice;
use crate::view_native::launcher_ui::lobby_reopen::{LobbyReopenWanted, LobbyReopening};
use crate::view_native::launcher_ui::login::forget_sign_in;
use crate::view_native::launcher_ui::refusal::DATA_UPDATED_CODE;
use crate::view_native::launcher_ui::{
    CharCreateError, CharCreateForm, Credentials, LauncherState, LoginForm, OpenedLobby,
    RuntimeHandle,
};
use crate::view_native::DatRootRes;

/// Refusals about the Gold World Pass, which lead back to the world stage:
/// FFXI-3111 'Gold World Pass too short to be valid.', FFXI-3316 'Incorrect
/// Gold World Pass.' and FFXI-3317 'Gold World Pass expired.'
/// (docs/gold-world-pass-paired-observations-survey-5ef9-w80-20261204.json).
const PASS_REFUSALS: [u16; 3] = [PASS_TOO_SHORT, PASS_INCORRECT, PASS_EXPIRED];

/// The two refusals the reference makes before it sends 0x22
/// (docs/character-creation-paired-observations-implement-b978-w39-20261222.json).
const NAME_TOO_SHORT: u16 = 110;
const PASS_TOO_SHORT: u16 = 111;
/// FFXI-3316 'Incorrect Gold World Pass.'
const PASS_INCORRECT: u16 = 316;
/// FFXI-3317 'Gold World Pass expired.'
const PASS_EXPIRED: u16 = 317;
const NAME_MIN: usize = 3;
/// A Gold World Pass is ten digits.
pub(super) const PASS_DIGITS: usize = 10;

/// The refusal the client makes itself; an empty pass is none.
fn local_refusal(form: &CharCreateForm) -> Option<u16> {
    if form.name.len() < NAME_MIN {
        return Some(NAME_TOO_SHORT);
    }
    let pass = form.gold_world_pass.len();
    (pass > 0 && pass < PASS_DIGITS).then_some(PASS_TOO_SHORT)
}

/// The worlds of this creation; `None` until the 0x23 reply arrives.
#[derive(Resource, Default, Debug)]
pub(super) struct CreationWorlds(pub Option<Vec<LobbyWorld>>);

/// Where OK on a refusal box leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AfterOk {
    Stage(CreationStage),
    /// Out of creation and out of the lobby, to the login form.
    LeaveLobby,
}

/// A refusal box with one OK.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Refusal {
    pub text: String,
    after_ok: AfterOk,
}

#[derive(Resource, Default, Debug)]
pub(super) struct CreationRefusal(pub Option<Refusal>);

impl CreationRefusal {
    /// OK on the box: closes it and goes where it leads.
    pub(super) fn dismiss(&mut self, stage: &mut CreationStage, request: &mut LobbyRequest) {
        match self.0.take().map(|refusal| refusal.after_ok) {
            Some(AfterOk::Stage(back_to)) => *stage = back_to,
            Some(AfterOk::LeaveLobby) => *request = LobbyRequest::Leave,
            None => {}
        }
    }
}

/// The box for a refused name check. A refused pass is cleared and leads to
/// the world stage; [`DATA_UPDATED_CODE`] leaves the lobby; any other refusal
/// leads to the name stage, name kept.
pub(super) fn refusal_box(
    dat: Option<&DatRootRes>,
    code: u16,
    form: &mut CharCreateForm,
) -> Refusal {
    let after_ok = if PASS_REFUSALS.contains(&code) {
        form.gold_world_pass.clear();
        AfterOk::Stage(CreationStage::World)
    } else if code == DATA_UPDATED_CODE {
        AfterOk::LeaveLobby
    } else {
        AfterOk::Stage(CreationStage::Name)
    };
    Refusal {
        text: PendingLobbyNotice::name_refused(dat, code).text,
        after_ok,
    }
}

type WorldsReply = (LobbyHandle, AuthSession, anyhow::Result<Vec<LobbyWorld>>);
type CheckReply = (anyhow::Result<NameCheckOutcome>, AuthSession);

/// The lobby request under way. Stage keys are ignored while one is.
#[derive(Resource, Default)]
pub(super) enum LobbyRequest {
    #[default]
    Idle,
    Worlds(oneshot::Receiver<WorldsReply>),
    /// The pass stage ended; the check is sent by [`drive`].
    CheckWanted,
    Checking {
        reply: oneshot::Receiver<CheckReply>,
        sent_at: f64,
    },
    /// OK on a box that leaves the lobby; [`drive`] goes to the login form.
    Leave,
}

impl LobbyRequest {
    pub(super) fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }

    pub(super) fn is_checking(&self) -> bool {
        matches!(self, Self::CheckWanted | Self::Checking { .. })
    }
}

fn take_lobby(opened: &OpenedLobby) -> Option<(LobbyHandle, AuthSession)> {
    let mut slot = opened.0.lock().ok()?;
    if slot.handle.is_none() || slot.auth.is_none() {
        return None;
    }
    slot.handle.take().zip(slot.auth.take())
}

fn return_lobby(opened: &OpenedLobby, handle: LobbyHandle, auth: AuthSession) {
    if let Ok(mut slot) = opened.0.lock() {
        slot.handle = Some(handle);
        slot.auth = Some(auth);
    }
}

/// Sends the request the current stage needs and applies its reply.
pub(super) fn drive(
    mut commands: Commands,
    mut request: ResMut<LobbyRequest>,
    mut stage: ResMut<CreationStage>,
    mut form: ResMut<CharCreateForm>,
    mut worlds: ResMut<CreationWorlds>,
    mut refusal: ResMut<CreationRefusal>,
    mut error: ResMut<CharCreateError>,
    mut next: ResMut<NextState<LauncherState>>,
    opened: Res<OpenedLobby>,
    runtime: Res<RuntimeHandle>,
    time: Res<Time<Real>>,
    dat: Option<Res<DatRootRes>>,
    login_form: Option<ResMut<LoginForm>>,
    creds: Option<ResMut<Credentials>>,
    reopening: LobbyReopening,
) {
    // The reference puts the cursor on the first world each time the world
    // stage opens.
    if stage.is_changed() && *stage == CreationStage::World {
        if let Some(first) = worlds.0.as_ref().and_then(|list| list.first()) {
            form.world_name = first.name.clone();
        }
    }
    match &mut *request {
        LobbyRequest::Idle => {
            if *stage != CreationStage::World || worlds.0.is_some() {
                return;
            }
            let Some((mut handle, auth)) = take_lobby(&opened) else {
                if !reopening.under_way() {
                    let message = NO_LOBBY_MESSAGE.to_owned();
                    fail(&mut commands, &mut error, &mut next, &mut request, message);
                }
                return;
            };
            let (tx, rx) = oneshot::channel();
            runtime.0.spawn(async move {
                let reply = handle.world_list().await;
                let _ = tx.send((handle, auth, reply));
            });
            *request = LobbyRequest::Worlds(rx);
        }
        LobbyRequest::Worlds(rx) => match rx.try_recv() {
            Ok((handle, auth, Ok(list))) => {
                return_lobby(&opened, handle, auth);
                form.world_name = list.first().map(|w| w.name.clone()).unwrap_or_default();
                worlds.0 = Some(list);
                *request = LobbyRequest::Idle;
            }
            Ok((_, _, Err(err))) => {
                fail(
                    &mut commands,
                    &mut error,
                    &mut next,
                    &mut request,
                    format!("{err:#}"),
                );
            }
            Err(oneshot::error::TryRecvError::Empty) => {}
            Err(oneshot::error::TryRecvError::Closed) => {
                let message = "world list task dropped its sender".to_owned();
                fail(&mut commands, &mut error, &mut next, &mut request, message);
            }
        },
        LobbyRequest::Leave => {
            if let (Some(mut login_form), Some(mut creds)) = (login_form, creds) {
                forget_sign_in(&mut login_form, &mut creds);
            }
            next.set(LauncherState::Login);
            *request = LobbyRequest::Idle;
        }
        LobbyRequest::CheckWanted => {
            if let Some(code) = local_refusal(&form) {
                refusal.0 = Some(refusal_box(dat.as_deref(), code, &mut form));
                *request = LobbyRequest::Idle;
                return;
            }
            let Some((handle, auth)) = take_lobby(&opened) else {
                if !reopening.under_way() {
                    let message = NO_LOBBY_MESSAGE.to_owned();
                    fail(&mut commands, &mut error, &mut next, &mut request, message);
                }
                return;
            };
            let spec = char_create_spec(&form);
            let (tx, rx) = oneshot::channel();
            runtime.0.spawn(async move {
                let reply = handle.check_name(&spec).await;
                let _ = tx.send((reply, auth));
            });
            *request = LobbyRequest::Checking {
                reply: rx,
                sent_at: time.elapsed_secs_f64(),
            };
        }
        LobbyRequest::Checking { reply, sent_at } => {
            if time.elapsed_secs_f64() < *sent_at + CHECK_HOLD_SECS {
                return;
            }
            match reply.try_recv() {
                Ok((Ok(NameCheckOutcome::Passed(handle)), auth)) => {
                    return_lobby(&opened, handle, auth);
                    commands.insert_resource(NameChecked(form.name.clone()));
                    *stage = CreationStage::Nation;
                    *request = LobbyRequest::Idle;
                }
                Ok((
                    Ok(NameCheckOutcome::Refused {
                        handle,
                        refusal: no,
                    }),
                    auth,
                )) => {
                    let shown = refusal_box(dat.as_deref(), no.code, &mut form);
                    // A refusal that leaves the lobby drops the handle here.
                    if shown.after_ok != AfterOk::LeaveLobby {
                        return_lobby(&opened, handle, auth);
                    }
                    refusal.0 = Some(shown);
                    *request = LobbyRequest::Idle;
                }
                Ok((Err(err), _)) => {
                    let message = match LobbyRefusal::of(&err) {
                        Some(refused) => format!("FFXI-{}: {err:#}", refused.ffxi_error_number()),
                        None => format!("{err:#}"),
                    };
                    fail(&mut commands, &mut error, &mut next, &mut request, message);
                }
                Err(oneshot::error::TryRecvError::Empty) => {}
                Err(oneshot::error::TryRecvError::Closed) => {
                    let message = "name check task dropped its sender".to_owned();
                    fail(&mut commands, &mut error, &mut next, &mut request, message);
                }
            }
        }
    }
}

const NO_LOBBY_MESSAGE: &str = "no live lobby session available - please log in again";

/// A failed request drops the handle it held, so the lobby is opened again.
fn fail(
    commands: &mut Commands,
    error: &mut CharCreateError,
    next: &mut NextState<LauncherState>,
    request: &mut LobbyRequest,
    message: String,
) {
    tracing::error!(error = %message, "creation lobby request failed");
    error.0 = message;
    *request = LobbyRequest::Idle;
    commands.insert_resource(LobbyReopenWanted);
    next.set(LauncherState::CharCreateError);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> CharCreateForm {
        CharCreateForm {
            name: "Zqwvab".into(),
            world_name: "Kuluutwo".into(),
            gold_world_pass: "ZZZZ9999QQ".into(),
            ..CharCreateForm::default()
        }
    }

    fn world_stage_without_a_session(reopening: bool) -> App {
        let runtime = tokio::runtime::Runtime::new().expect("test runtime");
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .insert_resource(CreationStage::World)
            .init_resource::<LobbyRequest>()
            .init_resource::<CharCreateForm>()
            .init_resource::<CreationWorlds>()
            .init_resource::<CreationRefusal>()
            .init_resource::<CharCreateError>()
            .init_resource::<OpenedLobby>()
            .init_resource::<Time<Real>>()
            .insert_resource(RuntimeHandle(runtime.handle().clone()))
            .add_systems(Update, drive);
        if reopening {
            app.insert_resource(LobbyReopenWanted);
        }
        app.update();
        app
    }

    #[test]
    fn the_world_stage_waits_for_a_reopening_lobby() {
        let app = world_stage_without_a_session(true);
        assert!(app.world().resource::<CharCreateError>().0.is_empty());
    }

    #[test]
    fn the_world_stage_without_a_session_reports_it_and_asks_for_one() {
        let app = world_stage_without_a_session(false);
        assert_eq!(
            app.world().resource::<CharCreateError>().0,
            NO_LOBBY_MESSAGE
        );
        assert!(app.world().contains_resource::<LobbyReopenWanted>());
    }

    #[test]
    fn a_refused_pass_is_cleared_and_returns_to_the_world_stage() {
        for code in PASS_REFUSALS {
            let mut chosen = form();
            let refusal = refusal_box(None, code, &mut chosen);
            assert_eq!(refusal.after_ok, AfterOk::Stage(CreationStage::World));
            assert!(chosen.gold_world_pass.is_empty());
            assert_eq!(chosen.world_name, "Kuluutwo");
        }
    }

    #[test]
    fn a_short_name_or_pass_is_refused_before_the_check() {
        let mut chosen = form();
        assert_eq!(local_refusal(&chosen), None);
        chosen.gold_world_pass = "123456789".into();
        assert_eq!(local_refusal(&chosen), Some(PASS_TOO_SHORT));
        chosen.gold_world_pass = "1234567890".into();
        assert_eq!(local_refusal(&chosen), None);
        chosen.gold_world_pass.clear();
        assert_eq!(local_refusal(&chosen), None);
        chosen.name = "Zq".into();
        assert_eq!(local_refusal(&chosen), Some(NAME_TOO_SHORT));
    }

    #[test]
    fn a_name_check_331_leaves_the_lobby() {
        let mut chosen = form();
        let mut shown = CreationRefusal(Some(refusal_box(None, DATA_UPDATED_CODE, &mut chosen)));
        let (mut stage, mut request) = (CreationStage::Pass, LobbyRequest::Idle);
        shown.dismiss(&mut stage, &mut request);
        assert!(matches!(request, LobbyRequest::Leave));
        assert_eq!(stage, CreationStage::Pass);
        assert!(shown.0.is_none());
    }

    #[test]
    fn a_refused_name_returns_to_the_name_stage_with_the_name_kept() {
        let mut chosen = form();
        let mut shown = CreationRefusal(Some(refusal_box(None, 313, &mut chosen)));
        let (mut stage, mut request) = (CreationStage::Pass, LobbyRequest::Idle);
        shown.dismiss(&mut stage, &mut request);
        assert_eq!(stage, CreationStage::Name);
        assert!(request.is_idle());
        assert_eq!(chosen.name, "Zqwvab");
        assert_eq!(chosen.gold_world_pass, "ZZZZ9999QQ");
    }
}
