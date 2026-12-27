//! `/battlebgm` and the party claim.

use super::*;

/// Longer than the hold of every battle start.
const SETTLED_SECS: f32 = 1.0;

#[test]
fn self_only_battle_music_ignores_a_party_claim_and_keeps_the_own_engagement() {
    let mut app = App::new();
    app.init_resource::<kuluu_render_core::snapshot::SceneState>()
        .init_resource::<BgmPlaybackState>()
        .init_resource::<Time>()
        .insert_resource(BattleMusicSelfOnly(true))
        .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
            12.0,
        ))
        .add_systems(Update, derive_bgm_playback_state);
    app.world_mut()
        .resource_mut::<kuluu_render_core::snapshot::SceneState>()
        .snapshot = snapshot_with(mob_at(MATE_ID, 1.0), vec![mate(SELF_ID), mate(MATE_ID)]);
    let battle_after_lag = |app: &mut App| {
        app.update();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(SETTLED_SECS));
        app.update();
        app.world().resource::<BgmPlaybackState>().engaged_party
    };
    assert!(!battle_after_lag(&mut app));

    app.world_mut()
        .resource_mut::<kuluu_render_core::snapshot::SceneState>()
        .snapshot
        .current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
        target_id: 1,
        attack_issued: true,
    });
    assert!(battle_after_lag(&mut app));
}
