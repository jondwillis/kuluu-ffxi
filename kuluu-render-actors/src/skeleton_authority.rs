//! The one pass with the final say over an actor's skeleton, run once per pose pass after the clips compose.
//!
//! Everything it decides is read from what is loaded and what was requested, so a swapped DAT, another rig or a
//! motion a cutscene opcode asked for runs through it unchanged:
//!
//! - The pose is the clips': the coordinator's records, written the way retail writes them.
//! - A bone that both clips of its slot's blend list is the sampler's to hand over, and this pass adds nothing to it.
//!   A clip that lists a bone only to mark its channels still takes part in the merge. The reference shows this on
//!   Mithra's joint 36, which only the side steps key and the idles mark
//!   (`docs/skeletal-marked-bone-blend-observations.json`). On a stop the bone fades to rest across the whole blend as
//!   the normalized weighted sum. On a start it takes the full side-step key on the first blend frame. The sampler's
//!   records already do both, so a carry or hand-on here would fade the stop twice and fade the start in from rest.
//! - Otherwise no bone changes hands faster than the request that moved it. A bone's source is the slot that writes it
//!   and that slot's clip. When it changes (a slot takes a bone nothing wrote, lets one go to rest, hands one to
//!   another slot, or has its clip swapped in with no blend) the bone is carried from where it stood to its new record
//!   over that request's blend. Only a request that asks for no blend gets none. This smoothing covers bones a clip
//!   does not list at all, which the reference has not been observed on.
//! - A bone only the outgoing clip of a running blend lists is on its way to whoever writes it once the blend lands:
//!   the layers under its slot, or nothing, which rests it. It goes there with the blend.
//! - Out of a clip that plays once and has played out (a weapon draw or sheathe, an action's motion), bones change
//!   hands exactly as the clips write them. That clip was authored to end where the next motion takes over; carrying
//!   its handover on top kept the weapon moving after the draw or sheathe had finished, as if it played again.
//! - The correction on top is the look-at, measured from the pose the bones stand in under those handovers, from the
//!   skeleton's own records, their limits and the reference joints they name, with the wire status choosing how many
//!   apply. Every state aims the same way: each record turns from where the bone it carries faces (where its subtree
//!   fans out: the head for the neck record, the chest itself for the chest record), shallow bone first in the pose
//!   the turns above it left, so a bone only takes what is still owed and the head lands on the look point instead of
//!   past it. Standing, stepping or locked on a side step, one point gives one head, so a stop leaves the head where
//!   it was looking and only untwists the body under it. [`Correction::Free`] opens that aim by the look-at's own
//!   weight; [`Correction::Held`], locked on a side step, holds it whole. A change of correction is given back over
//!   the blend running in the slot that writes the bone, or over the look-at's own opening when none runs.

use bevy::math::{Mat4, Quat, Vec3};
use ffxi_actor::animation::{
    BonePoseScratch, PreviousSide, SkeletonAnimationCoordinator, SkeletonAnimator, TransitionParams,
};
use ffxi_actor::look_bend::{self, BendFrame, POSE_FORWARD};
use ffxi_actor::skeleton_instance::{PoseScratch, RootTransform};
use ffxi_dat::datid::DatId;
use ffxi_dat::skel::Skeleton;
use ffxi_dat::skel_anim::KeyFrameTransform;

/// The correction the actor's state puts in force this pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Correction {
    /// The look-at, opened by its own weight.
    Free,
    /// Locked on a side step: the walker keeps the target dead ahead while the clip turns the body off it, so the
    /// look-at holds whole.
    Held,
}

/// This pass's look-at: the point it turns toward (pose space), how far it is open, how much it opens or closes per
/// skeleton frame, the record count and anchor drop the wire status allows (`crate::look_at_gates`), and which
/// record takes the look first.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub point: Vec3,
    pub weight: f32,
    pub pace: f32,
    pub records: usize,
    pub anchor_drop: f32,
    pub split: LookSplit,
}

/// How the two bend records share one look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookSplit {
    /// The playtest aim outside events ([`aim_turns`]): the chest turns first and the neck takes the rest, each
    /// from where its bone faces.
    ChestFirst,
    /// The reference's aim, which event looks keep ([`look_bend::look_bends`]): the neck turns first and the chest
    /// takes the rest, each from the actor's forward, on top of the clip.
    NeckFirst,
}

pub use ffxi_actor::skeleton_instance::PoseComposition as Composition;

#[cfg(test)]
use ffxi_actor::skeleton_instance::PosePolicy;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Law {
    correction: Correction,
    records: usize,
    anchor_drop: f32,
    open: bool,
}

/// How a bone's source changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handover {
    /// A slot took a bone nothing wrote.
    Taken,
    /// Its slot let it go and nothing writes it now, so it rests.
    Dropped,
    /// Another slot writes it now.
    Moved,
    /// Its slot's clip was swapped with no blend.
    Swapped,
}

impl Handover {
    fn name(self) -> &'static str {
        match self {
            Handover::Taken => "taken",
            Handover::Dropped => "dropped",
            Handover::Moved => "moved",
            Handover::Swapped => "swapped",
        }
    }
}

/// One bone as the last pass left it.
#[derive(Debug, Clone, Copy, Default)]
struct Watch {
    /// The slot whose layer wrote it; `None` when nothing did.
    writer: Option<usize>,
    /// Its record under the handovers, before the correction; `None` is its bind data.
    carried: Option<KeyFrameTransform>,
    /// The record it was shown with; `None` is its bind data.
    shown: Option<KeyFrameTransform>,
    /// What its last change of source still owes it, and how the source changed.
    carry: Option<(Residue, Handover)>,
    /// What its last change of correction still owes it.
    residue: Option<Residue>,
    /// For the bone log: how far a running blend has handed it on, the correction's turn on it, and what its carry and
    /// its residue still owe, in degrees.
    handed: Option<f32>,
    turned_deg: f32,
    carried_deg: f32,
    owed_deg: f32,
}

/// What a bone was shown with that nothing asks for any more, given back over `window` skeleton frames.
#[derive(Debug, Clone, Copy)]
struct Residue {
    rotation: Quat,
    translation: Vec3,
    scale: Vec3,
    window: f32,
    elapsed: f32,
}

impl Residue {
    /// The difference between what was shown and the goal, or nothing when the handover asked for none.
    fn between(
        shown: Option<KeyFrameTransform>,
        goal: Option<KeyFrameTransform>,
        window: f32,
    ) -> Option<Self> {
        if window <= 0.0 {
            return None;
        }
        let from = shown.unwrap_or_default();
        let to = goal.unwrap_or_default();
        let to_scale = Vec3::from(to.scale);
        Some(Self {
            rotation: unit(from.rotation) * unit(to.rotation).inverse(),
            translation: Vec3::from(from.translation) - Vec3::from(to.translation),
            scale: Vec3::select(
                to_scale.cmpeq(Vec3::ZERO),
                Vec3::ONE,
                Vec3::from(from.scale) / to_scale,
            ),
            window,
            elapsed: 0.0,
        })
    }

    fn advance(&mut self, elapsed_frames: f32) {
        self.elapsed = (self.elapsed + elapsed_frames.clamp(0.0, self.window)).min(self.window);
    }

    fn done(&self) -> bool {
        self.elapsed >= self.window
    }

    fn share_left(&self) -> f32 {
        1.0 - (self.elapsed / self.window).clamp(0.0, 1.0)
    }

    fn rotation_left(&self) -> Quat {
        Quat::IDENTITY.slerp(self.rotation, self.share_left())
    }

    /// The goal with what is left of this residue on top.
    fn over(&self, goal: Option<KeyFrameTransform>) -> KeyFrameTransform {
        let base = goal.unwrap_or_default();
        let left = self.share_left();
        KeyFrameTransform {
            rotation: (self.rotation_left() * unit(base.rotation)).to_array(),
            translation: (Vec3::from(base.translation) + self.translation * left).to_array(),
            scale: (Vec3::from(base.scale) * Vec3::ONE.lerp(self.scale, left)).to_array(),
        }
    }
}

