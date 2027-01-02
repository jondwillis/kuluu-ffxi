//! Pose selection shared by both motion producers. Selection steps the actor's own
//! selection state (action timer, death and rest phases, side-step latch) and names one pose;
//! each producer then plays that pose its own way.

use super::*;

/// The pose one frame selects, before a producer turns it into playback. It holds plain values
/// only, so either producer can consume it after the actor's fields are free again.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct MotionSelection {
    pub(super) id: DatId,
    pub(super) is_idle: bool,
    pub(super) tier: PoseTier,
    /// Whether the battle clip set joins the lookup.
    pub(super) use_battle: bool,
    /// Whether the actor stands on its battle set: engaged, drawing or sheathing. An action alone
    /// opens the battle set to the lookup and leaves this off.
    pub(super) in_battle: bool,
    /// The frame an action's clip loses the pose; its slots hand over to idle at once.
    pub(super) action_just_ended: bool,
    /// Travel as the side-step flip latch shows it this frame.
    pub(super) travel: actor_state::Direction,
    pub(super) special_clip_id: Option<DatId>,
    /// Every motion the draw or sheathe has started by now, in start order.
    pub(super) engage_overlay: Vec<StageMotion>,
    /// The routine stage that asks for this pose, when the selection itself follows a routine. An
    /// action carries its own stage values.
    pub(super) stage: Option<StageMotion>,
    pub(super) one_shot_rest: bool,
    /// Whether the window of a one-pass clip ran out this frame: a draw or sheathe, a stand-up, or
    /// an action. The window counts apart from the queue, so its clip can have a step left to play.
    pub(super) one_pass_ended: bool,
    /// Whether that window was a draw's that a turn had taken slot 0 from, so it ends on slot 1 only.
    pub(super) shared_draw_ended: bool,
    pub(super) fishing: Option<actor_state::FishingClip>,
    /// Whether a standing actor keeps a gait clip that no tier asked for this frame. Its rate
    /// stays at the last value it played with, because no new pick updates it.
    pub(super) holds_gait: bool,
    /// The settled state requests no base motion, so the layers stay as routines and earlier
    /// picks left them.
    pub(super) holds_base_pick: bool,
    /// A turn's motion that starts while the draw runs. It plays on slot 0 only and leaves the draw the others.
    pub(super) turn_over_draw: bool,
}

/// How far the running draw or sheathe has got with its motions. A Motion stage registers its clips once, when it
/// fires, so a motion another pose has taken over is not asked for again: the reference starts `ink0` once
/// (docs/monster-windup-and-blend-check-implement-084c-w236-20261224.json, `weapon_draw`). Without this a turn clip
/// (`@tl0`, `@tr0`) started just after the draw handed the pose back to the draw, which began its clip again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct EngageOverlayProgress {
    sheathing: bool,
    /// Motions the routine had started by this frame.
    started: usize,
    /// Of those, how many the pose has played.
    played: usize,
    /// Of those, how many another pose has taken over.
    taken: usize,
    /// That other pose is a turn's, so slot 1 still plays the motion ([`MotionSelection::turn_over_draw`]).
    shared_with_turn: bool,
}

impl EngageOverlayProgress {
    /// The motions of `started` that are still the draw's or sheathe's to play.
    fn remaining(
        &mut self,
        engage: EngageMachine,
        mut started: Vec<StageMotion>,
    ) -> Vec<StageMotion> {
        let sheathing = match engage {
            EngageMachine::Drawing { .. } => false,
            EngageMachine::Sheathing { .. } => true,
            EngageMachine::NotEngaged | EngageMachine::Engaged => {
                *self = Self::default();
                return started;
            }
        };
        if sheathing != self.sheathing {
            *self = Self {
                sheathing,
                ..Self::default()
            };
        }
        self.started = started.len();
        started.drain(..self.taken.min(started.len()));
        started
    }

    /// Whether the routine that ran on the last frame has played out: a draw ends engaged and a
    /// sheathe ends not engaged.
    fn ran_out(&self, engage: EngageMachine) -> bool {
        self.started > 0
            && match engage {
                EngageMachine::Engaged => !self.sheathing,
                EngageMachine::NotEngaged => self.sheathing,
                EngageMachine::Drawing { .. } | EngageMachine::Sheathing { .. } => false,
            }
    }

    /// Whether the routine has started a motion that the pose has not shown.
    fn starts_motion(&self) -> bool {
        self.started > self.played
    }

    /// Whether the running draw plays on under a turn's motion, or under the idle that followed it.
    pub(super) fn shared_with_turn(&self) -> bool {
        self.shared_with_turn
    }

    /// Records which tier won this frame's pose, and whether a turn's motion won it from a running draw.
    fn settle(&mut self, tier: PoseTier, turn_over_draw: bool) {
        match tier {
            PoseTier::EngageOverlay => {
                self.played = self.started;
                self.shared_with_turn = false;
            }
            PoseTier::Action | PoseTier::Death => {
                self.taken = self.played;
                self.shared_with_turn = turn_over_draw && self.played > 0;
            }
            _ => {}
        }
    }
}

/// The clip sets a selection resolves against.
#[derive(Clone, Copy)]
pub(super) struct ClipSets<'a> {
    pub(super) animations: &'a [SkeletonAnimation],
    pub(super) battle_clips: &'a [SkeletonAnimation],
    pub(super) action_clips: &'a [SkeletonAnimation],
    pub(super) role_admission: AnimationRoleAdmission,
}

impl<'a> ClipSets<'a> {
    /// Skill-DAT (localDir) clips win over the actor's own pose set, per XIM resolution order.
    /// The battle set joins them only while the selection uses it.
    pub(super) fn matches(self, use_battle: bool, id: DatId) -> Vec<&'a SkeletonAnimation> {
        let overlay: &[SkeletonAnimation] = if use_battle { self.battle_clips } else { &[] };
        let matches = if !self.action_clips.is_empty() {
            pose_clip_matches(
                self.animations,
                self.action_clips.iter().chain(overlay.iter()),
                id,
            )
        } else {
            pose_clip_matches(self.animations, overlay.iter(), id)
        };
        matches
            .into_iter()
            .filter(|clip| self.role_admission.animation_slot(clip.id).is_some())
            .collect()
    }
}

