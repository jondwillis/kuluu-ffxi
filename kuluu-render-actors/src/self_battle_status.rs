//! An actor's applied status: the wire status, held back while an action names the actor.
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
//! defeat line or a timer. A melee swing and a spell finish count by their busy stages
//! ([`crate::routine_timeline::RoutineBusy::Stages`],
//! [`crate::routine_timeline::RoutineBusy::FinishStages`]), as does a mob skill finish
//! ([`crate::routine_timeline::RoutineBusy::SkillStages`]); other action routines still count
//! until they end. An engage, a sit and a rest wait the same way. [`SelfBattleStatus`] is that applied
//! copy for the local player. The sheathe in [`crate::ffxi_actor_render`], the own rest pose and
//! the battle music read it, so they change together.
//!
//! Every other actor has the same two copies. The reference held the applied status of a third
//! player's sword kill until the swing's busy hold ended
//! (docs/battle-end-sword-observer-trace-implement-3417-w25-20261223.json), and it keeps a monster's
//! new status while an attack holds the monster as attacker or as target
//! (docs/charts/world-render-monster-engaged-motion.md, "What an attack in progress does"). So the
//! pose pass keeps an [`ActorStatusGate`] for each seen player, monster, NPC, pet and trust.
//!
//! The reference rule covers every status change
//! (docs/charts/audio-battle-music-return.md, "Defeat slot"). Only the idle, engaged, sit and
//! rest statuses wait here. The effects of the other statuses in Kuluu are not established.

use bevy::prelude::*;

use crate::routine_timeline::ActiveScheduler;

/// Seconds a busy count may stay unchanged before it is cleared: the client's 1800-tick timer
/// at 60 ticks per second.
pub const BUSY_SAFETY_SECS: f32 = 30.0;

/// The busy count of one actor and how long it has stayed unchanged.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct BusyTimer {
    count: usize,
    age: f32,
}

impl BusyTimer {
    fn step(&mut self, count: usize, dt: f32) {
        if count == self.count {
            self.age += dt;
        } else {
            self.count = count;
            self.age = 0.0;
        }
    }

    fn busy(&self) -> bool {
        self.count > 0 && self.age < BUSY_SAFETY_SECS
    }
}

/// The busy gate of a state that waits only to end. It rises at once, and a fall applies at once
/// on a cancel. [`crate::revive_hold`] holds a defeat with it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BattleStatusGate {
    applied: bool,
    busy: BusyTimer,
}

impl BattleStatusGate {
    /// Steps the gate by `dt` seconds. `wire` is the latest wire state, `busy_count` the running
    /// action routines that hold the actor, and `cancel` ends a pending hold. Returns the applied
    /// state.
    pub fn step(&mut self, wire: bool, busy_count: usize, cancel: bool, dt: f32) -> bool {
        self.busy.step(busy_count, dt);
        self.applied = wire || (self.applied && !cancel && self.busy.busy());
        self.applied
    }
}

/// Whether a change between these two status bytes waits for the actor's busy count.
fn change_waits(from: u8, to: u8) -> bool {
    use ffxi_proto::decode::animation::{ATTACK, HEALING, NONE, SIT};
    let gated = |status| matches!(status, NONE | ATTACK | SIT | HEALING);
    from != to && gated(from) && gated(to)
}

/// The busy gate between an actor's wire status byte and the status the client acts on.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ActorStatusGate {
    /// `None` until the first step, which takes the wire byte.
    applied: Option<u8>,
    busy: BusyTimer,
}

impl ActorStatusGate {
    /// The gate of an entity at its first record, which applies the wire byte at once.
    pub fn first_seen(wire: u8) -> Self {
        Self {
            applied: Some(wire),
            ..Self::default()
        }
    }

    /// This gate, or the one the entity carried before its actor was built.
    pub fn or_carried(self, carried: Option<&Self>) -> Self {
        match (self.applied, carried) {
            (None, Some(carried)) => *carried,
            _ => self,
        }
    }

    /// Steps the gate by `dt` seconds. `wire` is the latest status byte, `busy_count` the running
    /// action routines that name the actor, and `cancel` a K.O. or zone change. Returns the
    /// applied status byte.
    pub fn step(&mut self, wire: u8, busy_count: usize, cancel: bool, dt: f32) -> u8 {
        self.busy.step(busy_count, dt);
        let held = self
            .applied
            .filter(|&applied| !cancel && self.busy.busy() && change_waits(applied, wire));
        let applied = held.unwrap_or(wire);
        self.applied = Some(applied);
        applied
    }

    /// Whether an action routine that names the actor still runs, within the safety timer.
    pub fn busy(&self) -> bool {
        self.busy.busy()
    }

    /// The applied status byte, or `None` before the first step.
    pub fn applied(&self) -> Option<u8> {
        self.applied
    }
}

