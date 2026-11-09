//! Resource-driven admission, separate from frame-local pose claims and crossfade policy.

use ffxi_dat::datid::DatId;
use ffxi_dat::skel::{standard_position, Skeleton};
use ffxi_dat::skel_mesh::SkelMesh;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotionAdmission {
    allowed: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MotionAdmissionError {
    UnsupportedResource { resource: usize, id: DatId },
    InvalidJoint { index: usize, joint_count: usize },
    CyclicParent { index: usize },
}

impl std::fmt::Display for MotionAdmissionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedResource { resource, id } => {
                write!(
                    f,
                    "unqualified motion membership for resource {resource} ({})",
                    id.as_str()
                )
            }
            Self::InvalidJoint { index, joint_count } => {
                write!(
                    f,
                    "motion admission joint {index} exceeds joint count {joint_count}"
                )
            }
            Self::CyclicParent { index } => {
                write!(f, "cyclic motion admission ancestry at joint {index}")
            }
        }
    }
}

impl std::error::Error for MotionAdmissionError {}

impl MotionAdmission {
    /// Builds a fresh snapshot from whole resource lists, hand references, and ancestors.
    /// Missing references contribute nothing. An unsupported resource rejects the snapshot.
    /// Invalid indices and cycles return native validation errors; their original behavior is unqualified.
    pub fn from_resources(
        skeleton: &Skeleton,
        resources: &[SkelMesh],
    ) -> Result<Self, MotionAdmissionError> {
        let count = skeleton.joints.len();
        let mut seeds = Vec::new();
        for (resource, mesh) in resources.iter().enumerate() {
            let membership = mesh.motion_membership.as_ref().ok_or(
                MotionAdmissionError::UnsupportedResource {
                    resource,
                    id: mesh.id,
                },
            )?;
            seeds.extend(membership.iter().map(|&index| usize::from(index)));
        }
        for slot in [standard_position::LEFT_HAND, standard_position::RIGHT_HAND] {
            if let Some(reference) = skeleton.reference_at(slot) {
                if reference.index != 0 {
                    seeds.push(reference.index);
                }
            }
        }
        let mut allowed = vec![false; count];
        // Completed paths can be reused, but an unfinished path must detect its own cycle.
        for seed in seeds {
            let mut path = Vec::new();
            let mut next = Some(seed);
            while let Some(index) = next {
                let joint =
                    skeleton
                        .joints
                        .get(index)
                        .ok_or(MotionAdmissionError::InvalidJoint {
                            index,
                            joint_count: count,
                        })?;
                if allowed[index] {
                    break;
                }
                if path.contains(&index) {
                    return Err(MotionAdmissionError::CyclicParent { index });
                }
                path.push(index);
                next = match joint.parent {
                    Some(0) if index == 0 => None,
                    parent => parent,
                };
            }
            for index in path {
                allowed[index] = true;
            }
        }
        Ok(Self { allowed })
    }

    pub fn allowed(&self) -> &[bool] {
        &self.allowed
    }
}

#[cfg(test)]
mod tests;