impl MotionSelection {
    /// The clips this selection plays, one per admitted slot.
    pub(super) fn clips<'a>(&self, sets: ClipSets<'a>) -> Vec<&'a SkeletonAnimation> {
        let resolve = |id: DatId| sets.matches(self.use_battle, id);

        // A chosen tier resolved to a usable chunk above, so this is non-empty unless we fell
        // through every tier and the idle family itself (ffxi-actor/src/actor_state.rs
        // idle_animation_id) is missing from the model.
        let mut matches: Vec<&SkeletonAnimation> = resolve(self.id);
        // Every motion the draw or sheathe has started plays at once, a later start taking the slots it shares with an
        // earlier one, the way each Motion stage registers its own clips when it fires.
        if matches!(self.tier, PoseTier::EngageOverlay) && self.engage_overlay.len() > 1 {
            let slot_of = |clip: &SkeletonAnimation| {
                sets.role_admission
                    .animation_slot(clip.id)
                    .expect("admitted clip")
            };
            let mut layers: Vec<&SkeletonAnimation> = Vec::new();
            for motion in &self.engage_overlay {
                for clip in resolve(motion.clip) {
                    layers.retain(|held| slot_of(held) != slot_of(clip));
                    layers.push(clip);
                }
            }
            matches = layers;
        }
        if self.turn_over_draw {
            matches.retain(|clip| sets.role_admission.animation_slot(clip.id) == Some(0));
        }
        matches
    }

    /// The finite pass count this selection plays, or None for a loop. An action's own count
    /// wins; death, special, engage, resolved fishing and one-shot rest poses play once and hold.
    pub(super) fn finite_loops(&self, action: Option<&ActionPlayback>) -> Option<u32> {
        let one_shot_fishing = matches!(self.tier, PoseTier::Fishing)
            && matches!(self.fishing, Some(fc) if !fc.looping);
        action.and_then(|a| a.num_loops).or((one_shot_fishing
            || self.one_shot_rest
            || matches!(self.tier, PoseTier::Death)
            || matches!(self.tier, PoseTier::Special)
            || matches!(self.tier, PoseTier::EngageOverlay))
        .then_some(1))
    }
}

/// Whether a one-shot action that ended on a dying actor replaced its base clip, so the corpse
/// starts `cor?` (hebi at10 over btl0: cor0 one frame after at10 finished). An action in another
/// slot (at45) leaves the base clip playing under it, and the corpse keeps that clip. A model
/// whose `dead` routine plays a clip keeps that routine's pose.
pub(super) fn replaced_base_at_death(
    action_slot: Option<usize>,
    base_slot: Option<usize>,
    ships_death_routine: bool,
) -> bool {
    !ships_death_routine && action_slot.is_some() && action_slot == base_slot
}

fn ships_clip(
    animations: &[SkeletonAnimation],
    battle_clips: &[SkeletonAnimation],
    id: DatId,
) -> bool {
    animations
        .iter()
        .chain(battle_clips)
        .any(|clip| clip.id.parameterized_match(&id))
}

fn has_corpse_clip(animations: &[SkeletonAnimation], battle_clips: &[SkeletonAnimation]) -> bool {
    ships_clip(animations, battle_clips, actor_state::corpse_pose_id())
}

/// The draw or sheathe owns the pose with every motion its routine has started by now, the routines it starts
/// included ([`engage_timeline`]): with a weapon in each hand, both hands' routines at once. A routine that yields no
/// motion at all names its miss.
fn engage_overlay_motions(
    engage: EngageMachine,
    engage_routines: EngageRoutines,
    routines: &HashMap<DatId, Scheduler>,
    rejected_routines: &[ffxi_dat::resource_dir::RejectedRoutine],
    battle_clips: &[SkeletonAnimation],
    animations: &[SkeletonAnimation],
    (world_id, name, model_dat): (u32, Option<&str>, &str),
) -> Vec<StageMotion> {
    match engage {
        EngageMachine::Drawing { remaining } | EngageMachine::Sheathing { remaining } => {
            let routine = if matches!(engage, EngageMachine::Drawing { .. }) {
                engage_routines.draw
            } else {
                engage_routines.sheathe
            };
            let timeline = engage_timeline(routine, routines, engage_routines);
            if timeline.motions.is_empty() {
                if let Err(miss) =
                    routine_motion_lookup(routines, rejected_routines, routine, false)
                {
                    routine_motion_miss(world_id, name.unwrap_or("-"), model_dat, routine, &miss);
                }
                Vec::new()
            } else {
                let elapsed =
                    (engage_window(&timeline, battle_clips, animations) - remaining).max(0.0);
                timeline
                    .motions
                    .iter()
                    .filter(|&&(start, _)| start <= elapsed)
                    .map(|&(_, motion)| motion)
                    .collect()
            }
        }
        _ => Vec::new(),
    }
}

/// Whether a swing that ends on a dying actor keeps its last frame: it replaced the base clip and
/// no corpse clip can take over. The reference starts no clip at such a death
/// (docs/world-render-retrial-observations-20261221.json, row2_selh_3094).
fn swing_holds_at_death(
    action_slot: Option<usize>,
    base_slot: Option<usize>,
    ships_death_routine: bool,
    animations: &[SkeletonAnimation],
    battle_clips: &[SkeletonAnimation],
) -> bool {
    replaced_base_at_death(action_slot, base_slot, ships_death_routine)
        && !has_corpse_clip(animations, battle_clips)
}

fn end_layers_after_current_loop(coordinator: &mut SkeletonAnimationCoordinator, clip: DatId) {
    for ctx in coordinator
        .animations
        .iter_mut()
        .flatten()
        .filter_map(|animator| animator.current_animation.as_mut())
        .filter(|ctx| ctx.animation.id.parameterized_match(&clip))
    {
        ctx.loop_params.num_loops = Some(1);
    }
}

