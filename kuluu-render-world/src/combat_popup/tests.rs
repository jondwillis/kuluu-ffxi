use super::*;
use crate::nameplate_billboard::scale_for_view_depth;
use kuluu_render_core::damage_display::DamageDisplayMode;
use kuluu_snapshot::{BattlePacketKind, BattleResultMeta, BattleResultSlot};
use std::time::Duration;

const PLAYER: u32 = 0x0000_0007;
const HARE: u32 = 0x0106_403D;
const OTHER: u32 = 0x0000_0008;

fn meta(source_id: u32, target_id: u32, message_id: u16) -> BattleResultMeta {
    BattleResultMeta {
        packet: BattlePacketKind::Action,
        message_id,
        source_id,
        target_id,
        slot: BattleResultSlot::Main,
    }
}

fn damage(target_id: u32, value: u32) -> CombatPopupResult {
    CombatPopupResult {
        target_id,
        text: CombatPopupText::Damage(value),
        skillchain: false,
        battle: meta(PLAYER, target_id, 1),
    }
}

fn miss(target_id: u32) -> CombatPopupResult {
    CombatPopupResult {
        target_id,
        text: CombatPopupText::Miss,
        skillchain: false,
        battle: meta(PLAYER, target_id, 15),
    }
}

#[test]
fn a_popup_fades_in_for_one_frame_holds_and_fades_out_by_frame_21() {
    assert_eq!(popup_alpha(0.0), Some(FADE_IN_ALPHA));
    for frame in 1..=13 {
        assert_eq!(popup_alpha(frame as f32), Some(1.0), "frame {frame}");
    }
    let fading: Vec<f32> = (14..21).map(|f| popup_alpha(f as f32).unwrap()).collect();
    assert!(fading.windows(2).all(|w| w[1] < w[0]), "{fading:?}");
    assert!((fading[0] - 0.875).abs() < 1e-4);
    assert_eq!(popup_alpha(21.0), None);
    assert_eq!(popup_alpha(-0.1), None);
}

#[test]
fn numbers_and_misses_bounce_in_opposite_directions_then_hold() {
    let rise = |style, frame| popup_rise(style, frame);
    let number = PopupStyle::OtherDamage;
    assert_eq!(rise(number, 1.0), -NUMBER_DROP);
    assert!(rise(number, 2.0) > rise(number, 1.0));
    assert!(rise(number, 8.0) < rise(number, 1.0));
    assert_eq!(rise(number, 10.0), rise(number, 20.0));
    let miss = PopupStyle::Miss;
    assert_eq!(rise(miss, 1.0), -MISS_DROP);
    assert!(rise(miss, 2.0) < rise(miss, 1.0));
    assert!(rise(miss, 7.0) > rise(miss, 1.0));
    assert!((rise(number, 1.5) - (0.031 * NUMBER_BOUNCE_SCALE - NUMBER_DROP)).abs() < 1e-4);
}

#[test]
fn damage_on_the_local_player_takes_the_red_style() {
    assert_eq!(
        PopupStyle::of(&damage(PLAYER, 0), Some(PLAYER)),
        PopupStyle::SelfDamage
    );
    assert_eq!(
        PopupStyle::of(&damage(HARE, 42), Some(PLAYER)),
        PopupStyle::OtherDamage
    );
    assert_eq!(
        PopupStyle::of(&miss(PLAYER), Some(PLAYER)),
        PopupStyle::Miss
    );
}

#[test]
fn each_damage_callback_of_a_melee_round_shows_one_swing() {
    let mut pending = PendingCombatPopups::default();
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
        &[damage(HARE, 42), damage(HARE, 41)],
        0.0,
    );
    let mut out = Vec::new();
    pending.hit(PLAYER, 0.0, &mut out);
    assert_eq!(out, vec![damage(HARE, 42)]);
    pending.hit(PLAYER, 0.0, &mut out);
    assert_eq!(out, vec![damage(HARE, 42), damage(HARE, 41)]);
    assert!(pending.is_empty());
    pending.hit(PLAYER, 0.0, &mut out);
    assert_eq!(
        out.len(),
        2,
        "a callback with nothing pending shows nothing"
    );
}

#[test]
fn a_weapon_skill_shows_one_target_per_callback_and_its_chain_later() {
    let chain = CombatPopupResult {
        skillchain: true,
        ..damage(HARE, 383)
    };
    let mut pending = PendingCombatPopups::default();
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_SKILL_FINISH,
        &[damage(HARE, 591), damage(PLAYER, 12), chain],
        0.0,
    );
    let mut out = Vec::new();
    pending.hit(PLAYER, 0.0, &mut out);
    assert_eq!(out, vec![damage(HARE, 591)]);
    out.clear();
    pending.hit(PLAYER, 0.0, &mut out);
    assert_eq!(out, vec![damage(PLAYER, 12)]);
    out.clear();
    pending.release_chain(PLAYER, &mut out);
    assert!(out.is_empty(), "no chain effect has started");
    pending.chain_effect(PLAYER, 2.0);
    pending.expire(3.5, &mut out);
    assert!(out.is_empty(), "the number waits for the release stage");
    pending.release_chain(PLAYER, &mut out);
    assert_eq!(out, vec![chain]);
    assert!(pending.is_empty());
}

#[test]
fn a_chain_effect_without_a_release_stage_shows_its_number_after_the_fallback() {
    let chain = CombatPopupResult {
        skillchain: true,
        ..damage(HARE, 383)
    };
    let park = || {
        let mut pending = PendingCombatPopups::default();
        pending.park(
            PLAYER,
            ffxi_proto::melee::CATEGORY_SKILL_FINISH,
            &[chain],
            0.0,
        );
        pending
    };
    let mut out = Vec::new();

    let mut no_effect = park();
    no_effect.expire(SKILLCHAIN_FALLBACK_SECS, &mut out);
    assert_eq!(out, vec![chain]);
    out.clear();

    // A late effect stage gives the effect its full wait, and a repeated one does not extend it.
    let mut late = park();
    let started = SKILLCHAIN_FALLBACK_SECS - 1.0;
    late.chain_effect(PLAYER, started);
    late.chain_effect(PLAYER, started + 1.0);
    late.expire(SKILLCHAIN_FALLBACK_SECS, &mut out);
    assert!(out.is_empty());
    late.expire(started + CHAIN_RELEASE_FALLBACK_SECS, &mut out);
    assert_eq!(out, vec![chain]);
    assert!(late.is_empty());
}

