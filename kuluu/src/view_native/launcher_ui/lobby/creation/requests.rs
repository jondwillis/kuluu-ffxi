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
use crate::view_native::launcher_ui::{
    CharCreateError, CharCreateForm, LauncherState, OpenedLobby, RuntimeHandle,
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

/// A refusal box with one OK.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Refusal {
    pub text: String,
    back_to: CreationStage,
}

#[derive(Resource, Default, Debug)]
pub(super) struct CreationRefusal(pub Option<Refusal>);

impl CreationRefusal {
    /// OK on the box: the stage it leads to.
    pub(super) fn dismiss(&mut self) -> Option<CreationStage> {
        self.0.take().map(|refusal| refusal.back_to)
    }
}

/// The box for a refused name check. A refused pass is cleared and leads to
/// the world stage; any other refusal leads to the name stage, name kept.
pub(super) fn refusal_box(
    dat: Option<&DatRootRes>,
    code: u16,
    form: &mut CharCreateForm,
) -> Refusal {
    let back_to = if PASS_REFUSALS.contains(&code) {
        form.gold_world_pass.clear();
        CreationStage::World
    } else {
        CreationStage::Name
    };
    Refusal {
        text: PendingLobbyNotice::name_refused(dat, code).text,
        back_to,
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
                fail(&mut error, &mut next, &mut request, format!("{err:#}"));
            }
            Err(oneshot::error::TryRecvError::Empty) => {}
            Err(oneshot::error::TryRecvError::Closed) => {
                let message = "world list task dropped its sender".to_owned();
                fail(&mut error, &mut next, &mut request, message);
            }
        },
        LobbyRequest::CheckWanted => {
            if let Some(code) = local_refusal(&form) {
                refusal.0 = Some(refusal_box(dat.as_deref(), code, &mut form));
                *request = LobbyRequest::Idle;
                return;
            }
            let Some((handle, auth)) = take_lobby(&opened) else {
                let message = "no live lobby session available - please log in again".to_owned();
                fail(&mut error, &mut next, &mut request, message);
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
                    return_lobby(&opened, handle, auth);
                    refusal.0 = Some(refusal_box(dat.as_deref(), no.code, &mut form));
                    *request = LobbyRequest::Idle;
                }
                Ok((Err(err), _)) => {
                    let message = match LobbyRefusal::of(&err) {
                        Some(refused) => format!("FFXI-{}: {err:#}", refused.ffxi_error_number()),
                        None => format!("{err:#}"),
                    };
                    fail(&mut error, &mut next, &mut request, message);
                }
                Err(oneshot::error::TryRecvError::Empty) => {}
                Err(oneshot::error::TryRecvError::Closed) => {
                    let message = "name check task dropped its sender".to_owned();
                    fail(&mut error, &mut next, &mut request, message);
                }
            }
        }
    }
}

fn fail(
    error: &mut CharCreateError,
    next: &mut NextState<LauncherState>,
    request: &mut LobbyRequest,
    message: String,
) {
    tracing::error!(error = %message, "creation lobby request failed");
    error.0 = message;
    *request = LobbyRequest::Idle;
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

    #[test]
    fn a_refused_pass_is_cleared_and_returns_to_the_world_stage() {
        for code in PASS_REFUSALS {
            let mut chosen = form();
            let refusal = refusal_box(None, code, &mut chosen);
            assert_eq!(refusal.back_to, CreationStage::World);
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
    fn a_refused_name_returns_to_the_name_stage_with_the_name_kept() {
        let mut chosen = form();
        let mut shown = CreationRefusal(Some(refusal_box(None, 313, &mut chosen)));
        assert_eq!(shown.dismiss(), Some(CreationStage::Name));
        assert_eq!(chosen.name, "Zqwvab");
        assert_eq!(chosen.gold_world_pass, "ZZZZ9999QQ");
    }
}
