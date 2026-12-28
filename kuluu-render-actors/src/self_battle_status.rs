//! A player's applied battle status: the wire status, held back while an action names
//! the player.
//!
//! FFXiMain.dll 30261102_0 keeps two copies of an actor's status. The wire copy takes each
//! 0x037 at once. The applied copy takes the wire copy only while the actor's busy count is zero
//! (copy at VA 0x1008EC42, gated by VA 0x1008B460). Routine stages raise the count of the actor
//! they hold and lower it when they end ([`ffxi_dat::scheduler::SchedulerStage::busy_hold`]). A
//! 30 s safety timer, restarted by each raise and lower, clears a count that never returns to zero.
//!
//! The engage machine and the music selector both read the applied copy. On the frame it leaves
//! the engaged status, the disengage motion and the sheathe start, and the selector asks for the
//! zone track. So after a kill both wait for the killing swing's busy stages to end, not for the
//! defeat line or a timer. A melee swing counts by its busy stages
//! ([`crate::routine_timeline::RoutineBusy::Stages`]); other action routines still count until
//! they end. [`SelfBattleStatus`] is that applied copy for the local player. The
//! sheathe in [`crate::ffxi_actor_render`] and the battle music read it, so they change together.
//!
//! An observed player has the same two copies. The reference held the applied status of a third
//! player's sword kill until the swing's busy hold ended
//! (docs/battle-end-sword-observer-trace-implement-3417-w25-20261223.json), so the pose pass keeps a
//! [`BattleStatusGate`] for each observed player.

use bevy::prelude::*;
use ffxi_dat::scheduler::BusyHold;

/// Seconds a busy count may stay unchanged before it is cleared: the client's 1800-tick timer
/// at 60 ticks per second.
pub const BUSY_SAFETY_SECS: f32 = 30.0;

/// The busy gate between the player's wire status and the status the client acts on.
///
/// Only a fall from the engaged status waits. An engage applies at once, and a fall applies at
/// once on K.O. or zone change, so those cancel a pending hold.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BattleStatusGate {
    applied: bool,
    busy_count: usize,
    busy_age: f32,
}

impl BattleStatusGate {
    /// Steps the gate by `dt` seconds. `wire_engaged` is the latest wire status, `busy_count`
    /// the running action routines that name the player, and `cancel` a K.O. or zone change.
    /// Returns the applied engaged status.
    pub fn step(&mut self, wire_engaged: bool, busy_count: usize, cancel: bool, dt: f32) -> bool {
        if busy_count == self.busy_count {
            self.busy_age += dt;
        } else {
            self.busy_count = busy_count;
            self.busy_age = 0.0;
        }
        self.applied = wire_engaged || (self.applied && !cancel && self.busy());
        self.applied
    }

    /// Whether an action routine that names the player still runs, within the safety timer.
    pub fn busy(&self) -> bool {
        self.busy_count > 0 && self.busy_age < BUSY_SAFETY_SECS
    }

    /// The applied engaged status.
    pub fn applied(&self) -> bool {
        self.applied
    }
}

/// The local player's applied battle status, stepped once per frame before the pose pass and the
/// music selector read it.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct SelfBattleStatus {
    gate: BattleStatusGate,
    zone_generation: u64,
}

impl SelfBattleStatus {
    /// Whether the applied status is engaged.
    pub fn engaged(&self) -> bool {
        self.gate.applied()
    }

    /// Whether an action routine that names the player still runs. The engage machine does not
    /// step while this holds, so the weapon stays drawn even after its target is gone.
    pub fn busy(&self) -> bool {
        self.gate.busy()
    }
}

/// Runs after the action dispatchers have queued this frame's routines and before
/// [`crate::ffxi_actor_render::tick_live_ffxi_actors`] and the music selector.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SelfBattleStatusSet;

/// Steps [`SelfBattleStatus`] and [`kuluu_render_core::live_dead::LiveDead`] once per frame,
/// before the pose pass. The music selector orders itself after [`SelfBattleStatusSet`]; the
/// action dispatchers order the set after them.
pub struct SelfBattleStatusPlugin;

impl Plugin for SelfBattleStatusPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SelfBattleStatus>()
            .init_resource::<kuluu_render_core::live_dead::LiveDead>()
            .add_systems(
                Update,
                (
                    update_self_battle_status,
                    crate::revive_hold::update_live_dead,
                )
                    .in_set(SelfBattleStatusSet),
            );
        #[cfg(not(target_arch = "wasm32"))]
        app.configure_sets(
            Update,
            SelfBattleStatusSet.before(crate::ffxi_actor_render::tick_live_ffxi_actors),
        );
    }
}

