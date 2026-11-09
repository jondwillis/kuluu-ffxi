use ffxi_dat::skel_anim::{interpolate_rotation_raw, KeyFrameTransform, SkeletonAnimation};

/// Initial sampling can write a destination without claiming it for the layer.
#[derive(Debug, Clone, Copy)]
pub struct InitialChannelSample {
    pub record: KeyFrameTransform,
    pub admitted: bool,
}

/// Whether a record can claim a bone during initial sampling in this role.
pub fn initially_admits(animation: &SkeletonAnimation, joint: u32, role: usize) -> bool {
    let markers = animation.joint_markers(joint);
    animation.key_frame_sets.contains_key(&joint)
        && (role == 0
            || (!markers.rotation.iter().any(|&marked| marked) && !markers.translation[0]))
}

/// Enumerates initial claims without confusing retained records with active contributions.
pub fn admitted_joints(
    animation: &SkeletonAnimation,
    role: usize,
) -> impl Iterator<Item = u32> + '_ {
    animation
        .key_frame_sets
        .keys()
        .copied()
        .filter(move |&joint| initially_admits(animation, joint, role))
}

fn lower_key(animation: &SkeletonAnimation, joint: u32, frame: f32) -> Option<KeyFrameTransform> {
    let frames = animation.key_frame_sets.get(&joint)?;
    let index = (frame * animation.key_frame_duration).floor() as usize;
    frames.get(index.min(frames.len().checked_sub(1)?)).copied()
}

/// Samples authored data using the active role's initial-admission rules.
/// See `docs/skeletal-signed-channel-observations.json` for the covered marker contracts.
pub fn initial_sample(
    animation: &SkeletonAnimation,
    joint: u32,
    frame: f32,
    role: usize,
    prior: KeyFrameTransform,
) -> Option<InitialChannelSample> {
    let markers = animation.joint_markers(joint);
    let mut record = animation.get_joint_transform(joint, frame)?;
    if role != 0 {
        if let Some(first) = markers.rotation.iter().position(|&marked| marked) {
            record = if role < 5 {
                KeyFrameTransform::default()
            } else {
                let lower = lower_key(animation, joint, frame)?;
                let mut partial = prior;
                partial.rotation[..first].copy_from_slice(&lower.rotation[..first]);
                partial
            };
            return Some(InitialChannelSample {
                record,
                admitted: false,
            });
        }
        if markers.translation[0] {
            record.translation = [0.0; 3];
            return Some(InitialChannelSample {
                record,
                admitted: false,
            });
        }
    }
    Some(InitialChannelSample {
        record,
        admitted: true,
    })
}

pub(crate) fn blend(
    prior: KeyFrameTransform,
    incoming: KeyFrameTransform,
    weight: f32,
) -> KeyFrameTransform {
    KeyFrameTransform {
        rotation: interpolate_rotation_raw(prior.rotation, incoming.rotation, weight),
        translation: std::array::from_fn(|i| {
            prior.translation[i] * (1.0 - weight) + incoming.translation[i] * weight
        }),
        scale: std::array::from_fn(|i| {
            prior.scale[i] * (1.0 - weight) + incoming.scale[i] * weight
        }),
    }
}

/// Merges a record without substituting initial-admission rejection for merge behavior.
pub fn merge_sample(
    animation: &SkeletonAnimation,
    joint: u32,
    frame: f32,
    role: usize,
    prior: KeyFrameTransform,
    weight: f32,
) -> Option<KeyFrameTransform> {
    let markers = animation.joint_markers(joint);
    let mut incoming = animation.get_joint_transform(joint, frame)?;
    if role != 0 {
        if let Some(first) = markers.rotation.iter().position(|&marked| marked) {
            if role >= 5 {
                return Some(prior);
            }
            let lower = lower_key(animation, joint, frame)?;
            incoming = KeyFrameTransform::default();
            incoming.rotation[..first].copy_from_slice(&lower.rotation[..first]);
        }
    }
    Some(blend(prior, incoming, weight))
}

#[cfg(test)]
mod tests;
