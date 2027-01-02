//! Battle-log release: a 0x028 result's log entry prints when the caster's routine reaches the
//! result's damage callback, the frame its popup appears, not when the packet arrives.
//!
//! Observable baseline (pinned reference, docs/combat-popup-observations.md "Battle log release"):
//! - Each damage callback (scheduler stage 0x2B) of the caster's routine prints one result's
//!   entry, in packet order. The "casts X." or "uses X." lead is part of that entry and waits too.
//! - Results still held when the routine context tears down print then. A finish that starts no
//!   routine has no context to wait for.
//! - Results print on arrival when the caster or the target has no loaded model.
//! - "starts casting" is never held; the session leaves start packets untagged.
//! - A "defeats" line and the EXP, limit point and gil lines after it carry the killing result
//!   and print after it (docs/combat-war1-hare-paired-lines-f3aa-w13-20261214.json). Once that
//!   result has printed, they print on arrival. "was defeated by" is untagged and prints first
//!   (docs/combat-defeat-line-order-paired-f3aa-w16-20261214.json).
//! - A zone change drops the held results: the routine context goes with the zone, so the
//!   player's own Warp logs only "starts casting"
//!   (docs/warp-zone-change-log-paired-b978-w41-20261223.json).
//!
//! A held line stays in the session history but is hidden at its arrival position. On release
//! it is drawn again as a local line, so it follows every line that printed while it waited.
//! The release reads the same damage-callback stage as the popups ([`super::is_damage_callback`]).

use std::collections::{HashMap, VecDeque};

use bevy::diagnostic::FrameCount;
use bevy::prelude::*;
use kuluu_snapshot::{BattleResultTag, ViewerEvent};

use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::snapshot::{EventLog, SceneState};
use kuluu_render_effects::scheduler_runtime::{
    tick_active_schedulers, ActiveSchedulers, SchedulerStageEvent, SwinglessRounds,
};

/// Holds tagged battle-log lines until the caster's damage callback. Baseline profile.
/// Omitting it prints every line when its packet arrives.
pub struct BattleLogReleasePlugin;

impl Plugin for BattleLogReleasePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HeldBattleLog>().add_systems(
            Update,
            release_battle_log
                .after(tick_active_schedulers)
                .in_set(kuluu_render_core::schedule_sets::ChatFeedSet::Source),
        );
    }
}

/// Why held lines print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Release {
    Callback,
    Teardown,
    Deadline,
    Cleanup,
}

struct HeldResult {
    index: u8,
    /// Absolute session history indices of the result's lines, in arrival order.
    seqs: Vec<u64>,
}

struct HeldAction {
    action: u32,
    results: VecDeque<HeldResult>,
    deadline: f32,
    /// A basic attack, whose results one swing each would print.
    swings: bool,
    /// The caster's routine has run a stage since the packet arrived, so its teardown is
    /// this action's teardown.
    armed: bool,
    /// A damage callback printed a result, so the action's routine has started.
    called: bool,
}

/// Tagged battle-log lines waiting for their caster's routine, keyed by the caster's id.
#[derive(Resource, Default)]
pub struct HeldBattleLog {
    actors: HashMap<u32, VecDeque<HeldAction>>,
    /// The newest action held for each caster. A later line of an older action, such as a
    /// "defeats" or EXP line tagged with the killing result, joins it only while it is held.
    newest: HashMap<u32, u32>,
    /// Session lines already examined, in absolute history indices.
    scanned: u64,
}

impl HeldBattleLog {
    pub fn is_empty(&self) -> bool {
        self.actors.is_empty()
    }

    /// Queues line `seq` with its result, behind the earlier results of its caster. Returns
    /// false, and holds nothing, when the line's result has already printed.
    fn hold(&mut self, seq: u64, tag: BattleResultTag, now: f32) -> bool {
        let newest = self.newest.get(&tag.actor_id).copied();
        let queue = self.actors.entry(tag.actor_id).or_default();
        let position = match queue.iter().position(|a| a.action == tag.action) {
            Some(position) => position,
            None if newest.is_none_or(|newest| tag.action > newest) => {
                queue.push_back(HeldAction {
                    action: tag.action,
                    results: VecDeque::new(),
                    deadline: now + super::callback_wait(tag.action_kind),
                    swings: tag.action_kind == ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                    armed: false,
                    called: false,
                });
                self.newest.insert(tag.actor_id, tag.action);
                queue.len() - 1
            }
            None => {
                if queue.is_empty() {
                    self.actors.remove(&tag.actor_id);
                }
                return false;
            }
        };
        let action = &mut queue[position];
        if let Some(result) = action.results.iter_mut().find(|r| r.index == tag.index) {
            result.seqs.push(seq);
            return true;
        }
        if action.results.back().is_some_and(|r| r.index > tag.index) {
            return false;
        }
        action.results.push_back(HeldResult {
            index: tag.index,
            seqs: vec![seq],
        });
        true
    }