/// The count of running routines that hold each entity busy now, as caster or as target.
pub fn busy_counts<'a>(
    running: impl IntoIterator<Item = (Entity, &'a crate::routine_timeline::ActiveSchedulers)>,
) -> bevy::platform::collections::HashMap<Entity, usize> {
    busy_counts_by(
        running,
        crate::routine_timeline::ActiveScheduler::holds_busy,
    )
}

/// The count of running routines whose authored busy stage holds each entity now. A Raise lets go
/// of its target before its routine ends, so the revival cannot wait for [`busy_counts`].
pub fn stage_busy_counts<'a>(
    running: impl IntoIterator<Item = (Entity, &'a crate::routine_timeline::ActiveSchedulers)>,
) -> bevy::platform::collections::HashMap<Entity, usize> {
    busy_counts_by(
        running,
        crate::routine_timeline::ActiveScheduler::in_busy_stage,
    )
}

fn busy_counts_by<'a>(
    running: impl IntoIterator<Item = (Entity, &'a crate::routine_timeline::ActiveSchedulers)>,
    holds: impl Fn(&crate::routine_timeline::ActiveScheduler, BusyHold) -> bool,
) -> bevy::platform::collections::HashMap<Entity, usize> {
    let mut counts = bevy::platform::collections::HashMap::default();
    for (entity, scheds) in running {
        for routine in &scheds.routines {
            let holds_actor = holds(routine, BusyHold::Actor);
            if holds_actor {
                *counts.entry(entity).or_insert(0) += 1;
            }
            for target in routine.all_targets() {
                if holds(routine, BusyHold::Target) && !(holds_actor && target == entity) {
                    *counts.entry(target).or_insert(0) += 1;
                }
            }
        }
    }
    counts
}

/// The running routines that hold `entity` busy now, as caster or as target.
pub fn busy_count_for<'a>(
    entity: Entity,
    running: impl IntoIterator<Item = (Entity, &'a crate::routine_timeline::ActiveSchedulers)>,
) -> usize {
    busy_counts(running).get(&entity).copied().unwrap_or(0)
}

