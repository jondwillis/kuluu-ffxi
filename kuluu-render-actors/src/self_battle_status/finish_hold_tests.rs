//! How long a spell finish holds the status of its caster and target, from the stage lists of
//! game 30261102_0 (docs/cure-finish-busy-hold-implement-2d89-w236-20261229.json).

use ffxi_dat::scheduler::{Scheduler, StageKind, TimedStage};
use ffxi_proto::decode::animation::{ATTACK, DEATH, HEALING, NONE, SIT};
use kuluu_render_core::frame_clock::ROUTINE_FPS;

use super::*;
use crate::routine_timeline::{ActiveSchedulers, RoutineLookup};

/// The frame rate of the paired runs.
const FRAME_SECS: f32 = 1.0 / 30.0;
/// How late a hold may end, in routine frames: the update that starts the stage, the one that sees
/// its end, and one for rounding, at 2 frames each.
const LATEST_FRAMES: f32 = 6.0;

fn record(kind: StageKind, raw_type: u8, id: &[u8; 4], delay: i16, duration: i16) -> TimedStage {
    let mut record = tests::stage(0, kind, raw_type, duration);
    record.stage.id = *id;
    record.stage.delay_frames = delay;
    record
}

fn routine(name: &[u8; 4], mut stages: Vec<TimedStage>) -> Scheduler {
    let mut end = record(StageKind::Unknown, 0, &[0; 4], 0, 0);
    end.stage.stage_words = 2;
    stages.push(end);
    Scheduler {
        name: *name,
        stages,
    }
}

/// `main` and `tgt0` of Cure (file 2801), `shwh` and `sswh` of the player skeletons, and `eis4` and
/// `wash` of ROM/0/0.DAT. Stages that neither wait, hold nor end a routine later are left out.
fn cure() -> Vec<Scheduler> {
    use StageKind::{
        AnimationLock, BlockingSubRoutine, EveryTargetBusyFor, Motion, MovementLock, Particle,
        SubRoutine, TargetBusyFor,
    };
    vec![
        routine(
            b"main",
            vec![
                record(EveryTargetBusyFor, 0x56, b"    ", 0, 30),
                record(BlockingSubRoutine, 0x3C, b"shwh", 2, 0),
                record(StageKind::TargetLoopLabel, 0x31, b"    ", 2, 0),
                record(SubRoutine, 0x03, b"tgt0", 3, 0),
                record(StageKind::TargetLoopNext, 0x32, b"    ", 193, 0),
            ],
        ),
        routine(
            b"shwh",
            vec![
                record(SubRoutine, 0x03, b"eis4", 1, 0),
                record(SubRoutine, 0x03, b"sswh", 0, 0),
                record(BlockingSubRoutine, 0x3B, b"wash", 0, 0),
            ],
        ),
        routine(
            b"eis4",
            vec![record(EveryTargetBusyFor, 0x56, b"    ", 110, 110)],
        ),
        routine(
            b"sswh",
            vec![
                record(Motion, 0x05, b"mw1?", 60, 60),
                record(Motion, 0x05, b"mw2?", 120, 60),
            ],
        ),
        routine(
            b"wash",
            vec![
                record(AnimationLock, 0x59, b"    ", 0, 60),
                record(EveryTargetBusyFor, 0x56, b"    ", 0, 60),
                record(MovementLock, 0x2E, b"    ", 60, 60),
            ],
        ),
        routine(
            b"tgt0",
            vec![
                record(TargetBusyFor, 0x20, b"    ", 119, 30),
                record(Particle, 0x02, b"gr00", 120, 120),
            ],
        ),
    ]
}

/// `main` of the Raise III effect (file 3296), which calls the get-up `stnd` on its target.
fn raise_iii() -> Vec<Scheduler> {
    vec![routine(
        b"main",
        vec![
            record(StageKind::TargetBusyFor, 0x20, b"    ", 64, 268),
            record(StageKind::SubRoutineOnTarget, 0x09, b"stnd", 256, 0),
        ],
    )]
}

/// A finish that the caster runs on one target, updated as the client updates it.
struct Finish {
    running: ActiveSchedulers,
    caster: Entity,
}

impl Finish {
    fn new(file: &[Scheduler], caster: Entity, target: Entity) -> Self {
        let lookup = RoutineLookup::new().with_dat(file);
        let finish = ActiveScheduler::task_graph(&lookup)
            .expect("main is in the file")
            .with_target(Some(target))
            .holding_busy_by_finish_stages();
        Self {
            running: ActiveSchedulers::one(finish),
            caster,
        }
    }

    fn update(&mut self) {
        let routine = &mut self.running.routines[0];
        routine.elapsed += FRAME_SECS;
        routine.tick_tasks(FRAME_SECS);
    }

    fn busy_count(&self, entity: Entity) -> usize {
        busy_count_for(entity, [(self.caster, &self.running)])
    }

    fn stage_busy_count(&self, entity: Entity) -> usize {
        let counts = stage_busy_counts([(self.caster, &self.running)]);
        counts.get(&entity).copied().unwrap_or(0)
    }

