//! A melee result while the attacker runs a weapon skill, dance or rune finish draws no swing:
//! the voice routine runs alone and the round's results are due at once.

use super::caster_link_tests::{end, record, scheduler};
use super::*;
use kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test;
use kuluu_render_actors::routine_timeline::ActiveScheduler;
use kuluu_render_core::snapshot::EventLog;

const ATTACKER: u32 = 1;
const STANDING_PICK: u8 = 0x24;

fn routine_table(routines: Vec<Scheduler>) -> HashMap<ffxi_dat::datid::DatId, Scheduler> {
    routines
        .into_iter()
        .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
        .collect()
}

fn swing_app() -> App {
    let mut app = App::new();
    app.init_resource::<EventLog>()
        .init_resource::<Time>()
        .init_resource::<ActionDatRoot>()
        .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
        .init_resource::<kuluu_render_actors::melee_swing::MeleeTravel>()
        .init_resource::<kuluu_render_actors::combat_stance::EntityMotion>()
        .init_resource::<follow_up_swing::FollowUpSwings>()
        .init_resource::<SwinglessRounds>()
        .add_systems(Update, dispatch_melee_action_started);
    app
}

/// A tracked attacker with its voice and swing routines, running `finish` if given.
fn spawn_attacker(app: &mut App, finish: Option<ActiveScheduler>) -> Entity {
    let attacker = app.world_mut().spawn_empty().id();
    if let Some(finish) = finish {
        app.world_mut()
            .entity_mut(attacker)
            .insert(ActiveSchedulers::one(finish));
    }
    app.world_mut().spawn((
        ChildOf(attacker),
        render_actor_with_routines_for_test(
            ATTACKER,
            routine_table(vec![
                scheduler(
                    *b"atk0",
                    vec![
                        record(StageKind::SoundOnCaster, 0x53, *b"vatk", 0),
                        record(StageKind::Unknown, STANDING_PICK, [0; 4], 1),
                        end(),
                    ],
                ),
                scheduler(
                    *b"ati0",
                    vec![record(StageKind::Motion, 0x05, *b"at0?", 0), end()],
                ),
            ]),
        ),
    ));
    app.world_mut()
        .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
        .by_id
        .insert(ATTACKER, attacker);
    attacker
}

fn push_swing(app: &mut App) {
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(kuluu_snapshot::ViewerEvent::ActionStarted {
            actor_id: ATTACKER,
            action_id: 0,
            action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
            target_id: None,
            result: Some((0, 0)),
            animation: Some(0),
            outcome: None,
            first_value: Some(1),
            first_resolution: None,
        });
}

/// Whether one swing result, arriving while `finish` runs, armed a swing and whether its results
/// are due at once.
fn swing_during(finish: ActiveScheduler) -> (bool, bool) {
    let mut app = swing_app();
    let attacker = spawn_attacker(&mut app, Some(finish));
    push_swing(&mut app);
    app.update();
    let armed = app.world().get::<PendingHitReaction>(attacker).is_some();
    assert_eq!(
        app.world()
            .get::<ActiveSchedulers>(attacker)
            .map(|running| running.routines.len()),
        Some(2),
        "the voice routine starts either way"
    );
    let due = app
        .world()
        .resource::<SwinglessRounds>()
        .due(0.0)
        .any(|id| id == ATTACKER);
    (armed, due)
}

fn finish() -> ActiveScheduler {
    ActiveScheduler::from_scheduler(&scheduler(
        *b"main",
        vec![record(StageKind::Motion, 0x05, *b"b10?", 100), end()],
    ))
}

#[test]
fn a_swing_during_a_blocking_finish_plays_the_voice_alone() {
    assert_eq!(
        swing_during(finish().holding_busy_and_swings()),
        (false, true)
    );
}

/// The Violent Flourish finish shape: `main` waits 150 frames and calls a routine at frame 110 that
/// runs to frame 230.
fn flourish(elapsed_secs: f32) -> ActiveScheduler {
    let schedulers = [
        scheduler(
            *b"main",
            vec![
                record(StageKind::Motion, 0x05, *b"b10?", 50),
                record(StageKind::Motion, 0x05, *b"b12?", 60),
                record(StageKind::SubRoutine, 0x03, *b"proc", 40),
                end(),
            ],
        ),
        scheduler(
            *b"proc",
            vec![
                record(StageKind::Motion, 0x05, *b"b13?", 120),
                record(StageKind::Motion, 0x05, *b"b14?", 0),
                end(),
            ],
        ),
    ];
    let mut active =
        ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(&schedulers), b"main")
            .expect("main is in the lookup")
            .holding_busy_and_swings();
    active.elapsed = elapsed_secs;
    active
}

// Seconds from the finish to the melee result in the paired runs: the reference draws no swing at
// 1.64 and 2.46 and swings at 2.87.
#[test]
fn the_block_ends_with_the_waits_of_the_finish_itself() {
    assert_eq!(swing_during(flourish(1.64)), (false, true));
    assert_eq!(swing_during(flourish(2.46)), (false, true));
    let after = flourish(2.87);
    assert!(after.holds_actor_busy(), "the called routine still runs");
    assert_eq!(swing_during(after), (true, false));
}

// A job ability, spell or item finish holds the actor busy without blocking its swing.
#[test]
fn a_swing_during_another_finish_plays() {
    assert_eq!(swing_during(finish().holding_busy()), (true, false));
}

#[test]
fn only_weapon_skill_dance_and_rune_finishes_block_the_swing() {
    for category in 0..16 {
        assert_eq!(
            finish_blocks_swings(category),
            matches!(category, 3 | 14 | 15),
            "category {category}"
        );
    }
}

/// Whether the own first swing armed a swing, left a running routine, and was dropped, with the
/// player's 0x037 status at `status` on the frame before the swing arrives.
fn own_swing_at(status: u8) -> (bool, bool, bool) {
    use kuluu_render_actors::self_battle_status::{update_self_battle_status, SelfBattleStatus};
    use kuluu_render_core::snapshot::SceneState;

    let mut app = swing_app();
    app.init_resource::<SceneState>()
        .init_resource::<SelfBattleStatus>()
        .add_systems(
            Update,
            update_self_battle_status.after(dispatch_melee_action_started),
        );
    let attacker = spawn_attacker(&mut app, None);
    let snap = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
    snap.self_char_id = Some(ATTACKER);
    snap.self_server_status = status;
    app.update();
    push_swing(&mut app);
    app.update();
    let dropped = app
        .world()
        .resource::<SwinglessRounds>()
        .discarded(0.0)
        .any(|id| id == ATTACKER);
    (
        app.world().get::<PendingHitReaction>(attacker).is_some(),
        app.world().get::<ActiveSchedulers>(attacker).is_some(),
        dropped,
    )
}

#[test]
fn the_own_swing_before_the_draw_status_is_dropped_whole() {
    use ffxi_proto::decode::animation::{ATTACK, NONE};
    assert_eq!(own_swing_at(NONE), (false, false, true));
    assert_eq!(own_swing_at(ATTACK), (true, true, false));
}