/// Skeleton frames a repeated motion may outlast its countdown while its layers finish their
/// loops. It bounds the wait for a layer longer than the clip that set the countdown.
const LOOP_COUNT_GRACE_FRAMES: f32 = 4.0;

/// Whether a layer playing `clip` for `num_loops` loops has yet to complete them. While the
/// prepared queue owns the actor, its nodes are the layers.
fn layers_still_looping(
    coordinator: &SkeletonAnimationCoordinator,
    prepared: Option<&ffxi_actor::motion_queue::MotionQueue>,
    clip: DatId,
    num_loops: Option<u32>,
) -> bool {
    let Some(loops) = num_loops.filter(|&loops| loops > 1) else {
        return false;
    };
    if let Some(queue) = prepared {
        use ffxi_actor::motion_queue::{MotionRole, MOTION_ROLE_COUNT};
        return (0..MOTION_ROLE_COUNT)
            .filter_map(|index| MotionRole::try_from(index).ok())
            .flat_map(|role| queue.node_extents(role))
            .any(|(state, _)| {
                state.clip.parameterized_match(&clip)
                    && u32::try_from(state.requested_loops) == Ok(loops)
                    && state.remaining_loops >= 0
            });
    }
    coordinator
        .animations
        .iter()
        .flatten()
        .filter_map(|animator| animator.current_animation.as_ref())
        .any(|ctx| {
            ctx.animation.id.parameterized_match(&clip)
                && ctx.loop_params.num_loops == num_loops
                && !ctx.is_finished_one_shot()
        })
}

/// Whether a repeated motion waits until its layers have played every loop: the coordinator
/// counts a wrap after the countdown check, and a layer's playhead can trail the countdown by a
/// pass.
fn final_wrap_pending(
    coordinator: &SkeletonAnimationCoordinator,
    queue: Option<&ffxi_actor::motion_queue::MotionQueue>,
    act: &ActionPlayback,
) -> bool {
    act.remaining > -LOOP_COUNT_GRACE_FRAMES
        && layers_still_looping(coordinator, queue, act.clip_id, act.num_loops)
}

/// Whether an event gesture keeps the pose past its countdown: until its body clip has shown its
/// last frame, until the next Motion stage of its routine starts, or without limit when the
/// routine holds its end or the actor drives the event camera
/// ([`FfxiRenderActor::set_drives_event_camera`]).
fn holds_event_end(
    event: Option<EventMotion>,
    drives_camera: bool,
    act: &ActionPlayback,
    queue: Option<&ffxi_actor::motion_queue::MotionQueue>,
) -> bool {
    let body = ffxi_actor::motion_queue::MotionRole::try_from(0).expect("body role");
    event.is_some_and(|event| {
        let still_plays = || {
            queue
                .and_then(|queue| queue.nodes(body).last())
                .is_some_and(|node| {
                    node.clip.parameterized_match(&act.clip_id) && node.remaining_loops >= 0
                })
        };
        drives_camera
            || event.holds_end
            || (act.remaining > -event.end_hold_frames()
                && (event.precedes_motion || still_plays()))
    })
}

/// Selection state stepped before the tier chain runs.
struct SteppedSelection {
    action_id: Option<DatId>,
    action_just_ended: bool,
    one_pass_ended: bool,
    shared_draw_ended: bool,
    engage_overlay: Vec<StageMotion>,
    fishing: Option<actor_state::FishingClip>,
    special_clip_id: Option<DatId>,
    dead: bool,
    collapse_id: Option<DatId>,
}