#[test]
fn each_callback_of_an_area_skill_takes_its_targets_added_effect_with_it() {
    let added = follower(HARE, 25, 229, BattleResultSlot::AdditionalEffect);
    let mut pending = PendingCombatPopups::default();
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_SKILL_FINISH,
        &[damage(HARE, 324), added, damage(OTHER, 328)],
        0.0,
    );
    let mut out = Vec::new();
    pending.hit(PLAYER, 1.0, &mut out);
    assert_eq!(out, vec![damage(HARE, 324)]);
    out.clear();
    pending.expire(1.0 + ADDED_EFFECT_DELAY_SECS, &mut out);
    assert_eq!(out, vec![added]);
    out.clear();
    pending.hit(PLAYER, 2.0, &mut out);
    assert_eq!(out, vec![damage(OTHER, 328)]);
    assert!(pending.is_empty());
}

#[test]
fn the_end_of_the_routine_shows_what_its_callbacks_left() {
    let mut pending = PendingCombatPopups::default();
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_SKILL_FINISH,
        &[damage(HARE, 324), damage(OTHER, 328), damage(PLAYER, 331)],
        0.0,
    );
    assert!(
        pending.awaiting_routine_end().is_empty(),
        "no routine has run yet"
    );
    let mut out = Vec::new();
    pending.arm(PLAYER);
    pending.hit(PLAYER, 1.0, &mut out);
    assert_eq!(pending.awaiting_routine_end(), vec![PLAYER]);
    out.clear();
    pending.routine_ended(PLAYER, true, 1.5, &mut out);
    assert_eq!(out, vec![damage(OTHER, 328), damage(PLAYER, 331)]);
    assert!(pending.is_empty());
}

#[test]
fn a_batch_without_a_callback_waits_for_the_lingering_routine_to_leave() {
    let mut pending = PendingCombatPopups::default();
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_SKILL_FINISH,
        &[damage(HARE, 131), damage(OTHER, 132)],
        0.0,
    );
    pending.arm(PLAYER);
    let mut out = Vec::new();
    pending.routine_ended(PLAYER, true, 1.0, &mut out);
    assert!(out.is_empty());
    pending.routine_ended(PLAYER, false, 2.0, &mut out);
    assert_eq!(out, vec![damage(HARE, 131), damage(OTHER, 132)]);
}

#[test]
fn a_single_entry_and_a_melee_round_do_not_end_with_the_routine() {
    let added = follower(HARE, 25, 229, BattleResultSlot::AdditionalEffect);
    let mut pending = PendingCombatPopups::default();
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_SKILL_FINISH,
        &[damage(HARE, 46), added],
        0.0,
    );
    pending.park(
        OTHER,
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
        &[damage(HARE, 37), damage(HARE, 41)],
        0.0,
    );
    pending.arm(PLAYER);
    pending.arm(OTHER);
    assert!(pending.awaiting_routine_end().is_empty());
}

fn follower(
    target_id: u32,
    value: u32,
    message_id: u16,
    slot: BattleResultSlot,
) -> CombatPopupResult {
    CombatPopupResult {
        battle: BattleResultMeta {
            slot,
            ..meta(PLAYER, target_id, message_id)
        },
        ..damage(target_id, value)
    }
}

/// A spikes-block number: over `attacker`, from a result that struck `struck`.
fn reaction(attacker: u32, struck: u32, value: u32, message_id: u16) -> CombatPopupResult {
    CombatPopupResult {
        target_id: attacker,
        battle: BattleResultMeta {
            slot: BattleResultSlot::Reaction,
            ..meta(attacker, struck, message_id)
        },
        ..damage(attacker, value)
    }
}

#[test]
fn a_counter_number_shows_at_the_struck_actors_release_stage_without_a_main_number() {
    let counter = reaction(HARE, PLAYER, 24, 33);
    let mut pending = PendingCombatPopups::default();
    pending.park(
        HARE,
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
        &[counter],
        0.0,
    );
    let mut out = Vec::new();
    pending.hit(HARE, 0.5, &mut out);
    pending.release_reaction(OTHER, Some(HARE), &mut out);
    assert!(out.is_empty());
    pending.release_reaction(PLAYER, None, &mut out);
    assert_eq!(out, vec![counter]);
    assert!(pending.is_empty());
}

#[test]
fn a_spikes_number_with_no_release_stage_is_dropped() {
    let mut pending = PendingCombatPopups::default();
    pending.park(
        HARE,
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
        &[reaction(HARE, PLAYER, 24, 33)],
        0.0,
    );
    let mut out = Vec::new();
    pending.expire(REACTION_WAIT_SECS, &mut out);
    assert!(out.is_empty());
    assert!(pending.is_empty());
}

/// The one stage of a routine that releases result slot `slot`.
fn release_stage(slot: u32) -> ffxi_dat::scheduler::TimedStage {
    let mut body = vec![0u8; ffxi_dat::scheduler::SCHEDULER_HEADER_LEN];
    body.extend([
        ffxi_dat::scheduler::RESULT_RELEASE_OPCODE,
        3,
        0,
        0,
        0,
        0,
        0,
        0,
    ]);
    body.extend(slot.to_le_bytes());
    ffxi_dat::scheduler::Scheduler::parse(*b"dcnt", &body)
        .expect("routine")
        .stages[0]
}

#[test]
fn only_the_spikes_slot_of_the_release_stage_releases_a_spikes_number() {
    use ffxi_dat::scheduler::RESULT_RELEASE_SPIKES_SLOT;
    assert!(releases_reaction(
        &release_stage(RESULT_RELEASE_SPIKES_SLOT).stage
    ));
    assert!(!releases_reaction(&release_stage(1).stage));
}

#[test]
fn only_the_additional_slot_of_the_release_stage_releases_a_skillchain_number() {
    use ffxi_dat::scheduler::{RESULT_RELEASE_ADDITIONAL_SLOT, RESULT_RELEASE_SPIKES_SLOT};
    assert!(releases_chain(
        &release_stage(RESULT_RELEASE_ADDITIONAL_SLOT).stage
    ));
    assert!(!releases_chain(
        &release_stage(RESULT_RELEASE_SPIKES_SLOT).stage
    ));
}