pub fn update_self_battle_status(
    state: Res<kuluu_render_core::snapshot::SceneState>,
    tracked: Res<crate::scene::TrackedEntities>,
    q_scheds: Query<(Entity, &crate::routine_timeline::ActiveSchedulers)>,
    time: Res<Time>,
    mut status: ResMut<SelfBattleStatus>,
) {
    let snap = &state.snapshot;
    let wire_engaged = snap.self_server_status == ffxi_proto::decode::animation::ATTACK;
    let busy_count = snap
        .self_char_id
        .and_then(|id| tracked.by_id.get(&id).copied())
        .map_or(0, |self_entity| {
            busy_count_for(self_entity, q_scheds.iter())
        });
    let zone_changed = status.zone_generation != snap.zone_generation;
    status.zone_generation = snap.zone_generation;
    let cancel = zone_changed || kuluu_render_core::snapshot::self_knocked_out(snap);
    if busy_count != status.gate.busy_count {
        debug!(target: "self_battle_status", busy_count, "self busy count changed");
    }
    let was = status.gate.applied();
    let now = status
        .gate
        .step(wire_engaged, busy_count, cancel, time.delta_secs());
    if was != now {
        info!(
            target: "self_battle_status",
            applied_engaged = now,
            wire_status = snap.self_server_status,
            busy_count,
            "self battle status applied"
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 60.0;

    fn engaged_gate() -> BattleStatusGate {
        let mut gate = BattleStatusGate::default();
        assert!(gate.step(true, 0, false, FRAME));
        gate
    }

    #[test]
    fn idle_status_waits_while_an_action_names_the_player() {
        let mut gate = engaged_gate();
        assert!(gate.step(true, 1, false, FRAME));
        for _ in 0..60 {
            assert!(gate.step(false, 1, false, FRAME));
        }
        assert!(!gate.step(false, 0, false, FRAME));
    }

    #[test]
    fn idle_status_applies_at_once_with_no_action_running() {
        let mut gate = engaged_gate();
        assert!(!gate.step(false, 0, false, FRAME));
    }

    #[test]
    fn an_action_starting_after_the_fall_does_not_raise_the_status_again() {
        let mut gate = engaged_gate();
        assert!(!gate.step(false, 0, false, FRAME));
        assert!(!gate.step(false, 1, false, FRAME));
    }

    #[test]
    fn a_busy_count_unchanged_for_thirty_seconds_stops_holding() {
        let mut gate = engaged_gate();
        gate.step(true, 1, false, FRAME);
        let mut held = 0.0;
        while gate.step(false, 1, false, 0.1) {
            held += 0.1;
            assert!(held < BUSY_SAFETY_SECS + 0.2, "the hold never ended");
        }
        assert!(held >= BUSY_SAFETY_SECS - 0.2);
    }

    #[test]
    fn a_new_action_restarts_the_safety_timer() {
        let mut gate = engaged_gate();
        gate.step(true, 1, false, FRAME);
        for _ in 0..250 {
            gate.step(false, 1, false, 0.1);
        }
        assert!(gate.step(false, 2, false, 0.1));
        for _ in 0..250 {
            assert!(gate.step(false, 2, false, 0.1));
        }
    }

    #[test]
    fn knock_out_and_zone_change_cancel_the_hold() {
        let mut gate = engaged_gate();
        gate.step(true, 1, false, FRAME);
        assert!(gate.step(false, 1, false, FRAME));
        assert!(!gate.step(false, 1, true, FRAME));
    }

    fn routine_ending_at(frame: u32) -> crate::routine_timeline::ActiveScheduler {
        routine_of(&[(frame, ffxi_dat::scheduler::StageKind::SubRoutine, 0x03, 0)])
    }

    /// A routine of `(frame, kind, opcode, duration)` stages.
    fn routine_of(
        stages: &[(u32, ffxi_dat::scheduler::StageKind, u8, i16)],
    ) -> crate::routine_timeline::ActiveScheduler {
        let stages = stages
            .iter()
            .map(|&(frame, kind, raw_type, duration)| stage(frame, kind, raw_type, duration))
            .collect();
        crate::routine_timeline::ActiveScheduler::from_scheduler(&ffxi_dat::scheduler::Scheduler {
            name: *b"ati0",
            stages,
        })
    }

    pub(crate) fn stage(
        frame: u32,
        kind: ffxi_dat::scheduler::StageKind,
        raw_type: u8,
        duration_frames: i16,
    ) -> ffxi_dat::scheduler::TimedStage {
        use ffxi_dat::scheduler::{SchedulerStage, TimedStage};
        TimedStage {
            frame,
            stage: SchedulerStage {
                clock_window: None,
                hand_off_to: None,
                routine_call: 0,
                kind,
                raw_type,
                stage_words: 4,
                delay_frames: 0,
                duration_frames,
                id: *b"test",
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                model_transform: None,
                follow_points: None,
                screen_color: None,
                afterimage: None,
                actor_fade: None,
                idle_transition_time: None,
                flinch_duration: None,
                flinch_blend: None,
                knockback: None,
                defend_pose: None,
                model_visibility: None,
                look: None,
                death_motion_file_scope: None,
                actor_rotation: None,
                turn_toward_step_degrees: None,
                overlay: None,
                animation_mode: None,
                hand: None,
                spell_effect: None,
                light_multiplier: None,
                sound_range: None,
                control_flow: None,
                random_group: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
            },
        }
    }

    /// The Raise III effect locks its target for 320 routine frames from the start of its routine, past the
    /// end of the get-up it calls. The lock is the target's, so the caster stays unlocked.
    #[test]
    fn a_target_lock_stage_locks_the_target_until_it_ends() {
        use crate::routine_timeline::ActiveSchedulers;
        use ffxi_dat::scheduler::StageKind;
        let raised = Entity::from_bits(1 << 32 | 2);
        let raise_at = |frame: f32| {
            let mut raise = routine_of(&[(0, StageKind::TargetAnimationLock, 0x08, 320)])
                .with_target(Some(raised));
            raise.elapsed = frame / kuluu_render_core::frame_clock::ROUTINE_FPS;
            ActiveSchedulers::one(raise)
        };
        let held = raise_at(319.5);
        assert!(!held.is_locked_now());
        assert_eq!(held.locked_targets_now().collect::<Vec<_>>(), [raised]);
        assert_eq!(raise_at(321.0).locked_targets_now().count(), 0);
    }

    /// Hume M's unarmed `bti1`: the 0x59 lock holds the swinging player for 56 routine frames and
    /// the 0x20 stage holds the mob for 44. The 0x07 lock and the routine's later stages hold
    /// nobody, so the player's hold ends at frame 56 at either swing tempo.
    #[test]
    fn a_melee_swing_holds_each_actor_through_its_own_busy_stages() {
        use crate::routine_timeline::ActiveSchedulers;
        use ffxi_dat::scheduler::StageKind;
        let player = Entity::from_bits(1 << 32 | 1);
        let mob = Entity::from_bits(1 << 32 | 2);
        let swing_at = |speed: f32, frame: f32| {
            let mut swing = routine_of(&[
                (0, StageKind::TargetBusyFor, 0x20, 44),
                (0, StageKind::AnimationLock, 0x59, 56),
                (0, StageKind::AnimationLock, 0x07, 80),
                (40, StageKind::SubRoutine, 0x03, 0),
                (86, StageKind::SubRoutine, 0x00, 0),
            ])
            .with_target(Some(mob))
            .at_speed(speed)
            .holding_busy_by_stages();
            swing.elapsed = frame / kuluu_render_core::frame_clock::ROUTINE_FPS;
            ActiveSchedulers::one(swing)
        };
        for speed in [1.0, 1.0 / 0.7] {
            let swing = swing_at(speed, 43.0);
            assert_eq!(busy_count_for(player, [(player, &swing)]), 1);
            assert_eq!(busy_count_for(mob, [(player, &swing)]), 1);
            let swing = swing_at(speed, 50.0);
            assert_eq!(busy_count_for(player, [(player, &swing)]), 1);
            assert_eq!(
                busy_count_for(mob, [(player, &swing)]),
                0,
                "the target's hold ends at frame 44"
            );
            let swing = swing_at(speed, 56.5);
            assert_eq!(
                busy_count_for(player, [(player, &swing)]),
                0,
                "the caster's hold ends at frame 56, before the swing routine ends"
            );
        }
    }

    #[test]
    fn action_routines_naming_the_player_count_as_caster_or_target() {
        use crate::routine_timeline::ActiveSchedulers;
        let player = Entity::from_bits(1 << 32 | 1);
        let mob = Entity::from_bits(1 << 32 | 2);
        let other = Entity::from_bits(1 << 32 | 3);
        let swing =
            ActiveSchedulers::one(routine_ending_at(30).with_target(Some(mob)).holding_busy());
        let mob_hit = ActiveSchedulers::one(
            routine_ending_at(30)
                .with_target(Some(player))
                .holding_busy(),
        );
        let unrelated =
            ActiveSchedulers::one(routine_ending_at(30).with_target(Some(mob)).holding_busy());
        let emote = ActiveSchedulers::one(routine_ending_at(30));
        let running = [
            (player, &swing),
            (mob, &mob_hit),
            (other, &unrelated),
            (player, &emote),
        ];
        assert_eq!(busy_count_for(player, running), 2);

        let mut ended = routine_ending_at(30).with_target(Some(mob)).holding_busy();
        ended.cursor = 1;
        ended.elapsed = 1.0;
        let ended = ActiveSchedulers::one(ended);
        assert_eq!(
            busy_count_for(player, [(player, &ended)]),
            0,
            "a finished routine lingering for its post-finish TTL is not busy"
        );
    }

    #[test]
    fn busy_counts_one_routine_once_per_entity() {
        use crate::routine_timeline::ActiveSchedulers;
        let player = Entity::from_bits(1 << 32 | 1);
        let mob = Entity::from_bits(1 << 32 | 2);
        let self_cast = ActiveSchedulers::one(
            routine_ending_at(30)
                .with_target(Some(player))
                .holding_busy(),
        );
        let swing =
            ActiveSchedulers::one(routine_ending_at(30).with_target(Some(mob)).holding_busy());
        let counts = busy_counts([(player, &self_cast), (player, &swing)]);
        assert_eq!(counts.get(&player), Some(&2));
        assert_eq!(counts.get(&mob), Some(&1));
    }

    #[test]
    fn re_engage_applies_at_once_while_busy() {
        let mut gate = engaged_gate();
        gate.step(true, 1, false, FRAME);
        assert!(gate.step(false, 1, false, FRAME));
        assert!(gate.step(true, 1, false, FRAME));
        assert!(gate.step(true, 0, false, FRAME));
    }
}
