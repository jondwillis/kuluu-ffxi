use std::collections::HashMap;

use ffxi_dat::datid::DatId;
use ffxi_dat::skel_anim::{KeyFrameTransform, SkeletonAnimation};

use crate::motion_queue::OriginalMotionDelta;

/// Raw shortest-side interpolation shared by authored sampling and layer composition.
pub use ffxi_dat::skel_anim::interpolate_rotation_raw as merge_layer_rotation;

fn weighted_sum(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let inv = 1.0 - t;
    [
        a[0] * inv + b[0] * t,
        a[1] * inv + b[1] * t,
        a[2] * inv + b[2] * t,
        a[3] * inv + b[3] * t,
    ]
}

fn dot4(a: [f32; 4], b: [f32; 4]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

/// `q` or its negation, whichever lies on `reference`'s side of the sphere: the same rotation either way.
fn on_side_of(q: [f32; 4], reference: [f32; 4]) -> [f32; 4] {
    if dot4(q, reference) < 0.0 {
        q.map(|c| -c)
    } else {
        q
    }
}

/// A record's bind orientation: the rotation a bone no clip keys stands in.
const BIND_ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// How near `q` stands to `to`, normalised: 1 on it, 0 half a turn away. A sum with no length counts as furthest.
fn nearness(q: [f32; 4], to: [f32; 4]) -> f32 {
    let lengths = (dot4(q, q) * dot4(to, to)).sqrt();
    if lengths <= f32::EPSILON {
        0.0
    } else {
        dot4(q, to).abs() / lengths
    }
}

/// The two quaternions one bone's crossfade merges, each kept on the side of the sphere it stood on the tick
/// before. Retail picks the short way round afresh on every sample ([`merge_layer_rotation`]); where the
/// two poses sit about a half turn apart while both move, that pick changes sides between ticks and the bone
/// jumps across mid-blend. Holding the pair keeps the blend on the way it set out ([`HeldArc::set_out`]).
#[derive(Clone, Copy, Debug, PartialEq)]
struct HeldArc {
    outgoing: [f32; 4],
    incoming: [f32; 4],
}

impl HeldArc {
    /// The way a merge sets out: the incoming pose the short way round from the outgoing one. Turning toward
    /// the target ([`TransitionParams::turn_toward_target`]), `facing` is the bone's own record in the clip
    /// that faces the target, and where the short way swings the bone round behind both poses as seen from
    /// there, the merge sets out the opposite way instead, which comes round through it: a left/right
    /// side-step crossfade turns through the target. Each bone is measured against its own record there,
    /// never against bind, so a bone the clips all key near a half turn from bind is behind nothing.
    fn set_out(outgoing: [f32; 4], incoming: [f32; 4], facing: Option<[f32; 4]>) -> Self {
        let short = on_side_of(incoming, outgoing);
        let Some(facing) = facing else {
            return Self {
                outgoing,
                incoming: short,
            };
        };
        let opposite = short.map(|c| -c);
        let short_mid = nearness(weighted_sum(outgoing, short, 0.5), facing);
        let behind_both = short_mid < nearness(outgoing, facing).min(nearness(incoming, facing));
        let comes_through = nearness(weighted_sum(outgoing, opposite, 0.5), facing) > short_mid;
        Self {
            outgoing,
            incoming: if behind_both && comes_through {
                opposite
            } else {
                short
            },
        }
    }

    fn held(self, outgoing: [f32; 4], incoming: [f32; 4]) -> Self {
        Self {
            outgoing: on_side_of(outgoing, self.outgoing),
            incoming: on_side_of(incoming, self.incoming),
        }
    }

    /// Retail's raw weighted sum along the held pair: a copy of the incoming side at `t == 1`.
    fn rotation(self, t: f32) -> [f32; 4] {
        if t == 1.0 {
            return self.incoming;
        }
        weighted_sum(self.outgoing, self.incoming, t)
    }
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let inv = 1.0 - t;
    [
        a[0] * inv + b[0] * t,
        a[1] * inv + b[1] * t,
        a[2] * inv + b[2] * t,
    ]
}

/// One bone's byte of retail's per-bone motion mask (`FFXiMain.dll retail-2026-09` array `.data
/// 0x1045F028`). The low six bits hold a channel category (read by `and eax,0x3f` at RVA 0x19AA3 and by
/// `test al,0x3f` at RVA 0x1A516 / 0x1A5A7); bit 6 marks a bone already claimed while base layers were
/// sampled (armed inline after every sampled slot at RVA 0x1A50D..0x1A51C, wholesale at RVA 0x19B00) and
/// is consumed only by the queued-motion policy dispatch; bit 7 says the bone accepts blend layers
/// (`test al,al` / `jns` at RVA 0x1A5A3, same test in ApplyPolicy at RVA 0x19A92).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BoneMotionMask(u8);

impl BoneMotionMask {
    const CATEGORY_BITS: u8 = 0x3f;
    /// Bit 7: the bone accepts blend layers (crossfades).
    pub const ACCEPTS_BLEND_LAYERS: u8 = 1 << 7;

    /// Every bone of every rig ships like this: shipped clips carry no category kuluu can read yet, and a
    /// gate fed by data nobody has is worse than an open one.
    pub const DEFAULT: Self = Self(1 | Self::ACCEPTS_BLEND_LAYERS);

    /// No channel category and blends refused: nothing kuluu samples can take this bone while it stands
    /// like this.
    pub const BLOCKED: Self = Self(0);

    const fn bits(self) -> u8 {
        self.0
    }

    pub fn category(self) -> u8 {
        self.bits() & Self::CATEGORY_BITS
    }

    /// Whether any motion may write this bone. The sampler branch tests nothing itself (`test al,al` at
    /// `FFXiMain.dll retail-2026-09` RVA 0x1A5A3 is the merge gate); the category decides whether a bone
    /// has a channel to be written — the policy pass dispatches on it (`and eax,0x3f`, RVA 0x19AA3) and a
    /// bone with none reaches no handler.
    pub fn writable(self) -> bool {
        self.category() != 0
    }

    pub fn accepts_blend_layers(self) -> bool {
        self.bits() & Self::ACCEPTS_BLEND_LAYERS != 0
    }

    /// Clear bit 7: the bone keeps whatever its base layer produced through any crossfade.
    #[must_use]
    pub fn without_blend_layers(self) -> Self {
        Self(self.bits() & !Self::ACCEPTS_BLEND_LAYERS)
    }
}

/// Every bone's record for one frame — retail's pose scratch (`FFXiMain.dll retail-2026-09` array `.data
/// 0x1045F030`, stride `0x34`). The
/// queue resets all records to defaults each frame and then lets each active motion layer overwrite the
/// bones it keys; that reset pass is what pins the layout: quaternion at +0x00, translation at +0x10,
/// scale at +0x1C (RVA 0x1A463..0x1A4B5, writing defaults from the globals `[0x10456d2c]`..`[0x10456d38]`
/// and `[0x10456d3c]`, and scale from `.rdata 0x1035109C`).
///
/// A bone no layer keys this frame therefore holds **nothing**: the reset pass runs again next frame and
/// whatever is left standing is a live layer's sample or the skeleton's own default (`update_joint` builds
/// that bone's transform from its bind data when no record exists). Carrying an unkeyed bone across frames
/// instead makes the pose depend on which motion happened to write it last — an upper body twisted by one
/// finished battle clip and never written again stays twisted forever.
#[derive(Default)]
pub struct BonePoseScratch {
    records: Vec<Option<KeyFrameTransform>>,
    /// The slot whose layer wrote each record this frame.
    writers: Vec<Option<usize>>,
}

impl BonePoseScratch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Grow or shrink the record list to a skeleton's bone count. A different count is a different
    /// skeleton, so carried records do not survive it.
    pub fn set_bone_count(&mut self, bones: usize) {
        if self.records.len() != bones {
            self.records.clear();
            self.records.resize(bones, None);
            self.writers.clear();
            self.writers.resize(bones, None);
        }
    }

    pub fn bone_count(&self) -> usize {
        self.records.len()
    }

    /// retail's reset pass (`FFXiMain.dll retail-2026-09` RVA 0x1A463..0x1A4B5): size the record list and
    /// clear every record to nothing, which is what makes each frame read from the live layers rather than
    /// from history.
    pub fn begin_frame(&mut self, bones: usize) {
        self.set_bone_count(bones);
        self.clear();
    }

    /// This frame's record. `None` means no live layer keyed the bone, so the caller falls back to the
    /// skeleton default.
    pub fn get(&self, bone: usize) -> Option<KeyFrameTransform> {
        self.records.get(bone).copied().flatten()
    }

    /// The slot whose layer wrote this frame's record; `None` with no record.
    pub fn writer(&self, bone: usize) -> Option<usize> {
        self.writers.get(bone).copied().flatten()
    }

    /// Drop every carried record (pose-state reset or model swap).
    pub fn clear(&mut self) {
        for record in self.records.iter_mut() {
            *record = None;
        }
        for writer in self.writers.iter_mut() {
            *writer = None;
        }
    }

    /// Record what this frame sampled for one bone, including the empty case: an unkeyed bone is cleared,
    /// not inherited.
    fn write(&mut self, bone: usize, sampled: Option<(usize, KeyFrameTransform)>) {
        if let Some(slot) = self.records.get_mut(bone) {
            *slot = sampled.map(|(_, record)| record);
        }
        if let Some(writer) = self.writers.get_mut(bone) {
            *writer = sampled.map(|(slot, _)| slot);
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LoopParams {
    pub loop_duration: Option<f32>,

    pub num_loops: Option<u32>,
    pub low_priority: bool,
}

impl LoopParams {
    pub fn low_priority_loop() -> Self {
        LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: true,
        }
    }
}

#[derive(Clone)]
pub struct TransitionParams {
    pub transition_in_time: f32,
    pub transition_out_time: f32,
    pub eager_transition_out: bool,
    /// Start the clip in step with the one it replaces in its slot ([`in_step_start`]) instead of on its
    /// first frame. A request without parameters of its own takes this from the clip it replaces, the way
    /// it takes that clip's out time.
    pub in_step: bool,
    /// The crossfade turns toward the target rather than the short way round where the short way would swing
    /// a bone behind both poses ([`HeldArc::set_out`]): set while the actor is locked on, facing its target.
    /// The pose that faces the target is [`Self::facing`] when the request names one, otherwise the clip the slot
    /// holds when the request comes in: locked on, the chooser never goes from one side step straight to the other
    /// but shows the straight gait between them ([`crate::actor_state::SideStepFlipLatch`]), or idle when the feet
    /// stopped in between.
    pub turn_toward_target: bool,
    /// The pose that faces the target, when the request knows one better than the clip the slot holds: a clip
    /// authored turned off the actor's forward is no measure of where the target is.
    pub facing: Option<AnimationSnapshot>,
}

impl Default for TransitionParams {
    fn default() -> Self {
        TransitionParams {
            transition_in_time: 7.5,
            transition_out_time: 7.5,
            eager_transition_out: false,
            in_step: false,
            turn_toward_target: false,
            facing: None,
        }
    }
}

/// An outgoing clip shorter than this many frames hands no step on (`FFXiMain.dll retail-2026-09`
/// `.rdata` RVA 0x32A22C, read at RVA 0x1AE87).
const IN_STEP_MIN_SPAN: f32 = 0.001;

/// Aligns a request using prepared cycle spans, while retaining all encoded samples for interpolation.
/// The blend is measured in native playback units, like the outgoing playhead.
/// See `docs/skeletal-layer-input-producer-observations.json` for the observed clock conversion and covered inputs.
pub fn in_step_start(
    outgoing: &SkeletonAnimationContext,
    incoming: &SkeletonAnimation,
    blend_frames: f32,
) -> f32 {
    // Keep the span ratio wide until wrapping; long blends magnify early rounding.
    let span = |clip: &SkeletonAnimation| {
        clip.num_frames.saturating_sub(1) as f64 / f64::from(clip.key_frame_duration)
    };
    let (from, to) = (span(&outgoing.animation), span(incoming));
    let spans_usable = from > f64::from(IN_STEP_MIN_SPAN) && to > 0.0 && to.is_finite();
    if !spans_usable {
        return 0.0;
    }
    let keys = f64::from(outgoing.current_frame) * f64::from(outgoing.animation.key_frame_duration)
        + f64::from(incoming.key_frame_duration) * f64::from(blend_frames);
    (keys * to / from).rem_euclid(to) as f32
}

/// Raw clip sampling and playback state. An owning coordinator supplies admitted semantic roles.
/// Standalone construction does not establish a selected client motion owner.
#[derive(Clone)]
pub struct SkeletonAnimationContext {
    pub animation: SkeletonAnimation,
    pub loop_params: LoopParams,
    pub transition_params: Option<TransitionParams>,
    pub current_frame: f32,
    pub frames_since_complete: f32,
    pub total_life_time: f32,
    playback_rate: f32,
    completed: bool,
    loop_counter: u32,
    sampling_role: usize,
    /// Explicit key extent and playable slice `[start, end)` for clock selection and wrapping.
    extent: clip_range::CycleExtent,
}

/// One clock update for native motion contexts.
#[derive(Debug, Clone, Copy)]
pub enum MotionClockStep {
    /// Host-frame timing in skeleton frames. Every clip clock scales by its rate and the elapsed frames.
    /// Host frames have no original update cadence, so they never select the fixed one-key branch.
    /// A clock that one baseline update advances by whole cycles still holds its sampled phase.
    HostFrames(f32),
    /// One original motion update. A closed gate holds key clocks while blend and cleanup time continue.
    Original {
        delta: OriginalMotionDelta,
        clock_open: bool,
    },
}

impl MotionClockStep {
    /// Skeleton frames for blend progress and cleanup time.
    /// One original delta unit is half a skeleton frame (`docs/skeletal-queue-lifecycle-observations.json`).
    pub fn elapsed_frames(self) -> f32 {
        match self {
            Self::HostFrames(frames) => frames,
            Self::Original { delta, .. } => delta.effective() * 0.5,
        }
    }
}

impl SkeletonAnimationContext {
    pub fn new(
        animation: SkeletonAnimation,
        loop_params: LoopParams,
        transition_params: Option<TransitionParams>,
    ) -> Self {
        let sampling_role = (animation.id.final_digit().unwrap_or(0) as usize).min(7);
        SkeletonAnimationContext {
            animation,
            loop_params,
            transition_params,
            current_frame: 0.0,
            frames_since_complete: 0.0,
            total_life_time: 0.0,
            playback_rate: 1.0,
            completed: false,
            loop_counter: 0,
            sampling_role,
            extent: clip_range::CycleExtent::NONE,
        }
    }

    /// Selects a positive explicit key extent. Other values keep the authored extent.
    pub fn with_clock_limit(mut self, keys: f32) -> Self {
        self.extent.limit = if keys > 0.0 && keys.is_finite() {
            keys
        } else {
            0.0
        };
        self
    }

    pub fn advance(&mut self, elapsed_frames: f32) {
        self.step(MotionClockStep::HostFrames(elapsed_frames));
    }

    /// Applies one clock update. See `docs/skeletal-queue-lifecycle-observations.json` for the original rules.
    pub fn step(&mut self, step: MotionClockStep) {
        let elapsed_frames = step.elapsed_frames();
        self.total_life_time += elapsed_frames;

        let eager = self
            .transition_params
            .as_ref()
            .map(|t| t.eager_transition_out)
            .unwrap_or(false);
        if self.completed || eager {
            self.frames_since_complete += elapsed_frames;
        }

        if self.completed {
            return;
        }
        if matches!(
            step,
            MotionClockStep::Original {
                clock_open: false,
                ..
            }
        ) {
            return;
        }

        if self.loop_params.loop_duration == Some(0.0) {
            self.current_frame = self.cycle_bounds().0;
            self.completed = true;
            return;
        }

        let increment = match step {
            // The fixed branch ignores speed and delta. Its unit key rate makes one key one frame.
            MotionClockStep::Original { .. } if self.steps_one_key() => 1.0,
            _ => {
                let length = self.animation.length_in_frames();
                let loop_duration = self.loop_params.loop_duration.unwrap_or(length);
                elapsed_frames * self.playback_rate * (length / loop_duration)
            }
        };

        let previous_sample = self.current_frame;
        self.current_frame += increment;
        self.current_frame = self.apply_loop_bounds(previous_sample);
        // Loop counting above still follows host time; only the sampled phase is held.
        if matches!(step, MotionClockStep::HostFrames(_)) && self.wraps_whole_cycles_per_update() {
            self.current_frame = previous_sample;
        }
    }

    /// Whether one original update at the baseline cadence advances this clock by whole cycles.
    ///
    /// Original updates step whole delta units, and the baseline cadence publishes two units, one skeleton
    /// frame, per update (`docs/original-capped-clock-observations.json`). An unlimited clock wraps at its
    /// prepared extent (`docs/skeletal-terminal-key-observations.json`). A clip whose cycle that step
    /// spans exactly, such as a two-sample clip at unit key rate, therefore samples its entry key
    /// on every update. Fractional host frames would otherwise sweep it through the whole cycle.
    fn wraps_whole_cycles_per_update(&self) -> bool {
        let cycle = self.cycle_frames();
        let length = self.animation.length_in_frames();
        let loop_duration = self.loop_params.loop_duration.unwrap_or(length);
        let per_update = self.playback_rate * (length / loop_duration);
        if !(cycle > 0.0 && per_update > 0.0 && cycle.is_finite() && per_update.is_finite()) {
            return false;
        }
        let cycles = per_update / cycle;
        cycles.round() >= 1.0 && (cycles - cycles.round()).abs() <= 1e-4
    }

    /// Original updates advance one key when the effective extent is two keys at unit key rate.
    fn steps_one_key(&self) -> bool {
        let extent = if self.extent.limit > 0.0 {
            self.extent.limit
        } else {
            self.animation.num_frames.saturating_sub(1) as f32
        };
        extent == 2.0 && self.animation.key_frame_duration == 1.0
    }

    fn cycle_frames(&self) -> f32 {
        let (start, end) = self.cycle_bounds();
        end - start
    }

    pub fn get_joint_transform(&self, joint: usize) -> Option<KeyFrameTransform> {
        self.sample_initial(joint, KeyFrameTransform::default())
            .filter(|sample| sample.admitted)
            .map(|sample| sample.record)
    }

    pub fn sample_initial(
        &self,
        joint: usize,
        prior: KeyFrameTransform,
    ) -> Option<crate::channel_sampling::InitialChannelSample> {
        crate::channel_sampling::initial_sample(
            &self.animation,
            joint as u32,
            self.current_frame,
            self.sampling_role,
            prior,
        )
    }

    pub fn merge_sample(
        &self,
        joint: usize,
        prior: KeyFrameTransform,
        weight: f32,
    ) -> Option<KeyFrameTransform> {
        crate::channel_sampling::merge_sample(
            &self.animation,
            joint as u32,
            self.current_frame,
            self.sampling_role,
            prior,
            weight,
        )
    }

    pub fn is_done_looping(&self) -> bool {
        self.loop_params.num_loops.is_none() || self.completed
    }

    /// A clip with a loop count that has played them all, which retail's queue reads off an element whose
    /// count has run out (`FFXiMain.dll retail-2026-09` RVA 0x1A890).
    pub fn is_finished_one_shot(&self) -> bool {
        self.loop_params.num_loops.is_some() && self.completed
    }

    /// Clip-end crossings so far. A finite count stops rising when the context completes.
    pub fn loops_completed(&self) -> u32 {
        self.loop_counter
    }

    /// Frames in one cycle, the point where `current_frame` wraps or completes.
    pub fn cycle_length(&self) -> f32 {
        self.cycle_frames()
    }

    /// Whether an explicit key extent replaces the authored extent.
    pub fn has_clock_limit(&self) -> bool {
        self.extent.limit > 0.0
    }

    fn apply_loop_bounds(&mut self, previous_sample: f32) -> f32 {
        let max_loops = self.loop_params.num_loops.unwrap_or(0);
        let (start, end) = self.cycle_bounds();
        let length = end - start;
        if !(length > 0.0 && (self.current_frame >= end || self.current_frame < start)) {
            return self.current_frame;
        }
        // One update consumes one finite count, however many cycles it crosses.
        // The final crossing keeps the previous sample. The exact forward boundary counts as a crossing.
        self.loop_counter = self.loop_counter.saturating_add(1);
        if max_loops != 0 && self.loop_counter >= max_loops {
            self.completed = true;
            return previous_sample;
        }
        let relative = f64::from(self.current_frame - start).rem_euclid(f64::from(length));
        start + relative as f32
    }
}

/// Roles admitted by a motion owner for its complete lifetime.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AnimationRoleAdmission {
    #[default]
    ObservedSeven,
    /// Kuluu's own eighth slot: docs/animation-role-eight-inventory-implement-2d89-w47-20261228.json
    NativeEight,
}

impl AnimationRoleAdmission {
    pub fn resolve(self, role: usize) -> Option<usize> {
        match self {
            Self::ObservedSeven => crate::motion_queue::MotionRole::try_from(role)
                .ok()
                .map(|role| role.index()),
            Self::NativeEight => Some(role.min(7)),
        }
    }

    pub fn animation_slot(self, id: DatId) -> Option<usize> {
        self.resolve(id.final_digit().unwrap_or(0) as usize)
    }

    fn admits_slot(self, role: usize) -> bool {
        match self {
            Self::ObservedSeven => role < crate::motion_queue::MOTION_ROLE_COUNT,
            Self::NativeEight => role < 8,
        }
    }

    fn admits_sources(self, roles: u8) -> bool {
        self == Self::NativeEight || roles & (1 << 7) == 0
    }
}

// Base layers claim shared bones in descending order. Other slots retain the existing fallback order;
// their overlay composition has not been qualified by the base-layer observations.
fn sampling_priority(slot: usize) -> usize {
    if slot < 5 {
        4 - slot
    } else {
        slot
    }
}

fn sampling_slots() -> impl Iterator<Item = usize> {
    (0..5).rev().chain(5..8)
}

#[derive(Clone)]
pub struct AnimationSnapshot {
    joint_snapshots: HashMap<usize, KeyFrameTransform>,
    // Retained source roles let a new request reject an incompatible facing snapshot before allocation.
    source_roles: u8,
}

impl AnimationSnapshot {
    /// The first-frame pose from admitted seven-role layers, using the coordinator's per-bone precedence.
    pub fn of_layers<'a>(layers: impl IntoIterator<Item = &'a SkeletonAnimation>) -> Self {
        Self::of_layers_with_admission(layers, AnimationRoleAdmission::ObservedSeven)
    }

    /// Selects snapshot source roles explicitly, including the optional native eighth slot.
    pub fn of_layers_with_admission<'a>(
        layers: impl IntoIterator<Item = &'a SkeletonAnimation>,
        admission: AnimationRoleAdmission,
    ) -> Self {
        let mut layers: Vec<&SkeletonAnimation> = layers
            .into_iter()
            .filter(|clip| admission.animation_slot(clip.id).is_some())
            .collect();
        layers.sort_by_key(|clip| {
            sampling_priority((clip.id.final_digit().unwrap_or(0) as usize).min(7))
        });
        let mut joint_snapshots = HashMap::new();
        let mut source_roles = 0;
        for clip in layers {
            for &joint in clip.key_frame_sets.keys() {
                let role = (clip.id.final_digit().unwrap_or(0) as usize).min(7);
                if let Some(sample) = crate::channel_sampling::initial_sample(
                    clip,
                    joint,
                    0.0,
                    role,
                    KeyFrameTransform::default(),
                ) {
                    if sample.admitted {
                        if let std::collections::hash_map::Entry::Vacant(entry) =
                            joint_snapshots.entry(joint as usize)
                        {
                            entry.insert(sample.record);
                            source_roles |= 1 << role;
                        }
                    }
                }
            }
        }
        AnimationSnapshot {
            joint_snapshots,
            source_roles,
        }
    }

    /// Captures the effective semantic role. Standalone resource suffixes do not establish client admission.
    pub fn from_context(ctx: &SkeletonAnimationContext) -> Self {
        Self::from_context_with_admission(ctx, AnimationRoleAdmission::ObservedSeven)
    }

    pub fn from_context_with_admission(
        ctx: &SkeletonAnimationContext,
        admission: AnimationRoleAdmission,
    ) -> Self {
        let mut joint_snapshots = HashMap::new();
        if !admission.admits_slot(ctx.sampling_role) {
            return Self {
                joint_snapshots,
                source_roles: 0,
            };
        }
        for &joint in ctx.animation.key_frame_sets.keys() {
            if let Some(t) = ctx.get_joint_transform(joint as usize) {
                joint_snapshots.insert(joint as usize, t);
            }
        }
        AnimationSnapshot {
            joint_snapshots,
            source_roles: 1 << ctx.sampling_role,
        }
    }

    pub fn from_transition(transition: &AnimationTransition) -> Self {
        Self::from_transition_with_admission(transition, AnimationRoleAdmission::ObservedSeven)
    }

    pub fn from_transition_with_admission(
        transition: &AnimationTransition,
        admission: AnimationRoleAdmission,
    ) -> Self {
        let mut joint_snapshots = HashMap::new();
        let source_roles =
            transition.previous.source_roles() | (1 << transition.next.sampling_role);
        if !admission.admits_sources(source_roles) {
            return Self {
                joint_snapshots,
                source_roles: 0,
            };
        }
        let joints: std::collections::HashSet<usize> = transition
            .previous
            .joint_keys()
            .into_iter()
            .chain(
                transition
                    .next
                    .animation
                    .key_frame_sets
                    .keys()
                    .map(|&k| k as usize),
            )
            .collect();
        for joint in joints {
            if let Some(t) = transition.get_joint_transform(joint) {
                joint_snapshots.insert(joint, t);
            }
        }
        AnimationSnapshot {
            joint_snapshots,
            source_roles,
        }
    }

    fn get_joint_transform(&self, joint: usize) -> Option<KeyFrameTransform> {
        self.joint_snapshots.get(&joint).copied()
    }

    /// Whether the snapshot froze a record for `joint`.
    pub fn holds(&self, joint: usize) -> bool {
        self.joint_snapshots.contains_key(&joint)
    }
}

