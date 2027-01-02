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
    state.snapshot.chat = lines.into();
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
    held.teardown(PLAYER, false, &mut out);
    assert!(out.is_empty(), "no routine has run for the action yet");

    held.arm(PLAYER);
    held.hit(PLAYER, &mut out);
    assert_eq!(out, vec![1, 2]);
    out.clear();
    held.teardown(PLAYER, false, &mut out);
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
    assert_eq!(state.chat_held.iter().copied().collect::<Vec<_>>(), [1, 2]);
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
        .add_plugins(kuluu_render_effects::scheduler_runtime::SchedulerPlugins)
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

#[test]
fn a_zone_change_drops_the_held_lines() {
    bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
    let mut app = App::new();
    app.set_error_handler(bevy::ecs::error::ignore);
    app.init_resource::<Time>()
        .init_resource::<Assets<Image>>()
        .init_resource::<SceneState>()
        .init_resource::<EventLog>()
        .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
        .add_plugins(kuluu_render_effects::scheduler_runtime::SchedulerPlugins)
        .add_plugins(BattleLogReleasePlugin);
    let mut state = cure_log();
    let mut held = HeldBattleLog::default();
    hold_new_lines(&mut held, &mut state, 0.0, 0, |_| true);
    app.insert_resource(held).insert_resource(state);
    let mut events = app.world_mut().resource_mut::<EventLog>();
    events.recent.push_back(ViewerEvent::ZoneChanged {
        from: Some(100),
        to: 230,
    });
    events.pushed_total += 1;
    app.update();
    assert!(app.world().resource::<HeldBattleLog>().is_empty());
    // Only the untagged "starts casting" line stays on screen.
    assert_eq!(shown(app.world().resource::<SceneState>()).len(), 1);
}

/// The killing hit, with the "defeats" and EXP lines the session tags with its result
/// (docs/combat-war1-hare-paired-lines-f3aa-w13-20261214.json: hit, defeats, EXP).
fn kill_log() -> SceneState {
    state_with(vec![
        line("Player hits the Hare.", Some(tag(2, 0))),
        line("Player defeats the Hare.", Some(tag(2, 0))),
    ])
}

fn push(state: &mut SceneState, text: &str, result: Option<BattleResultTag>) {
    state.snapshot.chat.push(line(text, result));
    state.server_chat_seen += 1;
}

#[test]
fn the_defeat_and_exp_lines_print_after_the_killing_hit() {
    let mut held = HeldBattleLog::default();
    let mut state = kill_log();
    hold_new_lines(&mut held, &mut state, 0.0, 0, |_| true);
    push(&mut state, "Linkshell chatter.", None);
    push(
        &mut state,
        "Player gains 160 experience points.",
        Some(tag(2, 0)),
    );
    hold_new_lines(&mut held, &mut state, 0.1, 1, |_| true);
    assert_eq!(shown(&state), vec!["Linkshell chatter."]);

    let mut out = Vec::new();
    held.hit(PLAYER, &mut out);
    print(&mut state, out, Release::Callback, 2, 0.2);
    assert_eq!(
        shown(&state),
        vec![
            "Linkshell chatter.",
            "Player hits the Hare.",
            "Player defeats the Hare.",
            "Player gains 160 experience points.",
        ]
    );
    assert!(held.is_empty());
}

#[test]
fn a_defeat_line_after_its_hit_printed_prints_on_arrival() {
    let mut held = HeldBattleLog::default();
    let mut state = state_with(vec![line("Player hits the Hare.", Some(tag(2, 0)))]);
    hold_new_lines(&mut held, &mut state, 0.0, 0, |_| true);
    let mut out = Vec::new();
    held.hit(PLAYER, &mut out);
    print(&mut state, out, Release::Callback, 1, 0.1);
    push(&mut state, "Player defeats the Hare.", Some(tag(2, 0)));
    hold_new_lines(&mut held, &mut state, 0.2, 2, |_| true);
    assert_eq!(
        shown(&state),
        vec!["Player hits the Hare.", "Player defeats the Hare."]
    );
    assert!(held.is_empty());
}

#[test]
fn an_untagged_player_defeat_prints_before_the_held_killing_hit() {
    // The session leaves "was defeated by" untagged
    // (docs/combat-defeat-line-order-paired-f3aa-w16-20261214.json).
    let killing = BattleResultTag {
        actor_id: HARE,
        target_id: PLAYER,
        ..tag(3, 0)
    };
    let mut held = HeldBattleLog::default();
    let mut state = state_with(vec![
        line("The Hare hits Player.", Some(killing)),
        line("Player was defeated by the Hare.", None),
    ]);
    hold_new_lines(&mut held, &mut state, 0.0, 0, |_| true);
    let mut out = Vec::new();
    held.hit(HARE, &mut out);
    print(&mut state, out, Release::Callback, 1, 0.1);
    assert_eq!(
        shown(&state),
        vec!["Player was defeated by the Hare.", "The Hare hits Player."]
    );
}

#[test]
fn a_swingless_round_prints_the_held_attack_and_keeps_the_finish() {
    let attack = |index| BattleResultTag {
        action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
        ..tag(2, index)
    };
    let mut held = HeldBattleLog::default();
    let mut state = state_with(vec![
        line("Player casts Cure IV.", Some(tag(1, 0))),
        line("Player hits the Hare.", Some(attack(0))),
    ]);
    hold_new_lines(&mut held, &mut state, 0.0, 0, |_| true);
    let mut out = Vec::new();
    held.flush_swings(PLAYER, &mut out);
    print(&mut state, out, Release::Callback, 1, 0.0);
    assert_eq!(shown(&state), vec!["Player hits the Hare."]);
    assert!(!held.is_empty());

    let mut out = Vec::new();
    held.flush_finishes(PLAYER, &mut out);
    print(&mut state, out, Release::Callback, 2, 0.0);
    assert_eq!(
        shown(&state),
        vec!["Player hits the Hare.", "Player casts Cure IV."],
        "a finish that started no routine prints on its own mark"
    );
    assert!(held.is_empty());
}
