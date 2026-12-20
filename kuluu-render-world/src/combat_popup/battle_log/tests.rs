use super::*;
use kuluu_snapshot::{ChatChannel, ChatLine};

const PLAYER: u32 = 0x0000_0007;
const HARE: u32 = 0x0106_403D;
const MAGIC_FINISH: u8 = 4;

fn tag(action: u32, index: u8) -> BattleResultTag {
    BattleResultTag {
        actor_id: PLAYER,
        target_id: HARE,
        action,
        action_kind: MAGIC_FINISH,
        index,
    }
}

fn line(text: &str, result: Option<BattleResultTag>) -> ChatLine {
    ChatLine {
        channel: ChatChannel::System,
        text: text.into(),
        result,
        ..Default::default()
    }
}

/// A state as ingest leaves it: every session line seen.
fn state_with(lines: Vec<ChatLine>) -> SceneState {
    let mut state = SceneState {
        server_chat_seen: lines.len() as u64,
        ..Default::default()
    };
    state.snapshot.chat = lines;
    state
}

fn shown(state: &SceneState) -> Vec<String> {
    kuluu_render_core::snapshot::rendered_chat(state)
        .iter()
        .map(|l| l.text.clone())
        .collect()
}

/// "starts casting" (untagged), then a finish whose result 0 has its "casts" lead as a separate
/// line, and a second result.
fn cure_log() -> SceneState {
    state_with(vec![
        line("Player starts casting Cure IV.", None),
        line("Player casts Cure IV.", Some(tag(1, 0))),
        line("Player recovers 400 HP.", Some(tag(1, 0))),
        line("Hare recovers 380 HP.", Some(tag(1, 1))),
    ])
}

#[test]
fn tagged_lines_wait_and_untagged_lines_print_on_arrival() {
    let mut held = HeldBattleLog::default();
    let mut state = cure_log();
    hold_new_lines(&mut held, &mut state, 0.0, 0, |_| true);
    assert_eq!(shown(&state), vec!["Player starts casting Cure IV."]);
    assert!(!held.is_empty());
}

#[test]
fn each_damage_callback_prints_one_result_with_its_lead_after_later_lines() {
    let mut held = HeldBattleLog::default();
    let mut state = cure_log();
    hold_new_lines(&mut held, &mut state, 0.0, 0, |_| true);
    state.snapshot.chat.push(line("Linkshell chatter.", None));
    state.server_chat_seen += 1;
    hold_new_lines(&mut held, &mut state, 0.1, 1, |_| true);

    let mut out = Vec::new();
    held.hit(PLAYER, &mut out);
    print(&mut state, out, Release::Callback, 2, 0.0);
    assert_eq!(
        shown(&state),
        vec![
            "Player starts casting Cure IV.",
            "Linkshell chatter.",
            "Player casts Cure IV.",
            "Player recovers 400 HP.",
        ]
    );

    let mut out = Vec::new();
    held.hit(PLAYER, &mut out);
    print(&mut state, out, Release::Callback, 3, 0.0);
    assert_eq!(shown(&state).last().unwrap(), "Hare recovers 380 HP.");
    assert!(held.is_empty());
}

#[test]
fn teardown_prints_the_rest_of_an_armed_action_only() {
    let mut held = HeldBattleLog::default();
    let mut state = cure_log();
    hold_new_lines(&mut held, &mut state, 0.0, 0, |_| true);

    let mut out = Vec::new();
    held.teardown(PLAYER, &mut out);
    assert!(out.is_empty(), "no routine has run for the action yet");

    held.arm(PLAYER);
    held.hit(PLAYER, &mut out);
    assert_eq!(out, vec![1, 2]);
    out.clear();
    held.teardown(PLAYER, &mut out);
    assert_eq!(out, vec![3]);
    assert!(held.is_empty());
}

#[test]
fn a_caster_or_target_without_a_model_prints_on_arrival() {
    for missing in [PLAYER, HARE] {
        let mut held = HeldBattleLog::default();
        let mut state = cure_log();
        hold_new_lines(&mut held, &mut state, 0.0, 0, |id| id != missing);
        assert_eq!(shown(&state).len(), 4);
        assert!(held.is_empty());
    }
}

#[test]
fn a_missed_callback_prints_at_the_deadline_and_cleanup_prints_in_order() {
    let mut held = HeldBattleLog::default();
    let mut state = cure_log();
    hold_new_lines(&mut held, &mut state, 0.0, 0, |_| true);
    let mut out = Vec::new();
    held.expire(super::super::callback_wait(MAGIC_FINISH) - 0.1, &mut out);
    assert!(out.is_empty());
    held.expire(super::super::callback_wait(MAGIC_FINISH), &mut out);
    assert_eq!(out, vec![1, 2, 3]);

    let mut held = HeldBattleLog::default();
    let mut state = cure_log();
    hold_new_lines(&mut held, &mut state, 0.0, 0, |_| true);
    let mut out = Vec::new();
    held.flush_all(&mut out);
    print(&mut state, out, Release::Cleanup, 1, 0.0);
    assert_eq!(shown(&state).len(), 4);
    assert!(held.is_empty());
}

#[test]
fn a_filtered_line_is_not_held() {
    let mut held = HeldBattleLog::default();
    let mut state = cure_log();
    state.chat_hidden.insert(3);
    hold_new_lines(&mut held, &mut state, 0.0, 0, |_| true);
    let mut out = Vec::new();
    held.flush_all(&mut out);
    assert_eq!(out, vec![1, 2]);
}

// Composition: without the plugin, nothing holds the log; with it, a caster without a loaded
// model still prints on arrival.
#[test]
fn the_plugin_holds_nothing_for_an_actor_without_a_model() {
    bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
    let mut app = App::new();
    app.set_error_handler(bevy::ecs::error::ignore);
    app.init_resource::<Time>()
        .init_resource::<Assets<Image>>()
        .init_resource::<SceneState>()
        .init_resource::<EventLog>()
        .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
        .add_plugins(kuluu_render_effects::scheduler_runtime::SchedulerRuntimePlugin)
        .add_plugins(BattleLogReleasePlugin);
    app.world_mut().spawn(WorldEntity {
        id: PLAYER,
        act_index: 1,
        kind: kuluu_snapshot::EntityKind::Pc,
    });
    app.world_mut().resource_mut::<SceneState>().snapshot.chat = cure_log().snapshot.chat;
    app.update();
    assert!(app.world().resource::<HeldBattleLog>().is_empty());
    assert_eq!(shown(app.world().resource::<SceneState>()).len(), 4);
}