/// The outgoing side of a crossfade. Live layers continue sampling under the blend.
/// Default retargeting freezes the displayed composite. Explicit locomotion registration retains
/// interrupted blends until a newer layer fully supersedes them.
/// Build-scoped NPC layer observations and source identities are recorded in `docs/remote-npc-motion-observations.md`.
pub enum PreviousSide {
    Live(SkeletonAnimationContext),
    Frozen(AnimationSnapshot),
    Blending(Box<AnimationTransition>),
}

impl PreviousSide {
    fn source_roles(&self) -> u8 {
        match self {
            Self::Live(ctx) => 1 << ctx.sampling_role,
            Self::Frozen(snapshot) => snapshot.source_roles,
            Self::Blending(transition) => {
                transition.previous.source_roles() | (1 << transition.next.sampling_role)
            }
        }
    }

    fn get_joint_transform(&self, joint: usize) -> Option<KeyFrameTransform> {
        match self {
            PreviousSide::Live(ctx) => ctx.get_joint_transform(joint),
            PreviousSide::Frozen(snapshot) => snapshot.get_joint_transform(joint),
            PreviousSide::Blending(transition) => transition.get_joint_transform(joint),
        }
    }

    fn step(&mut self, step: MotionClockStep) {
        match self {
            PreviousSide::Live(ctx) => ctx.step(step),
            PreviousSide::Frozen(_) => {}
            PreviousSide::Blending(transition) => {
                if transition.step(step) {
                    *self = PreviousSide::Live(transition.next.clone());
                }
            }
        }
    }

