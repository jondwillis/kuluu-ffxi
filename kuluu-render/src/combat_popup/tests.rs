use super::*;
use std::time::Duration;

const PLAYER: u32 = 0x0000_0007;
const HARE: u32 = 0x0106_403D;

fn damage(target_id: u32, value: u32) -> CombatPopupResult {
    CombatPopupResult {
        target_id,
        text: CombatPopupText::Damage(value),
        skillchain: false,
    }
}

fn miss(target_id: u32) -> CombatPopupResult {
    CombatPopupResult {
        target_id,
        text: CombatPopupText::Miss,
        skillchain: false,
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
    assert!((rise(number, 1.5) - (0.031 - NUMBER_DROP)).abs() < 1e-4);
}

#[test]
fn damage_on_the_local_player_takes_the_red_style() {
    assert_eq!(
        PopupStyle::of(CombatPopupText::Damage(0), PLAYER, Some(PLAYER)),
        PopupStyle::SelfDamage
    );
    assert_eq!(
        PopupStyle::of(CombatPopupText::Damage(42), HARE, Some(PLAYER)),
        PopupStyle::OtherDamage
    );
    assert_eq!(
        PopupStyle::of(CombatPopupText::Miss, PLAYER, Some(PLAYER)),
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
    pending.hit(PLAYER, &mut out);
    assert_eq!(out, vec![damage(HARE, 42)]);
    pending.hit(PLAYER, &mut out);
    assert_eq!(out, vec![damage(HARE, 42), damage(HARE, 41)]);
    assert!(pending.is_empty());
    pending.hit(PLAYER, &mut out);
    assert_eq!(
        out.len(),
        2,
        "a callback with nothing pending shows nothing"
    );
}

#[test]
fn a_weapon_skill_shows_every_target_at_its_callback_and_its_chain_later() {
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
    pending.hit(PLAYER, &mut out);
    assert_eq!(out, vec![damage(HARE, 591), damage(PLAYER, 12)]);
    out.clear();
    pending.chain_effect(PLAYER, 2.0);
    pending.expire(2.5, &mut out);
    assert!(out.is_empty());
    pending.expire(2.0 + SKILLCHAIN_DELAY_SECS, &mut out);
    assert_eq!(out, vec![chain]);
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
    pending.hit(PLAYER, &mut out);
    assert_eq!(out, vec![damage(HARE, 200)]);

    pending.park(PLAYER, 3, &[damage(HARE, 46)], 10.0);
    out.clear();
    pending.expire(10.0 + ACTION_CALLBACK_FALLBACK_SECS, &mut out);
    assert_eq!(out, vec![damage(HARE, 46)], "an actor without a routine");
}

#[test]
fn a_ranged_finish_shows_at_its_impact_delay() {
    let mut pending = PendingCombatPopups::default();
    pending.park(
        PLAYER,
        ffxi_proto::melee::CATEGORY_RANGED_FINISH,
        &[damage(HARE, 70)],
        1.0,
    );
    let mut out = Vec::new();
    pending.expire(1.0 + RANGED_RELEASE_SECS - 0.01, &mut out);
    assert!(out.is_empty());
    pending.expire(1.0 + RANGED_RELEASE_SECS, &mut out);
    assert_eq!(out, vec![damage(HARE, 70)]);
}

#[test]
fn damage_on_another_player_shows_nothing_but_a_miss_still_shows() {
    const OTHER: u32 = 0x0000_0008;
    let pc = Some(kuluu_snapshot::EntityKind::Pc);
    let mob = Some(kuluu_snapshot::EntityKind::Mob);
    let me = Some(PLAYER);
    assert!(!shows_on_screen(damage(OTHER, 1), pc, me));
    assert!(shows_on_screen(miss(OTHER), pc, me));
    assert!(shows_on_screen(damage(PLAYER, 1), pc, me));
    assert!(shows_on_screen(damage(HARE, 43), mob, me));
    assert!(shows_on_screen(damage(HARE, 43), None, me), "kind unknown");
}

fn popup_app(with_popups: bool) -> App {
    bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
    let mut app = App::new();
    app.set_error_handler(bevy::ecs::error::ignore);
    app.init_resource::<Time>()
        .init_resource::<Assets<Font>>()
        .init_resource::<SceneState>()
        .init_resource::<EventLog>()
        .init_resource::<crate::scene::TrackedEntities>()
        .add_plugins(crate::scheduler_runtime::SchedulerRuntimePlugin);
    let group = CombatPresentationPlugins.build();
    let group = if with_popups {
        group
    } else {
        group.disable::<CombatPopupPlugin>()
    };
    app.add_plugins(group);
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
    let mut glyphs = app.world_mut().query::<(&PopupGlyph, &Text)>();
    let texts: Vec<String> = glyphs
        .iter(app.world())
        .map(|(_, text)| text.0.clone())
        .collect();
    assert_eq!(
        texts.len(),
        8 + FILL_BANDS,
        "eight outline copies, the in-flow fill and one copy per upper band"
    );
    assert!(texts.iter().all(|t| t == "42"));
    for _ in 0..8 {
        advance(&mut app, 0.1);
    }
    assert!(popups(&mut app).is_empty());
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
        .get_resource::<crate::scheduler_runtime::additional_effect::PendingAdditionalEffects>()
        .is_some());
    assert_eq!(app.world().resource::<EventLog>().pushed_total, 1);

    let mut with = popup_app(true);
    assert!(with
        .world()
        .get_resource::<crate::scheduler_runtime::additional_effect::PendingAdditionalEffects>()
        .is_some());
    advance(&mut with, CALLBACK_FALLBACK_SECS + 0.05);
    assert_eq!(popups(&mut with).len(), 1);
}

#[test]
fn the_fill_runs_from_the_top_colour_to_the_bottom_colour_without_a_step() {
    let fill = PopupStyle::OtherDamage.fill();
    let greens: Vec<f32> = (0..FILL_BANDS)
        .map(|band| band_color(fill, band).to_srgba().green)
        .collect();
    assert!(greens.windows(2).all(|w| w[1] <= w[0]), "{greens:?}");
    // Bands over the glyphs step evenly; bands in the empty line space hold the end colours.
    let glyph_bands: Vec<f32> = greens
        .iter()
        .copied()
        .filter(|g| *g < fill.0.to_srgba().green - 1e-5 && *g > fill.1.to_srgba().green + 1e-5)
        .collect();
    assert!(glyph_bands.len() >= 5, "{greens:?}");
    let step = glyph_bands[0] - glyph_bands[1];
    assert!(step > 0.0);
    assert!(glyph_bands
        .windows(2)
        .all(|w| (w[0] - w[1] - step).abs() < 1e-4));
    assert!((greens[0] - fill.0.to_srgba().green).abs() < 1e-5);
    assert!((greens[FILL_BANDS - 1] - fill.1.to_srgba().green).abs() < 1e-5);
}

#[test]
fn a_settled_number_rests_half_a_yalm_under_the_anchor() {
    let settled = popup_rise(PopupStyle::OtherDamage, 12.0);
    assert!((settled + 0.51).abs() < 0.01, "{settled}");
    assert!(POPUP_LIFT.pt() > 0.0);
}

#[test]
fn numerals_are_about_as_wide_as_they_are_tall() {
    assert!((1.2..=1.4).contains(&PopupStyle::OtherDamage.stretch()));
}

#[test]
fn popups_size_like_the_name_over_their_target() {
    use NameplateLettering::*;
    assert_eq!(name_depth_scale(Owned, 3.0, false), Some(1.0));
    assert_eq!(
        name_depth_scale(Owned, 30.0, false),
        scale_for_view_depth(30.0)
    );
    assert_eq!(name_depth_scale(Owned, 30.0, true), Some(1.0));
    assert_eq!(
        name_depth_scale(Legible, 30.0, false),
        legibility_scale_for_view_depth(30.0)
    );
    assert_eq!(name_depth_scale(ShapeGroup, 0.5, false), None);
}