#[test]
fn an_added_effect_follows_its_swing_and_spikes_wait_for_their_release_stage() {
    let added = follower(HARE, 1, 163, BattleResultSlot::AdditionalEffect);
    let spikes = reaction(PLAYER, HARE, 30, 44);
    let mut pending = PendingCombatPopups::default();
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
        &[damage(HARE, 37), added, spikes, damage(HARE, 41)],
        0.0,
    );
    let mut out = Vec::new();
    pending.hit(PLAYER, 1.0, &mut out);
    assert_eq!(out, vec![damage(HARE, 37)]);
    out.clear();
    pending.expire(1.0 + ADDED_EFFECT_DELAY_SECS - 0.01, &mut out);
    assert!(out.is_empty());
    pending.expire(1.0 + ADDED_EFFECT_DELAY_SECS, &mut out);
    assert_eq!(out, vec![added]);
    out.clear();
    assert!(out.is_empty(), "the attacker's hit does not release spikes");
    pending.release_reaction(HARE, Some(PLAYER), &mut out);
    assert_eq!(out, vec![spikes]);
    out.clear();
    pending.hit(PLAYER, 2.0, &mut out);
    assert_eq!(out, vec![damage(HARE, 41)]);
    assert!(pending.is_empty());
}

#[test]
fn an_added_effect_follows_a_hit_released_by_the_fallback() {
    let added = follower(HARE, 25, 229, BattleResultSlot::AdditionalEffect);
    let mut pending = PendingCombatPopups::default();
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
        &[damage(HARE, 36), added],
        0.0,
    );
    let mut out = Vec::new();
    pending.expire(CALLBACK_FALLBACK_SECS, &mut out);
    assert_eq!(out, vec![damage(HARE, 36)]);
    out.clear();
    pending.expire(CALLBACK_FALLBACK_SECS + ADDED_EFFECT_DELAY_SECS, &mut out);
    assert_eq!(out, vec![added]);
    assert!(pending.is_empty());
}

#[test]
fn results_without_a_callback_show_after_the_fallback() {
    let mut pending = PendingCombatPopups::default();
    pending.park(
        HARE,
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
        &[miss(PLAYER), damage(PLAYER, 0)],
        1.0,
    );
    let mut out = Vec::new();
    pending.expire(1.0 + CALLBACK_FALLBACK_SECS - 0.01, &mut out);
    assert!(out.is_empty());
    pending.expire(1.0 + CALLBACK_FALLBACK_SECS, &mut out);
    assert_eq!(out, vec![miss(PLAYER), damage(PLAYER, 0)]);
    assert!(pending.is_empty());
}

#[test]
fn a_spell_waits_past_the_swing_fallback_for_its_callback() {
    let mut pending = PendingCombatPopups::default();
    pending.park(PLAYER, 4, &[damage(HARE, 200)], 1.0);
    let mut out = Vec::new();
    pending.expire(1.0 + CALLBACK_FALLBACK_SECS + 1.6, &mut out);
    assert!(out.is_empty(), "Stone reaches its callback about 4.6 s in");
    pending.hit(PLAYER, 0.0, &mut out);
    assert_eq!(out, vec![damage(HARE, 200)]);

    pending.park(PLAYER, 3, &[damage(HARE, 46)], 10.0);
    out.clear();
    pending.expire(10.0 + ACTION_CALLBACK_FALLBACK_SECS, &mut out);
    assert_eq!(out, vec![damage(HARE, 46)], "an actor without a routine");
}

#[test]
fn a_ranged_finish_waits_for_its_shots_damage_callback() {
    let mut pending = PendingCombatPopups::default();
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_RANGED_FINISH,
        &[damage(HARE, 70)],
        1.0,
    );
    let mut out = Vec::new();
    pending.expire(1.0 + CALLBACK_FALLBACK_SECS - 0.01, &mut out);
    assert!(out.is_empty(), "no fixed delay releases a shot");
    pending.hit(PLAYER, 2.0, &mut out);
    assert_eq!(out, vec![damage(HARE, 70)]);
}

#[test]
fn a_ranged_finish_without_a_callback_shows_after_the_fallback() {
    let mut pending = PendingCombatPopups::default();
    pending.park(
        HARE,
        ffxi_proto::melee::CATEGORY_RANGED_FINISH,
        &[miss(PLAYER)],
        1.0,
    );
    let mut out = Vec::new();
    pending.expire(1.0 + CALLBACK_FALLBACK_SECS, &mut out);
    assert_eq!(out, vec![miss(PLAYER)]);
    assert!(pending.is_empty());
}

#[test]
fn another_players_number_is_near_white_and_the_local_players_is_red() {
    // Party membership is not an input to the popup path, so a party member and a
    // non-party player take the same style.
    assert_eq!(
        PopupStyle::of(&damage(OTHER, 1), Some(PLAYER)),
        PopupStyle::OtherDamage
    );
    assert_eq!(
        PopupStyle::of(&damage(PLAYER, 1), Some(PLAYER)),
        PopupStyle::SelfDamage
    );
    assert_eq!(PopupStyle::of(&miss(OTHER), Some(PLAYER)), PopupStyle::Miss);
    let (top, bottom) = PopupStyle::OtherDamage.fill();
    assert!(top.to_srgba().green > 0.9 && bottom.to_srgba().green > 0.7);
}

#[test]
fn a_hit_on_another_player_spawns_a_number_over_that_player() {
    let mut app = popup_app(true);
    app.world_mut().spawn((
        Transform::default(),
        WorldEntity {
            id: OTHER,
            act_index: 1025,
            kind: kuluu_snapshot::EntityKind::Pc,
        },
    ));
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::CombatPopups {
            actor_id: PLAYER,
            action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
            results: vec![damage(OTHER, 2), miss(OTHER)],
        });
    app.update();
    advance(&mut app, CALLBACK_FALLBACK_SECS + 0.05);
    let live = popups(&mut app);
    assert!(
        live.iter()
            .any(|p| p.target_id == OTHER && p.style == PopupStyle::OtherDamage),
        "{live:?}"
    );
    assert!(
        live.iter()
            .any(|p| p.target_id == OTHER && p.style == PopupStyle::Miss),
        "{live:?}"
    );
}

fn recovery(target_id: u32, value: u32) -> CombatPopupResult {
    CombatPopupResult {
        target_id,
        text: CombatPopupText::Recovery(value),
        skillchain: false,
        battle: meta(PLAYER, target_id, 7),
    }
}

#[test]
fn log_draws_no_popup_of_any_kind_and_both_and_screen_draw_them() {
    let results = [damage(PLAYER, 5), miss(PLAYER), recovery(PLAYER, 54)];
    for result in results {
        assert!(
            !DamageDisplayPolicy::from_mode(DamageDisplayMode::Log).allows_popup(&result.battle)
        );
        assert!(
            DamageDisplayPolicy::from_mode(DamageDisplayMode::Both).allows_popup(&result.battle)
        );
        assert!(
            DamageDisplayPolicy::from_mode(DamageDisplayMode::Screen).allows_popup(&result.battle)
        );
    }
}