    fn plays(&self) -> bool {
        let routine = &self.running.routines[0];
        !routine.finished() || routine.current_frame() < routine.end_frame()
    }
}

/// Counts the seconds from the start of a routine until `done` returns true after an update.
fn seconds_until(finish: &mut Finish, mut done: impl FnMut(&Finish, f32) -> bool) -> f32 {
    let mut secs = 0.0;
    while !done(finish, secs) {
        finish.update();
        secs += FRAME_SECS;
        assert!(secs < BUSY_SAFETY_SECS, "the routine never let go");
    }
    secs
}

fn assert_routine_frame(secs: f32, frame: f32) {
    let error = secs * ROUTINE_FPS - frame;
    assert!(
        (0.0..=LATEST_FRAMES).contains(&error),
        "{secs} s is {} routine frames, not {frame}",
        secs * ROUTINE_FPS
    );
}

const CASTER: Entity = Entity::from_bits(1 << 32 | 1);
const OTHER: Entity = Entity::from_bits(1 << 32 | 2);

/// The hold is that of `eis4`: 110 routine frames from its start. The reference starts the pose
/// 1.90 s after `mw10`, whether the status arrived 0.4 s or 1.6 s after the finish.
#[test]
fn a_status_after_a_self_cure_applies_when_the_finish_lets_go() {
    for wire in [HEALING, SIT, ATTACK] {
        for arrival in [0.4, 1.0, 1.1, 1.6] {
            for is_self in [true, false] {
                let mut own = SelfBattleStatus::default();
                let mut seen = ActorStatusGate::default();
                let mut finish = Finish::new(&cure(), CASTER, CASTER);
                let applied_at = seconds_until(&mut finish, |finish, secs| {
                    let status = if secs < arrival { NONE } else { wire };
                    let count = finish.busy_count(CASTER);
                    let applied = if is_self {
                        own.gate.step(status, count, false, FRAME_SECS)
                    } else {
                        step_seen_status(&mut seen, false, None, status, count, false, FRAME_SECS)
                            .expect("a seen player has a gate")
                    };
                    applied == wire
                });
                assert_routine_frame(applied_at, 110.0);
            }
        }
    }
}

#[test]
fn a_status_after_the_hold_of_a_self_cure_applies_at_once() {
    let mut gate = ActorStatusGate::default();
    let mut finish = Finish::new(&cure(), CASTER, CASTER);
    let applied = seconds_until(&mut finish, |finish, secs| {
        let status = if secs < 2.2 { NONE } else { HEALING };
        gate.step(status, finish.busy_count(CASTER), false, FRAME_SECS) == HEALING
    });
    assert!((2.2..2.3).contains(&applied), "{applied}");
}

/// The whole routine is the hold that spell finishes had before: 72 frames to `tgt0` and 239 of
/// its particles.
#[test]
fn a_self_cure_plays_for_three_more_seconds_after_it_lets_go() {
    let mut finish = Finish::new(&cure(), CASTER, CASTER);
    let end = seconds_until(&mut finish, |finish, _| !finish.plays());
    assert!((5.1..5.4).contains(&end), "{end}");
}

/// Only `wash` holds the caster of a Cure on another player.
#[test]
fn a_cure_on_another_player_holds_its_caster_for_a_shorter_time() {
    let mut finish = Finish::new(&cure(), CASTER, OTHER);
    let caster = seconds_until(&mut finish, |finish, _| finish.busy_count(CASTER) == 0);
    assert_routine_frame(caster, 60.0);
    let target = seconds_until(&mut finish, |finish, _| finish.busy_count(OTHER) == 0);
    assert_routine_frame(caster + target, 110.0);
}

/// The defeat of a raised player, and with it the grey name and the defeat track, waits for the
/// 0x20 stage of the Raise: 268 frames, so 3.4 s after the get-up that starts at frame 64
/// (docs/charts/audio-battle-music-return.md, "Defeat slot").
#[test]
fn a_raise_holds_the_defeat_for_the_same_time_as_before() {
    let mut finish = Finish::new(&raise_iii(), OTHER, CASTER);
    let mut defeat = BattleStatusGate::default();
    let freed = seconds_until(&mut finish, |finish, secs| {
        let dead = secs < 2.0;
        !defeat.step(dead, finish.stage_busy_count(CASTER), false, FRAME_SECS)
    });
    assert_routine_frame(freed, 268.0);
    let after_get_up = freed - 64.0 / ROUTINE_FPS;
    assert!((3.4..=3.5).contains(&after_get_up), "{after_get_up}");
}

/// A raised player who rests during the get-up kneels when the Raise lets go.
#[test]
fn a_rest_during_the_get_up_waits_for_the_raise() {
    let mut finish = Finish::new(&raise_iii(), OTHER, CASTER);
    let mut gate = ActorStatusGate::default();
    let knelt = seconds_until(&mut finish, |finish, secs| {
        let status = if secs < 2.0 {
            DEATH
        } else if secs < 3.0 {
            NONE
        } else {
            HEALING
        };
        gate.step(status, finish.busy_count(CASTER), false, FRAME_SECS) == HEALING
    });
    assert_routine_frame(knelt, 268.0);
}
