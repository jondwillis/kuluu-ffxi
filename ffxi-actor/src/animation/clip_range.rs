use ffxi_dat::scheduler::MotionClipRange;

use super::{SkeletonAnimation, SkeletonAnimationContext};

/// Playback extent in skeleton frames. A zero limit means the authored extent; an empty range
/// means the whole clip. Both fit in three words so the context stays compact.
#[derive(Clone, Copy)]
pub(super) struct CycleExtent {
    pub(super) limit: f32,
    pub(super) start: f32,
    pub(super) end: f32,
}

impl CycleExtent {
    pub(super) const NONE: Self = Self {
        limit: 0.0,
        start: 0.0,
        end: 0.0,
    };

    pub(super) fn range(self) -> Option<(f32, f32)> {
        (self.end > self.start).then_some((self.start, self.end))
    }
}

impl SkeletonAnimationContext {
    /// Restricts playback and wrapping to `[start, end)` in skeleton frames. The clock rate
    /// still comes from the whole clip, so a half clip lasts half as long at the same rate.
    pub(super) fn with_frame_range(mut self, start: f32, end: f32) -> Self {
        if start.is_finite() && end.is_finite() && end > start {
            self.extent.start = start;
            self.extent.end = end;
            self.current_frame = start;
        }
        self
    }

    pub(super) fn cycle_bounds(&self) -> (f32, f32) {
        if let Some((start, end)) = self.extent.range() {
            return (start, end);
        }
        let end = if self.extent.limit > 0.0 {
            self.extent.limit / self.animation.key_frame_duration
        } else {
            self.animation.length_in_frames()
        };
        (0.0, end)
    }
}

/// The playable skeleton-frame slice `[start, end)` a Motion stage's clip range selects.
/// `None` plays the whole clip.
pub fn clip_range_bounds(clip: &SkeletonAnimation, range: MotionClipRange) -> Option<(f32, f32)> {
    let key_duration = clip.key_frame_duration;
    if !(key_duration > 0.0 && key_duration.is_finite()) {
        return None;
    }
    let frames = clip.num_frames.saturating_sub(1) as f32;
    let length = clip.length_in_frames();
    let (start, end) = match range {
        MotionClipRange::Whole => return None,
        MotionClipRange::FirstHalf => (0.0, ((frames + 1.0) * 0.5 - 1.0) / key_duration),
        MotionClipRange::SecondHalf => (((frames + 1.0) * 0.5) / key_duration, length),
    };
    let start = start.clamp(0.0, length);
    let end = end.clamp(0.0, length);
    (end > start).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ffxi_dat::datid::DatId;
    use ffxi_dat::skel_anim::KeyFrameTransform;

    use super::*;
    use crate::animation::{LoopParams, MotionClockStep};

    fn clip() -> SkeletonAnimation {
        let frames = (0..15)
            .map(|f| KeyFrameTransform {
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [f as f32 * 10.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            })
            .collect();
        SkeletonAnimation {
            id: DatId::from_str("wlk0"),
            num_joints: 1,
            num_frames: 15,
            key_frame_duration: 0.5,
            channel_markers: Default::default(),
            key_frame_sets: HashMap::from([(0u32, frames)]),
        }
    }

    #[test]
    fn clip_range_bounds_convert_keys_and_context_wraps_inside_range() {
        let clip = clip();
        assert_eq!(clip_range_bounds(&clip, MotionClipRange::Whole), None);
        assert_eq!(
            clip_range_bounds(&clip, MotionClipRange::FirstHalf),
            Some((0.0, 13.0))
        );
        assert_eq!(
            clip_range_bounds(&clip, MotionClipRange::SecondHalf),
            Some((15.0, 28.0))
        );

        let mut ctx = SkeletonAnimationContext::new(
            clip.clone(),
            LoopParams {
                loop_duration: None,
                num_loops: Some(1),
                low_priority: false,
            },
            None,
        )
        .with_frame_range(15.0, 28.0);
        assert_eq!(ctx.current_frame, 15.0);
        ctx.step(MotionClockStep::HostFrames(6.5));
        assert!((ctx.current_frame - 21.5).abs() < 1e-4);
        assert!(!ctx.completed);
        ctx.step(MotionClockStep::HostFrames(7.0));
        assert!(ctx.completed);
        assert!((ctx.current_frame - 21.5).abs() < 1e-4);

        let mut looping = SkeletonAnimationContext::new(
            clip,
            LoopParams {
                loop_duration: None,
                num_loops: None,
                low_priority: false,
            },
            None,
        )
        .with_frame_range(15.0, 28.0);
        looping.step(MotionClockStep::HostFrames(20.0));
        assert!((looping.current_frame - 22.0).abs() < 1e-4);
    }
}