    /// The caster's routine reached a damage callback: its oldest held result prints.
    fn hit(&mut self, actor_id: u32, out: &mut Vec<u64>) {
        let Some(queue) = self.actors.get_mut(&actor_id) else {
            return;
        };
        if let Some(action) = queue.front_mut() {
            action.called = true;
            if let Some(result) = action.results.pop_front() {
                out.extend(result.seqs);
            }
            if action.results.is_empty() {
                queue.pop_front();
            }
        }
        if queue.is_empty() {
            self.actors.remove(&actor_id);
        }
    }

    /// The caster's routine ran a stage: every action already held is now in a routine context.
    fn arm(&mut self, actor_id: u32) {
        for action in self.actors.get_mut(&actor_id).into_iter().flatten() {
            action.armed = true;
        }
    }

    /// No routine of the caster holds an action context: the armed actions print what they still
    /// hold. While a finished routine `lingers` on the caster, a basic attack waits for its next
    /// swing, and an action that saw no damage callback waits for its own routine.
    fn teardown(&mut self, actor_id: u32, lingers: bool, out: &mut Vec<u64>) {
        let Some(queue) = self.actors.get_mut(&actor_id) else {
            return;
        };
        queue.retain_mut(|action| {
            if !action.armed || (lingers && (action.swings || !action.called)) {
                return true;
            }
            out.extend(action.results.drain(..).flat_map(|r| r.seqs));
            false
        });
        if queue.is_empty() {
            self.actors.remove(&actor_id);
        }
    }

    /// The attacker drew no swing: its held basic attacks print now ([`SwinglessRounds`]).
    fn flush_swings(&mut self, actor_id: u32, out: &mut Vec<u64>) {
        self.flush_kind(actor_id, true, out);
    }

    /// The attacker's swing was dropped: its held basic attacks never print ([`SwinglessRounds`]).
    fn discard_swings(&mut self, actor_id: u32) {
        let Some(queue) = self.actors.get_mut(&actor_id) else {
            return;
        };
        queue.retain(|action| !action.swings);
        if queue.is_empty() {
            self.actors.remove(&actor_id);
        }
    }

    /// The caster's finish started no routine: its held actions print now ([`SwinglessRounds`]).
    fn flush_finishes(&mut self, actor_id: u32, out: &mut Vec<u64>) {
        self.flush_kind(actor_id, false, out);
    }

    fn flush_kind(&mut self, actor_id: u32, swings: bool, out: &mut Vec<u64>) {
        let Some(queue) = self.actors.get_mut(&actor_id) else {
            return;
        };
        queue.retain_mut(|action| {
            if action.swings != swings {
                return true;
            }
            out.extend(action.results.drain(..).flat_map(|r| r.seqs));
            false
        });
        if queue.is_empty() {
            self.actors.remove(&actor_id);
        }
    }

    /// Every held line of `actor_id`, as when the caster leaves the scene.
    fn flush_actor(&mut self, actor_id: u32, out: &mut Vec<u64>) {
        for action in self.actors.remove(&actor_id).into_iter().flatten() {
            out.extend(action.results.into_iter().flat_map(|r| r.seqs));
        }
    }

    /// A zone change: no held line prints.
    fn drop_all(&mut self) {
        self.actors.clear();
        self.newest.clear();
    }

    /// Every held line, as on a lost connection.
    fn flush_all(&mut self, out: &mut Vec<u64>) {
        let actors: Vec<u32> = self.actors.keys().copied().collect();
        for actor_id in actors {
            self.flush_actor(actor_id, out);
        }
        self.newest.clear();
    }

    /// Actions whose routine never reached its callback in time.
    fn expire(&mut self, now: f32, out: &mut Vec<u64>) {
        self.actors.retain(|_, queue| {
            queue.retain_mut(|action| {
                if action.deadline > now {
                    return true;
                }
                out.extend(action.results.drain(..).flat_map(|r| r.seqs));
                false
            });
            !queue.is_empty()
        });
    }

    fn held_actors(&self) -> Vec<u32> {
        self.actors.keys().copied().collect()
    }
}

/// The scene's actors, with each one's routines and whether it has its model loaded.
#[derive(bevy::ecs::system::SystemParam)]
struct SceneActors<'w, 's> {
    actors: Query<
        'w,
        's,
        (
            Entity,
            &'static WorldEntity,
            Option<&'static ActiveSchedulers>,
        ),
    >,
    children: Query<'w, 's, &'static Children>,
    models: Query<'w, 's, (), With<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>>,
}

impl SceneActors<'_, '_> {
    /// Whether the entity with id `id` is in the scene with its model loaded.
    fn model_loaded(&self, id: u32) -> bool {
        self.actors
            .iter()
            .find(|(_, w, _)| w.id == id)
            .and_then(|(entity, _, _)| self.children.get(entity).ok())
            .is_some_and(|kids| kids.iter().any(|child| self.models.contains(child)))
    }

    /// `None` when actor `id` left the scene, else its routines.
    fn routines(&self, id: u32) -> Option<Option<&ActiveSchedulers>> {
        self.actors
            .iter()
            .find(|(_, w, _)| w.id == id)
            .map(|(_, _, routines)| routines)
    }
}