    fn reset_playback_rates(&mut self) {
        match self {
            PreviousSide::Live(ctx) => ctx.playback_rate = 1.0,
            PreviousSide::Frozen(_) => {}
            PreviousSide::Blending(transition) => {
                transition.next.playback_rate = 1.0;
                transition.previous.reset_playback_rates();
            }
        }
    }

    fn joint_keys(&self) -> Vec<usize> {
        match self {
            PreviousSide::Live(ctx) => ctx
                .animation
                .key_frame_sets
                .keys()
                .map(|&k| k as usize)
                .collect(),
            PreviousSide::Frozen(snapshot) => snapshot.joint_snapshots.keys().copied().collect(),
            PreviousSide::Blending(transition) => transition
                .previous
                .joint_keys()
                .into_iter()
                .chain(
                    transition
                        .next
                        .animation
                        .key_frame_sets
                        .keys()
                        .map(|&key| key as usize),
                )
                .collect(),
        }
    }

    /// Whether the motion on this side is a one-shot that has played out; a still holds no motion.
    fn holds_finished_one_shot(&self) -> bool {
        match self {
            PreviousSide::Live(ctx) => ctx.is_finished_one_shot(),
            PreviousSide::Frozen(_) => false,
            PreviousSide::Blending(transition) => transition.holds_finished_one_shot(),
        }
    }
}

pub struct AnimationTransition {
    pub previous: PreviousSide,
    pub next: SkeletonAnimationContext,
    pub transition_duration: f32,
    progress: f32,
    /// Per bone, the pair this merge stood on at its last tick; empty until its first.
    arcs: Vec<Option<HeldArc>>,
    /// Turning toward the target ([`TransitionParams::turn_toward_target`]), the pose that faces it: the one the
    /// request named ([`TransitionParams::facing`]), or else the slot's clip as it stood when the request came in.
    /// `None` sets every merge out the short way.
    facing: Option<AnimationSnapshot>,
}

impl AnimationTransition {
    pub fn new(
        previous: PreviousSide,
        next: SkeletonAnimationContext,
        transition_duration: f32,
        facing: Option<AnimationSnapshot>,
    ) -> Self {
        AnimationTransition {
            previous,
            next,
            transition_duration,
            progress: 0.0,
            arcs: Vec::new(),
            facing,
        }
    }

    /// The record `joint` stands on in the pose that faces the target, when this merge turns toward it: a bone
    /// that pose does not key stands in its bind orientation there.
    fn facing(&self, joint: usize) -> Option<[f32; 4]> {
        self.facing.as_ref().map(|pose| {
            pose.get_joint_transform(joint)
                .map_or(BIND_ROTATION, |record| record.rotation)
        })
    }

    /// Every tick under the blend steps both layers and the in-flight request
    /// — gait clips keep running through a crossfade rather than pausing at
    /// their entry frame (`FFXiMain.dll retail-2026-09` sampler RVA 0x1B230).
    pub fn update(&mut self, elapsed_frames: f32) -> bool {
        self.step(MotionClockStep::HostFrames(elapsed_frames))
    }

    /// Steps both layers and the blend clock; a closed original clock gate still advances the blend.
    pub fn step(&mut self, step: MotionClockStep) -> bool {
        self.previous.step(step);
        self.next.step(step);
        self.progress += step.elapsed_frames();
        self.hold_arcs();
        self.is_complete()
    }

    /// Record the pair each merged bone stands on at the playheads this tick left.
    fn hold_arcs(&mut self) {
        for &joint in self.next.animation.key_frame_sets.keys() {
            let joint = joint as usize;
            let (Some(outgoing), Some(incoming)) = (
                self.previous.get_joint_transform(joint),
                self.next.get_joint_transform(joint),
            ) else {
                continue;
            };
            let held = self.arcs.get(joint).copied().flatten();
            let arc = arc_for(
                held,
                outgoing.rotation,
                incoming.rotation,
                self.facing(joint),
            );
            if self.arcs.len() <= joint {
                self.arcs.resize(joint + 1, None);
            }
            self.arcs[joint] = Some(arc);
        }
    }

    /// Whether any motion in this blend is a one-shot that has played out.
    fn holds_finished_one_shot(&self) -> bool {
        self.next.is_finished_one_shot() || self.previous.holds_finished_one_shot()
    }

    /// The incoming layer's weight on the blend clock, independent of either clip's playback rate.
    pub fn incoming_weight(&self) -> f32 {
        (self.progress / self.transition_duration).clamp(0.0, 1.0)
    }

    pub fn is_complete(&self) -> bool {
        self.progress >= self.transition_duration
    }

    /// Frames this blend has run.
    pub fn progress(&self) -> f32 {
        self.progress
    }

    /// One weighted sum of the outgoing and incoming bone records, with no third pose in it (`FFXiMain.dll
    /// retail-2026-09` RVA 0x33220), taken along the pair the merge holds for the bone ([`HeldArc`]).
    ///
    /// A clip that does not key a bone writes nothing for it, so a side with no key is not a bind-pose key:
    /// whichever side keys the bone owns it outright (RVA 0x1B230 samples a slot and writes only the bones its
    /// motion keys; nothing blends a bone a layer never wrote). Blending against a stand-in instead walked every
    /// unkeyed bone to bind over the fade, which is the floating weapon: a battle turn-in-place clip keys no
    /// weapon joint, so each turn faded the weapon out of the hand.
    pub fn get_joint_transform(&self, joint: usize) -> Option<KeyFrameTransform> {
        let t = self.progress / self.transition_duration;
        if self.next.animation.joint_markers(joint as u32) != Default::default() {
            if let Some(prior) = self.previous.get_joint_transform(joint) {
                return self.next.merge_sample(joint, prior, t);
            }
        }
        match (
            self.previous.get_joint_transform(joint),
            self.next.get_joint_transform(joint),
        ) {
            (Some(outgoing), Some(incoming)) => {
                let held = self.arcs.get(joint).copied().flatten();
                let arc = arc_for(
                    held,
                    outgoing.rotation,
                    incoming.rotation,
                    self.facing(joint),
                );
                Some(KeyFrameTransform {
                    rotation: arc.rotation(t),
                    translation: lerp3(outgoing.translation, incoming.translation, t),
                    scale: lerp3(outgoing.scale, incoming.scale, t),
                })
            }
            (only, None) | (None, only) => only,
        }
    }
}

/// The pair a merge takes this tick: the one it held, kept continuous, or a fresh one.
fn arc_for(
    held: Option<HeldArc>,
    outgoing: [f32; 4],
    incoming: [f32; 4],
    facing: Option<[f32; 4]>,
) -> HeldArc {
    match held {
        Some(arc) => arc.held(outgoing, incoming),
        None => HeldArc::set_out(outgoing, incoming, facing),
    }
}

pub struct SkeletonAnimator {
    role_admission: AnimationRoleAdmission,
    animation_slot: usize,
    pub current_animation: Option<SkeletonAnimationContext>,
    pub transition: Option<AnimationTransition>,
}

impl SkeletonAnimator {
    pub fn new(animation_slot: usize) -> Self {
        Self::with_role_admission(animation_slot, AnimationRoleAdmission::ObservedSeven)
    }

    pub fn with_role_admission(
        animation_slot: usize,
        role_admission: AnimationRoleAdmission,
    ) -> Self {
        SkeletonAnimator {
            role_admission,
            animation_slot,
            current_animation: None,
            transition: None,
        }
    }

    pub fn update(&mut self, elapsed_frames: f32) {
        self.step(MotionClockStep::HostFrames(elapsed_frames));
    }

    pub fn step(&mut self, step: MotionClockStep) {
        if matches!(self.transition.as_mut().map(|t| t.step(step)), Some(true)) {
            self.transition = None;
        }
        // Stepping `current_animation` on every tick — including the one where
        // a blend completes — keeps its playhead on the frame the blend just
        // sampled, so the handoff cannot jump.
        if let Some(ctx) = self.current_animation.as_mut() {
            ctx.step(step);
        }
    }

    /// Whether any motion in this slot is a one-shot that has played out (`FFXiMain.dll retail-2026-09` RVA
    /// 0x1B360 asks each element of a slot).
    pub fn holds_finished_one_shot(&self) -> bool {
        self.current_animation
            .as_ref()
            .is_some_and(SkeletonAnimationContext::is_finished_one_shot)
            || self
                .transition
                .as_ref()
                .is_some_and(AnimationTransition::holds_finished_one_shot)
    }

    pub fn set_next_animation(
        &mut self,
        ctx: SkeletonAnimationContext,
        transition_params: Option<&TransitionParams>,
    ) {
        self.set_next_animation_with_live_retarget(ctx, transition_params, false);
    }

    fn set_next_animation_with_live_retarget(
        &mut self,
        mut ctx: SkeletonAnimationContext,
        transition_params: Option<&TransitionParams>,
        live_retarget: bool,
    ) {
        if !self.role_admission.admits_slot(self.animation_slot)
            || transition_params
                .and_then(|params| params.facing.as_ref())
                .is_some_and(|snapshot| !self.role_admission.admits_sources(snapshot.source_roles))
        {
            return;
        }
        ctx.sampling_role = self.animation_slot;
        let transition_in_zero = transition_params
            .map(|t| t.transition_in_time == 0.0)
            .unwrap_or(false);

        if self.current_animation.is_none() || transition_in_zero {
            self.transition = None;
            self.current_animation = Some(ctx);
            return;
        }

        let current = self.current_animation.as_ref().unwrap();

        if same_animation(&current.animation, &ctx.animation) && current.loop_params.low_priority {
            return;
        }

        let transition_duration = if let Some(tp) = transition_params {
            tp.transition_in_time
        } else if current
            .transition_params
            .as_ref()
            .map(|t| t.transition_out_time > 0.0)
            .unwrap_or(false)
        {
            current
                .transition_params
                .as_ref()
                .unwrap()
                .transition_out_time
        } else {
            7.5
        };
        let in_step = match transition_params {
            Some(tp) => tp.in_step,
            None => current
                .transition_params
                .as_ref()
                .is_some_and(|t| t.in_step),
        };
        let mut ctx = ctx;
        if in_step {
            ctx.current_frame = if live_retarget {
                let from = current.animation.length_in_frames();
                let to = ctx.animation.length_in_frames();
                if from > IN_STEP_MIN_SPAN && to > 0.0 && to.is_finite() {
                    let keys = current.current_frame * current.animation.key_frame_duration
                        + ctx.animation.key_frame_duration
                            * transition_duration
                            * ctx.playback_rate;
                    (keys * to / from).rem_euclid(to)
                } else {
                    0.0
                }
            } else {
                in_step_start(current, &ctx.animation, transition_duration)
            };
            if let Some((start, end)) = ctx.extent.range() {
                let length = end - start;
                ctx.current_frame = start + ctx.current_frame.rem_euclid(length);
            }
        }

        if self.animation_slot != 5 {
            let previous = if live_retarget {
                match self.transition.take() {
                    Some(transition) => PreviousSide::Blending(Box::new(transition)),
                    None => PreviousSide::Live(current.clone()),
                }
            } else {
                match &self.transition {
                    Some(t) => PreviousSide::Frozen(
                        AnimationSnapshot::from_transition_with_admission(t, self.role_admission),
                    ),
                    None => PreviousSide::Live(current.clone()),
                }
            };

            // Turning toward the target, the pose the request names faces it, or else the slot's clip as it stands
            // now ([`TransitionParams::turn_toward_target`]).
            let facing = transition_params
                .filter(|tp| tp.turn_toward_target)
                .map(|tp| {
                    tp.facing.clone().unwrap_or_else(|| {
                        AnimationSnapshot::from_context_with_admission(current, self.role_admission)
                    })
                });
            self.transition = Some(AnimationTransition::new(
                previous,
                fresh_copy(&ctx),
                transition_duration,
                facing,
            ));
        }

        self.current_animation = Some(ctx);
    }