fn step_selection_state(
    actor: &mut FfxiRenderActor,
    elapsed_frames: f32,
    animation_locked: bool,
    name: Option<&str>,
) -> SteppedSelection {
    // A gesture that has ended must not lend its hold to the next action.
    let event_motion = actor.event_motion.filter(|_| actor.action.is_some());
    actor.event_motion = event_motion;
    let FfxiRenderActor {
        animations,
        battle_clips,
        routines,
        inputs,
        current_clip,
        death_phase,
        coordinator,
        corpse_hold,
        routine_corpse,
        death_deferred,
        deferred_action_slot,
        death_holds_action,
        dead_motion_by_mode,
        dead_effect_by_mode,
        prepared_motion,
        seen_alive,
        bodiless_corpse,
        engage,
        action,
        action_clips,
        engage_routines,
        engage_overlay_progress,
        rejected_routines,
        model_dat,
        drives_camera,
        wire_animation,
        ..
    } = actor;
    let animations: &[SkeletonAnimation] = animations;
    let battle_clips: &[SkeletonAnimation] = battle_clips;

    // A model whose `dead` routine plays no clip has nothing to replace its pose at death, so it
    // keeps the idle of its last living frame (actor_state::corpse_idle). That covers a model
    // with no `dead` routine, one whose branches fall away for its mode (hebi 1151, hen- 1554) and
    // one whose `dead` routine names only clips the model lacks (selh 3094: `ded?`, `cor?`).
    // The update that reports the death can also drop the engage state, so the hold is taken
    // before that update applies.
    let mode = usize::from(inputs.special.sub & 3);
    inputs.ships_death_routine = *dead_motion_by_mode[mode].get_or_insert_with(|| {
        routines.contains_key(&actor_state::death_routine_id())
            && crate::routine_timeline::routine_plays_shipped_clip(
                routines,
                &actor_state::death_routine_id().0,
                mode as u8,
                |id| ships_clip(animations, battle_clips, id),
            )
    });
    *bodiless_corpse = apply_built_dead(inputs, seen_alive, corpse_hold, animations, battle_clips);
    if !inputs.ships_death_routine && !inputs.dead && !*routine_corpse {
        *corpse_hold = actor_state::idle_animation_id(inputs).first().copied();
    }
    // A one-shot that replaced the base clip, ended on an actor whose death waited for it, and
    // left no `dead` routine clip behind: the reference starts `cor?` at frame 0. A base clip
    // that still plays under the action (a different slot) stays.
    if inputs.dead {
        // A `dead` routine that plays its clips from a spell-effect DAT (cats 28: gh00, gh10) holds
        // no living idle. Once those clips end, `btl?` would replay under the faded body.
        let effect_driven = *dead_effect_by_mode[mode].get_or_insert_with(|| {
            routines.contains_key(&actor_state::death_routine_id())
                && crate::routine_timeline::routine_plays_spell_effect(
                    routines,
                    &actor_state::death_routine_id().0,
                    mode as u8,
                )
        });
        if effect_driven && !inputs.ships_death_routine {
            *corpse_hold = Some(actor_state::corpse_pose_id());
        }
        let base_slot =
            corpse_hold.and_then(|hold| coordinator.role_admission().animation_slot(hold));
        if replaced_base_at_death(
            deferred_action_slot.take(),
            base_slot,
            inputs.ships_death_routine,
        ) && has_corpse_clip(animations, battle_clips)
        {
            *corpse_hold = Some(actor_state::corpse_pose_id());
        }
    } else if !*death_deferred {
        *deferred_action_slot = None;
        *death_holds_action = false;
    }
    inputs.corpse_hold = *corpse_hold;
    inputs.routine_corpse = *routine_corpse;

    let action_pre = action.is_some();
    let mut one_pass_ended = false;
    // Moving ends an item preparation at once, before the server's interruption arrives. The
    // reference shows running 0.07-0.14 s after key down and receives `spit` 0.72 s after it
    // (docs/item-use-precision-observations.json `interrupt`). The pose does not come back
    // when the actor stops; the later `spit` finds nothing to drop.
    // A clip with no routine end also goes at a death and with the status it started under.
    if action.is_some_and(|a| {
        (inputs.moving && a.item_preparation)
            || a.unended_from
                .is_some_and(|status| inputs.dead || status != *wire_animation)
    }) {
        *action = None;
        action_clips.clear();
    }
    let action_id = match action.as_mut() {
        Some(act) => {
            act.remaining -= elapsed_frames;
            act.elapsed += elapsed_frames;
            advance_swing_chain(act, battle_clips, animations);
            // While an AnimationLock is held (StageKind::AnimationLock, ffxi-dat/src/scheduler.rs),
            // the routine's Motion stage owns the clip: keep it selected past its own length
            // instead of releasing to idle. One-shots pin their end frame in the coordinator
            // (num_loops = 1), so this is what holds a buried/emerged pose until the lock lapses.
            let queue = prepared_motion.as_ref().map(|state| &state.queue);
            let end_pending = final_wrap_pending(coordinator, queue, act)
                || holds_event_end(event_motion, *drives_camera, act, queue);
            if act.remaining <= 0.0 && !animation_locked && !end_pending {
                match act.settle {
                    Some(settled) => {
                        act.take_stage(settled);
                        if !act.item_preparation {
                            act.authored_rate = fitted_clip_rate(
                                battle_clips,
                                animations,
                                settled.clip,
                                settled.duration,
                            );
                        }
                        act.settle = None;
                        act.looping = true;
                        act.num_loops = None;
                        act.remaining = CAST_TIMEOUT_FRAMES;
                        Some(settled.clip)
                    }
                    None => {
                        let slot = coordinator.role_admission().animation_slot(act.clip_id);
                        let base = corpse_hold
                            .and_then(|hold| coordinator.role_admission().animation_slot(hold));
                        if *death_deferred
                            && swing_holds_at_death(
                                slot,
                                base,
                                inputs.ships_death_routine,
                                animations,
                                battle_clips,
                            )
                        {
                            *death_holds_action = true;
                            act.remaining = f32::INFINITY;
                            act.num_loops = Some(1);
                            end_layers_after_current_loop(coordinator, act.clip_id);
                            Some(act.clip_id)
                        } else {
                            if *death_deferred {
                                *deferred_action_slot = slot;
                            }
                            *action = None;
                            action_clips.clear();
                            one_pass_ended = true;
                            None
                        }
                    }
                }
            } else {
                Some(act.clip_id)
            }
        }
        None => None,
    };
    // The frame the action's clip loses the pose: its slot must hand over to
    // the idle selection at once (below) instead of waiting for the clip to
    // finish looping, which a hold loop never does on its own.
    let action_just_ended = action_pre && action.is_none();

    let started_motions = engage_overlay_motions(
        *engage,
        *engage_routines,
        routines,
        rejected_routines,
        battle_clips,
        animations,
        (actor.world_id, name, model_dat),
    );
    let overlay_ended = engage_overlay_progress.ran_out(*engage) && !inputs.dead;
    let shared_draw_ended =
        overlay_ended && !one_pass_ended && engage_overlay_progress.shared_with_turn();
    one_pass_ended |= overlay_ended;
    let engage_overlay = engage_overlay_progress.remaining(*engage, started_motions);

    // research/xim Actor.kt (updateFishingState) — the fishing macro-pose overrides
    // locomotion/idle/rest. fsh0 (cast/wait) and fsh1 (fighting) loop; fsh2..fsh6
    // (resolution) play once and hold (see the one-shot handling below).
    //
    // `fsh<n>` is a routine, not a clip: retail enqueues it as a model routine and
    // the routine's first Motion stage names the real `fh<n>?` animation. Looking
    // the routine id up in `animations` directly matches nothing, which is why the
    // pose never played.
    //
    // The tier only follows a fishing routine; it never starts the pose. A cast queues `fsh0`
    // before this pass, and its first Motion stage `fh0?` starts after it. Taking the tier
    // from idle would show the wait clip `fh1?` for a few frames before `fh00`. The reference
    // goes from idle straight to `fh00`
    // (docs/fishing-idle-nudge-fsh7-9-retrial-survey-131d-w513-20261209.json). A model that
    // has just loaded has no clip yet and takes the tier at once.
    let follows_fishing_routine =
        current_clip.is_none_or(|(held, _)| is_fishing_routine_motion(routines, held));
    let fishing = inputs
        .fishing_phase
        .filter(|_| follows_fishing_routine)
        .and_then(actor_state::fishing_clip)
        .and_then(|fc| {
            // crate::fishing_rod queues the whole `fsh<n>` routine on the angler and its rod,
            // so this tier only holds what follows it: the routine's last Motion stage, looped
            // for cast/wait and fighting, played once and held for a result.
            let motion = match routine_motion_lookup(routines, rejected_routines, fc.id, true) {
                Ok(clip) => clip,
                Err(miss) => {
                    routine_motion_miss(
                        actor.world_id,
                        name.unwrap_or("-"),
                        model_dat,
                        fc.id,
                        &miss,
                    );
                    None
                }
            };
            motion.map(|id| actor_state::FishingClip {
                id,
                looping: fc.looping,
            })
        });

    // Special-pose override: the wire's animationsub names a routine
    // (init/ini1/ini2/ini3) and retail plays it on this model through its named-play slots; the
    // resolver walks the model DAT, so a name the model does not ship is a no-op. The pose pass
    // asks for that routine's first Motion stage clip; models without the routine (or without a
    // usable chunk for it) fall through to locomotion like any other miss. No per-mob
    // interpretation: what the sub value does on this model is defined by its DAT alone (the
    // wire-state machine is ffxi-actor/src/actor_state.rs next_special_pose).
    //
    // The pose is held by whichever retail mechanism is active: the wire slot (a sub change on a
    // live actor - the dig's buried pose, held until the sub clears or the resurface) or the
    // routine's own AnimationLock (the resurface's 'init' on retail's slot-less fresh actor).
    // Once both lapse the pose falls to idle even if the server keeps the sub set: the wire
    // carries no stop-animation signal, so nothing here waits for one.
    //
    // The wire slot holds only a routine whose lead motion is also its last one. In a routine
    // with a later Motion stage, that later stage is the settled pose: Om'yovra's
    // `ini2` follows `dwn?` with the down idle `1dl?` and sets idle and battle mode 1. Its pose
    // falls to locomotion when the lock lapses, which resolves the same down family. The
    // reference's hand-over frame between the two motions is not yet observed.
    let special_held = |routine: DatId| {
        animation_locked
            || (inputs.special.slot_held && routine_ends_on_lead_motion(routines, routine))
    };
    let special_clip_id = inputs
        .special
        .active_routine
        .filter(|&routine_name| special_held(DatId::from_name(&routine_name)))
        .and_then(|routine_name| {
            let routine = DatId::from_name(&routine_name);
            match routine_motion_lookup(routines, rejected_routines, routine, false) {
                Ok(clip) => clip,
                Err(miss) => {
                    routine_motion_miss(
                        actor.world_id,
                        name.unwrap_or("-"),
                        model_dat,
                        routine,
                        &miss,
                    );
                    None
                }
            }
        });

    let (dead, collapse_id) =
        advance_collapse(inputs, routines, animations, death_phase, elapsed_frames);
    SteppedSelection {
        action_id,
        action_just_ended,
        one_pass_ended,
        shared_draw_ended,
        engage_overlay,
        fishing,
        special_clip_id,
        dead,
        collapse_id,
    }
}