/// Draws released lines at the current end of the log, in history order. A line already
/// evicted from the history is dropped.
/// `frame` and `now` only stamp the trace that live checks time the release against.
fn print(state: &mut SceneState, mut seqs: Vec<u64>, cause: Release, frame: u32, now: f32) {
    seqs.sort_unstable();
    let base = state.snapshot.chat_base_seq;
    for seq in seqs {
        let Some(line) = seq
            .checked_sub(base)
            .and_then(|i| state.snapshot.chat.get(i as usize))
        else {
            continue;
        };
        let mut line = line.clone();
        line.stamp.clear();
        tracing::debug!(
            target: "kuluu_render::battle_log",
            seq, frame, now, ?cause, result = ?line.result, text = %line.text,
            "battle-log line released"
        );
        state.push_local_toast(line);
    }
}

fn release_battle_log(
    time: Res<Time>,
    frame: Option<Res<FrameCount>>,
    events: Res<EventLog>,
    mut stages: MessageReader<SchedulerStageEvent>,
    scene: SceneActors,
    mut held: ResMut<HeldBattleLog>,
    swingless: Option<Res<SwinglessRounds>>,
    mut state: ResMut<SceneState>,
    mut last_event: Local<u64>,
) {
    let now = time.elapsed_secs();
    let frame = frame.map_or(0, |f| f.0);

    let new_events =
        (events.pushed_total.saturating_sub(*last_event)).min(events.recent.len() as u64) as usize;
    *last_event = events.pushed_total;
    let mut cleanup = Vec::new();
    for ev in events.recent.iter().rev().take(new_events).rev() {
        match ev {
            ViewerEvent::ZoneChanged { .. } => held.drop_all(),
            ViewerEvent::Disconnected { .. } => held.flush_all(&mut cleanup),
            _ => {}
        }
    }
    if !cleanup.is_empty() {
        print(&mut state, cleanup, Release::Cleanup, frame, now);
    }

    hold_new_lines(&mut held, &mut state, now, frame, |id| {
        scene.model_loaded(id)
    });

    for actor_id in swingless.iter().flat_map(|rounds| rounds.discarded(now)) {
        held.discard_swings(actor_id);
    }

    let mut hits = Vec::new();
    for actor_id in swingless.iter().flat_map(|rounds| rounds.due(now)) {
        held.flush_swings(actor_id, &mut hits);
    }
    for actor_id in swingless.iter().flat_map(|rounds| rounds.due_finishes(now)) {
        held.flush_finishes(actor_id, &mut hits);
    }
    for ev in stages.read() {
        let Ok((_, actor, _)) = scene.actors.get(ev.actor) else {
            continue;
        };
        held.arm(actor.id);
        if super::is_damage_callback(ev) {
            held.hit(actor.id, &mut hits);
        }
    }
    if !hits.is_empty() {
        print(&mut state, hits, Release::Callback, frame, now);
    }

    let mut torn = Vec::new();
    let mut gone = Vec::new();
    for actor_id in held.held_actors() {
        match scene.routines(actor_id) {
            None => held.flush_actor(actor_id, &mut gone),
            Some(routines) if routines.is_some_and(ActiveSchedulers::holds_action_context) => {}
            Some(routines) => held.teardown(actor_id, routines.is_some(), &mut torn),
        }
    }
    if !torn.is_empty() {
        print(&mut state, torn, Release::Teardown, frame, now);
    }
    if !gone.is_empty() {
        print(&mut state, gone, Release::Cleanup, frame, now);
    }

    let mut late = Vec::new();
    held.expire(now, &mut late);
    if !late.is_empty() {
        print(&mut state, late, Release::Deadline, frame, now);
    }
}

/// Examines the session lines that arrived since the last call and hides each tagged one whose
/// caster and target both have a loaded model. A line the Chat Filters policy hid is left alone.
fn hold_new_lines(
    held: &mut HeldBattleLog,
    state: &mut SceneState,
    now: f32,
    frame: u32,
    has_model: impl Fn(u32) -> bool,
) {
    let base = state.snapshot.chat_base_seq;
    let total = base + state.snapshot.chat.len() as u64;
    if total < held.scanned {
        // The history restarted; the held indices name other lines now.
        held.actors.clear();
        held.newest.clear();
        held.scanned = base;
    }
    for seq in held.scanned.max(base)..total {
        let Some(tag) = state.snapshot.chat[(seq - base) as usize].result else {
            continue;
        };
        if state.chat_hidden.contains(&seq) || !has_model(tag.actor_id) || !has_model(tag.target_id)
        {
            continue;
        }
        if !held.hold(seq, tag, now) {
            continue;
        }
        tracing::debug!(
            target: "kuluu_render::battle_log",
            seq, frame, now, ?tag, "battle-log line held"
        );
        state.chat_hidden.insert(seq);
        state.chat_held.insert(seq);
    }
    held.scanned = total;
}

#[cfg(test)]
mod tests;
