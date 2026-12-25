//! The Heal and Sit keys against a server that answers seconds after the request.

use super::tests::control_handler_app_with_commands;
use super::*;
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

/// Presses the Heal key, then presses it again `gap` later, and returns the requests sent. The
/// server answers with `status` before the second press.
fn two_heal_presses(gap: std::time::Duration, status: u8) -> Vec<AgentCommand> {
    let queue = Arc::new(Mutex::new(Vec::new()));
    let (mut app, mut rx) = control_handler_app_with_commands(
        queue.clone(),
        Bindings::from_pairs([(Action::Heal, KeyBind::new(KeyCode::KeyH))]),
    );
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(FRAME))
        .add_systems(Update, reconcile_self_rest_stance_system);
    app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
    app.update();

    let frames = (gap.as_secs_f32() / FRAME.as_secs_f32()).round() as usize;
    queue.lock().unwrap().push(KeyMsg::Press("h".into()));
    app.update();
    queue.lock().unwrap().push(KeyMsg::Release("h".into()));
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_server_status = status;
    for _ in 1..frames {
        app.update();
    }
    queue.lock().unwrap().push(KeyMsg::Press("h".into()));
    app.update();
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

/// The reference sent one packet for two presses 0.3 s apart, also when the status had already
/// arrived, and two for presses 1.9 s apart (kuluu-next-f6s0.67.113).
#[test]
fn a_quick_second_heal_press_sends_nothing() {
    let toggle = AgentCommand::Heal {
        mode: HealMode::Toggle,
    };
    for status in [animation::NONE, animation::HEALING] {
        assert_eq!(
            two_heal_presses(std::time::Duration::from_millis(300), status),
            std::slice::from_ref(&toggle),
            "status {status}"
        );
        assert_eq!(
            two_heal_presses(std::time::Duration::from_millis(1900), status),
            [toggle.clone(), toggle.clone()],
            "status {status}"
        );
    }
}