/// Steps the gate of a seen actor and returns its applied status. `None` for the local player,
/// which [`SelfBattleStatus`] gates, and for a mount body, which takes its rider's byte through
/// `motion_from`.
pub fn step_seen_status(
    gate: &mut ActorStatusGate,
    is_self: bool,
    motion_from: Option<u32>,
    wire: u8,
    busy_count: usize,
    dead: bool,
    dt: f32,
) -> Option<u8> {
    (!is_self && motion_from.is_none()).then(|| gate.step(wire, busy_count, dead, dt))
}

/// The own status byte that the weapon draw follows. The 0x058 accept publishes ATTACK 2 to 3 s
/// before the 0x037 reports it on a loaded host, and the reference draws on the 0x037
/// (docs/solo-combat-paired-observations-survey-b64a-w10-20261226.json). With no 0x037 received,
/// the published byte stands.
pub fn reported_status(published: u8, received: Option<u8>) -> u8 {
    let attack = ffxi_proto::decode::animation::ATTACK;
    match received {
        Some(status) if published == attack => status,
        _ => published,
    }
}

/// The local player's applied status, stepped once per frame before the pose pass and the
/// music selector read it.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct SelfBattleStatus {
    gate: ActorStatusGate,
    /// The same gate over [`reported_status`]. An action that holds the player when the 0x037
    /// arrives, such as a monster's swing, delays the draw until its busy stage ends. The accept
    /// comes too early for `gate` to see that action.
    draw: ActorStatusGate,
    self_id: Option<u32>,
    zone_generation: u64,
}

impl SelfBattleStatus {
    /// Whether the applied status is engaged.
    pub fn engaged(&self) -> bool {
        self.gate.applied() == Some(ffxi_proto::decode::animation::ATTACK)
    }

    /// The applied status byte, or `None` before the first step.
    pub fn status(&self) -> Option<u8> {
        self.gate.applied()
    }

    /// Whether the applied status is engaged for the own weapon draw and battle stance.
    pub fn draw_engaged(&self) -> bool {
        self.engaged() && self.draw.applied() == Some(ffxi_proto::decode::animation::ATTACK)
    }

    /// Whether a basic attack by `actor_id` is the own player's before its draw status applies.
    /// The reference drops such a result whole: no swing routine, voice, busy hold, damage number
    /// or log line. A stalled host delivers the first swing in the frame of the 0x037
    /// (docs/own-first-swing-undrawn-paired-implement-ae58-w17-20270102.json).
    pub fn drops_swing(&self, actor_id: u32) -> bool {
        self.self_id == Some(actor_id) && !self.draw_engaged()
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
        ActiveScheduler::holds_actor_busy,
        ActiveScheduler::holds_target_busy,
    )
}

/// The count of running routines whose authored busy stage holds each entity now. A Raise lets go
/// of its target before its routine ends, so the revival cannot wait for [`busy_counts`].
pub fn stage_busy_counts<'a>(
    running: impl IntoIterator<Item = (Entity, &'a crate::routine_timeline::ActiveSchedulers)>,
) -> bevy::platform::collections::HashMap<Entity, usize> {
    busy_counts_by(
        running,
        ActiveScheduler::actor_in_busy_stage,
        ActiveScheduler::target_in_busy_stage,
    )
}