/// One coordinator slot as a pass found it.
#[derive(Debug, Clone, Copy, Default)]
struct SlotWatch {
    clip: Option<DatId>,
    /// Its live blend: its length and how far it has run, in frames.
    blend: Option<(f32, f32)>,
    /// The blend the request behind its clip named, when it named one.
    asked: Option<f32>,
    /// It takes every request outright, whatever the request names.
    outright: bool,
    /// It is handing on from a clip that plays once and has played out, which ends where the next motion takes over:
    /// its bones change hands as the clips write them.
    authored: bool,
}

impl SlotWatch {
    fn of(layer: Option<&SkeletonAnimator>) -> Self {
        let Some(layer) = layer else {
            return Self::default();
        };
        let current = layer.current_animation.as_ref();
        Self {
            clip: current.map(|context| context.animation.id),
            blend: layer
                .transition
                .as_ref()
                .map(|blend| (blend.transition_duration, blend.progress())),
            asked: current
                .and_then(|context| context.transition_params.as_ref())
                .map(|params| params.transition_in_time),
            outright: layer.replaces_outright(),
            authored: layer.holds_finished_one_shot(),
        }
    }

    /// What is left of its live blend.
    fn left(&self) -> Option<f32> {
        self.blend.map(|(length, run)| (length - run).max(0.0))
    }
}

/// One joint a look-at record turns, and the bone it faces by.
#[derive(Debug, Clone, Copy)]
struct RecordBone {
    joint: usize,
    /// The end of the joint's unbranched chain: the subtree a record turns points where it fans out, so the neck
    /// record faces by the head the clip carries on it and the chest record by the chest itself.
    facing: usize,
    /// The facing bone's own axis that points along the body's forward in bind.
    axis: Vec3,
}

/// See the module docs.
#[derive(Default)]
pub struct SkeletonAuthority {
    record_bones: Vec<RecordBone>,
    bones: Vec<Watch>,
    /// Each coordinator slot at the last pass.
    slots: Vec<SlotWatch>,
    law: Option<Law>,
    carried: Vec<Option<KeyFrameTransform>>,
    shown: Vec<Option<KeyFrameTransform>>,
    /// The pose the bones stand in under the handovers, composed while one is being carried.
    carried_pose: Vec<Mat4>,
}

#[derive(Clone, Copy)]
enum AuthorityInput<'a> {
    Native {
        clips: &'a BonePoseScratch,
        motions: &'a SkeletonAnimationCoordinator,
    },
    Prepared(&'a ffxi_actor::motion_frame::MotionFrame),
}

impl SkeletonAuthority {
    /// The authority for one rig: which joints its look-at records name, the bone each faces by and how that bone
    /// faces in bind.
    pub fn of(skeleton: &Skeleton) -> Self {
        let mut bind = Vec::new();
        if ffxi_actor::skeleton_instance::pose_world_into(
            &mut bind,
            &mut PoseScratch::default(),
            skeleton,
            |_| None,
            RootTransform::identity(),
            &[],
        )
        .is_err()
        {
            return Self::default();
        }
        let record_bones = look_bend::authored_bones(skeleton, look_bend::BEND_RECORDS_MAX)
            .into_iter()
            .filter_map(|bone| {
                let facing = chain_end(skeleton, bone.joint);
                let rotation = look_bend::unit_rotation_from_matrix(*bind.get(facing)?)?;
                Some(RecordBone {
                    joint: bone.joint,
                    facing,
                    axis: rotation.inverse() * POSE_FORWARD,
                })
            })
            .collect();
        Self {
            record_bones,
            ..Self::default()
        }
    }

    /// Forget every bone's history (a pose-state reset): the next pass shows the clips as they stand.
    pub fn reset(&mut self) {
        self.bones.clear();
        self.slots.clear();
        self.law = None;
    }

    /// One pose pass. `pose` holds the clips' composition of `clips` on entry and the shown pose on exit.
    #[allow(clippy::too_many_arguments)]
    pub fn settle(
        &mut self,
        pose: &mut Vec<Mat4>,
        work: &mut PoseScratch,
        skeleton: &Skeleton,
        clips: &BonePoseScratch,
        motions: &SkeletonAnimationCoordinator,
        composition: Composition,
        look: Option<Look>,
        correction: Correction,
        elapsed_frames: f32,
    ) {
        self.settle_input(
            pose,
            work,
            skeleton,
            AuthorityInput::Native { clips, motions },
            composition,
            look,
            correction,
            elapsed_frames,
        );
    }

    /// Applies native look corrections to raw prepared records without adding legacy clip handovers.
    pub fn settle_prepared(
        &mut self,
        pose: &mut Vec<Mat4>,
        work: &mut PoseScratch,
        skeleton: &Skeleton,
        frame: &ffxi_actor::motion_frame::MotionFrame,
        composition: Composition,
        look: Option<Look>,
        correction: Correction,
        elapsed_frames: f32,
    ) {
        self.settle_input(
            pose,
            work,
            skeleton,
            AuthorityInput::Prepared(frame),
            composition,
            look,
            correction,
            elapsed_frames,
        );
    }

