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
