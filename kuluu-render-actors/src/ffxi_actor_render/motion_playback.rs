//! Read-only motion playback state for diagnostics. Sampling never changes the pose.

use super::*;

/// The completion motion that owns the pose, as a routine's Motion stage started it.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionStageSample {
    pub clip: DatId,
    /// Requested clip plays. `None` has no countdown.
    pub loop_limit: Option<u32>,
    /// Only a release ends this stage.
    pub unlimited: bool,
}

/// The newest clip in one coordinator slot, or one node of a prepared queue role.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionLayerSample {
    pub slot: u8,
    pub clip: DatId,
    pub frame: f32,
    /// The frame where `frame` wraps or completes.
    pub extent: f32,
    /// An explicit key extent replaces the clip's authored extent.
    pub custom_extent: bool,
    pub loops_completed: u32,
    /// Clip plays before the layer completes. `None` loops without a limit.
    pub loop_limit: Option<u32>,
    pub finished: bool,
    /// A blend from the previous clip is still running.
    pub blending: bool,
}

/// One actor's motion playback state at one pose update.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MotionPlaybackSample {
    pub stage: Option<MotionStageSample>,
    pub layers: Vec<MotionLayerSample>,
}

impl FfxiRenderActor {
    /// The completion stage and each occupied coordinator slot, in slot order.
    /// While the prepared queue owns the actor, the layers are its nodes by role, oldest first.
    pub fn motion_playback(&self) -> MotionPlaybackSample {
        if let Some(queue) = self.prepared_motions() {
            return MotionPlaybackSample {
                stage: None,
                layers: prepared_layers(queue),
            };
        }
        let stage = self.action.as_ref().map(|action| MotionStageSample {
            clip: action.clip_id,
            loop_limit: action.num_loops,
            unlimited: action.unlimited(),
        });
        let layers = self
            .coordinator
            .animations
            .iter()
            .enumerate()
            .filter_map(|(slot, animator)| {
                let animator = animator.as_ref()?;
                let ctx = animator.current_animation.as_ref()?;
                Some(MotionLayerSample {
                    slot: slot as u8,
                    clip: ctx.animation.id,
                    frame: ctx.current_frame,
                    extent: ctx.cycle_length(),
                    custom_extent: ctx.has_clock_limit(),
                    loops_completed: ctx.loops_completed(),
                    loop_limit: ctx.loop_params.num_loops,
                    finished: ctx.is_finished_one_shot(),
                    blending: animator.transition.is_some(),
                })
            })
            .collect();
        MotionPlaybackSample { stage, layers }
    }
}

fn prepared_layers(queue: &ffxi_actor::motion_queue::MotionQueue) -> Vec<MotionLayerSample> {
    use ffxi_actor::motion_queue::{MotionRole, WeightPhase, MOTION_ROLE_COUNT};
    let mut layers = Vec::new();
    for index in 0..MOTION_ROLE_COUNT {
        let Ok(role) = MotionRole::try_from(index) else {
            continue;
        };
        let nodes = queue.node_extents(role);
        let blending = nodes.len() > 1;
        for (state, extent) in nodes {
            let requested = u32::try_from(state.requested_loops).ok().filter(|&n| n > 0);
            let finished = state.remaining_loops < 0;
            let loops_completed = requested.map_or(0, |limit| {
                if finished {
                    limit
                } else {
                    limit.saturating_sub(state.remaining_loops.max(0) as u32)
                }
            });
            layers.push(MotionLayerSample {
                slot: index as u8,
                clip: state.clip,
                frame: state.key_clock,
                extent,
                custom_extent: state.clock_limit > 0.0,
                loops_completed,
                loop_limit: requested,
                finished,
                blending: blending || state.phase != WeightPhase::Steady,
            });
        }
    }
    layers
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_actor::animation::{SkeletonAnimationContext, SkeletonAnimator};

    fn clip(id: &str, frames: usize) -> SkeletonAnimation {
        SkeletonAnimation {
            id: DatId::from_str(id),
            num_joints: 0,
            num_frames: frames,
            key_frame_duration: 1.0,
            channel_markers: Default::default(),
            key_frame_sets: HashMap::new(),
        }
    }

    fn layer(slot: usize, id: &str, frames: usize, loops: Option<u32>) -> SkeletonAnimator {
        let mut animator = SkeletonAnimator::new(slot);
        animator.current_animation = Some(SkeletonAnimationContext::new(
            clip(id, frames),
            LoopParams {
                num_loops: loops,
                ..LoopParams::low_priority_loop()
            },
            None,
        ));
        animator
    }

    #[test]
    fn an_idle_stub_reports_no_stage_and_no_layers() {
        let actor = render_actor_stub(7);
        assert_eq!(actor.motion_playback(), MotionPlaybackSample::default());
    }

    #[test]
    fn a_layer_reports_its_frame_and_completed_loops() {
        let mut actor = render_actor_stub(7);
        actor.coordinator.animations[1] = Some(layer(1, "aa01", 11, Some(3)));
        let ctx = actor.coordinator.animations[1]
            .as_mut()
            .and_then(|a| a.current_animation.as_mut())
            .unwrap();
        ctx.advance(12.0);
        ctx.advance(10.0);

        let sample = actor.motion_playback();
        assert_eq!(sample.layers.len(), 1);
        let row = &sample.layers[0];
        assert_eq!(row.slot, 1);
        assert_eq!(row.clip, DatId::from_str("aa01"));
        assert_eq!(row.frame, 2.0);
        assert_eq!(row.extent, 10.0);
        assert!(!row.custom_extent);
        assert_eq!(row.loops_completed, 2);
        assert_eq!(row.loop_limit, Some(3));
        assert!(!row.finished);
        assert!(!row.blending);
    }

    #[test]
    fn sampling_leaves_the_clock_unchanged() {
        let mut actor = render_actor_stub(7);
        actor.coordinator.animations[2] = Some(layer(2, "aa02", 11, None));
        let first = actor.motion_playback();
        let second = actor.motion_playback();
        assert_eq!(first, second);
        assert_eq!(first.layers[0].loop_limit, None);
    }
}
