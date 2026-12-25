//! What a routine's Motion stage asks of the clip it plays.

use super::*;
use ffxi_dat::scheduler::SchedulerStage;

/// The blend times a Motion stage authors. A transition-in of 0 is a cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StageBlend {
    pub(super) incoming: HalfFrames,
    pub(super) outgoing: HalfFrames,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct StageMotion {
    pub(super) clip: DatId,
    /// The time of one pass in routine units of 1/60 s, or 0 when the stage authors none.
    pub(super) duration: f32,
    pub(super) blend: StageBlend,
}

impl StageMotion {
    pub(super) fn new(stage: &SchedulerStage) -> Self {
        Self {
            clip: DatId::from_name(&stage.id),
            duration: stage.duration_u32() as f32,
            blend: StageBlend {
                incoming: HalfFrames::from_dat(stage.transition_in),
                outgoing: HalfFrames::from_dat(stage.transition_out),
            },
        }
    }

    /// The rate that fits one pass of this stage's clip into its duration ([`fitted_loop_rate`]),
    /// measured on the clip's lowest layer in `clips`. Every layer shares it.
    pub(super) fn fitted_rate(&self, clips: &[SkeletonAnimation]) -> Option<f32> {
        clips
            .iter()
            .filter(|clip| clip.id.parameterized_match(&self.clip))
            .min_by_key(|clip| clip.id.final_digit().unwrap_or(0))
            .and_then(|clip| fitted_loop_rate(clip, self.duration))
    }
}

/// The Motion stages of the routine `name`, in stage order.
fn motion_stages(
    routines: &HashMap<DatId, Scheduler>,
    name: DatId,
) -> impl Iterator<Item = StageMotion> + '_ {
    routines
        .get(&name)
        .into_iter()
        .flat_map(|sched| &sched.stages)
        .filter(|timed| timed.stage.kind == StageKind::Motion)
        .map(|timed| StageMotion::new(&timed.stage))
}

/// The first Motion stage of `routine` itself, links not followed.
pub(super) fn first_motion_stage(
    routines: &HashMap<DatId, Scheduler>,
    routine: DatId,
) -> Option<StageMotion> {
    motion_stages(routines, routine).next()
}

/// How far down a wind-up routine's links are followed for its motion; deeper is a cycle.
const LINKED_MOTION_DEPTH: usize = 4;

/// The first Motion stage a routine reaches through the routines it links, its own stages first. A mob DAT's `cate`
/// holds no Motion stage: it links `nerm` (particles) and `cast`, which holds the wind-up's clip (ROM/4/123.DAT).
pub(super) fn linked_motion_stage(
    routines: &HashMap<DatId, Scheduler>,
    routine: DatId,
) -> Option<StageMotion> {
    fn walk(
        routines: &HashMap<DatId, Scheduler>,
        name: DatId,
        depth: usize,
    ) -> Option<StageMotion> {
        if let Some(stage) = first_motion_stage(routines, name) {
            return Some(stage);
        }
        if depth >= LINKED_MOTION_DEPTH {
            return None;
        }
        routines
            .get(&name)?
            .stages
            .iter()
            .filter(|t| {
                t.stage.random_group.is_none()
                    && matches!(
                        t.stage.kind,
                        StageKind::SubRoutine | StageKind::BlockingSubRoutine
                    )
            })
            .find_map(|t| walk(routines, DatId::from_name(&t.stage.id), depth + 1))
    }
    walk(routines, routine, 0)
}

/// The stage a once-through start routine settles into after its wind-up, or `None` when the
/// routine carries a single Motion stage and so has nothing to hold. `cait` is authored this way
/// (`dat-routine-stages 7072 ca`: `mi0?` dur=28 half-frames at frame 0, then `mi1?` dur=99) to
/// cover an item's activation window — `item_usable.activation`, 2s for the Hatchling Shield
/// (vendor/server/src/map/ai/states/item_state.cpp CItemState::Update) — which the wind-up alone
/// is a third of.
pub(super) fn settle_motion_stage(
    routines: &HashMap<DatId, Scheduler>,
    routine: DatId,
    wind_up: DatId,
) -> Option<StageMotion> {
    motion_stages(routines, routine)
        .last()
        .filter(|last| last.clip != wind_up)
}

/// The stage that plays a rest or sit clip: `res0` and `res2` name `rx0?` to `rx2?`, and `sit0`
/// and `sit2` name `si0?` to `si2?`. The routine of the chair clips `ci0?` to `ci2?` is not known.
pub(super) fn rest_stage(routines: &HashMap<DatId, Scheduler>, clip: DatId) -> Option<StageMotion> {
    let family = match &clip.0[..2] {
        b"rx" => b"res",
        b"si" => b"sit",
        _ => return None,
    };
    (b'0'..=b'2').find_map(|digit| {
        let name = DatId::from_name(&[family[0], family[1], family[2], digit]);
        motion_stages(routines, name).find(|stage| stage.clip == clip)
    })
}

/// How long a rest or sit clip owns the pose, in skeleton frames: its longest layer at the rate
/// its stage sets.
pub(super) fn rest_window(
    routines: &HashMap<DatId, Scheduler>,
    animations: &[SkeletonAnimation],
    clip: DatId,
) -> f32 {
    let rate = rest_stage(routines, clip).and_then(|stage| stage.fitted_rate(animations));
    rest_clip_len_frames(animations, clip) / rate.unwrap_or(1.0)
}