/// Steps the death phase. Returns whether the actor holds a corpse pose, and the collapse clip
/// while it plays.
///
/// The collapse heads the selection chain, above any action in flight. When its timer expires the
/// held `cor?` takes over through the locomotion tier ([`actor_state::next_death_phase`]). A
/// missing collapse clip would leave the corpse waiting on a pose that does not draw, so an actor
/// whose model lacks `ded?` settles straight to the held `cor?`.
fn advance_collapse(
    inputs: &ActorAnimInputs,
    routines: &HashMap<DatId, Scheduler>,
    animations: &[SkeletonAnimation],
    death_phase: &mut actor_state::DeathPhase,
    elapsed_frames: f32,
) -> (bool, Option<DatId>) {
    let dead = actor_state::corpse_pose_selected(inputs);
    let collapse = (dead && inputs.dead)
        .then(|| death_collapse_clip(routines))
        .flatten()
        .filter(|(id, _)| {
            animations
                .iter()
                .any(|clip| clip.id.parameterized_match(id))
        });
    *death_phase = actor_state::next_death_phase(
        *death_phase,
        dead,
        collapse.map_or(0.0, |(_, frames)| frames),
        elapsed_frames,
    );
    let collapse_id = match *death_phase {
        actor_state::DeathPhase::Collapsing { .. } => collapse.map(|(id, _)| id),
        _ => None,
    };
    (dead, collapse_id)
}

/// A swing routine that authors several Motion stages plays each in turn, once: the next stage
/// takes the clip when the action's elapsed frames reach its start, fitted to its duration.
fn advance_swing_chain(
    act: &mut ActionPlayback,
    battle_clips: &[SkeletonAnimation],
    animations: &[SkeletonAnimation],
) {
    let Some(next) = act.chain[0].filter(|c| act.elapsed >= c.start) else {
        return;
    };
    act.take_stage(next.stage);
    act.chain = [act.chain[1], None];
    match fitted_clip_rate(
        battle_clips,
        animations,
        next.stage.clip,
        next.stage.duration * next.speed,
    ) {
        Some(rate) => {
            act.authored_rate = Some(rate * next.speed);
            act.remaining = (next.stage.duration * 0.5).max(1.0);
        }
        None => {
            act.authored_rate = None;
            act.remaining = rest_clip_len_frames(battle_clips, next.stage.clip)
                .max(rest_clip_len_frames(animations, next.stage.clip))
                .max(1.0);
        }
    }
}