    fn settle_input(
        &mut self,
        pose: &mut Vec<Mat4>,
        work: &mut PoseScratch,
        skeleton: &Skeleton,
        input: AuthorityInput<'_>,
        composition: Composition,
        look: Option<Look>,
        correction: Correction,
        elapsed_frames: f32,
    ) {
        let bone_count = skeleton.joints.len();
        let primed = self.bones.len() == bone_count;
        if !primed {
            self.bones.clear();
            self.bones.resize(bone_count, Watch::default());
        }
        let slots: Vec<SlotWatch> = match input {
            AuthorityInput::Native { motions, .. } => motions
                .animations
                .iter()
                .map(|layer| SlotWatch::of(layer.as_ref()))
                .collect(),
            AuthorityInput::Prepared(_) => Vec::new(),
        };
        let last_slots = std::mem::take(&mut self.slots);
        // A slot holding another clip than at the last pass took a request since.
        let requested: Vec<bool> = slots
            .iter()
            .enumerate()
            .map(|(slot, now)| {
                last_slots
                    .get(slot)
                    .is_some_and(|last| last.clip != now.clip)
            })
            .collect();

        // Each bone under the handovers: the clips' record, handed on by a blend running in its slot and carried
        // through any change of source.
        self.carried.clear();
        self.carried.resize(bone_count, None);
        let mut carrying = false;
        for bone in 0..bone_count {
            let watch = &mut self.bones[bone];
            let (writer, record, handed, sampled) = match input {
                AuthorityInput::Native { clips, motions } => {
                    let writer = clips.writer(bone);
                    if sampler_hands_over(motions, writer.or(watch.writer), bone) {
                        (writer, clips.get(bone), None, true)
                    } else {
                        let (record, handed) = handed_on(motions, writer, bone, clips.get(bone));
                        (writer, record, handed, false)
                    }
                }
                AuthorityInput::Prepared(frame) => (None, frame.record(bone), None, false),
            };
            let handover = match (watch.writer, writer) {
                _ if !primed || sampled => None,
                (None, Some(_)) => Some(Handover::Taken),
                (Some(_), None) => Some(Handover::Dropped),
                (Some(was), Some(now)) if was != now => Some(Handover::Moved),
                (_, Some(now)) if requested[now] && slots[now].blend.is_none() => {
                    Some(Handover::Swapped)
                }
                _ => None,
            };
            match handover {
                Some(handover) => {
                    let authored = [watch.writer, writer]
                        .into_iter()
                        .flatten()
                        .any(|slot| slots.get(slot).is_some_and(|slot| slot.authored));
                    let window = if authored {
                        0.0
                    } else {
                        carry_window(
                            watch.writer,
                            writer,
                            &slots,
                            &last_slots,
                            &requested,
                            elapsed_frames,
                        )
                    };
                    watch.carry = Residue::between(watch.carried, record, window)
                        .map(|residue| (residue, handover));
                }
                None => {
                    if let Some((residue, _)) = watch.carry.as_mut() {
                        residue.advance(elapsed_frames);
                    }
                }
            }
            let carried = match &watch.carry {
                Some((residue, _)) => Some(residue.over(record)),
                None => record,
            };
            carrying |= handed.is_some() || watch.carry.is_some();
            watch.carried_deg = watch
                .carry
                .map_or(0.0, |(residue, _)| degrees(residue.rotation_left()));
            if watch.carry.is_some_and(|(residue, _)| residue.done()) {
                watch.carry = None;
            }
            watch.handed = handed;
            watch.writer = writer;
            watch.carried = carried;
            self.carried[bone] = carried;
        }

        // The look-at measures from the pose the bones stand in, so it turns from what is shown, not from a clip pose a
        // handover has not reached yet.
        if carrying {
            let carried = &self.carried;
            if composition
                .pose_into(&mut self.carried_pose, work, skeleton, |bone| {
                    carried.get(bone).copied().flatten()
                })
                .is_err()
            {
                pose.clear();
                self.reset();
                return;
            }
        }
        let standing: &[Mat4] = if carrying { &self.carried_pose } else { pose };
        let law = look.map(|look| Law {
            correction,
            records: look.records,
            anchor_drop: look.anchor_drop,
            open: look.weight > 0.0,
        });
        let law_changed = primed && law != self.law;
        let turns = match look {
            Some(look) => record_turns(
                standing,
                skeleton,
                composition.parent_overrides,
                &look,
                correction,
                &self.record_bones,
            ),
            None => Vec::new(),
        };
        let pace = look.map_or(0.0, |look| look.pace);

        self.shown.clear();
        self.shown.resize(bone_count, None);
        let mut recompose = carrying || !turns.is_empty();
        for bone in 0..bone_count {
            let carried = self.carried[bone];
            let turn = turns
                .iter()
                .find(|(joint, _)| *joint == bone)
                .map(|(_, turn)| *turn);
            let goal = match turn {
                Some(turn) => {
                    let base = carried.unwrap_or_default();
                    Some(KeyFrameTransform {
                        rotation: (turn * unit(base.rotation)).to_array(),
                        ..base
                    })
                }
                None => carried,
            };
            let recorrected =
                law_changed && self.record_bones.iter().any(|record| record.joint == bone);
            let watch = &mut self.bones[bone];
            if recorrected {
                watch.residue = Residue::between(
                    watch.shown,
                    goal,
                    recorrect_window(watch.writer, &slots, pace),
                );
            } else if let Some(residue) = watch.residue.as_mut() {
                residue.advance(elapsed_frames);
            }
            let shown = match &watch.residue {
                Some(residue) => {
                    recompose = true;
                    Some(residue.over(goal))
                }
                None => goal,
            };
            watch.owed_deg = watch
                .residue
                .map_or(0.0, |residue| degrees(residue.rotation_left()));
            if watch.residue.is_some_and(|residue| residue.done()) {
                watch.residue = None;
            }
            watch.turned_deg = turn.map_or(0.0, degrees);
            watch.shown = shown;
            self.shown[bone] = shown;
        }
        self.law = law;
        self.slots = slots;

        if recompose {
            let shown = &self.shown;
            if composition
                .pose_into(pose, work, skeleton, |bone| {
                    shown.get(bone).copied().flatten()
                })
                .is_err()
            {
                self.reset();
            }
        }
    }

    /// Whether `joint` still carries a handover or a change of correction it is being given back from.
    pub fn owes(&self, joint: usize) -> bool {
        self.bones
            .get(joint)
            .is_some_and(|watch| watch.carry.is_some() || watch.residue.is_some())
    }

    /// One bone's line for the bone log: the law in force, who wrote it, the correction's turn on it and what it is
    /// still owed, then the handover it is carried through (how its source changed and what that still owes) and how
    /// far a running blend has handed it on.
    pub fn describe(&self, joint: usize) -> String {
        let law = match self.law.map(|law| law.correction) {
            Some(Correction::Free) => "free",
            Some(Correction::Held) => "held",
            None => "none",
        };
        match self.bones.get(joint) {
            Some(watch) => format!(
                "law={law} writer={} turned={:.1} owed={:.1} carry={} carried={:.1} handed={}",
                watch
                    .writer
                    .map_or_else(|| "-".to_string(), |slot| slot.to_string()),
                watch.turned_deg,
                watch.owed_deg,
                watch.carry.map_or("-", |(_, handover)| handover.name()),
                watch.carried_deg,
                watch
                    .handed
                    .map_or_else(|| "-".to_string(), |share| format!("{share:.2}")),
            ),
            None => format!("law={law}"),
        }
    }
}

/// Whether `slot` runs a blend whose incoming and outgoing clips both list `bone`, keyed or only marked. The
/// sampler's merge then moves the bone between them itself (see the module docs).
fn sampler_hands_over(
    motions: &SkeletonAnimationCoordinator,
    slot: Option<usize>,
    bone: usize,
) -> bool {
    let Some(blend) = slot
        .and_then(|slot| motions.animations.get(slot))
        .and_then(Option::as_ref)
        .and_then(|layer| layer.transition.as_ref())
    else {
        return false;
    };
    lists(&blend.next.animation, bone) && outgoing_lists(&blend.previous, bone)
}

fn lists(clip: &ffxi_dat::skel_anim::SkeletonAnimation, bone: usize) -> bool {
    u32::try_from(bone).is_ok_and(|joint| clip.key_frame_sets.contains_key(&joint))
}

/// A frozen snapshot keeps records, not the clip's channel list, so it lists only the bones it froze a record for.
fn outgoing_lists(previous: &PreviousSide, bone: usize) -> bool {
    match previous {
        PreviousSide::Live(context) => lists(&context.animation, bone),
        PreviousSide::Frozen(snapshot) => snapshot.holds(bone),
        PreviousSide::Blending(blend) => {
            lists(&blend.next.animation, bone) || outgoing_lists(&blend.previous, bone)
        }
    }
}

