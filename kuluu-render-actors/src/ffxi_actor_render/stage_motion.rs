//! What a routine's Motion stage asks of the clip it plays.

use super::*;
use ffxi_dat::scheduler::SchedulerStage;

/// The blend times a Motion stage authors. A transition-in of 0 is a cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StageBlend {
    pub(super) incoming: HalfFrames,
    pub(super) outgoing: HalfFrames,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StageMotion {
    pub(super) clip: DatId,
    pub(super) blend: StageBlend,
}

impl StageMotion {
    pub(super) fn new(stage: &SchedulerStage) -> Self {
        Self {
            clip: DatId::from_name(&stage.id),
            blend: StageBlend {
                incoming: HalfFrames::from_dat(stage.transition_in),
                outgoing: HalfFrames::from_dat(stage.transition_out),
            },
        }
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
