//! Prepared pose composition from resource admission and seven ordered motion roles.

use crate::channel_sampling::{blend, initial_sample_key, merge_sample_key, SamplingClock};
use crate::motion_admission::MotionAdmission;
use ffxi_dat::skel_anim::{KeyFrameTransform, SkeletonAnimation};

const MIN_SAMPLE_WEIGHT: f32 = 0.0001;

/// One live node. Queue ownership, clocks, and weight progression belong to its producer.
#[derive(Clone, Copy)]
pub struct MotionNode<'a> {
    pub clip: Option<&'a SkeletonAnimation>,
    /// Context time, multiplied by the clip's authored key rate during sampling.
    pub frame: f32,
    pub sample_weight: f32,
    pub influence: f32,
}

pub(crate) struct FrameInput<'a> {
    pub clip: Option<&'a SkeletonAnimation>,
    pub clock: SamplingClock,
    pub sample_weight: f32,
    pub influence: f32,
}

pub(crate) trait FrameNode {
    fn input(&self) -> FrameInput<'_>;
}

impl FrameNode for MotionNode<'_> {
    fn input(&self) -> FrameInput<'_> {
        FrameInput {
            clip: self.clip,
            clock: SamplingClock::Context(self.frame),
            sample_weight: self.sample_weight,
            influence: self.influence,
        }
    }
}

/// Base roles zero through four, followed by overlay roles five and six.
/// Nodes within each role are ordered from predecessor to successor.
pub type MotionLayers<'a> = [&'a [MotionNode<'a>]; 7];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidMotionNode {
    pub role: usize,
    pub node: usize,
}

impl std::fmt::Display for InvalidMotionNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "unsupported motion input in role {}, node {}",
            self.role, self.node
        )
    }
}

impl std::error::Error for InvalidMotionNode {}

/// Reusable frame scratch. Persistent admission and crossfade preferences are never stored here.
#[derive(Default)]
pub struct MotionFrame {
    records: Vec<KeyFrameTransform>,
    writers: Vec<Option<usize>>,
    claimed: Vec<bool>,
    written: Vec<bool>,
    overlay_records: Vec<KeyFrameTransform>,
    overlay_written: Vec<bool>,
}

impl MotionFrame {
    /// Rebuilds the pose from current inputs, with no contribution from prior frame scratch.
    /// Unsupported clocks or nonfinite inputs clear the output and return a native validation error.
    /// This guard does not specify original behavior for negative clocks or nonfinite values.
    pub fn sample(
        &mut self,
        admission: &MotionAdmission,
        layers: MotionLayers<'_>,
    ) -> Result<(), InvalidMotionNode> {
        self.sample_inputs(admission, layers)
    }

    pub(crate) fn sample_inputs<N: FrameNode>(
        &mut self,
        admission: &MotionAdmission,
        layers: [&[N]; 7],
    ) -> Result<(), InvalidMotionNode> {
        let allowed = admission.allowed();
        let count = allowed.len();
        self.records.resize(count, KeyFrameTransform::default());
        self.records.fill(KeyFrameTransform::default());
        self.writers.resize(count, None);
        self.writers.fill(None);
        self.claimed.resize(count, false);
        self.claimed.fill(false);
        self.written.resize(count, false);
        self.written.fill(false);
        self.overlay_records
            .resize(count, KeyFrameTransform::default());
        self.overlay_written.resize(count, false);
        for (role, nodes) in layers.iter().enumerate() {
            for (node, source) in nodes.iter().enumerate() {
                let input = source.input();
                if !input.clock.value().is_finite()
                    || input.clock.value() < 0.0
                    || !input.sample_weight.is_finite()
                    || !input.influence.is_finite()
                {
                    return Err(InvalidMotionNode { role, node });
                }
            }
        }
        if layers[..5].iter().all(|nodes| nodes.is_empty()) {
            return Ok(());
        }
        for role in (0..5).rev() {
            sample_chain(
                role,
                layers[role],
                allowed,
                &self.claimed,
                &mut self.records,
                &mut self.written,
            );
            for bone in 0..count {
                if self.written[bone] && !self.claimed[bone] {
                    self.writers[bone] = Some(role);
                    self.claimed[bone] = true;
                }
            }
        }
        for (role, nodes) in layers.iter().enumerate().skip(5) {
            if nodes.is_empty() {
                continue;
            }
            self.overlay_records.fill(KeyFrameTransform::default());
            self.overlay_written.fill(false);
            self.claimed.fill(false);
            let influence = sample_chain(
                role,
                nodes,
                allowed,
                &self.claimed,
                &mut self.overlay_records,
                &mut self.overlay_written,
            );
            for (bone, &admitted) in allowed.iter().enumerate() {
                if admitted && self.overlay_written[bone] {
                    self.records[bone] =
                        blend(self.records[bone], self.overlay_records[bone], influence);
                    self.writers[bone] = Some(role);
                }
            }
        }
        Ok(())
    }

    /// Returns a record only when a layer claimed the bone this frame.
    pub fn get(&self, bone: usize) -> Option<KeyFrameTransform> {
        self.writer(bone).map(|_| self.records[bone])
    }

    /// Prepared raw record, including partial writes that did not claim the bone.
    /// Consumers must keep this distinction separate from writer ownership.
    pub fn record(&self, bone: usize) -> Option<KeyFrameTransform> {
        self.records.get(bone).copied()
    }

    pub fn writer(&self, bone: usize) -> Option<usize> {
        self.writers.get(bone).copied().flatten()
    }

    pub fn bone_count(&self) -> usize {
        self.records.len()
    }
}

fn sample_chain<N: FrameNode>(
    role: usize,
    nodes: &[N],
    allowed: &[bool],
    claimed: &[bool],
    records: &mut [KeyFrameTransform],
    written: &mut [bool],
) -> f32 {
    let mut influence = 0.0;
    for (index, source) in nodes.iter().enumerate() {
        let node = source.input();
        if role != 0 {
            influence =
                influence * (1.0 - node.sample_weight) + node.influence * node.sample_weight;
        }
        if nodes
            .get(index + 1)
            .is_some_and(|next| next.input().sample_weight == 1.0)
        {
            continue;
        }
        let Some(clip) = node.clip else {
            continue;
        };
        let weight = if role >= 5 && index == 0 {
            1.0
        } else {
            node.sample_weight
        };
        if weight < MIN_SAMPLE_WEIGHT {
            continue;
        }
        let key_clock = node.clock.key(clip);
        for (bone, &admitted) in allowed.iter().enumerate() {
            if !admitted || claimed[bone] {
                continue;
            }
            if written[bone] {
                if let Some(record) =
                    merge_sample_key(clip, bone as u32, key_clock, role, records[bone], weight)
                {
                    records[bone] = record;
                }
            } else if let Some(sample) =
                initial_sample_key(clip, bone as u32, key_clock, role, records[bone])
            {
                records[bone] = sample.record;
                written[bone] = sample.admitted;
            }
            // Root scale stays unit; authored scale channels apply only to descendant bones.
            if bone == 0 {
                records[bone].scale = [1.0; 3];
            }
        }
    }
    influence
}

#[cfg(test)]
mod tests;
