use super::*;

use ffxi_proto::monstrosity::{KO_ANSWER_CANCEL, KO_ANSWER_RETRY};
use kuluu_render::hud::death_prompt::{is_dead, DeathPromptSelection};
use kuluu_snapshot::DeathMenuOffer;

/// Owns the KO decision flow (kuluu-next-7m8.28): the selection for the
/// current Raise/Tractor offer, its keys, one response per answer, the
/// confirmed homepoint request when no offer is up (kuluu-next-ehv), and
/// logout cleanup. The session keeps offer and timer state; the HUD keeps the
/// prompt windows.
pub struct DeathUiPlugin;

impl Plugin for DeathUiPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<DeathPromptSelection>()
            .add_systems(
                Update,
                (close_windows_on_ko, death_input_system)
                    .chain()
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .init_resource::<kuluu_render::hud::death_prompt::DeathPromptHelp>()
            .add_systems(
                OnExit(AppPhase::InGame),
                kuluu_render::hud::death_prompt::drain_death_prompt_selection,
            );
    }
}

/// A KO closes every window but chat, as the reference drops the main menu,
/// Items and Trade at once and ignores its menu key while KO. Runs after the
/// world handler, so a menu opened this frame never draws. Trade's owner
/// cancels a player trade itself.
fn close_windows_on_ko(scene_state: Res<SceneState>, mut mode: ResMut<InputMode>) {
    if is_dead(&scene_state)
        && !matches!(
            *mode,
            InputMode::World | InputMode::Chat(_) | InputMode::Dialog(_)
        )
    {
        *mode = InputMode::World;
    }
}

/// The answer of the monipulator's K.O. window
/// (docs/monstrosity-paired-observations-20261202.json).
fn monster_ko_command(snapshot: &kuluu_snapshot::SceneSnapshot, retry: bool) -> AgentCommand {
    let self_id = snapshot.self_char_id.unwrap_or(0);
    let act_index = snapshot
        .party
        .iter()
        .find(|member| member.id == self_id)
        .map_or(0, |member| member.act_index);
    AgentCommand::Action {
        target_id: self_id,
        target_index: act_index,
        kind: ActionKind::HomepointMenu {
            status_id: if retry {
                KO_ANSWER_RETRY
            } else {
                KO_ANSWER_CANCEL
            },
        },
    }
}

/// While the player is KO'd in world input, answers the offer on screen, the
/// monipulator's Retry/Cancel rows, or walks "Back to Home Point" through its
/// Yes/No confirmation, and claims each key it uses, so the shared world handler does not also act on it. The
/// cutscene input lock keeps priority.
fn death_input_system(
    mut events: KeyEventStreams,
    mode: Res<InputMode>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    bindings: Res<Bindings>,
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut selection: ResMut<DeathPromptSelection>,
    mut claims: ResMut<WorldKeyClaims>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys = events.keyboard.read().chain(pad_synth.iter());
    if !matches!(*mode, InputMode::World)
        || dialog::cutscene_input_locked(&cutscene_mode, &scene_state)
        || !is_dead(&scene_state)
    {
        return;
    }
    for ev in keys {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        let key = &ev.logical_key;
        let offer = scene_state.snapshot.death_menu_offer;
        selection.sync(offer);
        let toggles = confirm_box::arrow(&bindings, key).is_some();
        let Some(offer) = offer else {
            if scene_state.snapshot.is_monipulator() {
                // Retry stands over Cancel (`mp_dead`).
                let retry = selection.retries();
                let to = ConfirmShape::Stacked.yes_after_key(retry, &bindings, key);
                if to != retry {
                    selection.choose_retry(to);
                    claims.claim(key);
                } else if bindings.matches_logical(Action::NavConfirm, key) {
                    let command = monster_ko_command(&scene_state.snapshot, selection.retries());
                    if let Err(e) = cmd_tx.0.try_send(command) {
                        push_system_chat_line(
                            &mut scene_state,
                            format!("death-menu response dropped (channel issue): {e}"),
                        );
                    }
                    claims.claim(key);
                } else if toggles || bindings.matches_logical(Action::NavCancel, key) {
                    claims.claim(key);
                }
                continue;
            }
            // The reference opens "Return to Home Point?" on No; Escape on the
            // K.O. window itself does nothing (kuluu-next-ehv).
            if !selection.confirming() {
                // The pad's Confirm sends the menu key, which a player can bind apart from
                // the field key.
                if bindings.matches_logical(Action::ConfirmAction, key)
                    || bindings.matches_logical(Action::NavConfirm, key)
                {
                    selection.open_confirm();
                    claims.claim(key);
                }
                continue;
            }
            // "Return to Home Point?" is the side-by-side `comyn` box.
            let yes = selection.accepts_offer();
            let to = ConfirmShape::SideBySide.yes_after_key(yes, &bindings, key);
            if to != yes {
                selection.choose(to);
                claims.claim(key);
            } else if toggles {
                claims.claim(key);
            } else if bindings.matches_logical(Action::NavConfirm, key) {
                if selection.accepts_offer() {
                    if let Err(e) = cmd_tx.0.try_send(AgentCommand::ReturnToHomePoint) {
                        push_system_chat_line(
                            &mut scene_state,
                            format!("/return dropped (channel issue): {e}"),
                        );
                    }
                }
                selection.close_confirm();
                claims.claim(key);
            } else if bindings.matches_logical(Action::NavCancel, key) {
                selection.close_confirm();
                claims.claim(key);
            }
            continue;
        };
        // Raise stacks its choices (`resynus`) and Tractor lays them side by side (`comyn`);
        // the other arrows and Escape do nothing (kuluu-sem-20261101 r05, r06, r11-r13).
        let shape = match offer {
            DeathMenuOffer::Raise => ConfirmShape::Stacked,
            DeathMenuOffer::Tractor => ConfirmShape::SideBySide,
        };
        let yes = selection.accepts_offer();
        let to = shape.yes_after_key(yes, &bindings, key);
        if to != yes {
            selection.choose(to);
            claims.claim(key);
            continue;
        }
        if toggles || bindings.matches_logical(Action::NavCancel, key) {
            claims.claim(key);
            continue;
        }
        if bindings.matches_logical(Action::NavConfirm, key) {
            let accept = selection.accepts_offer();
            if let Err(e) = cmd_tx
                .0
                .try_send(death_menu_response_command(offer, accept))
            {
                push_system_chat_line(
                    &mut scene_state,
                    format!("death-menu response dropped (channel issue): {e}"),
                );
            }
            claims.claim(key);
        }
    }
}