#[test]
fn a_recovery_shows_on_another_player_character_and_is_blue_white() {
    let style = PopupStyle::of(&recovery(OTHER, 33), Some(PLAYER));
    assert_eq!(style, PopupStyle::Recovery);
    let (top, bottom) = style.fill();
    let (top, bottom) = (top.to_srgba(), bottom.to_srgba());
    assert!(bottom.blue > bottom.red && top.blue >= top.red);
}

fn popup_app(with_popups: bool) -> App {
    popup_app_with(|group| {
        if with_popups {
            group
        } else {
            group.disable::<CombatPopupPlugin>()
        }
    })
}

fn popup_app_with(
    configure: impl FnOnce(bevy::app::PluginGroupBuilder) -> bevy::app::PluginGroupBuilder,
) -> App {
    bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
    let mut app = App::new();
    app.set_error_handler(bevy::ecs::error::ignore);
    app.init_resource::<Time>()
        .init_resource::<Assets<Image>>()
        .init_resource::<SceneState>()
        .init_resource::<EventLog>()
        .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
        .add_plugins(kuluu_render_effects::scheduler_runtime::SchedulerPlugins);
    app.add_plugins(configure(CombatPresentationPlugins.build()));
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = Some(PLAYER);
    app.world_mut().spawn((
        Transform::default(),
        WorldEntity {
            id: HARE,
            act_index: 61,
            kind: kuluu_snapshot::EntityKind::Mob,
        },
    ));
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::CombatPopups {
            actor_id: PLAYER,
            action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
            results: vec![damage(HARE, 42)],
        });
    app.update();
    app
}

fn advance(app: &mut App, secs: f32) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(secs));
    app.update();
}

fn popups(app: &mut App) -> Vec<CombatPopup> {
    let mut q = app.world_mut().query::<&CombatPopup>();
    q.iter(app.world()).copied().collect()
}

#[test]
fn a_popup_spawns_over_its_target_and_is_gone_after_its_lifetime() {
    let mut app = popup_app(true);
    assert!(popups(&mut app).is_empty(), "waits for the hit");
    advance(&mut app, CALLBACK_FALLBACK_SECS + 0.05);
    let live = popups(&mut app);
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].target_id, HARE);
    assert_eq!(live[0].style, PopupStyle::OtherDamage);
    let mut quads = app.world_mut().query::<(&FinalPassQuad, &PopupExtent)>();
    let (quad, extent) = quads.single(app.world()).unwrap();
    let texture = quad.texture.clone();
    assert!(
        extent.height_em > 1.2 && extent.width_em > 1.0,
        "a padded line box around two numerals: {extent:?}"
    );
    assert!(app.world().resource::<Assets<Image>>().contains(&texture));
    for _ in 0..8 {
        advance(&mut app, 0.1);
    }
    assert!(popups(&mut app).is_empty());
}

#[test]
fn log_mode_spawns_no_popup_and_removing_the_plugin_leaves_the_log_alone() {
    let mut app = popup_app(true);
    *app.world_mut().resource_mut::<DamageDisplayPolicy>() =
        DamageDisplayPolicy::from_mode(DamageDisplayMode::Log);
    advance(&mut app, CALLBACK_FALLBACK_SECS + 0.05);
    assert!(popups(&mut app).is_empty(), "Log draws no popups");
    assert!(
        app.world().resource::<PendingCombatPopups>().is_empty(),
        "the result is consumed, not kept for a later mode"
    );
    let mut without = popup_app(false);
    advance(&mut without, CALLBACK_FALLBACK_SECS + 0.05);
    assert!(popups(&mut without).is_empty());
}

#[test]
fn chat_filters_hide_a_popup_and_omitting_the_policy_plugin_keeps_both_unfiltered() {
    // Own hit row (B6) ON hides the player's own damage popup.
    let mut filtered = popup_app(true);
    filtered.insert_resource(ChatFilterPolicy {
        words: Some([1 << 6, 0]),
    });
    advance(&mut filtered, CALLBACK_FALLBACK_SECS + 0.05);
    assert!(popups(&mut filtered).is_empty());

    // With the policy plugin omitted, the result falls back to Both and no
    // Chat Filters gate applies.
    let mut without_policy = popup_app_with(|group| group.disable::<DamageDisplayPolicyPlugin>());
    without_policy.insert_resource(ChatFilterPolicy {
        words: Some([1 << 6, 0]),
    });
    advance(&mut without_policy, CALLBACK_FALLBACK_SECS + 0.05);
    assert_eq!(popups(&mut without_policy).len(), 1);
}

#[test]
fn a_disconnect_clears_live_and_pending_popups() {
    let mut app = popup_app(true);
    advance(&mut app, CALLBACK_FALLBACK_SECS + 0.05);
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::CombatPopups {
            actor_id: PLAYER,
            action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
            results: vec![damage(HARE, 41)],
        });
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::Disconnected {
            reason: "test".into(),
        });
    app.update();
    app.update();
    assert!(popups(&mut app).is_empty());
    assert!(app.world().resource::<PendingCombatPopups>().is_empty());
}

#[test]
fn overlapping_popups_on_one_actor_coexist() {
    let mut app = popup_app(true);
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::CombatPopups {
            actor_id: PLAYER,
            action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
            results: vec![damage(HARE, 591)],
        });
    app.update();
    advance(&mut app, CALLBACK_FALLBACK_SECS + 0.05);
    let mut values: Vec<u32> = popups(&mut app).iter().map(|p| p.target_id).collect();
    values.dedup();
    assert_eq!(popups(&mut app).len(), 2);
    assert_eq!(values, vec![HARE]);
}

#[test]
fn a_zone_change_removes_live_and_pending_popups() {
    let mut app = popup_app(true);
    advance(&mut app, CALLBACK_FALLBACK_SECS + 0.05);
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::CombatPopups {
            actor_id: PLAYER,
            action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
            results: vec![damage(HARE, 41)],
        });
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::ZoneChanged {
            from: Some(100),
            to: 101,
        });
    app.update();
    app.update();
    assert!(popups(&mut app).is_empty());
    assert!(app.world().resource::<PendingCombatPopups>().is_empty());
}