/// An actor built while its status is dead has no alive-to-dead transition. It starts no `dead`
/// routine and holds only the base `cor?` clip. Returns whether its family lacks that clip, so it
/// has no motion layer and draws no body.
fn apply_built_dead(
    inputs: &mut ActorAnimInputs,
    seen_alive: &mut bool,
    corpse_hold: &mut Option<DatId>,
    animations: &[SkeletonAnimation],
    battle_clips: &[SkeletonAnimation],
) -> bool {
    if !inputs.dead {
        *seen_alive = true;
    }
    let built_dead = inputs.dead && !*seen_alive && inputs.owner_is_none;
    if built_dead {
        inputs.ships_death_routine = true;
        *corpse_hold = None;
    }
    built_dead && {
        let corpse = actor_state::corpse_idle(inputs).unwrap_or_default();
        !corpse.iter().any(|id| {
            animations
                .iter()
                .chain(battle_clips)
                .any(|clip| clip.id.parameterized_match(id))
        })
    }
}

/// Fills the base slot for this selection and returns whether the base pick is held back. The
/// body draws once any tier has resolved; the terminal fallback does not count. In the settled
/// state the reference requests no base motion, so only a routine or action tier names a pose
/// (docs/settled-state-base-motion-reading-implement-d433-w185-20261226.json). A model that has
/// drawn nothing and whose arrival plays no motion takes the plain idle instead, so that it has
/// a pose.
fn step_motion_slot(
    slot: &mut MotionSlot,
    animation: u8,
    chosen: Option<(DatId, bool, PoseTier)>,
    routines: &HashMap<DatId, Scheduler>,
    animations: &[SkeletonAnimation],
) -> bool {
    let holds = animation == SETTLED_STATE_ANIMATION
        && chosen.is_none_or(|(_, _, tier)| matches!(tier, PoseTier::Locomotion))
        && (*slot == MotionSlot::Filled || arrival_plays_a_motion(routines, animations));
    *slot = slot.after_selection(chosen.is_some() && !holds);
    holds
}

/// The rest the phase machine follows: `asked`, except while a sit-down or stand-up waits for an
/// emote motion, when the actor keeps the pose it is in.
fn rest_to_follow(
    asked: actor_state::RestKind,
    waits: Option<u8>,
    phase: RestPlayback,
) -> actor_state::RestKind {
    match (waits, phase) {
        (None, _) => asked,
        (Some(_), RestPlayback::Looping { kind }) => kind,
        (Some(_), _) => actor_state::RestKind::None,
    }
}