/// A bone handed to lower layers because the incoming context cannot initially claim it.
/// The outgoing record moves toward the underlying pose over the blend, rather than jumping at completion.
/// Masks refusing blends and completed one-shots keep the existing handoff rules.
/// Returns the adjusted record and the handoff share.
fn handed_on(
    motions: &SkeletonAnimationCoordinator,
    writer: Option<usize>,
    bone: usize,
    record: Option<KeyFrameTransform>,
) -> (Option<KeyFrameTransform>, Option<f32>) {
    let Some(slot) = writer else {
        return (record, None);
    };
    let Some(layer) = motions.animations.get(slot).and_then(Option::as_ref) else {
        return (record, None);
    };
    let Some(blend) = layer.transition.as_ref() else {
        return (record, None);
    };
    if layer.holds_finished_one_shot()
        || !motions.mask_at(bone).accepts_blend_layers()
        || blend.next.get_joint_transform(bone).is_some()
    {
        return (record, None);
    }
    let share = if blend.transition_duration > 0.0 {
        (blend.progress() / blend.transition_duration).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let under = motions
        .sample_joint_under(slot, bone)
        .map(|(_, under)| under);
    (
        Some(mix(
            record.unwrap_or_default(),
            under.unwrap_or_default(),
            share,
        )),
        Some(share),
    )
}

/// `share` of the way from one record to another.
fn mix(from: KeyFrameTransform, to: KeyFrameTransform, share: f32) -> KeyFrameTransform {
    KeyFrameTransform {
        rotation: unit(from.rotation)
            .slerp(unit(to.rotation), share)
            .to_array(),
        translation: Vec3::from(from.translation)
            .lerp(Vec3::from(to.translation), share)
            .to_array(),
        scale: Vec3::from(from.scale)
            .lerp(Vec3::from(to.scale), share)
            .to_array(),
    }
}

/// The blend a change of source is carried over: the one of the request that made it. A slot holding another clip than
/// at the last pass took a request, and a bone that request moves goes with it (the slot that took the bone first,
/// then the one that let it go): what is left of the blend the request started in that slot; with none running there
/// (an empty slot takes its clip outright, and a blend shorter than the pass is already over) what is left of the
/// blend the request named, so a request for no blend gets none; for a request that named none, the blend it runs in
/// its other slots, or the coordinator's own handover. A layer that takes every request outright stays outright. With
/// no request behind it, a blend landed and its outgoing clip stopped writing the bone: what that blend still had to
/// run.
fn carry_window(
    from: Option<usize>,
    to: Option<usize>,
    slots: &[SlotWatch],
    last_slots: &[SlotWatch],
    requested: &[bool],
    elapsed_frames: f32,
) -> f32 {
    let request = [to, from]
        .into_iter()
        .flatten()
        .find(|&slot| requested.get(slot).copied().unwrap_or(false));
    if let Some(slot) = request.and_then(|slot| slots.get(slot)) {
        return match (slot.left(), slot.asked) {
            (Some(left), _) => left,
            _ if slot.outright => 0.0,
            (None, Some(asked)) => (asked - elapsed_frames).max(0.0),
            (None, None) => running_blend(slots).unwrap_or_else(default_handover),
        };
    }
    [from, to]
        .into_iter()
        .flatten()
        .filter(|&slot| slots.get(slot).is_some_and(|now| now.blend.is_none()))
        .find_map(|slot| last_slots.get(slot).and_then(SlotWatch::left))
        .map(|left| (left - elapsed_frames).max(0.0))
        .or_else(|| running_blend(slots))
        .unwrap_or_else(default_handover)
}

/// The handover the coordinator gives a request that names no blend of its own.
fn default_handover() -> f32 {
    TransitionParams::default().transition_in_time
}

/// A change of correction is given back over what is left of the handover that changed it: the blend in the slot
/// that writes the bone, or the one the request runs in its other slots for a bone no clip writes. With no blend
/// running it is a change of the look-at alone, given back over the span the look-at opens or closes in.
fn recorrect_window(slot: Option<usize>, slots: &[SlotWatch], pace: f32) -> f32 {
    if let Some(left) = slot
        .and_then(|slot| slots.get(slot))
        .and_then(SlotWatch::left)
    {
        return left;
    }
    if let Some(left) = running_blend(slots) {
        return left;
    }
    if pace > 0.0 {
        pace.recip()
    } else {
        0.0
    }
}

/// What is left of the longest blend running in any slot.
fn running_blend(slots: &[SlotWatch]) -> Option<f32> {
    slots.iter().filter_map(SlotWatch::left).reduce(f32::max)
}

/// The correction as multipliers on the records of the bones it turns: the aim its [`LookSplit`] names, the same in
/// every state, opened by the look-at's weight under [`Correction::Free`] and whole under [`Correction::Held`], so
/// at full weight the two are the same turn and a locked stop changes nothing about where the head looks. Turning
/// every record by its full clamp from the actor's forward against one pre-bend frame instead stacked the chest's turn
/// under the neck's: on Mithra's clips the head stood at 19.8 deg for a point 10 deg off and 37.1 for 20, twice as far
/// round as the point, while the locked side step put it on the point, so every stop swung the head with the target
/// standing still.
fn record_turns(
    pose: &[Mat4],
    skeleton: &Skeleton,
    parent_overrides: &[(usize, usize)],
    look: &Look,
    correction: Correction,
    record_bones: &[RecordBone],
) -> Vec<(usize, Quat)> {
    let strength = match correction {
        Correction::Free => look.weight.clamp(0.0, 1.0),
        Correction::Held => 1.0,
    };
    if strength <= 0.0 {
        return Vec::new();
    }
    let aim = match look.split {
        LookSplit::ChestFirst => aim_turns(pose, skeleton, parent_overrides, look, record_bones),
        LookSplit::NeckFirst => look_bend::look_bends(
            pose,
            skeleton,
            look.point,
            POSE_FORWARD,
            look.records,
            look.anchor_drop,
        ),
    };
    let turns: Vec<(usize, Quat)> = aim
        .into_iter()
        .map(|(joint, turn)| (joint, Quat::IDENTITY.slerp(turn, strength)))
        .collect();
    into_records(pose, skeleton, parent_overrides, &turns)
}

/// The aim: each record turns from where the bone it carries faces toward the look point, inside its own ellipse,
/// shallow bone first and measured in the pose the turns before it left, so the neck only takes what the chest left
/// owing and the head lands on the point.
fn aim_turns(
    pose: &[Mat4],
    skeleton: &Skeleton,
    parent_overrides: &[(usize, usize)],
    look: &Look,
    record_bones: &[RecordBone],
) -> Vec<(usize, Quat)> {
    let mut bones = look_bend::authored_bones(skeleton, look.records);
    bones.sort_by_key(|bone| look_bend::joint_depth(skeleton, bone.joint));
    let mut turned = pose.to_vec();
    let mut turns = Vec::with_capacity(bones.len());
    for bone in bones {
        let Some(record) = record_bones
            .iter()
            .find(|record| record.joint == bone.joint)
        else {
            continue;
        };
        let Some(facing) = turned
            .get(record.facing)
            .and_then(|matrix| look_bend::unit_rotation_from_matrix(*matrix))
            .and_then(|rotation| ground(rotation * record.axis))
        else {
            continue;
        };
        let Some(frame) = BendFrame::new(&turned, skeleton, look.point, facing, look.anchor_drop)
        else {
            continue;
        };
        let Some((aim, _)) = look_bend::clamp_bend_axis(frame.forward, frame.look, &bone.limit)
        else {
            continue;
        };
        let Some(aim) = aim.try_normalize() else {
            continue;
        };
        let turn = Quat::from_rotation_arc(frame.forward, aim);
        look_bend::rotate_about_pivot(
            &mut turned,
            skeleton,
            parent_overrides,
            bone.joint,
            turn,
            1.0,
        );
        turns.push((bone.joint, turn));
    }
    turns
}

/// Turns in `pose`'s space, shallow-first and each about its own joint, as multipliers on those joints' records: a
/// record composes under its parent, so each turn is carried into the frame its parent stands in once the turns
/// above it have landed.
fn into_records(
    pose: &[Mat4],
    skeleton: &Skeleton,
    parent_overrides: &[(usize, usize)],
    turns: &[(usize, Quat)],
) -> Vec<(usize, Quat)> {
    let parent_of = |joint: usize| {
        parent_overrides
            .iter()
            .find(|(child, _)| *child == joint)
            .map(|&(_, parent)| parent)
            .or_else(|| skeleton.joints.get(joint).and_then(|j| j.parent))
    };
    let is_above = |ancestor: usize, joint: usize| {
        let mut current = parent_of(joint);
        let mut hops = 0;
        while let Some(parent) = current {
            if parent == ancestor {
                return true;
            }
            hops += 1;
            if hops > skeleton.joints.len() {
                break;
            }
            current = parent_of(parent);
        }
        false
    };
    turns
        .iter()
        .enumerate()
        .map(|(index, &(joint, turn))| {
            let landed = turns[..index]
                .iter()
                .filter(|(earlier, _)| is_above(*earlier, joint))
                .fold(Quat::IDENTITY, |landed, (_, earlier)| *earlier * landed);
            let parent = parent_of(joint)
                .and_then(|parent| pose.get(parent))
                .and_then(|matrix| look_bend::unit_rotation_from_matrix(*matrix))
                .unwrap_or(Quat::IDENTITY);
            let frame = landed * parent;
            (joint, frame.inverse() * turn * frame)
        })
        .collect()
}

/// A record's rotation as a unit quaternion, normalised the way composition consumes it; a degenerate sum carries no
/// axis and leaves the bone on its bind rotation.
fn unit(rotation: [f32; 4]) -> Quat {
    let q = Quat::from_array(rotation);
    let length = q.length();
    if length.is_finite() && length > f32::EPSILON {
        q / length
    } else {
        Quat::IDENTITY
    }
}

/// Down from `joint` while it has exactly one child: where its subtree fans out.
fn chain_end(skeleton: &Skeleton, joint: usize) -> usize {
    let mut end = joint;
    for _ in 0..skeleton.joints.len() {
        let mut children = skeleton
            .joints
            .iter()
            .enumerate()
            .filter(|(_, child)| child.parent == Some(end))
            .map(|(index, _)| index);
        match (children.next(), children.next()) {
            (Some(only), None) => end = only,
            _ => break,
        }
    }
    end
}

/// How far a rotation turns, in degrees.
fn degrees(rotation: Quat) -> f32 {
    rotation.angle_between(Quat::IDENTITY).to_degrees()
}

/// The ground-plane direction of `v` (pose space is `-Y` up).
fn ground(v: Vec3) -> Option<Vec3> {
    Vec3::new(v.x, 0.0, v.z).try_normalize()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_actor::animation::LoopParams;
    use ffxi_dat::skel::{standard_position, Joint, JointReference, LookAtLimit};
    use ffxi_dat::skel_anim::SkeletonAnimation;

    const SPINE: usize = 2;
    const CHEST: usize = 3;
    const NECK: usize = 4;
    const HEAD: usize = 5;
    const TOLERANCE_DEG: f32 = 0.5;

    /// Root, hips, spine, chest, neck, head and two shoulders on the chest, standing up `-Y` and facing `+X`, with
    /// Hume M's two authored look-at records on references 3 (neck) and 7 (chest).
    fn rig() -> Skeleton {
        let joint = |parent: Option<usize>, rise: f32| Joint {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0, -rise, 0.0],
            parent,
        };
        let reference = |index: usize| JointReference {
            index,
            rotation: [0.0; 3],
            position_offset: [0.0; 3],
        };
        let mut references: Vec<JointReference> = (0..=standard_position::CHEST)
            .map(|_| reference(0))
            .collect();
        references[standard_position::NECK] = reference(NECK);
        references[standard_position::CHEST] = reference(CHEST);
        Skeleton {
            id: DatId::from_str("look"),
            joints: vec![
                joint(None, 0.0),
                joint(Some(0), 1.0),
                joint(Some(1), 0.1),
                joint(Some(2), 0.2),
                joint(Some(3), 0.25),
                joint(Some(4), 0.12),
                joint(Some(3), 0.24),
                joint(Some(3), 0.24),
            ],
            references,
            bounding_boxes: Vec::new(),
            look_at_limits: vec![
                LookAtLimit {
                    x_limit: 0.24,
                    y_limit: 0.16,
                    scale: 0.5,
                },
                LookAtLimit {
                    x_limit: 0.16,
                    y_limit: 0.06,
                    scale: 0.5,
                },
            ],
        }
    }

    /// A looping clip holding each named joint at a yaw about the up axis.
    fn clip(id: &[u8; 4], yaws: &[(usize, f32)]) -> SkeletonAnimation {
        let frames = 9;
        SkeletonAnimation {
            id: DatId::from_name(id),
            num_joints: 0,
            num_frames: frames,
            key_frame_duration: 1.0,
            channel_markers: Default::default(),
            key_frame_sets: yaws
                .iter()
                .map(|&(joint, yaw)| {
                    (
                        joint as u32,
                        vec![
                            KeyFrameTransform {
                                rotation: Quat::from_rotation_y(yaw).to_array(),
                                ..Default::default()
                            };
                            frames
                        ],
                    )
                })
                .collect(),
        }
    }

    fn looping() -> LoopParams {
        LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: false,
        }
    }

    struct Bench {
        skeleton: Skeleton,
        motions: SkeletonAnimationCoordinator,
        clips: BonePoseScratch,
        authority: SkeletonAuthority,
        pose: Vec<Mat4>,
        work: PoseScratch,
        policy: PosePolicy,
    }

    impl Bench {
        fn new() -> Self {
            let skeleton = rig();
            let authority = SkeletonAuthority::of(&skeleton);
            Self {
                skeleton,
                motions: SkeletonAnimationCoordinator::new(),
                clips: BonePoseScratch::new(),
                authority,
                pose: Vec::new(),
                work: PoseScratch::default(),
                policy: PosePolicy::DIRECT_AFFINE,
            }
        }

        fn play(&mut self, clip: SkeletonAnimation, blend: f32) {
            self.motions.register_animation(
                clip,
                looping(),
                Some(TransitionParams {
                    transition_in_time: blend,
                    ..Default::default()
                }),
                |_| true,
            );
        }

        /// The clips' pose this pass, before the authority.
        fn clips_pose(&mut self) -> Vec<Mat4> {
            self.motions.update(1.0);
            self.motions
                .sample_pose(self.skeleton.joints.len(), &mut self.clips);
            Composition {
                root: RootTransform::identity(),
                policy: self.policy,
                parent_overrides: &[],
                mount: None,
            }
            .pose_into(&mut self.pose, &mut self.work, &self.skeleton, |bone| {
                self.clips.get(bone)
            })
            .unwrap();
            self.pose.clone()
        }

        fn pass(&mut self, look: Option<Look>, correction: Correction) -> Vec<Mat4> {
            self.clips_pose();
            self.settle(look, correction)
        }

        /// The authority over the clips' pose already composed this pass.
        fn settle(&mut self, look: Option<Look>, correction: Correction) -> Vec<Mat4> {
            self.authority.settle(
                &mut self.pose,
                &mut self.work,
                &self.skeleton,
                &self.clips,
                &self.motions,
                Composition {
                    root: RootTransform::identity(),
                    policy: self.policy,
                    parent_overrides: &[],
                    mount: None,
                },
                look,
                correction,
                1.0,
            );
            self.pose.clone()
        }
    }

    /// The point straight ahead of the neck, at its height.
    fn ahead() -> Look {
        Look {
            point: Vec3::new(20.0, -1.55, 0.0),
            weight: 1.0,
            pace: 0.04,
            records: look_bend::BEND_RECORDS_MAX,
            anchor_drop: 0.0,
            split: LookSplit::ChestFirst,
        }
    }

    fn yaw_deg(pose: &[Mat4], joint: usize) -> f32 {
        let (_, rotation, _) = pose[joint].to_scale_rotation_translation();
        let facing = rotation * POSE_FORWARD;
        facing.z.atan2(facing.x).to_degrees()
    }

    /// [`yaw_deg`] signed the way [`clip`] writes a yaw (about `+Y`).
    fn clip_yaw_deg(pose: &[Mat4], joint: usize) -> f32 {
        -yaw_deg(pose, joint)
    }

    /// How far above level the joint faces (up is `-Y`).
    fn pitch_deg(pose: &[Mat4], joint: usize) -> f32 {
        let (_, rotation, _) = pose[joint].to_scale_rotation_translation();
        let facing = rotation * POSE_FORWARD;
        (-facing.y)
            .atan2((facing.x * facing.x + facing.z * facing.z).sqrt())
            .to_degrees()
    }

    #[test]
    fn handover_recomposition_keeps_the_selected_nonfinite_policy() {
        use ffxi_actor::skeleton_instance::NonfiniteRotationPolicy;
        for nonfinite_rotation in [
            NonfiniteRotationPolicy::Propagate,
            NonfiniteRotationPolicy::BindOrIdentity,
        ] {
            let mut bench = Bench::new();
            bench.policy = PosePolicy {
                nonfinite_rotation,
                ..PosePolicy::DIRECT_AFFINE
            };
            bench.skeleton.joints[0].rotation = [f32::NAN, 0.0, 0.0, 1.0];
            bench.play(clip(b"aaa0", &[(NECK, 0.2)]), 0.0);
            let first = bench.pass(None, Correction::Free);
            assert_eq!(
                first.iter().all(|m| m.is_finite()),
                nonfinite_rotation == NonfiniteRotationPolicy::BindOrIdentity
            );
            for _ in 0..2 {
                bench.pass(None, Correction::Free);
            }
            bench.play(clip(b"bbb0", &[(1, 0.0)]), 8.0);
            bench.clips_pose();
            bench.pose.fill(Mat4::IDENTITY);
            let shown = bench.settle(None, Correction::Free);
            assert!(bench
                .authority
                .bones
                .iter()
                .any(|bone| bone.carry.is_some()));
            assert_eq!(
                shown.iter().all(|m| m.is_finite()),
                nonfinite_rotation == NonfiniteRotationPolicy::BindOrIdentity
            );
            assert_ne!(shown[NECK], Mat4::IDENTITY);
            bench.authority.reset();
            assert!(bench.authority.bones.is_empty());
        }
    }

    #[test]
    fn prepared_records_preserve_native_look_without_legacy_handovers() {
        use ffxi_actor::motion_admission::MotionAdmission;
        use ffxi_actor::motion_frame::MotionFrame;
        use ffxi_actor::motion_queue::{MotionQueue, MotionRequest, MotionRole};
        use ffxi_dat::skel_mesh::SkelMesh;
        use std::sync::Arc;
        for correction in [Correction::Free, Correction::Held] {
            let mut native = Bench::new();
            let animation = clip(b"aaa0", &[(CHEST, 0.15), (NECK, -0.1), (HEAD, 0.2)]);
            native.play(animation.clone(), 0.0);
            let admission = MotionAdmission::from_resources(
                &native.skeleton,
                &[SkelMesh {
                    id: DatId::from_str("test"),
                    meshes: Vec::new(),
                    occlude_type: 0,
                    motion_membership: Some((0..native.skeleton.joints.len() as u16).collect()),
                }],
            )
            .unwrap();
            let mut queue = MotionQueue::default();
            queue
                .register(MotionRequest::new(
                    MotionRole::try_from(0).unwrap(),
                    Arc::new(animation),
                ))
                .unwrap();
            let mut frame = MotionFrame::default();
            queue.sample(&admission, &mut frame).unwrap();
            let mut prepared = SkeletonAuthority::of(&native.skeleton);
            let mut pose = Vec::new();
            let mut work = PoseScratch::default();
            let composition = Composition {
                root: RootTransform::identity(),
                policy: PosePolicy::DIRECT_AFFINE,
                parent_overrides: &[],
                mount: None,
            };
            for _ in 0..4 {
                let expected = native.pass(Some(ahead()), correction);
                composition
                    .pose_into(&mut pose, &mut work, &native.skeleton, |bone| {
                        frame.record(bone)
                    })
                    .unwrap();
                prepared.settle_prepared(
                    &mut pose,
                    &mut work,
                    &native.skeleton,
                    &frame,
                    composition,
                    Some(ahead()),
                    correction,
                    1.0,
                );
                for (a, b) in pose.iter().zip(&expected) {
                    for (a, b) in a.to_cols_array().into_iter().zip(b.to_cols_array()) {
                        assert!((a - b).abs() < 1e-5);
                    }
                }
            }
        }
    }

    #[test]
    fn a_bone_only_the_outgoing_clip_keys_goes_to_rest_with_the_blend_and_an_instant_one_snaps() {
        let held_deg = 30.0_f32;
        for blend in [6.0_f32, 0.0] {
            let mut bench = Bench::new();
            bench.play(clip(b"aaa0", &[(HEAD, held_deg.to_radians())]), 0.0);
            for _ in 0..3 {
                bench.pass(None, Correction::Free);
            }
            bench.play(clip(b"bbb0", &[(1, 0.0)]), blend);
            // Every pass of the blend takes its share of the way home, the pass it lands on included, so nothing is
            // held to the end and nothing is left over after it.
            for pass in 1..=(blend as usize).max(1) {
                let pose = bench.pass(None, Correction::Free);
                let expected = if blend == 0.0 {
                    0.0
                } else {
                    held_deg * (1.0 - pass as f32 / blend)
                };
                assert!(
                    (clip_yaw_deg(&pose, HEAD) - expected).abs() < TOLERANCE_DEG,
                    "blend {blend}: pass {pass} read the head at {:.2}, expected {expected:.2}",
                    clip_yaw_deg(&pose, HEAD)
                );
            }
            assert!(!bench.motions.is_transitioning());
            assert!(!bench.authority.owes(HEAD));
            let pose = bench.pass(None, Correction::Free);
            assert!(yaw_deg(&pose, HEAD).abs() < TOLERANCE_DEG);
        }
    }

    #[test]
    fn a_bone_handed_to_the_slot_under_it_goes_there_with_the_blend() {
        let over_deg = 30.0_f32;
        let under_deg = -20.0_f32;
        let blend = 8.0_f32;
        let mut bench = Bench::new();
        bench.play(clip(b"aaa1", &[(HEAD, over_deg.to_radians())]), 0.0);
        bench.play(clip(b"uuu0", &[(HEAD, under_deg.to_radians())]), 0.0);
        for _ in 0..3 {
            bench.pass(None, Correction::Free);
        }
        bench.play(clip(b"bbb1", &[(1, 0.0)]), blend);
        for pass in 1..=blend as usize {
            let pose = bench.pass(None, Correction::Free);
            let expected = over_deg + (under_deg - over_deg) * pass as f32 / blend;
            assert!(
                (clip_yaw_deg(&pose, HEAD) - expected).abs() < TOLERANCE_DEG,
                "pass {pass} read the head at {:.2}, expected {expected:.2}",
                clip_yaw_deg(&pose, HEAD)
            );
        }
        assert!(!bench.motions.is_transitioning());
        assert_eq!(bench.clips.writer(HEAD), Some(0));
        assert!(!bench.authority.owes(HEAD));
    }

    /// A clip that plays once and has played out (a weapon draw or sheathe) was authored to end where the next motion
    /// takes over, so what it hands on changes hands as the clips write it: a bone only the next clip keys is on its
    /// record from the first pass, and one only the played-out clip keys holds its key, as the sampler holds it. Out
    /// of a loop the same request is carried.
    #[test]
    fn a_handover_out_of_a_played_out_one_shot_goes_as_the_clips_write_it() {
        let taken_deg = 40.0_f32;
        let held_deg = 30.0_f32;
        let blend = 8.0_f32;
        for one_shot in [true, false] {
            let mut bench = Bench::new();
            bench.motions.register_animation(
                clip(b"ind0", &[(1, 0.0), (HEAD, held_deg.to_radians())]),
                LoopParams {
                    num_loops: one_shot.then_some(1),
                    ..looping()
                },
                Some(TransitionParams {
                    transition_in_time: 0.0,
                    ..Default::default()
                }),
                |_| true,
            );
            // Past the clip's own length, so a one-shot has played out.
            for _ in 0..12 {
                bench.pass(None, Correction::Free);
            }
            assert_eq!(bench.motions.holds_finished_one_shot(0), one_shot);
            bench.play(
                clip(b"btl0", &[(1, 0.0), (NECK, taken_deg.to_radians())]),
                blend,
            );
            let mut widest_gap = 0.0_f32;
            for _ in 0..blend as usize {
                let clips = bench.clips_pose();
                let shown = bench.settle(None, Correction::Free);
                for joint in [NECK, HEAD] {
                    widest_gap = widest_gap
                        .max((clip_yaw_deg(&shown, joint) - clip_yaw_deg(&clips, joint)).abs());
                }
            }
            if one_shot {
                assert!(
                    widest_gap < TOLERANCE_DEG,
                    "out of a played-out one-shot the pose left the clips' by {widest_gap:.2} deg"
                );
            } else {
                assert!(
                    widest_gap > taken_deg / 2.0,
                    "out of a loop the handover is carried: only {widest_gap:.2} deg off the clips' pose"
                );
            }
        }
    }

    #[test]
    fn a_bone_only_the_incoming_clip_keys_comes_in_over_the_blend_that_brought_it() {
        let taken_deg = 30.0_f32;
        let blend = 8.0_f32;
        let mut bench = Bench::new();
        bench.play(clip(b"aaa0", &[(1, 0.0)]), 0.0);
        for _ in 0..3 {
            bench.pass(None, Correction::Free);
        }
        bench.play(
            clip(b"bbb0", &[(1, 0.0), (HEAD, taken_deg.to_radians())]),
            blend,
        );
        let mut last = 0.0_f32;
        for pass in 1..=blend as usize {
            let pose = bench.pass(None, Correction::Free);
            let now = clip_yaw_deg(&pose, HEAD);
            assert!(
                (0.0..=taken_deg / (blend - 1.0) + TOLERANCE_DEG).contains(&(now - last)),
                "pass {pass}: the head stepped {:.2}",
                now - last
            );
            last = now;
        }
        // It arrives with the blend that brought it.
        assert!(!bench.motions.is_transitioning());
        assert!((last - taken_deg).abs() < TOLERANCE_DEG);
        assert!(!bench.authority.owes(HEAD));
    }

    /// An empty slot takes its clip outright whatever the request names, so the bones it takes come in on the
    /// request's own blend: the one it named, or with none named the blend it runs in its other slots. Named instant,
    /// they snap.
    #[test]
    fn a_clip_put_in_an_empty_slot_comes_in_on_its_request_s_blend() {
        let taken_deg = 30.0_f32;
        let legs_blend = 8.0_f32;
        // What the upper body's request names, and the pass its bone lands on.
        for (asked, lands) in [(None, 8_usize), (Some(4.0_f32), 4), (Some(0.0), 1)] {
            let mut bench = Bench::new();
            bench.play(clip(b"aaa0", &[(1, 0.0)]), 0.0);
            for _ in 0..3 {
                bench.pass(None, Correction::Free);
            }
            // One request: the legs blend on, and the upper body's slot had nothing, so its clip goes in outright.
            bench.play(clip(b"bbb0", &[(1, 0.0)]), legs_blend);
            bench.motions.register_animation(
                clip(b"bbb1", &[(HEAD, taken_deg.to_radians())]),
                looping(),
                asked.map(|blend| TransitionParams {
                    transition_in_time: blend,
                    ..Default::default()
                }),
                |_| true,
            );
            let step_limit = taken_deg / (lands.max(2) - 1) as f32 + TOLERANCE_DEG;
            let mut last = 0.0_f32;
            for pass in 1..=legs_blend as usize {
                let pose = bench.pass(None, Correction::Free);
                let now = clip_yaw_deg(&pose, HEAD);
                if lands > 1 {
                    assert!(
                        now - last <= step_limit,
                        "asked {asked:?}: pass {pass} stepped the head {:.2}",
                        now - last
                    );
                }
                assert_eq!(
                    (now - taken_deg).abs() < TOLERANCE_DEG,
                    pass >= lands,
                    "asked {asked:?}: pass {pass} read the head at {now:.2}, landing on pass {lands}"
                );
                last = now;
            }
            assert!(!bench.authority.owes(HEAD));
        }
    }

    /// A point at the neck's height, `yaw_deg` round from the actor's forward as [`yaw_deg`] reads it.
    fn point_at(yaw_deg: f32) -> Vec3 {
        let yaw = yaw_deg.to_radians();
        Vec3::new(20.0 * yaw.cos(), -1.55, 20.0 * yaw.sin())
    }

    /// An event look splits as the reference does: the neck takes it alone until its ellipse ends, and the
    /// chest takes the rest, both on top of the clip.
    #[test]
    fn a_neck_first_look_turns_the_chest_only_past_the_necks_reach() {
        let turned = |point_deg: Option<f32>| {
            let mut bench = Bench::new();
            bench.play(clip(b"idl0", &[(CHEST, 0.2), (NECK, -0.1)]), 0.0);
            let look = point_deg.map(|deg| Look {
                point: point_at(deg),
                split: LookSplit::NeckFirst,
                ..ahead()
            });
            let pose = bench.pass(look, Correction::Free);
            (yaw_deg(&pose, CHEST), yaw_deg(&pose, HEAD))
        };
        let (chest_clip, head_clip) = turned(None);

        let (chest, head) = turned(Some(-15.0));
        assert!((chest - chest_clip).abs() < TOLERANCE_DEG, "chest {chest}");
        assert!(
            (head - head_clip + 15.0).abs() < TOLERANCE_DEG,
            "head turned {}",
            head - head_clip
        );

        let (chest, head) = turned(Some(-35.0));
        assert!(chest - chest_clip < -5.0, "chest {chest}");
        assert!(
            (head - head_clip + 35.0).abs() < TOLERANCE_DEG,
            "head turned {}",
            head - head_clip
        );
    }

    /// The look-at measures from the pose the bones stand in, so while a handover turns the spine under it the head
    /// stays on the point instead of riding the turn.
    #[test]
    fn under_a_handover_the_head_stays_on_the_point() {
        let spine = 0.7_f32;
        let blend = 8.0_f32;
        let point_deg = -30.0_f32;
        let look = Look {
            point: point_at(point_deg),
            ..ahead()
        };
        let mut bench = Bench::new();
        bench.play(clip(b"aaa0", &[(SPINE, spine), (CHEST, 0.2)]), 0.0);
        for _ in 0..4 {
            bench.pass(Some(look), Correction::Free);
        }
        bench.play(clip(b"bbb0", &[(CHEST, 0.2)]), blend);
        for pass in 1..=(blend as usize + 2) {
            let pose = bench.pass(Some(look), Correction::Free);
            assert!(
                (yaw_deg(&pose, HEAD) - point_deg).abs() < TOLERANCE_DEG,
                "pass {pass}: the head read {:.2} with the point at {point_deg}",
                yaw_deg(&pose, HEAD)
            );
        }
        assert!(
            bench.clips.get(SPINE).is_none(),
            "the spine went to rest under the head"
        );
    }

    /// One point gives one head: the look-at lands the head on the point wherever the clip has the body, and stops at
    /// its records' reach rather than ever turning past it. Half open, it turns half way.
    #[test]
    fn the_head_lands_on_the_point_and_never_past_it() {
        let idle = || clip(b"idl0", &[(CHEST, 0.2), (NECK, -0.1), (HEAD, 0.05)]);
        let mut bench = Bench::new();
        bench.play(idle(), 0.0);
        let clip_head = yaw_deg(&bench.pass(None, Correction::Free), HEAD);
        let reach = 0.16_f32.atan2(0.5).to_degrees() + 0.24_f32.atan2(0.5).to_degrees();
        for point_deg in [-40.0_f32, -20.0, -10.0, 10.0, 20.0, 30.0] {
            let mut bench = Bench::new();
            bench.play(idle(), 0.0);
            let look = Look {
                point: point_at(point_deg),
                ..ahead()
            };
            let pose = bench.pass(Some(look), Correction::Free);
            assert!(
                (yaw_deg(&pose, HEAD) - point_deg).abs() < TOLERANCE_DEG,
                "a point at {point_deg}: the head read {:.2}",
                yaw_deg(&pose, HEAD)
            );
            let half = bench.pass(
                Some(Look {
                    weight: 0.5,
                    ..look
                }),
                Correction::Free,
            );
            let halfway = clip_head + (point_deg - clip_head) * 0.5;
            assert!(
                (yaw_deg(&half, HEAD) - halfway).abs() < 2.0 * TOLERANCE_DEG,
                "half open on a point at {point_deg}: the head read {:.2}, half way is {halfway:.2}",
                yaw_deg(&half, HEAD)
            );
        }
        let mut bench = Bench::new();
        bench.play(idle(), 0.0);
        let far = Look {
            point: point_at(60.0),
            ..ahead()
        };
        let pose = bench.pass(Some(far), Correction::Free);
        assert!(
            (yaw_deg(&pose, HEAD) - (clip_head + reach)).abs() < TOLERANCE_DEG,
            "out of reach the head stops at its records' reach; read {:.2}",
            yaw_deg(&pose, HEAD)
        );
    }

    /// A point rising through either record's up/down reach turns the head smoothly: inside its ellipse each record turns
    /// toward the point as it was given, the way retail's clamp hands it back, so nothing changes as the point reaches a
    /// rim. A clamp handing back its stretched projection inside the rim lifts the aim by the record's aspect ratio right
    /// up to the rim and drops it there, a jump of the head by 8 and 11 deg on these records.
    #[test]
    fn a_point_rising_through_a_records_reach_turns_the_head_smoothly() {
        const STEP_DEG: f32 = 0.1;
        let mut bench = Bench::new();
        bench.play(clip(b"idl0", &[(CHEST, 0.0), (NECK, 0.0)]), 0.0);
        let mut last: Option<f32> = None;
        // Level to 30 deg up, past both records' up/down reach (6.8 and 17.7 deg).
        for step in 0..=300 {
            let rise = (step as f32 * STEP_DEG).to_radians();
            let look = Look {
                point: Vec3::new(20.0, -1.55 - 20.0 * rise.tan(), 0.0),
                ..ahead()
            };
            let now = pitch_deg(&bench.pass(Some(look), Correction::Free), HEAD);
            if let Some(last) = last {
                assert!(
                    (now - last).abs() < 1.0,
                    "the head jumped {:.2} deg with the point {:.1} deg up",
                    now - last,
                    rise.to_degrees()
                );
            }
            last = Some(now);
        }
    }

    /// The rule a locked stop has to keep: the target did not move, so the head does not either. The side step's
    /// twist comes out of the body under a head that stays on the point.
    #[test]
    fn a_locked_stop_keeps_the_head_on_the_point_and_untwists_the_body_under_it() {
        let blend = 8.0_f32;
        for point_deg in [0.0_f32, -15.0, 15.0] {
            let look = Look {
                point: point_at(point_deg),
                ..ahead()
            };
            let mut bench = Bench::new();
            bench.play(
                clip(
                    b"mvl0",
                    &[(CHEST, 40_f32.to_radians()), (NECK, -28.6_f32.to_radians())],
                ),
                0.0,
            );
            let mut pose = Vec::new();
            for _ in 0..4 {
                pose = bench.pass(Some(look), Correction::Held);
            }
            let twisted = yaw_deg(&pose, CHEST);
            let idle = || clip(b"idl0", &[(CHEST, 0.0), (NECK, 0.0)]);
            bench.play(idle(), blend);
            for pass in 1..=(blend as usize + 3) {
                pose = bench.pass(Some(look), Correction::Free);
                assert!(
                    (yaw_deg(&pose, HEAD) - point_deg).abs() < TOLERANCE_DEG,
                    "point {point_deg}, pass {pass}: the head read {:.2}",
                    yaw_deg(&pose, HEAD)
                );
            }
            // The stop lands on exactly the pose standing still gives the same point, the twist gone from the body.
            let mut standing = Bench::new();
            standing.play(idle(), 0.0);
            let still = standing.pass(Some(look), Correction::Free);
            for (joint, (a, b)) in pose.iter().zip(&still).enumerate() {
                assert!(
                    a.abs_diff_eq(*b, 1e-3),
                    "point {point_deg}: joint {joint} stopped at {a:?}, standing still is {b:?}"
                );
            }
            assert!(
                (yaw_deg(&still, CHEST) - twisted).abs() > 5.0,
                "point {point_deg}: the chest stood the same twisted as still ({twisted:.1})"
            );
        }
    }

    #[test]
    fn locked_on_a_side_step_each_record_turns_from_its_own_bone_and_the_head_lands_on_the_point() {
        let chest_deg = 40.0_f32;
        let neck_deg = -28.6_f32;
        let clip_head_deg = -(chest_deg + neck_deg);

        let mut held = Bench::new();
        held.play(
            clip(
                b"mvl0",
                &[
                    (CHEST, chest_deg.to_radians()),
                    (NECK, neck_deg.to_radians()),
                ],
            ),
            0.0,
        );
        let pose = held.pass(Some(ahead()), Correction::Held);
        assert!(
            yaw_deg(&pose, HEAD).abs() < TOLERANCE_DEG,
            "held, the head should land on the point; read {:.2}",
            yaw_deg(&pose, HEAD)
        );
        let chest_limit_deg = 0.16_f32.atan2(0.5).to_degrees();
        assert!(
            (yaw_deg(&pose, CHEST).abs() - (chest_deg - chest_limit_deg)).abs() < TOLERANCE_DEG,
            "held, the chest takes out only its own record's reach; read {:.2}",
            yaw_deg(&pose, CHEST)
        );

        // Unlocked at full weight the look-at aims the same way: one point, one pose.
        let mut free = Bench::new();
        free.play(
            clip(
                b"mvl0",
                &[
                    (CHEST, chest_deg.to_radians()),
                    (NECK, neck_deg.to_radians()),
                ],
            ),
            0.0,
        );
        let unlocked = free.pass(Some(ahead()), Correction::Free);
        for (joint, (a, b)) in unlocked.iter().zip(&pose).enumerate() {
            assert!(
                a.abs_diff_eq(*b, 1e-4),
                "joint {joint}: unlocked {a:?} against locked {b:?}"
            );
        }
        // With the look-at closed only the lock aims; the clip's head stands where the clip put it.
        let mut closed = Bench::new();
        closed.play(
            clip(
                b"mvl0",
                &[
                    (CHEST, chest_deg.to_radians()),
                    (NECK, neck_deg.to_radians()),
                ],
            ),
            0.0,
        );
        let pose = closed.pass(
            Some(Look {
                weight: 0.0,
                ..ahead()
            }),
            Correction::Free,
        );
        assert!((yaw_deg(&pose, HEAD) - clip_head_deg).abs() < TOLERANCE_DEG);
    }

    #[test]
    fn a_change_of_correction_never_jumps_and_lands_with_the_blend_that_made_it() {
        let blend = 8.0_f32;
        let mut bench = Bench::new();
        bench.play(clip(b"mvl0", &[(CHEST, 40_f32.to_radians())]), 0.0);
        let mut last = Vec::new();
        for _ in 0..4 {
            last = bench.pass(Some(ahead()), Correction::Held);
        }
        bench.play(clip(b"idl0", &[(CHEST, 0.0)]), blend);
        let first = bench.pass(Some(ahead()), Correction::Free);
        for joint in [CHEST, NECK, HEAD] {
            let moved = yaw_deg(&first, joint) - yaw_deg(&last, joint);
            assert!(
                moved.abs() < 40.0 / blend + TOLERANCE_DEG,
                "joint {joint} jumped {moved:.2} on the pass the correction changed"
            );
        }
        let mut owed_until = None;
        let mut blend_until = None;
        for pass in 2..=(blend as usize + 4) {
            bench.pass(Some(ahead()), Correction::Free);
            if owed_until.is_none() && !(bench.authority.owes(CHEST) || bench.authority.owes(NECK))
            {
                owed_until = Some(pass);
            }
            if blend_until.is_none() && !bench.motions.is_transitioning() {
                blend_until = Some(pass);
            }
        }
        assert_eq!(owed_until, blend_until);
    }
}