#[test]
fn a_popup_leaves_with_its_actor() {
    let mut app = popup_app(true);
    advance(&mut app, CALLBACK_FALLBACK_SECS + 0.05);
    assert_eq!(popups(&mut app).len(), 1);
    let mut actors = app
        .world_mut()
        .query_filtered::<Entity, With<WorldEntity>>();
    let hare = actors.single(app.world()).unwrap();
    app.world_mut().despawn(hare);
    app.update();
    app.update();
    assert!(popups(&mut app).is_empty());
}

// Composition: disabling the popup plugin removes only the popups; the skillchain effect in
// the same group and the shared event log keep working.
#[test]
fn omitting_the_popup_plugin_removes_only_popups() {
    let mut app = popup_app(false);
    advance(&mut app, CALLBACK_FALLBACK_SECS + 0.05);
    assert!(popups(&mut app).is_empty());
    assert!(app.world().get_resource::<PendingCombatPopups>().is_none());
    assert!(app
        .world()
        .get_resource::<kuluu_render_effects::scheduler_runtime::additional_effect::PendingAdditionalEffects>()
        .is_some());
    assert_eq!(app.world().resource::<EventLog>().pushed_total, 1);

    let mut with = popup_app(true);
    assert!(with
        .world()
        .get_resource::<kuluu_render_effects::scheduler_runtime::additional_effect::PendingAdditionalEffects>()
        .is_some());
    advance(&mut with, CALLBACK_FALLBACK_SECS + 0.05);
    assert_eq!(popups(&mut with).len(), 1);
}

fn popup_raster(text: &str) -> raster::PopupRaster {
    let face = CombatPopupFont::default();
    let style = PopupStyle::OtherDamage;
    raster::raster_popup(
        &face.0,
        text,
        style.fill(),
        OUTLINE_COLOR,
        OUTLINE.pt() / style.size().pt(),
    )
}

#[test]
fn the_fill_runs_from_the_top_colour_to_the_bottom_colour_without_a_step() {
    let fill = PopupStyle::OtherDamage.fill();
    let top = fill.0.to_srgba().green;
    let bottom = fill.1.to_srgba().green;
    assert!((raster::fill_at(fill, 0.0).to_srgba().green - top).abs() < 1e-5);
    assert!((raster::fill_at(fill, 1.0).to_srgba().green - bottom).abs() < 1e-5);
    let greens: Vec<f32> = (0..=40)
        .map(|i| raster::fill_at(fill, i as f32 / 40.0).to_srgba().green)
        .collect();
    assert!(greens.windows(2).all(|w| w[1] <= w[0]), "{greens:?}");
    // Across the glyphs the fill changes in many small steps, not one jump.
    let largest = greens
        .windows(2)
        .map(|w| w[0] - w[1])
        .fold(0.0f32, f32::max);
    assert!(largest < (top - bottom) / 8.0, "{largest}");
}

#[test]
fn the_popup_raster_is_premultiplied_and_outlined() {
    let raster = popup_raster("43");
    let image = &raster.image;
    let width = image.width() as usize;
    let data = image.data.as_ref().unwrap();
    let texels = &data[..width * image.height() as usize * 4];
    let mut filled = 0;
    let mut dark = 0;
    for px in texels.as_chunks::<4>().0 {
        for c in &px[..3] {
            assert!(
                raster::unpremultiply(*c, px[3]) <= 1.0 + 1e-2,
                "no texel outshines its coverage"
            );
        }
        if px[3] == 255 {
            if px[1] > 150 {
                filled += 1;
            } else if px[1] < 20 {
                dark += 1;
            }
        }
    }
    assert!(filled > 200, "{filled}");
    assert!(dark > 200, "the outline rings the fill: {dark}");
    // Corners hold empty padding around the outline.
    assert_eq!(texels[3], 0);
}

#[test]
fn a_popup_numeral_is_a_cap_height_of_its_font_size() {
    let raster = popup_raster("4");
    let image = &raster.image;
    let width = image.width() as usize;
    let data = image.data.as_ref().unwrap();
    let rows: Vec<usize> = (0..image.height() as usize)
        .filter(|y| {
            data[y * width * 4..(y + 1) * width * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[3] == 255 && px[1] > 150)
        })
        .collect();
    let fill_em = (rows[rows.len() - 1] - rows[0] + 1) as f32 / raster::EM_PX;
    // The face's numerals stand about 0.73 em, as the same face's UI text drew them.
    assert!((0.68..0.78).contains(&fill_em), "{fill_em}");
}

#[test]
fn a_settled_number_rests_half_a_yalm_under_the_anchor() {
    let settled = popup_rise(PopupStyle::OtherDamage, 12.0);
    assert!((settled + 0.51).abs() < 0.01, "{settled}");
}

#[test]
fn numerals_are_about_as_wide_as_they_are_tall() {
    assert!((1.2..=1.4).contains(&PopupStyle::OtherDamage.stretch()));
}

#[test]
fn popups_size_like_the_name_over_their_target() {
    use NameplateLettering::*;
    assert_eq!(name_depth_scale(Owned, 3.0), Some(1.0));
    assert_eq!(name_depth_scale(Owned, 30.0), scale_for_view_depth(30.0));
    assert_eq!(
        name_depth_scale(Legible, 30.0),
        legibility_scale_for_view_depth(30.0)
    );
    assert_eq!(name_depth_scale(ShapeGroup, 0.5), None);
}

