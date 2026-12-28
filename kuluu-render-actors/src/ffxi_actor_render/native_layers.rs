//! Native selection playback: registers a selection's clips into the skeleton coordinator,
//! with held crossfades, matched idle settling and turn-toward-target transitions.

use super::*;

/// The coordinator state one selection change registers into.
pub(super) struct NativeLayers<'a> {
    pub(super) coordinator: &'a mut SkeletonAnimationCoordinator,
    pub(super) registered_slots: &'a mut [Option<(DatId, bool)>; 8],
    pub(super) pending_idle_registrations: &'a mut [Option<(DatId, bool)>; 8],
    pub(super) animations: &'a [SkeletonAnimation],
    pub(super) battle_clips: &'a [SkeletonAnimation],
    pub(super) role_admission: AnimationRoleAdmission,
}

/// The clip rate of a selection that registers over the live layers: a presentation-paced gait, or
/// the gait pick after the event end. None leaves the other registrations.
pub(super) fn live_retarget_rate(
    presentation: Option<f32>,
    event_hand_back: &mut bool,
    tier: PoseTier,
) -> Option<f32> {
    let hand_back = std::mem::take(event_hand_back);
    if !matches!(tier, PoseTier::Locomotion) {
        return None;
    }
    // Rate 1 after the event end: the frame step already carries the gait's rate.
    presentation.or(hand_back.then_some(1.0))
}

/// A presentation-paced locomotion selection: each new layer plays at the presentation rate.
pub(super) fn register_presentation_locomotion(
    layers: NativeLayers<'_>,
    matches: &[&SkeletonAnimation],
    is_idle: bool,
    rate: f32,
) {
    let NativeLayers {
        coordinator,
        registered_slots,
        battle_clips,
        role_admission,
        ..
    } = layers;

    for &clip in matches {
        let slot = role_admission
            .animation_slot(clip.id)
            .expect("admitted clip");
        let from_battle = battle_clips.iter().any(|b| std::ptr::eq(b, clip));
        if !slot_keeps_clip(coordinator, registered_slots, slot, (clip.id, from_battle)) {
            coordinator.register_locomotion_animation(
                clip.clone(),
                if is_idle { 1.0 } else { rate },
                LOCOMOTION_XFADE_IN,
            );
            registered_slots[slot] = Some((clip.id, from_battle));
        }
    }
}

pub(super) fn register_idle_layers(
    layers: NativeLayers<'_>,
    matches: &[&SkeletonAnimation],
    action_just_ended: bool,
) {
    let NativeLayers {
        coordinator,
        registered_slots,
        pending_idle_registrations,
        battle_clips,
        role_admission,
        ..
    } = layers;

    // A stop settles instead of playing out: the locomotion on screen is frozen at this
    // tick and idle rises from its own key frame closest to that pose. Letting the held
    // gait keep running under the crossfade made limbs wind back past what they were
    // holding before landing forward in idle - 15-30 deg of fresh swing after release
    // against holds of 20 deg or less, on spine and arm joints alike
    // (`stopping_a_held_movement_never_winds_the_arms_up_after_release`). Every settling
    // layer enters on the one frame closest over all of them: legs, upper body and waist
    // idle are one authored motion, and a frame matched per layer plays them out of step.
    let mut settling = Vec::new();
    for &clip in matches {
        let slot = role_admission
            .animation_slot(clip.id)
            .expect("admitted clip");
        let from_battle = battle_clips.iter().any(|b| std::ptr::eq(b, clip));
        if slot_keeps_clip(coordinator, registered_slots, slot, (clip.id, from_battle)) {
            continue;
        }
        if let Some(outgoing) = settling_locomotion(coordinator, slot) {
            settling.push((outgoing, clip));
        }
    }
    let shared_start = matched_idle_start(&settling);
    for &clip in matches {
        let slot = role_admission
            .animation_slot(clip.id)
            .expect("admitted clip");
        let from_battle = battle_clips.iter().any(|b| std::ptr::eq(b, clip));
        if slot_keeps_clip(coordinator, registered_slots, slot, (clip.id, from_battle)) {
            continue;
        }
        let settled_from =
            shared_start.filter(|_| settling_locomotion(coordinator, slot).is_some());
        let accepted = if action_just_ended {
            coordinator.register_idle_animation_eager(clip.clone())
        } else if let Some(frame) = settled_from {
            coordinator.register_idle_animation_matched(clip.clone(), frame, LOCOMOTION_XFADE_IN)
        } else {
            coordinator.register_idle_animation(clip.clone(), true)
        };
        // A declined handover is not a registration: the slot still holds whoever refused it,
        // so record the request as outstanding rather than satisfied.
        if accepted {
            registered_slots[slot] = Some((clip.id, from_battle));
            pending_idle_registrations[slot] = None;
        } else {
            pending_idle_registrations[slot] = Some((clip.id, from_battle));
        }
    }
}