/// Steps this frame's selection state and names the pose. Both producers call it once per pose
/// pass, so the state machines advance the same way whichever producer plays the result.
pub(super) fn select_motion(
    actor: &mut FfxiRenderActor,
    elapsed_frames: f32,
    animation_locked: bool,
    name: Option<&str>,
) -> MotionSelection {
    let SteppedSelection {
        mut action_id,
        mut action_just_ended,
        mut one_pass_ended,
        shared_draw_ended,
        engage_overlay,
        fishing,
        special_clip_id,
        dead,
        collapse_id,
    } = step_selection_state(actor, elapsed_frames, animation_locked, name);
    if let Some(prepared) = actor.prepared_motion.as_ref() {
        actor.base_replay.observe(&prepared.queue);
    }
    actor.step_emote_motion(&mut action_id);
    let FfxiRenderActor {
        animations,
        battle_clips,
        routines,
        coordinator,
        inputs,
        current_clip,
        rest_phase,
        emote_before_sit_change,
        engage,
        action,
        base_pick,
        base_replay,
        baseline_motion,
        event_idle,
        event_motion,
        action_clips,
        side_step_latch,
        engage_overlay_progress,
        rejected_clips,
        model_dat,
        motion_slot,
        drives_camera,
        wire_animation,
        ..
    } = actor;
    // The draw is the later Motion stage, so it replaces the turn's clip instead of waiting for it.
    // The pose of a new status replaces the clip of a swing or a spell finish the same way: the
    // status has already waited for the busy stages of that routine.
    let draws = matches!(*engage, EngageMachine::Drawing { .. });
    let sheathes = matches!(*engage, EngageMachine::Sheathing { .. });
    let overlay_starts = (draws || sheathes) && engage_overlay_progress.starts_motion();
    let sits_down = !animation_locked && rest_phase.sits_down_for(inputs.rest);
    if action.as_ref().is_some_and(|a| {
        (a.turn && draws && overlay_starts) || (a.yields_to_status && (overlay_starts || sits_down))
    }) {
        *action = None;
        action_clips.clear();
        action_id = None;
    }
    // The chooser reads travel through the side-step flip latch, which steps every frame whatever tier ends
    // up owning the pose. It counts retail's rendered frames, so the skeleton-frame step is converted.
    let travel = side_step_latch.advance(
        inputs.travel(),
        elapsed_frames * kuluu_render_core::frame_clock::RETAIL_FPS / FRAME_RATE,
    );
    // The reference keeps the id of its last successful base pick and plays a new pick over
    // whatever holds the layers. A routine's Motion stage leaves that id unchanged
    // (docs/turn-routine-base-pick-20261221.json). No base pick is played while the actor is
    // animation-locked, so the last played id stays and the change is seen when the lock lapses
    // (docs/race-standing-swing-release-implement-1462-w65-20261222.json). An actor that drives the
    // event camera makes no base pick either ([`FfxiRenderActor::set_drives_event_camera`]).
    let stance_sets = ClipSets {
        animations,
        battle_clips,
        action_clips: &[],
        role_admission: coordinator.role_admission(),
    };
    let in_battle =
        !matches!(*engage, EngageMachine::NotEngaged) || inputs.engage_state.is_battle_idle();
    let locomotion = actor_state::selected_animation(inputs, travel);
    let pick = [
        Some(locomotion.id),
        other_gait_family(locomotion.id).filter(|_| !locomotion.idle),
    ]
    .into_iter()
    .flatten()
    .find(|&id| {
        stance_sets
            .matches(in_battle, id)
            .iter()
            .any(|a| is_usable_clip(a))
    });
    if let Some(pick) = pick.filter(|_| {
        !animation_locked && !*drives_camera && *wire_animation != SETTLED_STATE_ANIMATION
    }) {
        let changed = base_pick.replace(pick).is_some_and(|last| last != pick);
        // A dying actor keeps its swing: the death that waits for it decides what follows.
        // An event motion yields to a changed pick only: its own end is the action's countdown.
        // The end of a draw on slot 1 replays nothing either: the stance follows it.
        let replayed = changed
            || (base_replay.is_due()
                && event_motion.is_none()
                && !engage_overlay_progress.shared_with_turn());
        let yields = action
            .as_ref()
            .is_some_and(|a| a.yields_to_pick && (changed || !a.holds_through_replay));
        if replayed && !inputs.dead && yields {
            *action = None;
            // The base clip plays again even when it is the clip the queue was last asked for.
            baseline_motion.requested = None;
            action_clips.clear();
            action_id = None;
            action_just_ended = true;
        }
    }
    let sets = ClipSets {
        animations,
        battle_clips,
        action_clips,
        role_admission: coordinator.role_admission(),
    };
    let animations: &[SkeletonAnimation] = animations;

    let mut use_battle = action.is_some()
        || !matches!(*engage, EngageMachine::NotEngaged)
        || inputs.engage_state.is_battle_idle();
    // The collapse keeps the clip set it started on. A battle-set flip while `ded?` plays, such as
    // the death action ending a tick before the phase timer, re-registers every collapse layer.
    // The layer that has played out restarts, and replays the fall under the corpse pose.
    if let (Some(collapse), Some((held, held_battle))) = (collapse_id, *current_clip) {
        if held == collapse {
            use_battle = held_battle;
        }
    }
    // A held corpse pose keeps its clip set too. A model without a `dead` routine holds `btl?`
    // after the death drops the engage state, and its battle set is what draws it.
    if let (Some(hold), Some((held, held_battle))) =
        (inputs.corpse_hold.filter(|_| dead), *current_clip)
    {
        if held == hold {
            use_battle = held_battle;
        }
    }
    // The fishing tier keeps the clip set of the Motion stage it follows, for the same reason.
    // When a result routine's action ends, the set flips but the tier asks for the same clip.
    // A one-shot that has already played out would then replay a whole second pass.
    if let (Some(fc), Some((held, held_battle))) = (fishing, *current_clip) {
        if held == fc.id {
            use_battle = held_battle;
        }
    }
    let resolve = |id: DatId| sets.matches(use_battle, id);
    let usable = |matches: &[&SkeletonAnimation]| matches.iter().any(|a| is_usable_clip(a));

    let mut one_shot_rest = false;
    let try_tier = |id: DatId, is_idle: bool, tier: PoseTier| {
        if usable(&resolve(id)) {
            Some((id, is_idle, tier))
        } else {
            clip_miss(
                actor.world_id,
                name.unwrap_or("-"),
                model_dat,
                &id,
                rejected_clips,
                tier,
            );
            None
        }
    };
    let chosen = collapse_id
        .and_then(|id| try_tier(id, false, PoseTier::Death))
        .or_else(|| action_id.and_then(|id| try_tier(id, false, PoseTier::Action)))
        // The latest motion the draw or sheathe has started names the pose, so a start re-registers its layers.
        .or_else(|| {
            engage_overlay
                .iter()
                .rev()
                .find_map(|motion| try_tier(motion.clip, false, PoseTier::EngageOverlay))
        })
        .or_else(|| fishing.and_then(|fc| try_tier(fc.id, fc.looping, PoseTier::Fishing)))
        .or_else(|| special_clip_id.and_then(|id| try_tier(id, false, PoseTier::Special)))
        .or_else(|| {
            // SAFETY (ffxi-actor/src/actor_state.rs RestPhase): the rest state machine advances
            // only once selection reaches the Rest tier; a higher-priority override that
            // resolved above leaves it untouched.
            let standing_up = matches!(
                rest_phase,
                RestPlayback::Stopping { .. } | RestPlayback::Stood { .. }
            );
            let clip = advance_rest_phase(
                rest_phase,
                rest_to_follow(inputs.rest, *emote_before_sit_change, *rest_phase),
                routines,
                animations,
                elapsed_frames,
                inputs.stand_up_into_move && !inputs.moving,
            );
            one_pass_ended |= standing_up && clip.is_none();
            let id = clip?;
            let looping = matches!(rest_phase, RestPlayback::Looping { .. });
            let chosen = try_tier(id, looping, PoseTier::Rest)?;
            one_shot_rest = !looping;
            Some(chosen)
        })
        .or_else(|| {
            let s = locomotion;
            // The base clip of a camera actor goes on, whatever the actor's movement asks for.
            let kept = base_pick.filter(|&last| *drives_camera && last != s.id);
            if let Some(last) = kept {
                return try_tier(last, !is_gait_clip(last), PoseTier::Locomotion);
            }
            // An event's idle motion name replaces the standing idle only.
            s.idle
                .then_some(*event_idle)
                .flatten()
                .filter(|_| !inputs.dead && !s.id.starts_with("btl"))
                .and_then(|id| try_tier(id, true, PoseTier::Locomotion))
                .or_else(|| try_tier(s.id, s.idle, PoseTier::Locomotion))
                .or_else(|| {
                    // A model that ships only one gait family plays it for either pick.
                    let other = other_gait_family(s.id).filter(|_| !s.idle)?;
                    try_tier(other, false, PoseTier::Locomotion)
                })
        });

    let holds_base_pick =
        step_motion_slot(motion_slot, *wire_animation, chosen, routines, animations);

    let held_gait =
        chosen
            .is_none()
            .then_some(*current_clip)
            .flatten()
            .filter(|&(held, held_battle)| {
                keeps_after_failed_pick(inputs, held) && usable(&sets.matches(held_battle, held))
            });

    // Terminal fallback: even the lowest tier resolved to nothing, so fall back to the idle family
    // (ffxi-actor/src/actor_state.rs idle_animation_id; retail's behavior). If that too is empty
    // there is genuinely no usable clip in this model and current_clip stays untouched; that is
    // the frozen-mob signature CLIP_WARN reports.
    let (id, is_idle, tier) = match (chosen, held_gait) {
        (Some(c), _) => c,
        // The reference plays a corpse's held gait at the authored rate, as it plays an idle.
        (None, Some((held, _))) => (
            held,
            inputs.dead || !is_gait_clip(held),
            PoseTier::Locomotion,
        ),
        (None, None) => {
            let fallback = fallback_idle_id(inputs, |id| usable(&resolve(id)));
            clip_warn_once(
                actor.world_id,
                name.unwrap_or("-"),
                model_dat,
                &DatId::from_str("idl?"),
                "not_found",
            );
            (fallback, true, PoseTier::Locomotion)
        }
    };
    if let Some((_, held_battle)) = held_gait {
        use_battle = held_battle;
    }
    let turn_over_draw = matches!(tier, PoseTier::Action)
        && matches!(*engage, EngageMachine::Drawing { .. })
        && action.as_ref().is_some_and(|a| a.turn);
    engage_overlay_progress.settle(tier, turn_over_draw);
    let stage = match tier {
        PoseTier::EngageOverlay => engage_overlay
            .iter()
            .rfind(|motion| motion.clip == id)
            .copied(),
        PoseTier::Rest => stage_motion::rest_stage(routines, id),
        _ => None,
    };
    MotionSelection {
        id,
        is_idle,
        tier,
        use_battle,
        in_battle,
        action_just_ended,
        travel,
        special_clip_id,
        engage_overlay,
        stage,
        one_shot_rest,
        one_pass_ended,
        shared_draw_ended,
        fishing,
        holds_gait: held_gait.is_some() && !inputs.moving && !inputs.dead,
        holds_base_pick,
        turn_over_draw,
    }
}