#[test]
fn a_popup_draws_in_the_name_pass_behind_the_name_at_its_depth() {
    let mut app = popup_app(true);
    app.world_mut().spawn((
        OperatorCamera,
        Transform::from_xyz(0.0, 2.6, 4.0).looking_at(Vec3::new(0.0, 0.5, -10.0), Vec3::Y),
        Projection::Perspective(PerspectiveProjection {
            fov: 1.0,
            ..default()
        }),
    ));
    let mut actors = app
        .world_mut()
        .query_filtered::<Entity, With<WorldEntity>>();
    let hare = actors.single(app.world()).unwrap();
    app.world_mut().entity_mut(hare).insert((
        Transform::from_xyz(1.0, 0.0, -8.0),
        kuluu_render_actors::scene::NameplateLocator {
            offset: Some(Vec3::Y * 1.7),
            root_attached: false,
            anchor_joint: None,
            plate_reference: None,
            model_scale: 1.0,
            seat_shift: Vec3::ZERO,
            name_rise: kuluu_render_core::nameplate_locator::MOUNTED_ANCHOR_RISE,
        },
    ));
    // The release frame also places the new popup.
    advance(&mut app, CALLBACK_FALLBACK_SECS + 0.05);
    let mut q = app
        .world_mut()
        .query_filtered::<(&FinalPassQuad, &Transform, &Visibility), With<CombatPopup>>();
    let (quad, placed, vis) = q.single(app.world()).unwrap();
    let (quad, placed, vis) = (quad.clone(), *placed, *vis);
    assert_eq!(vis, Visibility::Visible);
    assert!(quad.alpha > 0.0);
    assert!(quad.sort_behind >= SORT_BEHIND_NAME);
    let mut cams = app
        .world_mut()
        .query_filtered::<&Transform, With<OperatorCamera>>();
    let cam = *cams.single(app.world()).unwrap();
    assert_eq!(placed.rotation, cam.rotation, "faces the camera");
    // Sorted no nearer than the name anchor, so the name blends over it.
    let anchor = Vec3::new(1.0, 1.7, -8.0);
    let forward = Vec3::from(cam.forward());
    let sort_depth = (placed.translation - cam.translation).dot(forward) + quad.sort_behind;
    let anchor_depth = (anchor - cam.translation).dot(forward);
    assert!(sort_depth > anchor_depth, "{sort_depth} vs {anchor_depth}");
    // Drawn in front of the actor, so its own head does not hide the number.
    let quad_depth = (placed.translation - cam.translation).dot(forward);
    assert!(
        quad_depth < anchor_depth - 0.5 * POPUP_VIEW_LEAD,
        "{quad_depth} vs {anchor_depth}"
    );
}

#[test]
fn a_popup_leads_along_the_view_axis_and_keeps_its_size_on_screen() {
    let eye = Vec3::new(1.0, 3.0, 4.0);
    let forward = Vec3::new(0.0, -0.3, -1.0).normalize();
    let center = Vec3::new(-2.0, 1.2, -6.0);
    let (led, size) = lead_along_view(eye, forward, center);
    let depth = (center - eye).dot(forward);
    assert!(led.abs_diff_eq(center - forward * POPUP_VIEW_LEAD, 1e-5));
    assert!((size - (depth - POPUP_VIEW_LEAD) / depth).abs() < 1e-6);
    // Near the eye it stops at half the depth.
    let near = eye + forward;
    assert_eq!(lead_along_view(eye, forward, near).1, 0.5);
}

/// Pixels per unit of view offset over view depth, on a 720-line frame at the recorded focal.
const RECORD_FOCAL_PX: f32 = 656.0;
/// Half of the 720 lines.
const RECORD_CENTRE_ROW: f32 = 360.0;

#[test]
fn the_settled_number_reproduces_the_recorded_reference_heights() {
    // docs/combat-counter-popup-paired-survey-1bba-w7-20261228.json, rest_height: camera pitch
    // 0.359. Per pose: view depth of the name anchor, its pixels above the screen centre, the
    // row of the mob's feet, and the reference number centre above the feet.
    let pitch = 0.359_f32;
    let forward = Vec3::new(0.0, -pitch.sin(), -pitch.cos());
    let up = Vec3::new(0.0, pitch.cos(), -pitch.sin());
    let eye = Vec3::new(0.0, 2.866, 0.0);
    for (depth, anchor_px, feet_row, reference_px) in [
        (9.0_f32, 33.5_f32, 424.5_f32, 62.5_f32),
        (16.8, 67.4, 345.0, 38.0),
    ] {
        let anchor = eye + forward * depth + up * (anchor_px * depth / RECORD_FOCAL_PX);
        let world = anchor + Vec3::Y * popup_rise(PopupStyle::OtherDamage, 12.0);
        let (led, _) = lead_along_view(eye, forward, world);
        let above_centre = RECORD_FOCAL_PX * (led - eye).dot(up) / (led - eye).dot(forward);
        let above_feet = feet_row - (RECORD_CENTRE_ROW - above_centre);
        assert!(
            (above_feet - reference_px).abs() <= 3.0,
            "depth {depth}: {above_feet} px vs {reference_px}"
        );
    }
}

#[test]
fn the_view_lead_reproduces_the_recorded_sideways_offsets() {
    // docs/combat-popup-observations.md, "Horizontal offset of the number from the name":
    // (lateral yalms, view depth, number centre minus name centre in pixels).
    for (lateral, depth, reference_px) in [
        (6.0_f32, 9.439_f32, 48.5_f32),
        (-3.0, 9.353, -22.0),
        (5.0, 15.145, 15.5),
        (-6.0, 15.0, -15.5),
        (10.0, 20.09, 16.0),
    ] {
        let point = Vec3::new(lateral, 0.0, -depth);
        let (led, _) = lead_along_view(Vec3::ZERO, Vec3::NEG_Z, point);
        let px = RECORD_FOCAL_PX * (led.x / -led.z - lateral / depth);
        assert!(
            (px - reference_px).abs() <= 3.5,
            "lateral {lateral} depth {depth}: {px} px vs {reference_px}"
        );
    }
}

#[test]
fn a_recovery_rests_lower_than_damage() {
    for damage in [PopupStyle::OtherDamage, PopupStyle::SelfDamage] {
        assert_eq!(damage.drop(), NUMBER_DROP);
        let gap = popup_rise(damage, 12.0) - popup_rise(PopupStyle::Recovery, 12.0);
        assert!((gap - RECOVERY_EXTRA_DROP).abs() < 1e-5, "{gap}");
    }
    assert_eq!(PopupStyle::Miss.drop(), MISS_DROP);
}

#[test]
fn numbers_scale_their_bounce_and_a_miss_does_not() {
    let styles = [
        (PopupStyle::OtherDamage, NUMBER_BOUNCE, NUMBER_BOUNCE_SCALE),
        (PopupStyle::SelfDamage, NUMBER_BOUNCE, NUMBER_BOUNCE_SCALE),
        (PopupStyle::Recovery, NUMBER_BOUNCE, NUMBER_BOUNCE_SCALE),
        (PopupStyle::Miss, MISS_BOUNCE, 1.0),
    ];
    for (style, keys, scale) in styles {
        for (frame, key) in keys.iter().enumerate() {
            let bounce = popup_rise(style, frame as f32) + style.drop();
            assert!(
                (bounce - key * scale).abs() < 1e-5,
                "{style:?} frame {frame}: {bounce}"
            );
        }
    }
}

/// Message 187: a drain spell takes HP from its target.
const DRAIN_MESSAGE: u16 = 187;

fn drain(source_id: u32, target_id: u32) -> CombatPopupResult {
    CombatPopupResult {
        battle: meta(source_id, target_id, DRAIN_MESSAGE),
        ..recovery(target_id, 33)
    }
}