fn busy_counts_by<'a>(
    running: impl IntoIterator<Item = (Entity, &'a crate::routine_timeline::ActiveSchedulers)>,
    holds_actor: impl Fn(&ActiveScheduler) -> bool,
    holds_target: impl Fn(&ActiveScheduler, Entity) -> bool,
) -> bevy::platform::collections::HashMap<Entity, usize> {
    let mut counts = bevy::platform::collections::HashMap::default();
    for (entity, scheds) in running {
        for routine in &scheds.routines {
            let actor_held = holds_actor(routine);
            if actor_held {
                *counts.entry(entity).or_insert(0) += 1;
            }
            for target in routine.all_targets() {
                if !(actor_held && target == entity) && holds_target(routine, target) {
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
    let busy_count = snap
        .self_char_id
        .and_then(|id| tracked.by_id.get(&id).copied())
        .map_or(0, |self_entity| {
            busy_count_for(self_entity, q_scheds.iter())
        });
    let zone_changed = status.zone_generation != snap.zone_generation;
    status.zone_generation = snap.zone_generation;
    status.self_id = snap.self_char_id;
    let cancel = zone_changed || kuluu_render_core::snapshot::self_knocked_out(snap);
    if busy_count != status.gate.busy.count {
        debug!(target: "self_battle_status", busy_count, "self busy count changed");
    }
    let was = status.gate.applied();
    let now = status.gate.step(
        snap.self_server_status,
        busy_count,
        cancel,
        time.delta_secs(),
    );
    let draw_was = status.draw.applied();
    let draw_now = status.draw.step(
        reported_status(snap.self_server_status, snap.received_self_server_status),
        busy_count,
        cancel,
        time.delta_secs(),
    );
    if draw_was != Some(draw_now) {
        debug!(target: "self_battle_status", draw_now, busy_count, "self draw status applied");
    }
    if was != Some(now) {
        info!(
            target: "self_battle_status",
            applied_status = now,
            applied_engaged = status.engaged(),
            wire_status = snap.self_server_status,
            busy_count,
            "self battle status applied"
        );
    }
}

#[cfg(test)]
mod finish_hold_tests;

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

    /// A Forest Hare Dust Cloud: its 0x56 holds every target for 157 routine frames and the
    /// reaction it calls at frame 145 holds the target for 81 more. The routine's particles
    /// run to frame 284 and hold nobody.
    #[test]
    fn a_mob_skill_holds_its_target_until_its_last_busy_stage_ends() {
        use crate::routine_timeline::ActiveSchedulers;
        use ffxi_dat::scheduler::StageKind;
        let player = Entity::from_bits(1 << 32 | 1);
        let mob = Entity::from_bits(1 << 32 | 2);
        let held_at = |frame: f32| {
            let mut skill = routine_of(&[
                (0, StageKind::EveryTargetBusyFor, 0x56, 157),
                (145, StageKind::TargetBusyFor, 0x20, 81),
                (284, StageKind::SubRoutine, 0x03, 0),
            ])
            .with_target(Some(player))
            .holding_busy_by_skill_stages();
            skill.elapsed = frame / kuluu_render_core::frame_clock::ROUTINE_FPS;
            let running = ActiveSchedulers::one(skill);
            busy_count_for(player, [(mob, &running)])
        };
        assert!(held_at(150.0) > 0);
        assert_eq!(held_at(225.0), 1);
        assert_eq!(held_at(227.0), 0);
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
    fn a_monster_keeps_the_engaged_status_while_a_swing_holds_it_as_target() {
        use crate::routine_timeline::ActiveSchedulers;
        use ffxi_dat::scheduler::StageKind;
        use ffxi_proto::decode::animation::{ATTACK, NONE};
        let player = Entity::from_bits(1 << 32 | 1);
        let mob = Entity::from_bits(1 << 32 | 2);
        let held_mob = |frame: f32| {
            let mut swing = routine_of(&[
                (0, StageKind::TargetBusyFor, 0x20, 30),
                (86, StageKind::SubRoutine, 0x00, 0),
            ])
            .with_target(Some(mob))
            .holding_busy_by_stages();
            swing.elapsed = frame / kuluu_render_core::frame_clock::ROUTINE_FPS;
            busy_count_for(mob, [(player, &ActiveSchedulers::one(swing))])
        };
        let mut gate = ActorStatusGate::default();
        let mut seen =
            |wire, busy| step_seen_status(&mut gate, false, None, wire, busy, false, FRAME);
        assert_eq!(seen(ATTACK, held_mob(10.0)), Some(ATTACK));
        assert_eq!(seen(NONE, held_mob(20.0)), Some(ATTACK));
        assert_eq!(seen(NONE, held_mob(31.0)), Some(NONE));
    }

    #[test]
    fn a_monster_no_action_holds_takes_the_new_status_on_the_next_step() {
        use ffxi_proto::decode::animation::{ATTACK, NONE};
        let mut gate = ActorStatusGate::default();
        let mut seen = |wire| step_seen_status(&mut gate, false, None, wire, 0, false, FRAME);
        assert_eq!(seen(ATTACK), Some(ATTACK));
        assert_eq!(seen(NONE), Some(NONE));
    }

    #[test]
    fn a_hold_that_is_never_released_ends_after_1800_ticks() {
        use ffxi_proto::decode::animation::{ATTACK, NONE};
        const LIMIT_TICKS: u32 = 1800;
        // The f32 age accumulates one tick at a time.
        const ROUNDING_TICKS: u32 = 2;
        let mut gate = ActorStatusGate::default();
        gate.step(ATTACK, 0, false, FRAME);
        gate.step(ATTACK, 1, false, FRAME);
        let mut held = 0;
        while gate.step(NONE, 1, false, FRAME) == ATTACK {
            held += 1;
            assert!(held <= LIMIT_TICKS + ROUNDING_TICKS, "the hold never ended");
        }
        assert!(held >= LIMIT_TICKS - ROUNDING_TICKS, "{held}");
    }

    #[test]
    fn the_local_player_and_a_mount_body_take_no_seen_gate() {
        use ffxi_proto::decode::animation::ATTACK;
        let mut gate = ActorStatusGate::default();
        let own = step_seen_status(&mut gate, true, None, ATTACK, 0, false, FRAME);
        let mount = step_seen_status(&mut gate, false, Some(7), ATTACK, 0, false, FRAME);
        assert_eq!((own, mount), (None, None));
    }

    #[test]
    fn an_engage_a_sit_and_a_rest_wait_for_the_busy_count_to_clear() {
        use ffxi_proto::decode::animation::{ATTACK, HEALING, NONE, SIT};
        for (from, to) in [
            (NONE, ATTACK),
            (NONE, SIT),
            (NONE, HEALING),
            (ATTACK, NONE),
            (HEALING, NONE),
            (SIT, NONE),
        ] {
            let mut gate = ActorStatusGate::default();
            assert_eq!(gate.step(from, 0, false, FRAME), from);
            assert_eq!(gate.step(to, 1, false, FRAME), from, "{from} to {to}");
            assert_eq!(gate.step(to, 0, false, FRAME), to);
        }
    }

    /// The mob's swing and the 0x037 share a frame, 2.5 s after the accept. The reference starts
    /// the draw 0.62 to 0.71 s after such a 0x037, and 0.09 to 0.11 s after one with no swing
    /// (docs/solo-combat-paired-observations-survey-b64a-w10-20261226.json).
    #[test]
    fn the_own_draw_waits_for_a_swing_that_lands_with_the_reported_status() {
        use ffxi_dat::scheduler::StageKind;
        use ffxi_proto::decode::animation::{ATTACK, NONE};
        /// The 0x20 stage of the Forest Hare's `ati0`, in routine frames.
        const HOLD_FRAMES: i16 = 36;
        let draw_after = |swing: bool| {
            let mut app = App::new();
            app.init_resource::<Time>()
                .init_resource::<kuluu_render_core::snapshot::SceneState>()
                .init_resource::<crate::scene::TrackedEntities>()
                .init_resource::<SelfBattleStatus>()
                .add_systems(Update, update_self_battle_status);
            let player = app.world_mut().spawn_empty().id();
            app.world_mut()
                .resource_mut::<crate::scene::TrackedEntities>()
                .by_id
                .insert(7, player);
            let report = |app: &mut App, published, received| {
                let mut scene = app
                    .world_mut()
                    .resource_mut::<kuluu_render_core::snapshot::SceneState>();
                scene.snapshot.self_char_id = Some(7);
                scene.snapshot.self_server_status = published;
                scene.snapshot.received_self_server_status = Some(received);
            };
            let frame = |app: &mut App| {
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(std::time::Duration::from_secs_f32(FRAME));
                app.update();
                *app.world().resource::<SelfBattleStatus>()
            };
            report(&mut app, NONE, NONE);
            frame(&mut app);
            report(&mut app, ATTACK, NONE);
            for _ in 0..75 {
                let status = frame(&mut app);
                assert!(status.engaged() && !status.draw_engaged());
            }
            report(&mut app, ATTACK, ATTACK);
            let mob = swing.then(|| {
                let swing = routine_of(&[
                    (0, StageKind::TargetBusyFor, 0x20, HOLD_FRAMES),
                    (80, StageKind::SubRoutine, 0x00, 0),
                ])
                .with_target(Some(player))
                .holding_busy_by_stages();
                app.world_mut()
                    .spawn(crate::routine_timeline::ActiveSchedulers::one(swing))
                    .id()
            });
            let mut frames = 0;
            while !frame(&mut app).draw_engaged() {
                frames += 1;
                assert!(frames < 90, "the draw never started");
                if let Some(mob) = mob {
                    let mut scheds = app
                        .world_mut()
                        .get_mut::<crate::routine_timeline::ActiveSchedulers>(mob)
                        .expect("the swing runs");
                    scheds.routines[0].elapsed += FRAME;
                }
            }
            frames as f32 * FRAME
        };
        assert_eq!(draw_after(false), 0.0);
        let hold = f32::from(HOLD_FRAMES) / kuluu_render_core::frame_clock::ROUTINE_FPS;
        let waited = draw_after(true);
        assert!((waited - hold).abs() <= FRAME * 1.5, "{waited}");
    }

    #[test]
    fn a_first_status_a_defeat_and_a_cancel_apply_while_busy() {
        use ffxi_proto::decode::animation::{ATTACK, DEATH, HEALING, NONE};
        let mut gate = ActorStatusGate::default();
        assert_eq!(gate.step(HEALING, 1, false, FRAME), HEALING);
        assert_eq!(gate.step(DEATH, 1, false, FRAME), DEATH);
        let mut gate = ActorStatusGate::default();
        gate.step(ATTACK, 1, false, FRAME);
        assert_eq!(gate.step(NONE, 1, true, FRAME), NONE);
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