    /// A handover that settles instead of playing out. The outgoing side is snapshotted at the tick of
    /// registration and never advances again - a stop asks for rest, so nothing may swing further than
    /// it already was (see `register_idle_animation_matched`). The incoming clip enters at `start_frame`,
    /// chosen by the caller to match that frozen pose, and rises over `fade_frames`. Slot 5 behaves as in
    /// [`Self::set_next_animation`]: replaced outright, no blend.
    pub fn set_settled_animation(
        &mut self,
        animation: SkeletonAnimation,
        loop_params: LoopParams,
        start_frame: f32,
        fade_frames: f32,
    ) {
        if !self.role_admission.admits_slot(self.animation_slot) {
            return;
        }
        let mut ctx = SkeletonAnimationContext::new(animation, loop_params, None);
        ctx.sampling_role = self.animation_slot;
        let length = ctx.animation.length_in_frames();
        if length > 0.0 {
            ctx.current_frame = start_frame.rem_euclid(length);
        }
        if self.current_animation.is_none() || fade_frames <= 0.0 || self.animation_slot == 5 {
            self.transition = None;
            self.current_animation = Some(ctx);
            return;
        }
        let previous = match &self.transition {
            // Interrupting a live blend: freeze the composite on screen, exactly as a retarget during a
            // blend does in `set_next_animation`.
            Some(t) => PreviousSide::Frozen(AnimationSnapshot::from_transition_with_admission(
                t,
                self.role_admission,
            )),
            None => PreviousSide::Frozen(AnimationSnapshot::from_context_with_admission(
                self.current_animation.as_ref().unwrap(),
                self.role_admission,
            )),
        };
        self.transition = Some(AnimationTransition::new(
            previous,
            fresh_copy(&ctx),
            fade_frames,
            None,
        ));
        self.current_animation = Some(ctx);
    }

    pub fn get_joint_transform(&self, joint: usize) -> Option<KeyFrameTransform> {
        self.sample(joint, true)
    }

    /// Whether this layer takes every request outright, with no blend: slot 5 does, in
    /// [`Self::set_next_animation`] and [`Self::set_settled_animation`] alike.
    pub fn replaces_outright(&self) -> bool {
        self.animation_slot == 5
    }

    /// Sample this layer for one bone, refusing the crossfade when the bone's mask has cleared bit 7.
    /// A refused blend leaves the bone on whichever side was already in the slot: retail runs a blend
    /// as an extra layer over the base sample and skips that merge entirely when bit 7 is clear
    /// (`test al,al` / `jns` at `FFXiMain.dll retail-2026-09` RVA 0x1A5A3), and kuluu's slot keeps its
    /// outgoing side as `previous` while the blend runs.
    fn sample(&self, joint: usize, blend_allowed: bool) -> Option<KeyFrameTransform> {
        match &self.transition {
            Some(t) if blend_allowed => t.get_joint_transform(joint),
            Some(t) => t.previous.get_joint_transform(joint),
            None => self
                .current_animation
                .as_ref()
                .and_then(|c| c.get_joint_transform(joint)),
        }
    }
}

fn same_animation(a: &SkeletonAnimation, b: &SkeletonAnimation) -> bool {
    a.id == b.id
}

/// A copy of a freshly requested clip with its counters at zero, starting where the request put its playhead.
fn fresh_copy(ctx: &SkeletonAnimationContext) -> SkeletonAnimationContext {
    let mut copy = SkeletonAnimationContext::new(
        ctx.animation.clone(),
        ctx.loop_params,
        ctx.transition_params.clone(),
    );
    copy.current_frame = ctx.current_frame;
    copy.playback_rate = ctx.playback_rate;
    copy.sampling_role = ctx.sampling_role;
    copy.extent = ctx.extent;
    copy
}

mod clip_range;
pub use clip_range::clip_range_bounds;

#[derive(Default)]
pub struct SkeletonAnimationCoordinator {
    role_admission: AnimationRoleAdmission,
    pub animations: [Option<SkeletonAnimator>; 8],
    /// One mask byte per bone (`FFXiMain.dll retail-2026-09` array `.data 0x1045F028`, the law in
    /// [`BoneMotionMask`]).
    masks: Vec<BoneMotionMask>,
}

impl SkeletonAnimationCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Constructs an owner with a fixed role policy; clearing motions does not change that selection.
    pub fn with_role_admission(role_admission: AnimationRoleAdmission) -> Self {
        Self {
            role_admission,
            ..Self::default()
        }
    }

    pub fn role_admission(&self) -> AnimationRoleAdmission {
        self.role_admission
    }

    pub fn admitted_slot(&self, id: DatId) -> Option<usize> {
        self.role_admission.animation_slot(id)
    }

    /// Size the mask array to a skeleton. Growing fills with [`BoneMotionMask::DEFAULT`] (everything
    /// allowed), shrinking drops the tail.
    pub fn set_bone_count(&mut self, bones: usize) {
        if self.masks.len() < bones {
            self.masks.resize(bones, BoneMotionMask::DEFAULT);
        } else if self.masks.len() > bones {
            self.masks.truncate(bones);
        }
    }

    pub fn mask_at(&self, bone: usize) -> BoneMotionMask {
        self.masks
            .get(bone)
            .copied()
            .unwrap_or(BoneMotionMask::DEFAULT)
    }

    /// Set one bone's mask, growing the array with defaults as needed. Callers use this to take bones
    /// away from a layer (clearing the category) or to freeze them against crossfades (clearing bit 7).
    pub fn set_mask(&mut self, bone: usize, mask: BoneMotionMask) {
        if bone >= self.masks.len() {
            self.masks.resize(bone + 1, BoneMotionMask::DEFAULT);
        }
        self.masks[bone] = mask;
    }

    /// Reset every bone to the default (new model instance).
    pub fn reset_masks(&mut self) {
        self.masks.clear();
    }

    pub fn update(&mut self, elapsed_frames: f32) {
        self.step(MotionClockStep::HostFrames(elapsed_frames));
    }

    /// Applies one clock update to every admitted role.
    pub fn step(&mut self, step: MotionClockStep) {
        for (index, slot) in self.animations.iter_mut().enumerate() {
            if self.role_admission.admits_slot(index) {
                if let Some(slot) = slot {
                    slot.step(step);
                }
            }
        }
    }

    /// Changes the named incoming clip's nominal playback without changing its blend clock.
    /// An outgoing layer retains the rate it had when the next clip was registered.
    pub fn set_current_playback_rate(&mut self, id: DatId, rate: f32) {
        if !rate.is_finite() || rate < 0.0 {
            return;
        }
        let Some(slot) = self.admitted_slot(id) else {
            return;
        };
        let Some(animator) = self.animations[slot].as_mut() else {
            return;
        };
        if let Some(current) = animator.current_animation.as_mut() {
            if current.animation.id == id {
                current.playback_rate = rate;
            }
        }
        if let Some(transition) = animator.transition.as_mut() {
            if transition.next.animation.id == id {
                transition.next.playback_rate = rate;
            }
        }
    }

    /// Restores authored playback on all live layers when a cadence provider relinquishes ownership.
    /// Playheads and blend progress survive the handoff.
    pub fn reset_playback_rates(&mut self) {
        for animator in self.animations.iter_mut().flatten() {
            if let Some(current) = animator.current_animation.as_mut() {
                current.playback_rate = 1.0;
            }
            if let Some(transition) = animator.transition.as_mut() {
                transition.next.playback_rate = 1.0;
                transition.previous.reset_playback_rates();
            }
        }
    }

    /// Registers locomotion with a separate blend clock and rate-aware phase alignment.
    /// Interrupted blends stay live until a newer layer fully supersedes them.
    pub fn register_locomotion_animation(
        &mut self,
        animation: SkeletonAnimation,
        playback_rate: f32,
        blend_frames: f32,
    ) {
        if !playback_rate.is_finite()
            || playback_rate < 0.0
            || !blend_frames.is_finite()
            || blend_frames < 0.0
        {
            return;
        }
        let Some(slot) = self.admitted_slot(animation.id) else {
            return;
        };
        let params = TransitionParams {
            transition_in_time: blend_frames,
            transition_out_time: blend_frames,
            in_step: true,
            ..Default::default()
        };
        let mut ctx = SkeletonAnimationContext::new(
            animation,
            LoopParams::low_priority_loop(),
            Some(params.clone()),
        );
        ctx.playback_rate = playback_rate;
        self.get_or_put(slot)
            .set_next_animation_with_live_retarget(ctx, Some(&params), true);
    }

    /// Installs the request when that slot's current layer will hand over, and says whether it did: a
    /// caller that assumes success can strand the slot on whoever refused.
    pub fn register_animation(
        &mut self,
        animation: SkeletonAnimation,
        loop_params: LoopParams,
        transition_params: Option<TransitionParams>,
        override_condition: impl Fn(&SkeletonAnimator) -> bool,
    ) -> bool {
        self.register_animation_with_range(
            animation,
            loop_params,
            transition_params,
            None,
            override_condition,
        )
    }

    /// Like [`Self::register_animation`], with an optional skeleton-frame slice to play and wrap.
    pub fn register_animation_with_range(
        &mut self,
        animation: SkeletonAnimation,
        loop_params: LoopParams,
        transition_params: Option<TransitionParams>,
        frame_range: Option<(f32, f32)>,
        override_condition: impl Fn(&SkeletonAnimator) -> bool,
    ) -> bool {
        let Some(slot) = self.admitted_slot(animation.id) else {
            return false;
        };
        if transition_params
            .as_ref()
            .and_then(|params| params.facing.as_ref())
            .is_some_and(|snapshot| !self.role_admission.admits_sources(snapshot.source_roles))
        {
            return false;
        }
        let animator = self.get_or_put(slot);

        if override_condition(animator) {
            let mut ctx =
                SkeletonAnimationContext::new(animation, loop_params, transition_params.clone());
            if let Some((start, end)) = frame_range {
                ctx = ctx.with_frame_range(start, end);
            }
            animator.set_next_animation(ctx, transition_params.as_ref());
            true
        } else {
            false
        }
    }

    pub fn register_idle_animation(
        &mut self,
        animation: SkeletonAnimation,
        require_transition_out: bool,
    ) -> bool {
        self.register_animation(
            animation,
            LoopParams::low_priority_loop(),
            None,
            |animator| ready_for_transition_out(animator, require_transition_out),
        )
    }

    /// The idle registration that hands the slot over at once even though the
    /// current clip is still mid-loop: the action driving that clip just
    /// ended, and retail's kill drops the sequence's animation instance, so
    /// the pinned end frame must not outlive it. The crossfade runs the
    /// current clip's own transition-out window.
    pub fn register_idle_animation_eager(&mut self, animation: SkeletonAnimation) -> bool {
        self.register_animation(animation, LoopParams::low_priority_loop(), None, |_| true)
    }

    /// The idle registration for a stop: the outgoing pose is frozen where it stands and the incoming
    /// clip takes its playhead from the key frame closest to that pose. A held gait is still playing at
    /// the tick the movement ends, and letting it run under the crossfade winds limbs back past what
    /// they were holding before landing in idle - measured on Hume M at 15-30 deg of fresh swing after
    /// release against holds of 20 deg or less (`stopping_a_held_movement_never_winds_the_arms_up_
    /// after_release`, kuluu-render). A stop settles: it matches key frames and smooths, and plays no
    /// animation further.
    pub fn register_idle_animation_matched(
        &mut self,
        animation: SkeletonAnimation,
        start_frame: f32,
        fade_frames: f32,
    ) -> bool {
        let Some(slot) = self.admitted_slot(animation.id) else {
            return false;
        };
        let animator = self.get_or_put(slot);
        if !ready_for_transition_out(animator, true) {
            return false;
        }
        animator.set_settled_animation(
            animation,
            LoopParams::low_priority_loop(),
            start_frame,
            fade_frames,
        );
        true
    }

    /// This frame's transform for one bone. Higher base layers retain bones they successfully sample;
    /// lower layers fill uncovered bones. See `docs/skeletal-base-layer-ownership-observations.json`.
    /// Native mask phases and non-base overlay composition remain separately unqualified.
    pub fn get_joint_transform(&self, joint: usize) -> Option<KeyFrameTransform> {
        self.sample_joint(joint)
    }

    pub fn sample_joint(&self, joint: usize) -> Option<KeyFrameTransform> {
        self.sample_joint_by_slot(joint).map(|(_, record)| record)
    }

    /// [`Self::sample_joint`] with the slot whose layer wrote the bone.
    pub fn sample_joint_by_slot(&self, joint: usize) -> Option<(usize, KeyFrameTransform)> {
        let mask = self.mask_at(joint);
        if !mask.writable() {
            return None;
        }
        let blend_allowed = mask.accepts_blend_layers();
        for slot in sampling_slots().filter(|&slot| self.role_admission.admits_slot(slot)) {
            let Some(animator) = self.animations[slot].as_ref() else {
                continue;
            };
            if let Some(t) = animator.sample(joint, blend_allowed) {
                return Some((slot, t));
            }
        }
        None
    }

    /// The bone as the layers under `slot` alone would write it: who owns it once `slot` stops writing it, under
    /// the same law as [`Self::sample_joint_by_slot`]. `None` is nothing, so the bone would rest on its bind data.
    pub fn sample_joint_under(
        &self,
        slot: usize,
        joint: usize,
    ) -> Option<(usize, KeyFrameTransform)> {
        let mask = self.mask_at(joint);
        if !mask.writable() {
            return None;
        }
        let blend_allowed = mask.accepts_blend_layers();
        sampling_slots()
            .filter(|&slot| self.role_admission.admits_slot(slot))
            .filter(|&under| sampling_priority(under) > sampling_priority(slot))
            .find_map(|under| {
                self.animations[under]
                    .as_ref()?
                    .sample(joint, blend_allowed)
                    .map(|record| (under, record))
            })
    }

    /// A frame of the pose pass: retail's reset pass first (`FFXiMain.dll retail-2026-09` RVA
    /// 0x1A463..0x1A4B5 clears every bone record before any sampling), then each bone sampled through the
    /// ownership law. A bone no live layer keys ends the frame with no record; it is not inherited.
    pub fn sample_pose(&mut self, bones: usize, scratch: &mut BonePoseScratch) {
        self.set_bone_count(bones);
        scratch.begin_frame(bones);
        for bone in 0..scratch.bone_count() {
            let sampled = self.sample_joint_by_slot(bone);
            scratch.write(bone, sampled);
        }
    }

    pub fn is_transitioning(&self) -> bool {
        self.animations
            .iter()
            .flatten()
            .any(|a| a.transition.is_some())
    }

    /// Drop every layer and mask: the next frame starts from bind again, so carried records must go with
    /// them (`BonePoseScratch::clear`).
    pub fn clear(&mut self) {
        for slot in self.animations.iter_mut() {
            *slot = None;
        }
        self.masks.clear();
    }

    pub fn occupied_slots(&self) -> u8 {
        let mut mask = 0u8;
        for (i, slot) in self.animations.iter().enumerate() {
            if slot.is_some() {
                mask |= 1 << i;
            }
        }
        mask
    }

    pub fn clear_slot(&mut self, slot: usize) {
        if let Some(s) = self.animations.get_mut(slot) {
            *s = None;
        }
    }

    pub fn holds_finished_one_shot(&self, slot: usize) -> bool {
        self.animations
            .get(slot)
            .and_then(Option::as_ref)
            .is_some_and(SkeletonAnimator::holds_finished_one_shot)
    }

    fn get_or_put(&mut self, slot: usize) -> &mut SkeletonAnimator {
        if self.animations[slot].is_none() {
            self.animations[slot] = Some(SkeletonAnimator::with_role_admission(
                slot,
                self.role_admission,
            ));
        }
        self.animations[slot].as_mut().unwrap()
    }
}