pub(super) fn register_selected_layers(
    layers: NativeLayers<'_>,
    selection: &MotionSelection,
    matches: &[&SkeletonAnimation],
    action: Option<ActionPlayback>,
    input_travel: actor_state::Direction,
    locked_on: bool,
) {
    let NativeLayers {
        coordinator,
        registered_slots,
        animations,
        battle_clips,
        role_admission,
        ..
    } = layers;
    let &MotionSelection {
        id: selected_id,
        tier: selected_tier,
        travel,
        ..
    } = selection;

    // research/xim EffectRoutineInterpolatedEffects.kt SkeletonAnimationInstance loopParams — when the pose came from
    // a completion motion, honor its parsed transition + loop params; otherwise use the
    // locomotion crossfade defaults.
    let action = action.filter(|a| a.clip_id == selected_id);
    // Locked on, a crossfade into a side step turns toward the target
    // (`a_crossfade_toward_the_target_turns_through_it_and_any_other_the_short_way` in ffxi-actor), and so does
    // the straight gait the flip latch shows between two side steps while the travel is still to a side: it is
    // the first half of the flip. From the gait or a stop the short way already passes through the target, so
    // only a flip comes at it from the far side. A release into the gait keeps the short route: measured on
    // Hume M, routing wide pairs long-way swings the chest chain 30+ deg/tick past anything the gait itself
    // reaches.
    let flip_shows_straight = travel == actor_state::Direction::Forward
        && matches!(
            input_travel,
            actor_state::Direction::Left | actor_state::Direction::Right
        );
    let turn_toward_target = locked_on && (brings_in_side_step(selected_id) || flip_shows_straight);
    let tp = TransitionParams {
        transition_in_time: action.map_or(LOCOMOTION_XFADE_IN, |a| a.transition_in),
        transition_out_time: action.map_or(LOCOMOTION_XFADE_OUT, |a| a.transition_out),
        in_step: action.is_none() && matches!(selected_tier, PoseTier::Locomotion),
        turn_toward_target,
        // What faces the target is the actor's standing pose from its own sets: the walker keeps the target
        // dead ahead, and that pose stands square to it. Engaged, the gait and stance a slot holds are the
        // battle set's, authored side-on (Hume M's weapon blocks turn the stance's chest 21 to 33 deg off the
        // root and the battle run's up to 52, against 2 deg standing); measured from a side-on gait, Mithra's
        // flip went round her back.
        facing: turn_toward_target.then(|| {
            AnimationSnapshot::of_layers_with_admission(
                pose_clip_matches(
                    animations,
                    std::iter::empty(),
                    DatId::from_str(STANDING_POSE),
                ),
                role_admission,
            )
        }),
        ..Default::default()
    };
    // Fishing resolution clips (fsh2..fsh6) have no ActionPlayback, so without an
    // explicit single loop they would default to looping forever; they must play once and
    // hold the final frame until the server advances the state. Only when the fishing tier
    // actually won: a fall-through from it plays a lower-tier clip that loops normally.
    // Special-pose and death-collapse clips are one-shots (the routine's motion clip
    // holds its end frame until the wire state settles; ffxi-actor/src/actor_state.rs).
    // Keyed on the winning tier so an entity whose named routine does not resolve loops
    // its locomotion clip instead of pinning it.
    // The engage transition clips are one-shots too. Traced live at the default cap
    // (KULUU_ANIM_LOG): `in 0`'s motion played to its last frame and wrapped back to
    // frame 0 on the closing step of the window (`| ina0:35.50 | -> | ina0:0.00 |`), so
    // the pull-out restarted itself under the crossfade into battle idle — and identically
    // at the sheathe edge, which is what reads as "it plays those frames again".
    let authored_rate = action.and_then(|a| a.authored_rate);
    let loop_params = LoopParams {
        loop_duration: None,
        num_loops: selection.finite_loops(action.as_ref()),
        low_priority: false,
    };
    for &clip in matches {
        let slot = role_admission
            .animation_slot(clip.id)
            .expect("admitted clip");
        let from_battle = battle_clips.iter().any(|b| std::ptr::eq(b, clip));
        if slot_keeps_clip(coordinator, registered_slots, slot, (clip.id, from_battle)) {
            continue;
        }
        let loop_params = LoopParams {
            loop_duration: authored_rate.map(|rate| clip.length_in_frames() / rate),
            ..loop_params
        };
        let frame_range =
            action.and_then(|a| ffxi_actor::animation::clip_range_bounds(clip, a.clip_range));
        coordinator.register_animation_with_range(
            clip.clone(),
            loop_params,
            Some(tp.clone()),
            frame_range,
            |_| true,
        );
        registered_slots[slot] = Some((clip.id, from_battle));
    }
}

/// `registered_slots` decides whether a slot gets re-registered, so a layer in the coordinator
/// that the bookkeeping does not name can never be replaced: every later frame takes it as
/// already present. Saying so here beats waiting for the pose to look wrong.
pub(super) fn trace_stale_layers(
    world_id: u32,
    coordinator: &SkeletonAnimationCoordinator,
    registered_slots: &[Option<(DatId, bool)>; 8],
    pending_idle_registrations: &[Option<(DatId, bool)>; 8],
) {
    if anim_traced(world_id) {
        for (slot, animator) in coordinator.animations.iter().enumerate() {
            let live = animator
                .as_ref()
                .and_then(|a| a.current_animation.as_ref())
                .map(|c| c.animation.id);
            if pending_idle_registrations[slot].is_some() {
                continue;
            }
            let book = registered_slots[slot];
            let differs = match (live, book) {
                (None, None) => false,
                (Some(live), Some(book)) => live != book.0,
                _ => true,
            };
            if differs {
                tracing::warn!(
                    target: "clip",
                    "ANIM_STALE id={:#x} slot {slot}: coordinator={} book={}",
                    world_id,
                    live.map_or("-".to_string(), |id| id.as_str().to_string()),
                    book.map_or("-".to_string(), |(id, battle)| format!("{}/b{battle}", id.as_str())),
                );
            }
        }
    }
}