#[cfg(test)]
mod plugin_tests {
    use super::*;
    use crate::view_native::AppPhase;
    use kuluu_snapshot::PartyMember;

    use crate::test_support::SELF_ID;

    fn app(with_plugin: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(InputMode::World);
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        if with_plugin {
            app.add_plugins(DeathUiPlugin);
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_char_id = Some(SELF_ID);
        scene.snapshot.party = vec![PartyMember {
            id: SELF_ID,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }];
        (app, cmd_rx)
    }

    fn offer(app: &mut App, offer: Option<DeathMenuOffer>) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .death_menu_offer = offer;
    }

    fn press(app: &mut App, key: Key) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: bevy::input::keyboard::KeyCode::Enter,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        app.update();
    }

    fn sent(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    /// A KO closes an open menu, as the reference does, and leaves chat open.
    #[test]
    fn a_ko_closes_the_menu_but_not_chat() {
        let (mut app, _rx) = app(true);
        app.insert_resource(InputMode::Menu(kuluu_render::input_mode::MenuStack::root()));
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        app.insert_resource(InputMode::Chat(
            kuluu_render::input_mode::ChatBuffer::empty(),
        ));
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Chat(_)
        ));
    }

    /// Raise opens on Yes; Down and Up move between its stacked choices and
    /// Enter answers once. The world handler sees none of the keys.
    #[test]
    fn plugin_answers_the_offer_once() {
        let (mut app, mut rx) = app(true);
        offer(&mut app, Some(DeathMenuOffer::Raise));
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::ArrowUp);
        press(&mut app, Key::Enter);
        assert_eq!(
            sent(&mut rx),
            [death_menu_response_command(DeathMenuOffer::Raise, true)]
        );
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    /// Escape leaves an offer up, and Tractor moves on Left/Right only, as
    /// in the reference.
    #[test]
    fn escape_keeps_the_offer_and_tractor_moves_sideways() {
        let (mut app, mut rx) = app(true);
        offer(&mut app, Some(DeathMenuOffer::Tractor));
        press(&mut app, Key::Escape);
        assert!(sent(&mut rx).is_empty(), "Escape sends no answer");
        press(&mut app, Key::ArrowUp);
        press(&mut app, Key::Enter);
        assert_eq!(
            sent(&mut rx),
            [death_menu_response_command(DeathMenuOffer::Tractor, false)],
            "Up does not move the Tractor cursor"
        );
        offer(&mut app, None);
        app.update();
        offer(&mut app, Some(DeathMenuOffer::Tractor));
        press(&mut app, Key::ArrowLeft);
        press(&mut app, Key::Enter);
        assert_eq!(
            sent(&mut rx),
            [death_menu_response_command(DeathMenuOffer::Tractor, true)]
        );
    }

    #[test]
    fn left_and_right_leave_the_raise_cursor_on_its_row() {
        let (mut app, mut rx) = app(true);
        offer(&mut app, Some(DeathMenuOffer::Raise));
        press(&mut app, Key::ArrowLeft);
        press(&mut app, Key::ArrowRight);
        press(&mut app, Key::Enter);
        assert_eq!(
            sent(&mut rx),
            [death_menu_response_command(DeathMenuOffer::Raise, true)]
        );
    }

    /// A replacement offer starts on its own default: a Raise selection does
    /// not carry over to Tractor.
    #[test]
    fn a_new_offer_does_not_inherit_the_old_selection() {
        let (mut app, mut rx) = app(true);
        offer(&mut app, Some(DeathMenuOffer::Raise));
        press(&mut app, Key::ArrowDown);
        offer(&mut app, Some(DeathMenuOffer::Tractor));
        press(&mut app, Key::Enter);
        assert_eq!(
            sent(&mut rx),
            [death_menu_response_command(DeathMenuOffer::Tractor, false)]
        );
    }

    /// Enter asks first; the box opens on No, so a second Enter only closes it.
    #[test]
    fn the_homepoint_waits_for_a_confirmed_yes() {
        let (mut app, mut rx) = app(true);
        press(&mut app, Key::Enter);
        assert!(app.world().resource::<DeathPromptSelection>().confirming());
        press(&mut app, Key::Enter);
        assert!(sent(&mut rx).is_empty());
        assert!(!app.world().resource::<DeathPromptSelection>().confirming());

        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowLeft);
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), [AgentCommand::ReturnToHomePoint]);
    }

    /// Left and Right wrap between Yes and No
    /// (docs/pad-input-paired-observations-survey-b64a-w101-20261227.json `ko_pad_home_point`).
    #[test]
    fn a_second_left_in_the_homepoint_confirm_returns_to_no() {
        let (mut app, mut rx) = app(true);
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowLeft);
        press(&mut app, Key::ArrowLeft);
        press(&mut app, Key::Enter);
        assert!(sent(&mut rx).is_empty());
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowRight);
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), [AgentCommand::ReturnToHomePoint]);
    }

    fn monster_answer(status_id: u32) -> AgentCommand {
        AgentCommand::Action {
            target_id: SELF_ID,
            target_index: 0,
            kind: ActionKind::HomepointMenu { status_id },
        }
    }

    /// Enter answers Retry at once; Down moves to Cancel; Escape sends nothing
    /// and no key asks "Return to Home Point?".
    #[test]
    fn a_monipulator_answers_retry_or_cancel() {
        let (mut app, mut rx) = app(true);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .main_job = kuluu_snapshot::MONSTROSITY_JOB;
        press(&mut app, Key::Escape);
        assert!(sent(&mut rx).is_empty());
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), [monster_answer(KO_ANSWER_RETRY)]);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::ArrowLeft);
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), [monster_answer(KO_ANSWER_CANCEL)]);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert_eq!(sent(&mut rx), [monster_answer(KO_ANSWER_RETRY)], "wraps");
        assert!(!app.world().resource::<DeathPromptSelection>().confirming());
    }

    /// Up and Down leave the horizontal Yes/No on No (kuluu-next-ewrr.1).
    #[test]
    fn up_in_the_homepoint_confirm_keeps_no() {
        let (mut app, mut rx) = app(true);
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowUp);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn escape_closes_the_confirmation_without_a_request() {
        let (mut app, mut rx) = app(true);
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowLeft);
        press(&mut app, Key::Escape);
        assert!(!app.world().resource::<DeathPromptSelection>().confirming());
        assert!(sent(&mut rx).is_empty());
    }

    /// The choice moved to No before logout does not survive it: the offer
    /// reopens on Raise's default, Yes.
    #[test]
    fn logout_clears_the_selection() {
        let (mut app, mut rx) = app(true);
        offer(&mut app, Some(DeathMenuOffer::Raise));
        press(&mut app, Key::ArrowDown);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        press(&mut app, Key::Enter);
        assert_eq!(
            sent(&mut rx),
            [death_menu_response_command(DeathMenuOffer::Raise, true)]
        );
    }

    #[test]
    fn omitting_the_plugin_sends_no_death_response() {
        let (mut app, mut rx) = app(false);
        offer(&mut app, Some(DeathMenuOffer::Raise));
        press(&mut app, Key::Enter);
        assert!(!sent(&mut rx).iter().any(|c| matches!(
            c,
            AgentCommand::Action {
                kind: ActionKind::RaiseMenu { .. },
                ..
            } | AgentCommand::ReturnToHomePoint
        )));
    }
}