fn ready_for_transition_out(animator: &SkeletonAnimator, require_transition_out: bool) -> bool {
    let current = animator.current_animation.as_ref();

    let transition_out_reqs = if !require_transition_out {
        true
    } else {
        let out_time = current
            .and_then(|c| c.transition_params.as_ref())
            .map(|t| t.transition_out_time);
        let no_out = matches!(out_time, None | Some(0.0));
        let has_out = matches!(out_time, Some(t) if t > 0.0);
        no_out || has_out
    };

    let mut done_looping = match current {
        None => true,
        Some(c) => c.is_done_looping(),
    };

    let eager = current
        .and_then(|c| c.transition_params.as_ref())
        .map(|t| t.eager_transition_out)
        .unwrap_or(false);
    if eager {
        done_looping = true;
    }

    transition_out_reqs && done_looping
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::datid::DatId;
    use ffxi_dat::skel_anim::SkeletonAnimation;
    use std::collections::HashMap;

    fn anim(id: &str, num_frames: usize, duration: f32) -> SkeletonAnimation {
        let mut sets = HashMap::new();
        let frames: Vec<KeyFrameTransform> = (0..num_frames)
            .map(|f| KeyFrameTransform {
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [f as f32 * 10.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            })
            .collect();
        sets.insert(0u32, frames);
        SkeletonAnimation {
            id: DatId::from_str(id),
            num_joints: 1,
            num_frames,
            key_frame_duration: duration,
            channel_markers: Default::default(),
            key_frame_sets: sets,
        }
    }

    #[test]
    fn live_retarget_preserves_sampling_roles_and_retires_outgoing_tree() {
        fn check(side: &PreviousSide) {
            match side {
                PreviousSide::Live(context) => assert_eq!(context.sampling_role, 4),
                PreviousSide::Blending(fade) => {
                    assert_eq!(fade.next.sampling_role, 4);
                    check(&fade.previous);
                }
                PreviousSide::Frozen(_) => panic!("live retarget froze its outgoing layers"),
            }
        }
        let mut coordinator = SkeletonAnimationCoordinator::new();
        for name in ["idl4", "wlk4", "run4"] {
            coordinator.register_locomotion_animation(anim(name, 100, 1.0), 0.6, 8.0);
            coordinator.update(1.0);
        }
        let animator = coordinator.animations[4].as_ref().unwrap();
        let fade = animator.transition.as_ref().unwrap();
        assert_eq!(fade.next.sampling_role, 4);
        check(&fade.previous);
        assert!(matches!(fade.previous, PreviousSide::Blending(_)));
        coordinator.update(8.0);
        let animator = coordinator.animations[4].as_ref().unwrap();
        assert!(animator.transition.is_none());
        let context = animator.current_animation.as_ref().unwrap();
        assert_eq!(context.sampling_role, 4);
        assert_eq!(context.animation.id, DatId::from_str("run4"));
    }

    #[test]
    fn context_rate_keeps_the_finite_loop_completion_sample() {
        let mut coordinator = SkeletonAnimationCoordinator::new();
        let id = DatId::from_str("wlk0");
        let loops = LoopParams {
            num_loops: Some(1),
            ..LoopParams::low_priority_loop()
        };
        coordinator.register_animation(anim("wlk0", 5, 1.0), loops, None, |_| true);
        coordinator.update(1.0);
        coordinator.set_current_playback_rate(id, 2.0);
        coordinator.update(2.0);
        let context = coordinator.animations[0]
            .as_ref()
            .unwrap()
            .current_animation
            .as_ref()
            .unwrap();
        assert!(context.is_finished_one_shot());
        assert_eq!(context.current_frame, 1.0);
    }

    #[test]
    fn per_clip_rates_preserve_outgoing_cadence_and_unscaled_blend_time() {
        let mut coord = SkeletonAnimationCoordinator::new();
        let loops = LoopParams::low_priority_loop();
        let transition = TransitionParams {
            transition_in_time: 8.0,
            transition_out_time: 8.0,
            in_step: false,
            ..Default::default()
        };
        let walk = DatId::from_str("wlk0");
        let run = DatId::from_str("run0");
        coord.register_animation(
            anim("wlk0", 100, 1.0),
            loops,
            Some(transition.clone()),
            |_| true,
        );
        coord.set_current_playback_rate(walk, 0.6);
        coord.update(1.0);
        coord.register_animation(anim("run0", 100, 0.5), loops, Some(transition), |_| true);
        coord.set_current_playback_rate(run, 0.8);
        coord.update(1.0);
        let animator = coord.animations[0].as_ref().unwrap();
        let fade = animator.transition.as_ref().unwrap();
        let PreviousSide::Live(previous) = &fade.previous else {
            panic!("expected live outgoing motion")
        };
        assert!((previous.current_frame - 1.2).abs() < 1e-6);
        assert!((fade.next.current_frame - 0.8).abs() < 1e-6);
        assert_eq!(fade.progress, 1.0);
        coord.set_current_playback_rate(run, 0.4);
        coord.update(1.0);
        let animator = coord.animations[0].as_ref().unwrap();
        let fade = animator.transition.as_ref().unwrap();
        let PreviousSide::Live(previous) = &fade.previous else {
            panic!("expected live outgoing motion")
        };
        assert!((previous.current_frame - 1.8).abs() < 1e-6);
        assert!((fade.next.current_frame - 1.2).abs() < 1e-6);
        assert_eq!(fade.progress, 2.0);
        assert!(
            (animator.current_animation.as_ref().unwrap().current_frame - fade.next.current_frame)
                .abs()
                < 1e-6
        );
        coord.reset_playback_rates();
        coord.update(1.0);
        let animator = coord.animations[0].as_ref().unwrap();
        let fade = animator.transition.as_ref().unwrap();
        let PreviousSide::Live(previous) = &fade.previous else {
            panic!("expected live outgoing motion")
        };
        assert!((previous.current_frame - 2.8).abs() < 1e-6);
        assert!((fade.next.current_frame - 2.2).abs() < 1e-6);
        assert_eq!(fade.progress, 3.0);
        for _ in 0..5 {
            coord.update(1.0);
        }
        let animator = coord.animations[0].as_ref().unwrap();
        assert!(animator.transition.is_none());
        assert!((animator.current_animation.as_ref().unwrap().current_frame - 7.2).abs() < 1e-5);
    }

    #[test]
    fn invalid_or_unrelated_rates_leave_authored_playback() {
        let mut coord = SkeletonAnimationCoordinator::new();
        coord.register_animation(
            anim("idl0", 100, 0.25),
            LoopParams::low_priority_loop(),
            None,
            |_| true,
        );
        for rate in [f32::NAN, f32::INFINITY, -1.0] {
            coord.set_current_playback_rate(DatId::from_str("idl0"), rate);
        }
        coord.set_current_playback_rate(DatId::from_str("wlk0"), 2.0);
        coord.update(2.0);
        assert_eq!(
            coord.animations[0]
                .as_ref()
                .unwrap()
                .current_animation
                .as_ref()
                .unwrap()
                .current_frame,
            2.0
        );
    }

    /// Model 2358's `idl ` has two samples at unit key rate. Original whole-unit updates always land on
    /// its first sample; fractional host frames must not sweep it toward the second.
    #[test]
    fn a_cycle_spanned_by_one_update_holds_its_entry_key_under_host_frames() {
        let looping = LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: false,
        };
        let mut ctx = SkeletonAnimationContext::new(anim("idl ", 2, 1.0), looping, None);
        for elapsed in [0.3, 0.45, 1.0, 1.7, 2.25, 0.05] {
            ctx.advance(elapsed);
            assert_eq!(ctx.current_frame, 0.0, "after {elapsed} frames");
            assert_eq!(ctx.get_joint_transform(0).unwrap().translation[0], 0.0);
        }

        // Half rate spans half the cycle per update, so the clock keeps moving.
        let mut half = SkeletonAnimationContext::new(anim("idl ", 2, 1.0), looping, None);
        half.playback_rate = 0.5;
        half.advance(0.5);
        assert_eq!(half.current_frame, 0.25);

        // A finite request still completes on host time while it holds the entry key.
        let mut once = SkeletonAnimationContext::new(
            anim("idl ", 2, 1.0),
            LoopParams {
                num_loops: Some(2),
                ..looping
            },
            None,
        );
        once.advance(1.2);
        assert!(!once.is_done_looping());
        once.advance(1.2);
        assert!(once.is_done_looping());
        assert_eq!(once.current_frame, 0.0);
    }

    #[test]
    fn advance_wraps_within_length() {
        let mut ctx = SkeletonAnimationContext::new(
            anim("idl0", 5, 1.0),
            LoopParams {
                loop_duration: None,
                num_loops: None,
                low_priority: false,
            },
            None,
        );

        ctx.advance(5.0);
        assert!(
            ctx.current_frame <= 4.0,
            "frame {} not wrapped",
            ctx.current_frame
        );
        assert!(ctx.current_frame >= 0.0);
    }

    #[test]
    fn single_frame_freeze_when_loop_duration_zero() {
        let mut ctx = SkeletonAnimationContext::new(
            anim("idl0", 5, 1.0),
            LoopParams {
                loop_duration: Some(0.0),
                num_loops: None,
                low_priority: false,
            },
            None,
        );
        ctx.advance(3.0);
        assert_eq!(ctx.current_frame, 0.0);
        assert!(ctx.is_done_looping());
    }

    #[test]
    fn num_loops_completes() {
        let mut ctx = SkeletonAnimationContext::new(
            anim("idl0", 5, 1.0),
            LoopParams {
                loop_duration: None,
                num_loops: Some(1),
                low_priority: false,
            },
            None,
        );
        assert!(!ctx.is_done_looping());
        ctx.advance(5.0);
        assert!(ctx.is_done_looping());
        assert_eq!(ctx.current_frame, 0.0);
    }

    /// A step reaching the cycle boundary completes a one-shot and permits the pending registration to take ownership.
    #[test]
    fn landing_exactly_on_the_end_frame_completes_a_one_shot() {
        let animation = anim("otd0", 5, 1.0);
        let length = animation.length_in_frames();
        let mut ctx = SkeletonAnimationContext::new(
            animation,
            LoopParams {
                loop_duration: None,
                num_loops: Some(1),
                low_priority: false,
            },
            None,
        );

        assert!(!ctx.is_done_looping());
        ctx.advance(length / 2.0);
        ctx.advance(length / 2.0);

        assert!(
            ctx.is_done_looping(),
            "frame {} of {length}",
            ctx.current_frame
        );
        assert_eq!(ctx.current_frame, length / 2.0);
    }

    /// Looping clips are unchanged by that rule: on a loop the end frame and the first are one pose.
    #[test]
    fn a_looping_clip_wraps_at_the_end_frame_rather_than_resting_on_it() {
        let animation = anim("idl0", 5, 1.0);
        let length = animation.length_in_frames();
        let mut ctx = SkeletonAnimationContext::new(
            animation,
            LoopParams {
                loop_duration: None,
                num_loops: None,
                low_priority: false,
            },
            None,
        );

        ctx.advance(length);

        assert_eq!(ctx.current_frame, 0.0);
    }

    #[test]
    fn registered_clip_slot0_returns_interpolated() {
        let mut coord = SkeletonAnimationCoordinator::new();
        coord.register_animation(
            anim("idl0", 3, 1.0),
            LoopParams {
                loop_duration: None,
                num_loops: None,
                low_priority: false,
            },
            None,
            |_| true,
        );

        let t0 = coord.get_joint_transform(0).unwrap();
        assert!((t0.translation[0] - 0.0).abs() < 1e-4);

        coord.update(0.5);
        let t1 = coord.get_joint_transform(0).unwrap();
        assert!(
            (t1.translation[0] - 5.0).abs() < 1e-3,
            "got {}",
            t1.translation[0]
        );
    }

    #[test]
    fn the_highest_base_layer_that_keys_a_bone_owns_it() {
        let mut coord = SkeletonAnimationCoordinator::new();
        coord.register_animation(
            authored("aaa0", 0, 10.0),
            LoopParams::low_priority_loop(),
            None,
            |_| true,
        );
        coord.register_animation(
            authored("bbb3", 0, 100.0),
            LoopParams::low_priority_loop(),
            None,
            |_| true,
        );

        let t = coord.get_joint_transform(0).unwrap();
        assert!(
            (t.translation[0] - 100.0).abs() < 1e-4,
            "slot 0 took a bone slot 3 owns: got {}",
            t.translation[0]
        );
    }

    #[test]
    fn a_bone_keyed_only_by_the_higher_layer_still_comes_through() {
        let mut coord = SkeletonAnimationCoordinator::new();
        coord.register_animation(
            authored("aaa0", 0, 10.0),
            LoopParams::low_priority_loop(),
            None,
            |_| true,
        );
        coord.register_animation(
            authored("bbb3", 7, 100.0),
            LoopParams::low_priority_loop(),
            None,
            |_| true,
        );

        let t = coord.get_joint_transform(7).unwrap();
        assert!(
            (t.translation[0] - 100.0).abs() < 1e-4,
            "got {}",
            t.translation[0]
        );
    }

    /// A bone with no channel category has nothing to sample: the policy pass dispatches on that field
    /// (`and eax,0x3f`, `FFXiMain.dll retail-2026-09` RVA 0x19AA3) and a bone below every handler is never
    /// written. Clearing it is how kuluu takes a bone away from the clips that key it.
    #[test]
    fn a_mask_without_a_channel_category_is_written_by_nothing() {
        let mut coord = SkeletonAnimationCoordinator::new();
        coord.set_bone_count(8);
        coord.register_animation(
            authored("aaa0", 3, 10.0),
            LoopParams::low_priority_loop(),
            None,
            |_| true,
        );

        assert!(coord.get_joint_transform(3).is_some());

        coord.set_mask(3, BoneMotionMask::BLOCKED);
        assert!(coord.get_joint_transform(3).is_none());
        assert!(
            coord.get_joint_transform(4).is_none(),
            "masking one bone must not touch the others' sampling"
        );
    }

    /// A bone whose mask cleared bit 7 takes no merge, so it stands on its outgoing side for the whole
    /// crossfade while its neighbours blend.
    #[test]
    fn a_bone_refusing_blend_layers_holds_its_outgoing_side() {
        let mut coord = SkeletonAnimationCoordinator::new();
        coord.set_bone_count(8);
        coord.register_animation(
            authored("idl0", 0, 10.0),
            LoopParams::low_priority_loop(),
            None,
            |_| true,
        );
        let tp = TransitionParams {
            transition_in_time: 7.5,
            ..Default::default()
        };
        coord.register_animation(
            authored("run0", 0, 100.0),
            LoopParams::low_priority_loop(),
            Some(tp.clone()),
            |_| true,
        );
        // Part-way through the blend, so an allowed merge is measurably between its two sides.
        coord.update(2.5);
        assert!(coord.is_transitioning());

        coord.set_mask(0, BoneMotionMask::DEFAULT.without_blend_layers());
        let refused = coord.get_joint_transform(0).unwrap().translation[0];

        let animators = coord.animations[0].as_ref().unwrap();
        let outgoing = animators
            .transition
            .as_ref()
            .unwrap()
            .previous
            .get_joint_transform(0)
            .unwrap()
            .translation[0];
        assert!(
            (refused - outgoing).abs() < 1e-4,
            "blend not refused at the bone: {refused} vs outgoing {outgoing}"
        );

        coord.set_mask(0, BoneMotionMask::DEFAULT);
        let blended = coord.get_joint_transform(0).unwrap().translation[0];
        assert!(
            (blended - refused).abs() > 1e-4,
            "the same bone should blend once bit 7 is set again: {blended} vs {refused}"
        );
    }

    /// Nothing inherits: once no live layer keys a bone its record is gone on the next frame, so a pose can
    /// never keep a rotation left behind by a motion that has finished. retail runs this reset pass before
    /// every sample (`FFXiMain.dll retail-2026-09` RVA 0x1A463..0x1A4B5).
    #[test]
    fn an_unkeyed_bone_is_reset_the_next_frame() {
        let mut coord = SkeletonAnimationCoordinator::new();
        let mut scratch = BonePoseScratch::new();
        coord.register_animation(
            authored("aaa0", 5, 42.0),
            LoopParams::low_priority_loop(),
            None,
            |_| true,
        );

        coord.sample_pose(9, &mut scratch);
        assert!((scratch.get(5).unwrap().translation[0] - 42.0).abs() < 1e-4);

        coord.clear_slot(0);
        coord.sample_pose(9, &mut scratch);
        assert!(
            scratch.get(5).is_none(),
            "bone 5 outlived the layer that keyed it"
        );
    }

    /// A crossfade out of a clip into one that never keys the bone leaves the bone where the outgoing
    /// clip has it through the whole fade — the unkeyed side is not a bind-pose key, and fading against one
    /// walked the weapon out of the hand mid-turn. When the fade finishes and nothing keys the bone any
    /// more, its record goes with them.
    #[test]
    fn a_bone_the_incoming_clip_never_keys_holds_the_outgoing_pose_through_the_fade() {
        let mut coord = SkeletonAnimationCoordinator::new();
        let mut scratch = BonePoseScratch::new();
        let loops = LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: false,
        };
        let tp = TransitionParams {
            transition_in_time: 8.0,
            transition_out_time: 8.0,
            ..Default::default()
        };
        // btl0 keys bone 5 (the weapon) at 42; the turn clip keys only bone 0.
        coord.register_animation(authored("btl0", 5, 42.0), loops, Some(tp.clone()), |_| true);
        coord.update(1.0);
        coord.sample_pose(9, &mut scratch);
        assert!((scratch.get(5).unwrap().translation[0] - 42.0).abs() < 1e-4);

        coord.register_animation(authored("ind0", 0, 7.0), loops, Some(tp), |_| true);
        for _ in 0..4 {
            coord.update(1.0);
            coord.sample_pose(9, &mut scratch);
            assert!(coord.is_transitioning(), "the fade is still running");
            assert!(
                (scratch.get(5).unwrap().translation[0] - 42.0).abs() < 1e-4,
                "mid-fade the weapon bone must stay where btl0 left it, got {}",
                scratch.get(5).unwrap().translation[0]
            );
        }
        for _ in 0..8 {
            coord.update(1.0);
            coord.sample_pose(9, &mut scratch);
        }
        assert!(!coord.is_transitioning());
        assert!(
            scratch.get(5).is_none(),
            "the weapon bone outlived every layer that keyed it"
        );
    }

    /// Who writes a bone once a slot stops writing it: the next layer down that keys it, under the same ownership
    /// law, or nothing.
    #[test]
    fn the_layers_under_a_slot_name_the_bone_s_next_owner() {
        let mut coord = SkeletonAnimationCoordinator::new();
        let loops = LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: false,
        };
        coord.register_animation(authored("aaa0", 5, 1.0), loops, None, |_| true);
        coord.register_animation(authored("bbb2", 5, 2.0), loops, None, |_| true);
        coord.update(1.0);
        assert_eq!(coord.sample_joint_by_slot(5).map(|(slot, _)| slot), Some(2));
        let (slot, record) = coord.sample_joint_under(2, 5).expect("slot 0 keys bone 5");
        assert_eq!(slot, 0);
        assert!((record.translation[0] - 1.0).abs() < 1e-6);
        assert!(
            coord.sample_joint_under(0, 5).is_none(),
            "nothing under slot 0 keys bone 5"
        );
        coord.set_mask(5, BoneMotionMask::BLOCKED);
        assert!(
            coord.sample_joint_under(2, 5).is_none(),
            "a bone nothing may write has no owner under any slot"
        );
    }

    #[test]
    fn slot_five_alone_takes_every_request_outright() {
        for slot in 0..8 {
            assert_eq!(SkeletonAnimator::new(slot).replaces_outright(), slot == 5);
        }
    }

    /// The other direction: when only the incoming side keys a bone, that side owns the bone outright —
    /// there is no ramp in from wherever the frame before left it and no blend against bind.
    #[test]
    fn a_bone_only_the_incoming_side_keys_is_written_by_it_at_full_weight() {
        let mut coord = SkeletonAnimationCoordinator::new();
        let mut scratch = BonePoseScratch::new();
        let loops = LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: false,
        };
        let tp = TransitionParams {
            transition_in_time: 10.0,
            transition_out_time: 10.0,
            ..Default::default()
        };
        coord.register_animation(authored("btl0", 5, 42.0), loops, Some(tp.clone()), |_| true);
        coord.update(1.0);
        coord.sample_pose(9, &mut scratch);
        coord.register_animation(authored("ind0", 0, 7.0), loops, Some(tp.clone()), |_| true);
        for _ in 0..12 {
            coord.update(1.0);
            coord.sample_pose(9, &mut scratch);
        }
        // Bone 5 has no live key; now a clip keys it at 2 — mid-fade is that sample, not a midpoint.
        coord.register_animation(authored("btl0", 5, 2.0), loops, Some(tp), |_| true);
        coord.update(1.0);
        let sampled = coord.get_joint_transform(5).unwrap().translation[0];
        assert!(
            (sampled - 2.0).abs() < 1e-3,
            "the side that keys the bone owns it, got {sampled}"
        );
    }

    /// One frame of one bone, at a chosen value, so precedence assertions read as authored numbers.
    fn authored(id: &str, joint: u32, x: f32) -> SkeletonAnimation {
        let mut clip = anim(id, 1, 1.0);
        let mut frames = clip.key_frame_sets.remove(&0).expect("anim keys joint 0");
        frames[0].translation[0] = x;
        clip.key_frame_sets.insert(joint, frames);
        clip
    }

    #[test]
    fn same_low_priority_idle_not_retriggered() {
        let mut animator = SkeletonAnimator::new(0);
        let a = anim("idl0", 3, 1.0);
        animator.set_next_animation(
            SkeletonAnimationContext::new(a.clone(), LoopParams::low_priority_loop(), None),
            None,
        );

        animator.update(1.0);
        let frame_before = animator.current_animation.as_ref().unwrap().current_frame;

        animator.set_next_animation(
            SkeletonAnimationContext::new(a.clone(), LoopParams::low_priority_loop(), None),
            None,
        );
        let frame_after = animator.current_animation.as_ref().unwrap().current_frame;
        assert_eq!(frame_before, frame_after);
        assert!(animator.transition.is_none());
    }

    /// Retail's queue samples every active layer each tick and crossfades
    /// live poses (`FFXiMain.dll retail-2026-09` sampler RVA 0x1B230), so a
    /// gait clip must keep stepping underneath the blend instead of pausing
    /// at its entry frame — and the completion handoff must land on the same
    /// frame the blend was sampling.
    #[test]
    fn a_crossfade_steps_both_layers_under_the_blend() {
        let mut animator = SkeletonAnimator::new(0);
        animator.set_next_animation(
            SkeletonAnimationContext::new(
                anim("idl0", 13, 1.0),
                LoopParams::low_priority_loop(),
                None,
            ),
            None,
        );
        animator.update(2.0);

        let tp = TransitionParams {
            transition_in_time: 7.5,
            ..Default::default()
        };
        animator.set_next_animation(
            SkeletonAnimationContext::new(
                anim("run0", 13, 1.0),
                LoopParams {
                    loop_duration: None,
                    num_loops: None,
                    low_priority: false,
                },
                Some(tp.clone()),
            ),
            Some(&tp),
        );

        animator.update(1.0);
        let t = animator.transition.as_ref().unwrap();
        assert!(matches!(&t.previous, PreviousSide::Live(p) if p.current_frame == 3.0));
        assert_eq!(t.next.current_frame, 1.0);

        // Helper clips put joint x at frame*10: one tick in, prev sits at 30
        // and the incoming clip at 10 — both moving.
        let visible = animator.get_joint_transform(0).unwrap().translation[0];
        let expected = 30.0 + (10.0 - 30.0) * (1.0 / 7.5);
        assert!((visible - expected).abs() < 1e-3, "got {visible}");

        animator.update(7.0);
        assert!(animator.transition.is_none());
        let handed_off = animator.current_animation.as_ref().unwrap().current_frame;
        assert_eq!(handed_off, 8.0);
    }

    #[test]
    fn zero_in_replacement_renders_new_pose_during_an_outgoing_blend() {
        const RAISED_TRANSLATION: f32 = 100.0;
        let mut raised = anim("mw10", 3, 1.0);
        for frame in raised.key_frame_sets.get_mut(&0).unwrap() {
            frame.translation[0] = RAISED_TRANSLATION;
        }
        let looping = LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: false,
        };
        let mut animator = SkeletonAnimator::new(0);
        animator.set_next_animation(
            SkeletonAnimationContext::new(raised.clone(), looping, None),
            None,
        );
        animator.set_next_animation(
            SkeletonAnimationContext::new(anim("idl0", 3, 1.0), looping, None),
            None,
        );
        animator.update(1.0);
        assert!(animator.get_joint_transform(0).unwrap().translation[0] < RAISED_TRANSLATION);

        raised.id = DatId::from_str("mw20");
        let immediate = TransitionParams {
            transition_in_time: 0.0,
            ..Default::default()
        };
        animator.set_next_animation(
            SkeletonAnimationContext::new(raised, looping, Some(immediate.clone())),
            Some(&immediate),
        );
        for _ in 0..3 {
            assert_eq!(
                animator.get_joint_transform(0).unwrap().translation[0],
                RAISED_TRANSLATION
            );
            animator.update(1.0);
        }
    }

    fn locomotion_blend(frames: f32) -> TransitionParams {
        TransitionParams {
            transition_in_time: frames,
            ..Default::default()
        }
    }

    fn request(animator: &mut SkeletonAnimator, clip: SkeletonAnimation, blend: Option<f32>) {
        let tp = blend.map(locomotion_blend);
        let looping = LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: false,
        };
        animator.set_next_animation(
            SkeletonAnimationContext::new(clip, looping, tp.clone()),
            tp.as_ref(),
        );
    }

    fn x_of(animator: &SkeletonAnimator) -> f32 {
        animator.get_joint_transform(0).unwrap().translation[0]
    }

    /// A request that lands mid-blend crossfades from the blend as it stood on screen at that moment: the
    /// running blend is kept as a still, not stepped on under the new one.
    #[test]
    fn a_request_mid_blend_crossfades_from_the_blend_as_it_stood() {
        let mut animator = SkeletonAnimator::new(0);
        request(&mut animator, authored("aaa0", 0, 0.0), None);
        request(&mut animator, authored("bbb0", 0, 10.0), Some(8.0));
        animator.update(2.0);
        let on_screen = x_of(&animator);
        request(&mut animator, authored("ccc0", 0, 100.0), Some(12.0));
        assert!(matches!(
            animator.transition.as_ref().unwrap().previous,
            PreviousSide::Frozen(_)
        ));
        animator.update(1.0);
        let want = on_screen + (100.0 - on_screen) / 12.0;
        assert!(
            (x_of(&animator) - want).abs() < 1e-3,
            "the new blend should start from the still: got {}, want {want}",
            x_of(&animator)
        );
    }

    fn request_in_step(animator: &mut SkeletonAnimator, clip: SkeletonAnimation, blend: f32) {
        let tp = TransitionParams {
            in_step: true,
            ..locomotion_blend(blend)
        };
        let looping = LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: false,
        };
        animator.set_next_animation(
            SkeletonAnimationContext::new(clip, looping, Some(tp.clone())),
            Some(&tp),
        );
    }

    fn playhead(animator: &SkeletonAnimator) -> f32 {
        animator.current_animation.as_ref().unwrap().current_frame
    }

    /// The current context and transition input share the same aligned playhead.
    #[test]
    fn a_request_in_step_starts_where_the_outgoing_clip_hands_it_on() {
        // Twenty and twelve encoded samples produce cycle extents nineteen and eleven.
        // The ten-key lead therefore scales by twenty-two over nineteen.
        let mut animator = SkeletonAnimator::new(0);
        request(&mut animator, anim("aaa0", 20, 1.0), None);
        animator.update(6.0);
        request_in_step(&mut animator, anim("bbb0", 12, 0.5), 8.0);
        assert!((playhead(&animator) - 220.0 / 19.0).abs() < 1e-5);
        let incoming = &animator.transition.as_ref().unwrap().next;
        assert!((incoming.current_frame - 220.0 / 19.0).abs() < 1e-5);
    }

    /// Different key rates retain the observed key-clock and span arithmetic.
    #[test]
    fn a_key_rate_off_one_uses_prepared_spans() {
        // Fourteen keys scale from span 9.5 to span nine, then wrap within nine.
        let mut animator = SkeletonAnimator::new(0);
        request(&mut animator, anim("aaa0", 20, 2.0), None);
        animator.update(3.0);
        request_in_step(&mut animator, anim("bbb0", 10, 1.0), 8.0);
        assert!((playhead(&animator) - 81.0 / 19.0).abs() < 1e-5);
    }

    /// The idle a stop brings in carries no parameters of its own, so it takes the step from the clip it
    /// replaces, as it takes that clip's out time. A request out of step starts on its first frame.
    #[test]
    fn an_idle_return_takes_its_step_from_the_clip_it_replaces() {
        let mut animator = SkeletonAnimator::new(0);
        request(&mut animator, anim("idl0", 20, 1.0), None);
        // From the idle on frame 0: eight keys over the blend, so the run starts on frame 8.
        request_in_step(&mut animator, anim("run0", 20, 1.0), 8.0);
        assert!((playhead(&animator) - 8.0).abs() < 1e-5);
        animator.update(10.0);

        // The nineteen-unit cycle wraps the 25.5-key lead to 6.5.
        animator.set_next_animation(
            SkeletonAnimationContext::new(
                anim("idl0", 20, 1.0),
                LoopParams::low_priority_loop(),
                None,
            ),
            None,
        );
        assert!((playhead(&animator) - 6.5).abs() < 1e-4);

        request(&mut animator, anim("act0", 20, 1.0), Some(8.0));
        assert_eq!(playhead(&animator), 0.0);
    }

    /// One bone turned about y, so a test can read which way a blend swings it.
    fn turned(id: &str, deg: f32) -> SkeletonAnimation {
        let mut clip = anim(id, 1, 1.0);
        clip.key_frame_sets.get_mut(&0).unwrap()[0].rotation = yaw_quat(deg);
        clip
    }

    /// The turn a bone makes between two ticks, in degrees, whatever the sign of either quaternion.
    fn turn_between(a: [f32; 4], b: [f32; 4]) -> f32 {
        let unit = |q: [f32; 4]| q.map(|c| c / dot4(q, q).sqrt());
        (2.0 * dot4(unit(a), unit(b)).abs().min(1.0).acos()).to_degrees()
    }

    /// One bone turning about y from `from` to `to` degrees across `keys` keys, one key per frame.
    fn turning(id: &str, from: f32, to: f32, keys: usize) -> SkeletonAnimation {
        let mut clip = anim(id, keys, 1.0);
        let last = (keys - 1) as f32;
        for (k, key) in clip
            .key_frame_sets
            .get_mut(&0)
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            key.rotation = yaw_quat(from + (to - from) * k as f32 / last);
        }
        clip
    }

    /// An incoming pose that crosses the half turn from the outgoing one mid-blend keeps the blend going the way
    /// it set out. Taking the short way afresh every tick swings the bone over to the other side in one tick
    /// the moment the short way changes sides.
    #[test]
    fn a_blend_keeps_its_way_round_when_the_poses_cross_a_half_turn() {
        const FRAME: f32 = 0.5;
        const BLEND: f32 = 8.0;
        const WIDEST_TICK_DEG: f32 = 45.0;
        let mut animator = SkeletonAnimator::new(0);
        request(&mut animator, turned("aaa0", 0.0), None);
        request(&mut animator, turning("bbb0", 170.0, 200.0, 9), Some(BLEND));
        let mut last = animator.get_joint_transform(0).unwrap().rotation;
        let mut widest_tick: f32 = 0.0;
        for _ in 0..(BLEND / FRAME) as usize {
            animator.update(FRAME);
            let now = animator.get_joint_transform(0).unwrap().rotation;
            widest_tick = widest_tick.max(turn_between(last, now));
            last = now;
        }
        assert!(
            widest_tick < WIDEST_TICK_DEG,
            "the bone jumped {widest_tick} degrees in one tick"
        );
    }

    /// Locked on, a left side step never goes straight to a right one: the chooser shows the straight gait for two
    /// frames between them (`actor_state::SideStepFlipLatch`), so the side step that lands the flip is asked for
    /// while the slot holds that gait, and crossfades from a still that is nearly all the first side step. Between
    /// poses turned past a right angle either side the short way swings the bone round behind both; turning toward
    /// the target it comes round through the gait, which faces the target. A bone every pose keeps near a half
    /// turn from bind has the gait there too, and keeps its short way. Any other crossfade keeps the short way.
    #[test]
    fn a_crossfade_toward_the_target_turns_through_it_and_any_other_the_short_way() {
        const BLEND: f32 = 8.0;
        // At 60 fps the gait's two rendered frames run one key frame of its blend before the side step lands.
        const STRAIGHT_FRAMES: f32 = 1.0;
        const NEAR: f32 = 0.9;
        const FAR: f32 = 0.1;
        let mid_blend = |left: f32, gait: f32, right: f32, toward_target: bool| {
            let mut animator = SkeletonAnimator::new(0);
            request(&mut animator, turned("mvl1", left), None);
            request(&mut animator, turned("run1", gait), Some(BLEND));
            animator.update(STRAIGHT_FRAMES);
            let tp = TransitionParams {
                turn_toward_target: toward_target,
                ..locomotion_blend(BLEND)
            };
            let looping = LoopParams {
                loop_duration: None,
                num_loops: None,
                low_priority: false,
            };
            animator.set_next_animation(
                SkeletonAnimationContext::new(turned("mvr1", right), looping, Some(tp.clone())),
                Some(&tp),
            );
            animator.update(BLEND / 2.0);
            animator.get_joint_transform(0).unwrap().rotation
        };
        let off =
            |q: [f32; 4], deg: f32| (2.0 * nearness(q, yaw_quat(deg)).min(1.0).acos()).to_degrees();

        let toward = mid_blend(100.0, 0.0, -100.0, true);
        assert!(
            nearness(toward, BIND_ROTATION) > NEAR,
            "turning toward the target, mid-crossfade sits {} deg off it",
            off(toward, 0.0)
        );
        let short = mid_blend(100.0, 0.0, -100.0, false);
        assert!(
            nearness(short, BIND_ROTATION) < FAR,
            "any other crossfade keeps the short way round the back: {} deg off the front",
            off(short, 0.0)
        );
        let half_turned = mid_blend(165.0, 180.0, -165.0, true);
        assert!(
            nearness(half_turned, yaw_quat(180.0)) > NEAR,
            "a bone the gait holds near a half turn keeps its short way through it: {} deg off it",
            off(half_turned, 180.0)
        );
    }

    /// A gait authored turned off the actor's forward (a battle set's) is no measure of where the target is. Measured
    /// from it, a flip between side steps turned past a right angle either side keeps the short way round the back;
    /// measured from the pose the request names as facing the target, it comes round through the front.
    #[test]
    fn a_crossfade_toward_the_target_measures_from_the_pose_it_is_given() {
        const BLEND: f32 = 8.0;
        // At 60 fps the gait's two rendered frames run one key frame of its blend before the side step lands.
        const STRAIGHT_FRAMES: f32 = 1.0;
        const SIDE_ON_GAIT_DEG: f32 = -60.0;
        const FRONT_DEG: f32 = 30.0;
        const BEHIND_DEG: f32 = 150.0;
        let mid_blend = |facing: Option<AnimationSnapshot>| {
            let mut animator = SkeletonAnimator::new(0);
            request(&mut animator, turned("mvl1", 110.0), None);
            request(&mut animator, turned("run1", SIDE_ON_GAIT_DEG), Some(BLEND));
            animator.update(STRAIGHT_FRAMES);
            let tp = TransitionParams {
                turn_toward_target: true,
                facing,
                ..locomotion_blend(BLEND)
            };
            let looping = LoopParams {
                loop_duration: None,
                num_loops: None,
                low_priority: false,
            };
            animator.set_next_animation(
                SkeletonAnimationContext::new(turned("mvr1", -110.0), looping, Some(tp.clone())),
                Some(&tp),
            );
            animator.update(BLEND / 2.0);
            animator.get_joint_transform(0).unwrap().rotation
        };
        let off_front =
            |q: [f32; 4]| (2.0 * nearness(q, BIND_ROTATION).min(1.0).acos()).to_degrees();

        let from_gait = mid_blend(None);
        assert!(
            off_front(from_gait) > BEHIND_DEG,
            "measured from the side-on gait the flip keeps the short way: {} deg off the front",
            off_front(from_gait)
        );
        let standing = turned("idl1", 0.0);
        let toward = mid_blend(Some(AnimationSnapshot::of_layers([&standing])));
        assert!(
            off_front(toward) < FRONT_DEG,
            "measured from the pose that faces the target, mid-crossfade sits {} deg off it",
            off_front(toward)
        );
    }

    /// A slot still blending away from a one-shot that has played out holds it until the blend is done.
    #[test]
    fn a_slot_blending_off_a_played_out_one_shot_still_holds_it() {
        let mut animator = SkeletonAnimator::new(0);
        let once = LoopParams {
            loop_duration: None,
            num_loops: Some(1),
            low_priority: false,
        };
        animator.set_next_animation(
            SkeletonAnimationContext::new(anim("atk0", 3, 1.0), once, None),
            None,
        );
        assert!(!animator.holds_finished_one_shot());
        animator.update(5.0);
        assert!(animator.holds_finished_one_shot());
        request(&mut animator, anim("idl0", 3, 1.0), Some(8.0));
        assert!(
            animator.holds_finished_one_shot(),
            "it is still under the blend"
        );
        animator.update(8.0);
        assert!(
            !animator.holds_finished_one_shot(),
            "the blend is done and only the loop is left"
        );
    }

    #[test]
    fn slot5_skips_same_slot_transition() {
        let mut animator = SkeletonAnimator::new(5);
        animator.set_next_animation(
            SkeletonAnimationContext::new(
                anim("aaa5", 3, 1.0),
                LoopParams {
                    loop_duration: None,
                    num_loops: None,
                    low_priority: false,
                },
                None,
            ),
            None,
        );
        animator.set_next_animation(
            SkeletonAnimationContext::new(
                anim("bbb5", 3, 1.0),
                LoopParams {
                    loop_duration: None,
                    num_loops: None,
                    low_priority: false,
                },
                None,
            ),
            Some(&TransitionParams::default()),
        );

        assert!(animator.transition.is_none());
    }

    /// Retail's merge stores the weighted sum raw, so half-way between two layers whose
    /// bones sit 90 degrees apart the quaternion has magnitude cos(22.5°) — a normalising
    /// merge would rescale that back to unit and quietly undo the squash retail keeps.
    #[test]
    fn a_layer_merge_keeps_the_magnitude_retail_stores() {
        let (a, b) = ([0.0, 0.0, 0.0, 1.0], yaw_quat(90.0));
        let merged = merge_layer_rotation(a, b, 0.5);
        let raw = [
            (a[0] + b[0]) * 0.5,
            (a[1] + b[1]) * 0.5,
            (a[2] + b[2]) * 0.5,
            (a[3] + b[3]) * 0.5,
        ];
        for i in 0..4 {
            assert!(
                (merged[i] - raw[i]).abs() < 1e-7,
                "component {i}: merged {:?} is not the stored sum {raw:?}",
                merged
            );
        }
        let mag = merged[0] * merged[0]
            + merged[1] * merged[1]
            + merged[2] * merged[2]
            + merged[3] * merged[3];
        let expected = 22.5f32.to_radians().cos();
        assert!(
            (mag.sqrt() - expected).abs() < 1e-6,
            "magnitude {} is not retail's cos(22.5°) = {expected}",
            mag.sqrt()
        );
    }

    /// `t == 1` is a copy, not a blend: even when the incoming quaternion sits on the far
    /// hemisphere it lands unflipped.
    #[test]
    fn a_complete_merge_copies_the_incoming_quaternion_unflipped() {
        let b = yaw_quat(40.0).map(|c| -c);
        let a = [0.0, 0.0, 0.0, 1.0];
        assert!(a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3] < 0.0);
        assert_eq!(merge_layer_rotation(a, b, 1.0), b);
    }

    fn yaw_quat(deg: f32) -> [f32; 4] {
        let h = deg.to_radians() / 2.0;
        [0.0, h.sin(), 0.0, h.cos()]
    }

    /// Retail's merge has no arc choice at all: a joint turning +100 degrees to -100
    /// crosses the back whether or not that looks wrong to us, because `FFXiMain.dll
    /// retail-2026-09` RVA 0x33220 only ever flips the sign on a negative dot product.
    #[test]
    fn every_blend_takes_the_short_arc_whatever_the_twist() {
        let merged = merge_layer_rotation(yaw_quat(100.0), yaw_quat(-100.0), 0.5);
        assert!(
            merged[3].abs() < 0.2,
            "the mid-blend must sit on the far side, like retail: {merged:?}"
        );
    }
    #[test]
    fn secondary_base_layer_owns_overlap_and_primary_fills_uncovered_bones() {
        let mut coord = SkeletonAnimationCoordinator::new();
        let mut primary = authored("idl0", 0, 10.0);
        primary
            .key_frame_sets
            .extend(authored("idl0", 1, 20.0).key_frame_sets);
        coord.register_idle_animation(primary, false);
        coord.register_idle_animation(authored("idl1", 0, 100.0), false);
        let mut pose = BonePoseScratch::default();
        coord.sample_pose(2, &mut pose);
        assert_eq!(pose.writer(0), Some(1));
        assert_eq!(pose.writer(1), Some(0));
        assert_eq!(pose.get(0).unwrap().translation[0], 100.0);
        assert_eq!(pose.get(1).unwrap().translation[0], 20.0);
    }
    #[test]
    fn base_layer_snapshots_and_release_follow_sampling_precedence() {
        for slots in [[0, 1, 2, 3, 4], [4, 3, 2, 1, 0], [2, 0, 4, 1, 3]] {
            let clips: Vec<_> = slots
                .into_iter()
                .map(|slot| authored(&format!("idl{slot}"), 0, slot as f32 + 1.0))
                .collect();
            let snapshot = AnimationSnapshot::of_layers(&clips);
            assert_eq!(snapshot.get_joint_transform(0).unwrap().translation[0], 5.0);
            let mut coord = SkeletonAnimationCoordinator::new();
            for clip in clips {
                coord.register_idle_animation(clip, false);
            }
            for owner in (0..5).rev() {
                assert_eq!(coord.sample_joint_by_slot(0).unwrap().0, owner);
                let under = coord.sample_joint_under(owner, 0).map(|(slot, _)| slot);
                assert_eq!(under, owner.checked_sub(1));
                coord.animations[owner] = None;
            }
            assert!(coord.sample_joint(0).is_none());
        }
    }

    #[test]
    fn non_base_slots_retain_their_existing_fallback_order() {
        let mut coord =
            SkeletonAnimationCoordinator::with_role_admission(AnimationRoleAdmission::NativeEight);
        for slot in [7, 6, 5, 0] {
            coord.register_idle_animation(authored(&format!("idl{slot}"), 0, slot as f32), false);
        }
        assert_eq!(coord.sample_joint_by_slot(0).unwrap().0, 0);
        assert_eq!(coord.sample_joint_under(0, 0).unwrap().0, 5);
        assert_eq!(coord.sample_joint_under(5, 0).unwrap().0, 6);
        assert_eq!(coord.sample_joint_under(6, 0).unwrap().0, 7);
    }
    mod alignment_cases;
    mod finite_clock_cases;
    #[test]
    fn completed_motion_retains_the_last_sample_and_advances_only_cleanup_time() {
        let mut ctx = SkeletonAnimationContext::new(
            anim("at00", 50, 1.0),
            LoopParams {
                num_loops: Some(1),
                ..LoopParams::low_priority_loop()
            },
            None,
        );
        for _ in 0..97 {
            ctx.advance(0.5);
        }
        assert!(!ctx.is_finished_one_shot());
        assert_eq!(ctx.current_frame, 48.5);
        ctx.advance(0.5);
        assert!(ctx.is_finished_one_shot());
        assert_eq!(ctx.current_frame, 48.5);
        assert_eq!(ctx.get_joint_transform(0).unwrap().translation[0], 485.0);
        let snapshot = AnimationSnapshot::from_context(&ctx);
        for _ in 0..4 {
            ctx.advance(0.5);
        }
        assert_eq!(ctx.current_frame, 48.5);
        assert_eq!(ctx.loop_counter, 1);
        assert_eq!(ctx.frames_since_complete, 2.0);
        assert_eq!(ctx.total_life_time, 51.0);
        assert_eq!(
            snapshot.get_joint_transform(0).unwrap().translation[0],
            485.0
        );
    }

    #[test]
    fn finite_completion_retains_the_sample_across_overshot_and_multiple_cycles() {
        let mut ctx = SkeletonAnimationContext::new(
            anim("act0", 5, 1.0),
            LoopParams {
                num_loops: Some(2),
                ..LoopParams::low_priority_loop()
            },
            None,
        );
        ctx.advance(3.0);
        ctx.advance(2.0);
        assert_eq!(ctx.current_frame, 1.0);
        assert_eq!(ctx.loop_counter, 1);
        assert!(!ctx.is_finished_one_shot());
        ctx.advance(9.0);
        assert!(ctx.is_finished_one_shot());
        assert_eq!(ctx.current_frame, 1.0);
        assert_eq!(ctx.loop_counter, 2);
        ctx.advance(100.0);
        assert_eq!(ctx.current_frame, 1.0);
        assert_eq!(ctx.loop_counter, 2);
        assert_eq!(ctx.loops_completed(), 2);
    }

    #[test]
    fn reverse_requests_hold_finite_samples_and_wrap_unlimited_samples() {
        for finite in [false, true] {
            let mut ctx = SkeletonAnimationContext::new(
                anim("ded0", 27, 0.5),
                LoopParams {
                    loop_duration: Some(-52.0),
                    num_loops: finite.then_some(1),
                    low_priority: false,
                },
                None,
            );
            ctx.advance(0.5);
            assert_eq!(ctx.is_finished_one_shot(), finite);
            assert_eq!(ctx.current_frame, if finite { 0.0 } else { 51.5 });
            if finite {
                ctx.advance(0.5);
                assert_eq!(ctx.current_frame, 0.0);
            }
        }
    }

    fn marked_clip(id: &str) -> SkeletonAnimation {
        let mut clip = anim(id, 3, 1.0);
        clip.channel_markers.insert(
            0,
            ffxi_dat::skel_anim::JointChannelMarkers {
                rotation: [true; 4],
                ..Default::default()
            },
        );
        clip
    }

    #[test]
    fn marked_initial_records_fall_back_and_clear_without_stale_snapshots() {
        let low = anim("low0", 3, 1.0);
        let high = marked_clip("bad1");
        let snapshot = AnimationSnapshot::of_layers([&high, &low]);
        assert_eq!(snapshot.get_joint_transform(0).unwrap().translation[0], 0.0);
        let mut coord = SkeletonAnimationCoordinator::new();
        coord.register_animation(low, LoopParams::low_priority_loop(), None, |_| true);
        coord.register_animation(high, LoopParams::low_priority_loop(), None, |_| true);
        assert_eq!(coord.sample_joint_by_slot(0).unwrap().0, 0);
        let rejected = coord.animations[1]
            .as_ref()
            .unwrap()
            .current_animation
            .as_ref()
            .unwrap();
        assert!(AnimationSnapshot::from_context(rejected)
            .get_joint_transform(0)
            .is_none());
        coord.clear();
        assert!(coord.get_joint_transform(0).is_none());
    }

    #[test]
    fn explicit_sampling_roles_survive_registration_and_settled_copies() {
        let mut overlay = SkeletonAnimator::new(6);
        overlay.set_next_animation(
            SkeletonAnimationContext::new(
                marked_clip("old0"),
                LoopParams::low_priority_loop(),
                None,
            ),
            None,
        );
        assert!(overlay.get_joint_transform(0).is_none());
        overlay.set_settled_animation(
            marked_clip("new0"),
            LoopParams::low_priority_loop(),
            0.25,
            2.0,
        );
        assert!(overlay
            .current_animation
            .as_ref()
            .unwrap()
            .get_joint_transform(0)
            .is_none());
        assert!(overlay
            .transition
            .as_ref()
            .unwrap()
            .next
            .get_joint_transform(0)
            .is_none());
        let mut base = SkeletonAnimator::new(0);
        base.set_next_animation(
            SkeletonAnimationContext::new(
                marked_clip("bad1"),
                LoopParams::low_priority_loop(),
                None,
            ),
            None,
        );
        assert!(base.get_joint_transform(0).is_some());
    }

    #[test]
    fn marked_base_merges_retain_the_observed_fallback_contribution() {
        let mut animator = SkeletonAnimator::new(1);
        animator.set_next_animation(
            SkeletonAnimationContext::new(
                anim("old1", 3, 1.0),
                LoopParams::low_priority_loop(),
                None,
            ),
            None,
        );
        animator.update(1.0);
        let params = locomotion_blend(2.0);
        animator.set_next_animation(
            SkeletonAnimationContext::new(
                marked_clip("bad1"),
                LoopParams::low_priority_loop(),
                Some(params.clone()),
            ),
            Some(&params),
        );
        animator.transition.as_mut().unwrap().progress = 1.0;
        let sample = animator.get_joint_transform(0).unwrap();
        assert_eq!(sample.translation[0], 5.0);
        let snapshot = AnimationSnapshot::from_transition(animator.transition.as_ref().unwrap());
        assert_eq!(snapshot.get_joint_transform(0).unwrap().translation[0], 5.0);
    }
}

#[cfg(test)]
mod role_admission_tests;