/// The fill, the echo and the settled height a popup of `result` takes for [`PLAYER`].
fn look(result: CombatPopupResult) -> (PopupStyle, (Color, Color), Option<Color>, f32) {
    let style = PopupStyle::of(&result, Some(PLAYER));
    (style, style.fill(), style.echo(), popup_rise(style, 12.0))
}

const SETTLED_BOUNCE: f32 = NUMBER_BOUNCE[10] * NUMBER_BOUNCE_SCALE;

/// Where a damage number settles.
fn damage_height() -> f32 {
    popup_rise(PopupStyle::OtherDamage, 12.0)
}

#[test]
fn the_players_drain_on_a_mob_is_dark_blue_with_a_red_echo_at_damage_height() {
    assert_eq!(
        look(drain(PLAYER, HARE)),
        (
            PopupStyle::OwnDrain,
            OWN_RECOVERY_FILL,
            Some(DAMAGE_ECHO),
            damage_height()
        )
    );
}

#[test]
fn another_actors_drain_is_light_blue_with_a_red_echo_at_damage_height() {
    for target in [HARE, PLAYER] {
        assert_eq!(
            look(drain(OTHER, target)),
            (
                PopupStyle::Drain,
                RECOVERY_FILL,
                Some(DAMAGE_ECHO),
                damage_height()
            ),
            "target {target}"
        );
    }
}

/// The ends are the ones sampled from a Cure on the player.
#[test]
fn a_cure_on_the_player_keeps_the_sampled_fill_a_blue_echo_and_the_lower_height() {
    let (style, fill, echo, height) = look(recovery(PLAYER, 54));
    assert_eq!(style, PopupStyle::OwnRecovery);
    assert_eq!(
        fill,
        (Color::srgb_u8(190, 253, 253), Color::srgb_u8(154, 230, 253))
    );
    assert_eq!(echo, Some(RECOVERY_ECHO));
    assert!((damage_height() - height - RECOVERY_EXTRA_DROP).abs() < 1e-5);
}

#[test]
fn a_cure_on_another_actor_is_light_blue_with_a_blue_echo_and_the_lower_height() {
    let (style, fill, echo, height) = look(recovery(OTHER, 54));
    assert_eq!(style, PopupStyle::Recovery);
    assert_eq!(fill, RECOVERY_FILL);
    assert_eq!(echo, Some(RECOVERY_ECHO));
    assert!((damage_height() - height - RECOVERY_EXTRA_DROP).abs() < 1e-5);
}

#[test]
fn plain_damage_keeps_its_fill_echo_and_height_whoever_deals_it() {
    for source in [PLAYER, OTHER] {
        for (target, style, fill) in [
            (HARE, PopupStyle::OtherDamage, OTHER_DAMAGE_FILL),
            (PLAYER, PopupStyle::SelfDamage, SELF_DAMAGE_FILL),
        ] {
            let result = CombatPopupResult {
                battle: meta(source, target, 1),
                ..damage(target, 9)
            };
            assert_eq!(
                look(result),
                (
                    style,
                    fill,
                    Some(DAMAGE_ECHO),
                    -NUMBER_DROP + SETTLED_BOUNCE
                ),
                "source {source} target {target}"
            );
        }
    }
}

#[test]
fn recovery_and_damage_have_echoes_and_a_miss_has_none() {
    let recovery = PopupStyle::Recovery.echo().unwrap();
    let damage = PopupStyle::OtherDamage.echo().unwrap();
    assert_eq!(PopupStyle::SelfDamage.echo(), Some(damage));
    assert_eq!(PopupStyle::Miss.echo(), None);
    let blue = recovery.to_srgba();
    assert!(blue.blue > blue.red && blue.blue > blue.green);
    let red = damage.to_srgba();
    assert!(red.red > red.green && red.red > red.blue);
}

/// What an echo of `style` leaves on `behind` at `frame`, in stored bytes.
fn echoed(style: PopupStyle, frame: f32, behind: [u8; 3]) -> [f32; 3] {
    let color = style.echo().unwrap().to_srgba().to_u8_array_no_alpha();
    std::array::from_fn(|c| {
        (f32::from(behind[c]) + f32::from(color[c]) * echo_alpha(frame)).min(255.0)
    })
}

fn assert_near(got: [f32; 3], reference: [u8; 3], what: &str) {
    let near = |(got, reference): (&f32, &u8)| (got - f32::from(*reference)).abs() <= 30.0;
    assert!(
        got.iter().zip(&reference).all(near),
        "{what}: {got:?}, not {reference:?}"
    );
}

/// Single reference pixels, each at some moment of the fade that its capture did not record.
#[test]
fn an_added_echo_reaches_the_recorded_reference_pixels() {
    for (style, frame, behind, reference) in [
        (PopupStyle::OtherDamage, 4.0, [43, 48, 44], [170, 80, 72]),
        (PopupStyle::Recovery, 3.0, [82, 98, 66], [103, 149, 255]),
        (PopupStyle::Recovery, 3.5, [208, 144, 110], [212, 184, 255]),
        (PopupStyle::Recovery, 4.0, [22, 22, 24], [38, 50, 145]),
        (PopupStyle::Recovery, 4.0, [16, 14, 18], [37, 64, 147]),
    ] {
        assert_near(
            echoed(style, frame, behind),
            reference,
            &format!("{style:?} over {behind:?}"),
        );
    }
}

/// Stroke interiors of one reference Cure over a near-black ceiling, one capture frame apart. The
/// number hides its echo in the frame left out.
#[test]
fn a_recovery_echo_follows_the_reference_fade_over_a_dark_ceiling() {
    for (frame, reference) in [
        (0.0, [36, 41, 84]),
        (1.0, [40, 50, 179]),
        (3.0, [43, 73, 233]),
        (4.0, [39, 48, 146]),
        (5.0, [34, 41, 117]),
    ] {
        assert_near(
            echoed(PopupStyle::Recovery, frame, [16, 15, 18]),
            reference,
            &format!("frame {frame}"),
        );
    }
}

#[test]
fn an_echo_is_opaque_at_the_top_of_the_bounce_and_gone_at_the_end() {
    assert_eq!(echo_alpha(2.0), 1.0);
    assert!(echo_alpha(6.0) < 0.3);
    assert_eq!(echo_alpha(ECHO_LIFE_FRAMES), 0.0);
}

