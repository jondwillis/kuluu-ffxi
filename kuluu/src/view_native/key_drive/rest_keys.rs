//! The Heal and Sit keys against a server that answers seconds after the request.

use super::tests::control_handler_app_with_commands;
use super::*;
use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
use ffxi_proto::decode::animation;
use kuluu_render::combat_stance::{reconcile_self_rest_stance_system, RestKind, RestStance};
use kuluu_render::keybinds::{Action, Bindings, KeyBind};
use kuluu_render::SceneState;
use kuluu_session::state::{AgentCommand, HealMode};

const FRAME: std::time::Duration = std::time::Duration::from_millis(33);
/// About 3 s. The trial server answered a rest request 1 s to 7 s after it
/// (docs/play-clip-sequences-paired-implement-084c-w316-20261224.json).
const IN_FLIGHT_FRAMES: usize = 90;

/// Presses `key` to rest and again to stand up, with a late server answer to each press.
/// Returns the distinct poses in order and the requests sent.
fn rest_and_stand(
    action: Action,
    key: KeyCode,
    name: &str,
    status: u8,
) -> (Vec<RestKind>, Vec<AgentCommand>) {
    let queue = Arc::new(Mutex::new(Vec::new()));
    let (mut app, mut rx) = control_handler_app_with_commands(
        queue.clone(),
        Bindings::from_pairs([(action, KeyBind::new(key))]),
    );
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(FRAME))
        .add_systems(Update, reconcile_self_rest_stance_system);
    app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;

    let mut poses = vec![RestKind::None];
    for (before, after) in [(animation::NONE, status), (status, animation::NONE)] {
        queue.lock().unwrap().push(KeyMsg::Press(name.into()));
        for answer in [before, after] {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .self_server_status = answer;
            for _ in 0..IN_FLIGHT_FRAMES {
                app.update();
                let pose = app.world().resource::<RestStance>().kind;
                if poses.last() != Some(&pose) {
                    poses.push(pose);
                }
            }
        }
        queue.lock().unwrap().push(KeyMsg::Release(name.into()));
        app.update();
    }
    let sent = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    (poses, sent)
}

#[test]
fn the_heal_key_rests_once_and_stands_once_at_the_server_status() {
    let (poses, sent) = rest_and_stand(Action::Heal, KeyCode::KeyH, "h", animation::HEALING);
    assert_eq!(poses, [RestKind::None, RestKind::Heal, RestKind::None]);
    assert_eq!(
        sent,
        [
            AgentCommand::Heal {
                mode: HealMode::Toggle
            },
            AgentCommand::Heal {
                mode: HealMode::Toggle
            },
        ]
    );
}

#[test]
fn the_sit_key_sits_once_and_stands_once_at_the_server_status() {
    let (poses, sent) = rest_and_stand(Action::Sit, KeyCode::KeyJ, "j", animation::SIT);
    assert_eq!(poses, [RestKind::None, RestKind::Sit, RestKind::None]);
    assert_eq!(
        sent,
        [
            AgentCommand::Sit {
                mode: HealMode::Toggle
            },
            AgentCommand::Sit {
                mode: HealMode::Toggle
            },
        ]
    );
}

/// The reference shows no early pose: a request that the server never answers draws nothing.
#[test]
fn a_rest_request_alone_changes_no_pose() {
    for (action, key, name) in [
        (Action::Heal, KeyCode::KeyH, "h"),
        (Action::Sit, KeyCode::KeyJ, "j"),
    ] {
        let (poses, _) = rest_and_stand(action, key, name, animation::NONE);
        assert_eq!(poses, [RestKind::None], "{name}");
    }
}

/// Presses `key` while the server status is `status`. Returns the requests sent and the lines
/// printed.
fn press_at_status(
    action: Action,
    key: KeyCode,
    name: &str,
    status: u8,
) -> (Vec<AgentCommand>, Vec<CommandFeedback>) {
    let queue = Arc::new(Mutex::new(Vec::new()));
    let (mut app, mut rx) = control_handler_app_with_commands(
        queue.clone(),
        Bindings::from_pairs([(action, KeyBind::new(key))]),
    );
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(FRAME))
        .add_systems(Update, reconcile_self_rest_stance_system);
    let mut scene = app.world_mut().resource_mut::<SceneState>();
    scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
    scene.snapshot.self_server_status = status;
    app.update();
    app.update();
    queue.lock().unwrap().push(KeyMsg::Press(name.into()));
    app.update();
    let printed = app
        .world_mut()
        .resource_mut::<Messages<CommandFeedbackEmitted>>()
        .drain()
        .map(|CommandFeedbackEmitted(feedback)| feedback)
        .collect();
    (std::iter::from_fn(|| rx.try_recv().ok()).collect(), printed)
}

#[test]
fn the_heal_key_while_sitting_sends_nothing_and_says_so() {
    let (sent, printed) = press_at_status(Action::Heal, KeyCode::KeyH, "h", animation::SIT);
    assert!(sent.is_empty(), "{sent:?}");
    assert_eq!(
        printed,
        [CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::WHILE_SITTING
        )]
    );
}

#[test]
fn the_sit_key_in_a_heal_rest_sends_nothing_and_says_so() {
    let (sent, printed) = press_at_status(Action::Sit, KeyCode::KeyJ, "j", animation::HEALING);
    assert!(sent.is_empty(), "{sent:?}");
    assert_eq!(
        printed,
        [CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::WHILE_HEALING
        )]
    );
}

/// The Heal key sounds as it is pressed, and the view key as it switches the camera.
#[test]
fn the_heal_and_view_keys_play_their_cues() {
    use kuluu_render::audio::{SfxEvent, SystemSfxTable};
    for (action, key, name, cue) in [
        (Action::Heal, KeyCode::KeyH, "h", 2),
        (Action::ToggleFirstPerson, KeyCode::KeyV, "v", 14),
    ] {
        let queue = Arc::new(Mutex::new(Vec::new()));
        let (mut app, _rx) = control_handler_app_with_commands(
            queue.clone(),
            Bindings::from_pairs([(action, KeyBind::new(key))]),
        );
        app.add_message::<SfxEvent>()
            .insert_resource(SystemSfxTable::reference_baseline());
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        queue.lock().unwrap().push(KeyMsg::Press(name.into()));
        app.update();
        let heard: Vec<u32> = app
            .world_mut()
            .resource_mut::<Messages<SfxEvent>>()
            .drain()
            .map(|event| event.se_id)
            .collect();
        assert_eq!(heard, [cue]);
    }
}