/// Whether the last clip goes on after a pick that the model cannot play.
///
/// An engaged actor that stops asks for `btl?`. Reference observation
/// (docs/engaged-stop-held-gait-20261221.json): when the model cannot play it, the actor keeps the
/// gait clip it last played, at that clip's last rate, until the engage ends. A mover whose side
/// or back step is missing keeps its gait too; the reference keeps the old clip after any failed
/// pick, but that case is inferred, not observed.
fn keeps_after_failed_pick(inputs: &actor_state::ActorAnimInputs, held: DatId) -> bool {
    // A model with no death clip fails the corpse pick at death too, so the gait it dies in plays
    // on (docs/death-held-gait-implement-b978-w29-20261222.json).
    let keeps = if inputs.dead {
        !inputs.ships_death_routine
    } else {
        inputs.moving || inputs.engage_state.is_battle_idle()
    };
    // A variant-2 name the model lacks starts nothing, so the clip before it goes on.
    inputs.variant_two || (keeps && is_gait_clip(held))
}

/// The other straight-gait family of a walk or run pick, or `None` for any other clip. A model
/// that lacks the picked family plays the other one (Amaura, model 144, has `wlk?` and no `run?`).
fn other_gait_family(id: DatId) -> Option<DatId> {
    let name = id.as_str();
    match name.get(..3)? {
        "run" => Some(DatId::from_str("wlk?")),
        "wlk" => Some(DatId::from_str("run?")),
        _ => None,
    }
}

/// Whether a clip id names a gait family: walk, run, or a side or back step, in any mode variant.
fn is_gait_clip(id: DatId) -> bool {
    let name = id.as_str();
    name.get(1..3)
        .is_some_and(|stem| matches!(stem, "lk" | "un" | "vb"))
        || name.starts_with("mv")
        || matches!(name.get(..3), Some("ark" | "hsr"))
}

/// The clip an actor keeps when its chosen locomotion clip is missing: the first idle of its
/// current state that the model ships (`btl?` while engaged), else the plain `idl?`. A model with
/// no gait clips (mob model 1012 pursuing at 18 yalms) keeps its battle idle in the reference.
fn fallback_idle_id(
    inputs: &actor_state::ActorAnimInputs,
    usable: impl Fn(DatId) -> bool,
) -> DatId {
    actor_state::idle_animation_id(inputs)
        .into_iter()
        .find(|&id| usable(id))
        .unwrap_or_else(|| DatId::from_str("idl?"))
}

/// Starts or advances the weapon-hold routines. The engage machine stepped before this pass: a
/// flip onto the engaged side started the draw, a flip off it the sheathe, and that routine's
/// hold changes, and a draw's engaged flag, run from here ([`WeaponHolds`]).
pub(super) fn step_weapon_holds(actor: &mut FfxiRenderActor, elapsed_frames: f32) {
    let FfxiRenderActor {
        routines,
        engage,
        weapon_holds,
        engage_routines,
        ..
    } = actor;

    let engaged_side = matches!(
        *engage,
        EngageMachine::Drawing { .. } | EngageMachine::Engaged
    );
    if engaged_side != weapon_holds.drawn {
        let routine = if engaged_side {
            engage_routines.draw
        } else {
            engage_routines.sheathe
        };
        weapon_holds.start(
            engaged_side,
            engage_timeline(routine, routines, *engage_routines),
        );
    } else {
        weapon_holds.advance(elapsed_frames);
    }
}

#[cfg(test)]
mod fallback_idle_tests {
    use super::*;

    #[test]
    fn engaged_mover_without_gait_clips_keeps_battle_idle() {
        let inputs = actor_state::ActorAnimInputs {
            moving: true,
            engage_state: actor_state::EngageAnimationState::Engaged,
            ..Default::default()
        };
        let btl = DatId::from_str("btl?");
        let id = fallback_idle_id(&inputs, |id| id == btl);
        assert_eq!(id, btl);
        let id = fallback_idle_id(&inputs, |_| false);
        assert_eq!(id, DatId::from_str("idl?"));
    }

    #[test]
    fn a_missing_gait_family_falls_to_the_other_one() {
        assert_eq!(
            other_gait_family(DatId::from_str("run?")),
            Some(DatId::from_str("wlk?"))
        );
        assert_eq!(
            other_gait_family(DatId::from_str("wlk0")),
            Some(DatId::from_str("run?"))
        );
        assert_eq!(other_gait_family(DatId::from_str("mvl?")), None);
        assert_eq!(other_gait_family(DatId::from_str("idl?")), None);
    }
}