#[test]
fn an_echo_stands_where_the_number_stood_the_lag_before() {
    for style in [PopupStyle::OtherDamage, PopupStyle::Recovery] {
        for frame in [2.0, 5.5, 10.0] {
            assert_eq!(
                echo_rise(style, frame),
                Some(popup_rise(style, frame - ECHO_LAG_FRAMES)),
                "{style:?} frame {frame}"
            );
        }
    }
    assert_eq!(echo_rise(PopupStyle::Miss, 2.0), None);
}

#[test]
fn an_echo_is_hidden_while_the_number_holds_still() {
    for style in [PopupStyle::OtherDamage, PopupStyle::Recovery] {
        assert_eq!(echo_rise(style, 0.0), None, "not yet moved");
        let settled = NUMBER_BOUNCE.len() as f32 - 1.0 + ECHO_LAG_FRAMES;
        assert_eq!(echo_rise(style, settled), None);
        assert_eq!(echo_rise(style, 20.0), None);
    }
}

/// A camera and a name anchor over the hare, so that popups have a place on screen.
fn add_view(app: &mut App) {
    app.world_mut().spawn((
        OperatorCamera,
        Transform::from_xyz(0.0, 2.6, 4.0).looking_at(Vec3::new(0.0, 0.5, -10.0), Vec3::Y),
        Projection::Perspective(PerspectiveProjection {
            fov: 1.0,
            ..default()
        }),
    ));
    let mut actors = app
        .world_mut()
        .query_filtered::<Entity, With<WorldEntity>>();
    let hare = actors.single(app.world()).unwrap();
    app.world_mut().entity_mut(hare).insert((
        Transform::from_xyz(1.0, 0.0, -8.0),
        kuluu_render_actors::scene::NameplateLocator {
            offset: Some(Vec3::Y * 1.7),
            root_attached: false,
            anchor_joint: None,
            plate_reference: None,
            model_scale: 1.0,
            seat_shift: Vec3::ZERO,
            name_rise: kuluu_render_core::nameplate_locator::MOUNTED_ANCHOR_RISE,
        },
    ));
}

/// Lays every popup out again at `frame` without letting time pass.
fn lay_out_at(app: &mut App, frame: f32) {
    let mut q = app.world_mut().query::<&mut CombatPopup>();
    for mut popup in q.iter_mut(app.world_mut()) {
        popup.age = frame / FRAME_RATE;
    }
    advance(app, 0.0);
}

fn echo_count(app: &mut App) -> usize {
    let mut q = app.world_mut().query::<&PopupEcho>();
    q.iter(app.world()).count()
}

#[test]
fn each_number_spawns_one_echo_and_a_miss_spawns_none() {
    let mut app = popup_app(true);
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::CombatPopups {
            actor_id: PLAYER,
            action_kind: ffxi_proto::melee::CATEGORY_SKILL_FINISH,
            results: vec![miss(HARE), recovery(HARE, 54)],
        });
    app.update();
    advance(&mut app, ACTION_CALLBACK_FALLBACK_SECS + 0.05);
    let live = popups(&mut app);
    assert_eq!(live.len(), 3, "{live:?}");
    assert_eq!(echo_count(&mut app), 2);
    let mut echoes = app.world_mut().query::<&PopupEcho>();
    let owners: Vec<Entity> = echoes.iter(app.world()).map(|e| e.popup).collect();
    for owner in owners {
        let popup = app.world().get::<CombatPopup>(owner).unwrap();
        assert_ne!(popup.style, PopupStyle::Miss);
    }
}

#[test]
fn a_moving_echo_draws_behind_its_number_and_hides_once_settled() {
    let mut app = popup_app(true);
    add_view(&mut app);
    advance(&mut app, CALLBACK_FALLBACK_SECS + 0.05);

    // Frame 2 of the bounce: the number has risen since frame 1.
    lay_out_at(&mut app, 2.0);
    let mut fills = app
        .world_mut()
        .query_filtered::<(&FinalPassQuad, &Transform), With<CombatPopup>>();
    let (fill, placed) = fills.single(app.world()).unwrap();
    let (fill, placed) = (fill.clone(), *placed);
    let mut echoes = app
        .world_mut()
        .query_filtered::<(&FinalPassQuad, &Transform, &Visibility), With<PopupEcho>>();
    let (echo, trail, vis) = echoes.single(app.world()).unwrap();
    assert_eq!(*vis, Visibility::Visible);
    assert!(echo.additive && !fill.additive);
    assert!(echo.alpha > 0.0 && echo.alpha <= fill.alpha);
    assert!(trail.translation.y < placed.translation.y, "lags below");
    let mut cams = app
        .world_mut()
        .query_filtered::<&Transform, With<OperatorCamera>>();
    let cam = *cams.single(app.world()).unwrap();
    let forward = Vec3::from(cam.forward());
    let sort_depth = |t: &Transform, q: &FinalPassQuad| {
        (t.translation - cam.translation).dot(forward) + q.sort_behind
    };
    let mut echoes = app
        .world_mut()
        .query_filtered::<(&FinalPassQuad, &Transform), With<PopupEcho>>();
    let (echo, trail) = echoes.single(app.world()).unwrap();
    assert!(
        sort_depth(trail, echo) > sort_depth(&placed, &fill),
        "the farther quad draws first, so the number blends over its echo"
    );

    lay_out_at(&mut app, 12.0);
    let mut echoes = app
        .world_mut()
        .query_filtered::<&Visibility, With<PopupEcho>>();
    assert_eq!(*echoes.single(app.world()).unwrap(), Visibility::Hidden);
}

#[test]
fn an_echo_leaves_with_its_popup() {
    let mut app = popup_app(true);
    advance(&mut app, CALLBACK_FALLBACK_SECS + 0.05);
    assert_eq!(echo_count(&mut app), 1);
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::Disconnected {
            reason: "test".into(),
        });
    app.update();
    app.update();
    assert_eq!(echo_count(&mut app), 0);
}

#[test]
fn a_swingless_round_shows_its_main_hits_at_once_and_no_follower() {
    let added = follower(HARE, 1, 163, BattleResultSlot::AdditionalEffect);
    let mut pending = PendingCombatPopups::default();
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_DANCE_FINISH,
        &[miss(HARE)],
        0.0,
    );
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
        &[damage(HARE, 37), added, damage(HARE, 41)],
        0.0,
    );
    let mut out = Vec::new();
    pending.flush_swings(PLAYER, &mut out);
    assert_eq!(out, vec![damage(HARE, 37), damage(HARE, 41)]);
    out.clear();
    pending.hit(PLAYER, 0.0, &mut out);
    assert_eq!(out, vec![miss(HARE)], "the finish keeps its own callback");
    assert!(pending.is_empty());
}
