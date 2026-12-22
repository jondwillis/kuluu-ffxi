//! Compact keyboard world input: the context-dependent H key and the Attack chord.

use super::tests::control_handler_app_with_commands;
use super::*;

fn wire_entity(id: u32, kind: &str) -> kuluu_snapshot::Entity {
    serde_json::from_value(serde_json::json!({
        "id": id, "act_index": 0, "kind": kind, "name": "Guard",
        "pos": {"x": 1.0, "y": 0.0, "z": 0.0}, "heading": 0,
        "speed": 0, "speed_base": 0, "hp_pct": 100, "bt_target_id": 0,
    }))
    .unwrap()
}

fn press_key(app: &mut App, queue: &Arc<Mutex<Vec<KeyMsg>>>, msg: KeyMsg) {
    queue.lock().unwrap().push(msg);
    app.update();
    app.update();
}

/// Compact 2 H locks on when a target is set and heals only without a
/// target (docs/config-client-local-paired-observations-20261128.json,
/// compact2-h). A locked target takes no heal request.
#[test]
fn compact2_h_locks_on_with_a_target_and_heals_without_one() {
    use kuluu_render::combat_stance::{RestKind, RestStance};
    use kuluu_render::keybinds::Preset;
    use kuluu_render::{LockOn, SceneState, Target};
    use kuluu_session::state::{AgentCommand, HealMode};
    const TARGET: u32 = 0x0100_0042;
    let queue = Arc::new(Mutex::new(Vec::new()));
    let (mut app, mut rx) =
        control_handler_app_with_commands(queue.clone(), Preset::Compact2.bindings());
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .entities = vec![wire_entity(TARGET, "npc")];
    app.world_mut().resource_mut::<Target>().id = Some(TARGET);

    press_key(&mut app, &queue, KeyMsg::Press("h".into()));
    assert_eq!(
        app.world().resource::<LockOn>().target_id,
        Some(TARGET),
        "H with a target locks on"
    );
    assert_eq!(
        app.world().resource::<RestStance>().kind,
        RestKind::None,
        "H with a target does not heal"
    );
    assert!(rx.try_recv().is_err(), "no heal request was sent");

    press_key(&mut app, &queue, KeyMsg::Release("h".into()));
    press_key(&mut app, &queue, KeyMsg::Press("h".into()));
    assert_eq!(
        app.world().resource::<LockOn>().target_id,
        None,
        "H again releases the lock"
    );
    assert!(rx.try_recv().is_err(), "no heal request was sent");

    press_key(&mut app, &queue, KeyMsg::Release("h".into()));
    app.world_mut().resource_mut::<Target>().id = None;
    press_key(&mut app, &queue, KeyMsg::Press("h".into()));
    assert_eq!(
        app.world().resource::<RestStance>().kind,
        RestKind::Heal,
        "H without a target heals"
    );
    assert_eq!(
        rx.try_recv().ok(),
        Some(AgentCommand::Heal { mode: HealMode::On })
    );
}

/// Compact Ctrl or Alt with A is the Attack command: a non-attackable NPC
/// target prints the reference refusal in mode 141, a monster is engaged as by
/// `/attack <t>`, and no target does nothing
/// (docs/key-assignment-paired-observations-survey-67d9-p18-20261205.json,
/// commands-attack-key).
#[test]
fn chord_attack_engages_a_monster_and_refuses_an_npc() {
    use super::super::command_feedback::CommandFeedbackEmitted;
    use super::super::command_surface::{basic_message, CommandFeedback, MessageResource};
    use kuluu_render::keybinds::Preset;
    use kuluu_render::{SceneState, Target};
    const TARGET: u32 = 0x0100_0042;
    let chord = || KeyMsg::from_json_line(r#"{"key":"a","modifiers":["ctrl"]}"#).unwrap();
    for (kind, expected, engages) in [
        (
            Some("npc"),
            Some(CommandFeedback::GameMessageInMode {
                log_mode: 141,
                resource: MessageResource::Basic,
                index: basic_message::CANNOT_ATTACK_TARGET,
                target_name: None,
            }),
            false,
        ),
        (Some("mob"), None, true),
        (None, None, false),
    ] {
        let queue = Arc::new(Mutex::new(Vec::new()));
        let (mut app, mut rx) =
            control_handler_app_with_commands(queue.clone(), Preset::Compact2.bindings());
        app.add_plugins(super::super::text_input::AttackKeyPlugin)
            .insert_resource(super::super::slash_commands::all_plugin_commands())
            .init_resource::<super::super::command_surface::CommandSurface>();
        if let Some(kind) = kind {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities = vec![wire_entity(TARGET, kind)];
            app.world_mut().resource_mut::<Target>().id = Some(TARGET);
        }
        press_key(&mut app, &queue, chord());
        let emitted: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .map(|m| m.0)
            .collect();
        assert_eq!(
            emitted,
            expected.into_iter().collect::<Vec<_>>(),
            "{kind:?}"
        );
        assert_eq!(
            rx.try_recv().ok(),
            engages.then_some(kuluu_session::state::AgentCommand::Engage { target_id: TARGET }),
            "{kind:?}"
        );
    }
}

/// Ctrl or Alt with C sends what `/check <t>` sends and opens the equipment
/// view for a player, on the Compact and Full layouts
/// (docs/input-bindings-paired-observations-survey-131d-w286-20261206.json).
#[test]
fn chord_check_sends_the_typed_check() {
    use kuluu_render::hud::check_view::CheckTarget;
    use kuluu_render::keybinds::Preset;
    use kuluu_render::{InputMode, SceneState, Target};
    use kuluu_session::state::{AgentCommand, CheckKind};
    const TARGET: u32 = 0x0100_0042;
    let chord = || KeyMsg::from_json_line(r#"{"key":"c","modifiers":["ctrl"]}"#).unwrap();
    for preset in [Preset::Compact2, Preset::Standard] {
        for (kind, sent, view) in [
            ("mob", true, false),
            ("pc", true, true),
            ("npc", false, false),
        ] {
            let queue = Arc::new(Mutex::new(Vec::new()));
            let (mut app, mut rx) =
                control_handler_app_with_commands(queue.clone(), preset.bindings());
            app.add_plugins(super::super::text_input::AttackKeyPlugin)
                .insert_resource(super::super::slash_commands::all_plugin_commands())
                .init_resource::<super::super::command_surface::CommandSurface>()
                .init_resource::<CheckTarget>();
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities = vec![wire_entity(TARGET, kind)];
            app.world_mut().resource_mut::<Target>().id = Some(TARGET);
            press_key(&mut app, &queue, chord());
            assert_eq!(
                rx.try_recv().ok(),
                sent.then_some(AgentCommand::CheckTarget {
                    target_id: TARGET,
                    target_index: 0,
                    kind: CheckKind::Check,
                }),
                "{preset:?} {kind}"
            );
            assert_eq!(
                matches!(*app.world().resource::<InputMode>(), InputMode::Check),
                view,
                "{preset:?} {kind}"
            );
        }
    }
}
