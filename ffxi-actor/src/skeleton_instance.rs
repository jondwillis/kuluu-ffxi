//! The `research/` and XIM citations in this file record history, not authority.
//! `docs/reference-citation-actors-camera-contracts.json` maps the audited ones to evidence or an open question.

use ffxi_dat::skel::Skeleton;
use ffxi_dat::skel_anim::KeyFrameTransform;
use glam::{Affine3A, DMat4, DQuat, DVec4, Mat4, Quat, Vec3};

#[derive(Debug, Clone, Copy)]
pub struct RootTransform {
    pub facing_dir: f32,

    /// The floor alignment under the heading ([`crate::ground_tilt`]); identity stands upright.
    pub tilt: Quat,

    pub scale: Vec3,
}

impl RootTransform {
    pub fn identity() -> Self {
        RootTransform {
            facing_dir: 0.0,
            tilt: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

/// Where authored joint scale enters hierarchy composition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HierarchyComposition {
    /// Compose orientation and translation before applying cumulative scale to each completed world basis.
    ActorDispatch,
    /// Multiply each full local affine matrix by its parent matrix.
    DirectAffine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalRootMotion {
    Preserve,
    /// Suppress the sampled vertical offset while retaining the authored bind offset.
    Lock,
}

/// How nonfinite combined sample and bind rotations enter matrix construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NonfiniteRotationPolicy {
    /// Propagate nonfinite values, as observed in the covered ordinary consumption path.
    /// Actor-specific and attachment malformed-record fidelity remains unqualified.
    Propagate,
    /// Use the normalized finite bind rotation, or identity when the bind is invalid.
    BindOrIdentity,
}

/// Skeletal composition policy; entity movement and grounding remain outside this contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PosePolicy {
    pub hierarchy: HierarchyComposition,
    pub vertical_root: VerticalRootMotion,
    pub nonfinite_rotation: NonfiniteRotationPolicy,
}

impl PosePolicy {
    pub const ACTOR_BASELINE: Self = Self {
        hierarchy: HierarchyComposition::ActorDispatch,
        vertical_root: VerticalRootMotion::Preserve,
        nonfinite_rotation: NonfiniteRotationPolicy::Propagate,
    };
    pub const DIRECT_AFFINE: Self = Self {
        hierarchy: HierarchyComposition::DirectAffine,
        vertical_root: VerticalRootMotion::Preserve,
        nonfinite_rotation: NonfiniteRotationPolicy::Propagate,
    };
}

impl Default for PosePolicy {
    fn default() -> Self {
        Self::ACTOR_BASELINE
    }
}

/// One policy shared by initial composition and any later recomposition of the same actor pose.
#[derive(Debug, Clone, Copy)]
pub struct PoseComposition<'a> {
    pub root: RootTransform,
    pub parent_overrides: &'a [(usize, usize)],
    pub mount: Option<MountAttach>,
    pub policy: PosePolicy,
}

impl PoseComposition<'_> {
    /// Publish a complete pose, or clear all output matrices on an invalid effective parent graph.
    pub fn pose_into(
        self,
        out: &mut Vec<Mat4>,
        scratch: &mut PoseScratch,
        skeleton: &Skeleton,
        get_anim: impl Fn(usize) -> Option<KeyFrameTransform>,
    ) -> Result<(), PoseGraphError> {
        let result = compose_pose_into(out, scratch, skeleton, get_anim, self);
        scratch.last_error = result.err();
        if result.is_err() {
            out.clear();
        }
        result
    }
}

/// The hip, which every FFXI skeleton files third.
pub const HIP_JOINT: usize = 2;

/// Moves a whole posed rider so that its seat point rests on the mount's
/// (docs/mount-size-and-seat-rule-implement-084c-w792-20261227.json).
#[derive(Debug, Clone, Copy)]
pub struct MountAttach {
    /// The mount's seat point for the rider's race, in the pose frame both actors share.
    pub seat: Vec3,

    /// The rider's turn away from the mount's heading, in radians.
    pub turn: f32,
}

/// Rest the rider's seat point on `mount`. A skeleton without the point stays in place.
fn seat_rider(world: &mut [Mat4], skeleton: &Skeleton, mount: MountAttach) {
    let Some(point) = standard_joint_world_position(
        world,
        skeleton,
        ffxi_dat::skel::standard_position::RIDER_SEAT,
    ) else {
        return;
    };
    let shift = (mount.seat - point).extend(0.0);
    for joint in world {
        joint.w_axis += shift;
    }
}

#[derive(Clone, Copy)]
struct JointTransform {
    matrix: Mat4,
    // Actor dispatch retains cumulative scale separately until the completed world basis is published.
    scale: Vec3,
    // Parent overrides keep native rotation-only attachment without decomposing a sheared or singular matrix.
    rotation: Quat,
}

impl JointTransform {
    fn from_srt(scale: Vec3, rotation: Quat, translation: Vec3, policy: PosePolicy) -> Self {
        let (matrix, scale) = match policy.hierarchy {
            HierarchyComposition::ActorDispatch => {
                (actor_local_matrix(rotation, translation), scale)
            }
            HierarchyComposition::DirectAffine => {
                let matrix = if rotation.is_finite() {
                    Mat4::from_scale_rotation_translation(scale, rotation, translation)
                } else {
                    let rotation = nonfinite_rotation_matrix(rotation, translation);
                    Mat4::from_cols(
                        rotation.x_axis * scale.x,
                        rotation.y_axis * scale.y,
                        rotation.z_axis * scale.z,
                        rotation.w_axis,
                    )
                };
                (matrix, Vec3::ONE)
            }
        };
        Self {
            matrix,
            scale,
            rotation,
        }
    }

    fn to_mat4(self) -> Mat4 {
        Mat4::from_cols(
            self.matrix.x_axis * self.scale.x,
            self.matrix.y_axis * self.scale.y,
            self.matrix.z_axis * self.scale.z,
            self.matrix.w_axis,
        )
    }
}

fn actor_local_matrix(rotation: Quat, translation: Vec3) -> Mat4 {
    if !rotation.is_finite() {
        return nonfinite_rotation_matrix(rotation, translation);
    }
    DMat4::from_rotation_translation(
        DQuat::from_array(rotation.to_array().map(f64::from)),
        translation.as_dvec3(),
    )
    .as_mat4()
}

// Explicit algebra preserves nonfinite propagation without normalized-quaternion constructor assertions.
fn nonfinite_rotation_matrix(rotation: Quat, translation: Vec3) -> Mat4 {
    let [x, y, z, w] = rotation.to_array().map(f64::from);
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, xy, xz) = (x * x2, x * y2, x * z2);
    let (yy, yz, zz) = (y * y2, y * z2, z * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    DMat4::from_cols(
        DVec4::new(1.0 - (yy + zz), xy + wz, xz - wy, 0.0),
        DVec4::new(xy - wz, 1.0 - (xx + zz), yz + wx, 0.0),
        DVec4::new(xz + wy, yz - wx, 1.0 - (xx + yy), 0.0),
        translation.as_dvec3().extend(1.0),
    )
    .as_mat4()
}

fn actor_matrix_product(parent: Mat4, child: Mat4) -> Mat4 {
    // Accumulate in f64 before publishing f32 matrices to limit hierarchy rounding drift.
    (parent.as_dmat4() * child.as_dmat4()).as_mat4()
}

fn rotate270(v: Vec3) -> Vec3 {
    Vec3::new(-v.z, v.y, v.x)
}

fn consume_pose_rotation(
    sample: [f32; 4],
    bind: [f32; 4],
    nonfinite: NonfiniteRotationPolicy,
) -> Quat {
    // Widen before multiplication so finite f32 records retain their direction across the full magnitude range.
    let bind = DQuat::from_array(bind.map(f64::from));
    let combined = DQuat::from_array(sample.map(f64::from)) * bind;
    let squared_length = combined.length_squared();
    if squared_length.is_finite() && squared_length > 0.0 {
        combined.normalize().as_quat()
    } else if squared_length == 0.0 {
        Quat::IDENTITY
    } else if nonfinite == NonfiniteRotationPolicy::Propagate {
        combined.as_quat()
    } else {
        let bind_length = bind.length_squared();
        if bind_length.is_finite() && bind_length > 0.0 {
            bind.normalize().as_quat()
        } else {
            Quat::IDENTITY
        }
    }
}

fn arr3(a: [f32; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

/// Invalid effective parent graphs cannot publish a complete skeletal pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoseGraphError {
    OverrideChildOutOfRange {
        child: usize,
        joints: usize,
    },
    ParentOutOfRange {
        child: usize,
        parent: usize,
        joints: usize,
    },
    /// This joint remains blocked by a cycle, but need not belong to that cycle.
    UnresolvedCycle {
        joint: usize,
    },
}

/// Reusable working buffers for [`pose_world_into`]: a per-caller scratch that
/// removes the per-call `Vec` allocations on the hot per-actor-per-frame path.
#[derive(Default)]
pub struct PoseScratch {
    jt: Vec<Option<JointTransform>>,
    override_parent: Vec<Option<usize>>,
    last_error: Option<PoseGraphError>,
}

impl PoseScratch {
    /// The latest composition outcome; untouched scratch has no graph failure.
    pub fn last_error(&self) -> Option<PoseGraphError> {
        self.last_error
    }
}

/// Return a complete pose, or an empty vector when the effective parent graph is invalid.
pub fn pose_world(
    skeleton: &Skeleton,
    get_anim: impl Fn(usize) -> Option<KeyFrameTransform>,
    root: RootTransform,
    parent_overrides: &[(usize, usize)],
) -> Vec<Mat4> {
    pose_world_mounted(skeleton, get_anim, root, parent_overrides, None)
}

/// Return a complete mounted pose, or an empty vector for an invalid effective parent graph.
pub fn pose_world_mounted(
    skeleton: &Skeleton,
    get_anim: impl Fn(usize) -> Option<KeyFrameTransform>,
    root: RootTransform,
    parent_overrides: &[(usize, usize)],
    mount: Option<MountAttach>,
) -> Vec<Mat4> {
    let mut out = Vec::new();
    let _ = pose_world_mounted_into(
        &mut out,
        &mut PoseScratch::default(),
        skeleton,
        get_anim,
        root,
        parent_overrides,
        mount,
    );
    out
}

/// Reuse output storage; invalid graphs clear every matrix and return their typed failure.
pub fn pose_world_into(
    out: &mut Vec<Mat4>,
    scratch: &mut PoseScratch,
    skeleton: &Skeleton,
    get_anim: impl Fn(usize) -> Option<KeyFrameTransform>,
    root: RootTransform,
    parent_overrides: &[(usize, usize)],
) -> Result<(), PoseGraphError> {
    pose_world_mounted_into(
        out,
        scratch,
        skeleton,
        get_anim,
        root,
        parent_overrides,
        None,
    )
}

/// Reuse mounted-pose storage; invalid graphs clear every matrix and return their typed failure.
#[allow(clippy::too_many_arguments)]
pub fn pose_world_mounted_into(
    out: &mut Vec<Mat4>,
    scratch: &mut PoseScratch,
    skeleton: &Skeleton,
    get_anim: impl Fn(usize) -> Option<KeyFrameTransform>,
    root: RootTransform,
    parent_overrides: &[(usize, usize)],
    mount: Option<MountAttach>,
) -> Result<(), PoseGraphError> {
    PoseComposition {
        root,
        parent_overrides,
        mount,
        policy: PosePolicy::DIRECT_AFFINE,
    }
    .pose_into(out, scratch, skeleton, get_anim)
}

fn compose_pose_into(
    out: &mut Vec<Mat4>,
    scratch: &mut PoseScratch,
    skeleton: &Skeleton,
    get_anim: impl Fn(usize) -> Option<KeyFrameTransform>,
    composition: PoseComposition<'_>,
) -> Result<(), PoseGraphError> {
    let PoseComposition {
        root,
        parent_overrides,
        mount,
        policy,
    } = composition;
    let root = RootTransform {
        facing_dir: root.facing_dir + mount.map_or(0.0, |mount| mount.turn),
        ..root
    };
    let n = skeleton.joints.len();
    out.clear();
    out.resize(n, Mat4::IDENTITY);
    let jt = &mut scratch.jt;
    jt.clear();
    jt.resize(n, None);

    let override_parent = &mut scratch.override_parent;
    override_parent.clear();
    override_parent.resize(n, None);
    for &(child, new_parent) in parent_overrides {
        if child >= n {
            return Err(PoseGraphError::OverrideChildOutOfRange { child, joints: n });
        }
        override_parent[child] = Some(new_parent);
    }

    for (child, joint) in skeleton.joints.iter().enumerate() {
        if let Some(parent) = override_parent[child].or(joint.parent) {
            if parent >= n {
                return Err(PoseGraphError::ParentOutOfRange {
                    child,
                    parent,
                    joints: n,
                });
            }
        }
    }

    loop {
        let mut missing_parent = None;
        let mut progressed = false;

        for i in 0..n {
            if jt[i].is_some() {
                continue;
            }

            let effective_parent = override_parent[i].or(skeleton.joints[i].parent);

            if let Some(p) = effective_parent {
                if jt[p].is_none() {
                    missing_parent.get_or_insert(i);
                    continue;
                }
            }

            let transform = if override_parent[i].is_some() {
                let parent = jt[override_parent[i].unwrap()].unwrap();
                update_with_parent_override(parent, get_anim(i), policy)
            } else {
                update_joint(
                    skeleton,
                    i,
                    effective_parent.and_then(|p| jt[p]),
                    &get_anim,
                    root,
                    policy,
                )
            };

            out[i] = transform.to_mat4();
            jt[i] = Some(transform);
            progressed = true;
        }

        match missing_parent {
            None => {
                if let Some(mount) = mount {
                    seat_rider(out, skeleton, mount);
                }
                return Ok(());
            }
            Some(joint) if !progressed => {
                return Err(PoseGraphError::UnresolvedCycle { joint });
            }
            Some(_) => {}
        }
    }
}

fn update_joint(
    skeleton: &Skeleton,
    index: usize,
    parent: Option<JointTransform>,
    get_anim: &impl Fn(usize) -> Option<KeyFrameTransform>,
    root: RootTransform,
    policy: PosePolicy,
) -> JointTransform {
    let joint = &skeleton.joints[index];
    let is_root = index == 0;

    let jt_r = if is_root {
        Quat::from_rotation_y(root.facing_dir) * root.tilt
    } else {
        Quat::IDENTITY
    };
    let jt_s = if is_root { root.scale } else { Vec3::ONE };

    let mut translation = arr3(joint.translation);
    let animation = get_anim(index);
    // Preserve raw magnitudes through sample/bind composition, then normalize once for matrix consumption.
    let rotation = consume_pose_rotation(
        animation.map_or(Quat::IDENTITY.to_array(), |anim| anim.rotation),
        joint.rotation,
        policy.nonfinite_rotation,
    );
    let mut scale = Vec3::ONE;

    if let Some(anim) = animation {
        let anim_t = arr3(anim.translation);
        translation += if is_root && policy.vertical_root == VerticalRootMotion::Lock {
            Vec3::new(anim_t.x, 0.0, anim_t.z)
        } else {
            anim_t
        };

        if !is_root {
            scale *= arr3(anim.scale);
        }
    }

    if is_root {
        translation = rotate270(translation);
    }

    match parent {
        None => {
            let mut transform = JointTransform::from_srt(scale, rotation, translation, policy);
            // External root scale precedes the sampled root rotation in both qualified composition paths.
            let external = Mat4::from_scale_rotation_translation(jt_s, jt_r, Vec3::ZERO);
            transform.matrix = match policy.hierarchy {
                HierarchyComposition::ActorDispatch => {
                    actor_matrix_product(external, transform.matrix)
                }
                HierarchyComposition::DirectAffine => external * transform.matrix,
            };
            transform.rotation = jt_r * rotation;
            transform
        }
        Some(parent) => match policy.hierarchy {
            HierarchyComposition::ActorDispatch => JointTransform {
                matrix: actor_matrix_product(
                    parent.matrix,
                    actor_local_matrix(rotation, parent.scale * translation),
                ),
                scale: parent.scale * scale,
                rotation: parent.rotation * rotation,
            },
            HierarchyComposition::DirectAffine => JointTransform {
                matrix: parent.matrix
                    * JointTransform::from_srt(scale, rotation, translation, policy).matrix,
                scale: Vec3::ONE,
                rotation: parent.rotation * rotation,
            },
        },
    }
}

fn update_with_parent_override(
    parent: JointTransform,
    anim: Option<KeyFrameTransform>,
    policy: PosePolicy,
) -> JointTransform {
    let scale = match anim {
        Some(a) => Vec3::ONE * arr3(a.scale),
        None => Vec3::ONE,
    };
    JointTransform::from_srt(
        scale,
        parent.rotation,
        parent.matrix.w_axis.truncate(),
        policy,
    )
}

// FFXiMain.dll horizonxi-2023 RVA 0x2B9A0 / retail-2026-09 RVA 0x2C400: locator 2 bypasses
// animated bones and facing; scale is in DAT axes (Model.Scale.x,z,y). Corroborated by
// research/XIClient/src/XIClient/source/World/Model/ModelInstance.cpp GetLocatorWorldPosition.
pub fn nameplate_locator_offset(skeleton: &Skeleton, dat_axis_scale: Vec3) -> Option<Vec3> {
    let reference = skeleton.reference_at(ffxi_dat::skel::standard_position::ABOVE_HEAD)?;
    let offset = arr3(reference.position_offset) * dat_axis_scale;
    offset.is_finite().then_some(offset)
}

/// Bind-pose position of joint `joint`, in DAT axes, scaled by `dat_axis_scale`.
///
/// Used where a model files its nameplate on a joint instead of the above-head reference:
/// the reference for the Mhaura sign (kuluu-next-fk50.110) puts the label on a joint of the
/// prop's Galka chain. Animation does not move it, as with [`nameplate_locator_offset`].
pub fn nameplate_joint_offset(
    skeleton: &Skeleton,
    joint: usize,
    dat_axis_scale: Vec3,
) -> Option<Vec3> {
    let root = RootTransform {
        scale: dat_axis_scale,
        ..RootTransform::identity()
    };
    let world = pose_world(skeleton, |_| None, root, &[]);
    let p = world.get(joint)?.w_axis.truncate();
    p.is_finite().then_some(p)
}

/// Bind-pose position of standard reference `reference`, in DAT axes, scaled by `dat_axis_scale`:
/// its joint's bind matrix applied to the reference's local offset.
pub fn reference_bind_position(
    skeleton: &Skeleton,
    reference: usize,
    dat_axis_scale: Vec3,
) -> Option<Vec3> {
    let root = RootTransform {
        scale: dat_axis_scale,
        ..RootTransform::identity()
    };
    let world = pose_world(skeleton, |_| None, root, &[]);
    let p = standard_joint_world_position(&world, skeleton, reference)?;
    p.is_finite().then_some(p)
}

pub fn standard_joint_world_position(
    world: &[Mat4],
    skeleton: &Skeleton,
    standard_index: usize,
) -> Option<Vec3> {
    let reference = skeleton.references.get(standard_index)?;
    let mat = world.get(reference.index)?;
    Some(mat.transform_point3(arr3(reference.position_offset)))
}

/// Reference numbers that select a point instead of placing one: the skeleton files put joint 0
/// with a zero offset there. Each stands for the ring reference (13..=20, at torso height)
/// nearest a second point. That point is the other actor's position for 49 and 50, and the
/// camera eye for 51. This puts a melee hit spark on the struck side of the victim
/// (docs/attach-selector-49-51-static-read-implement-084c-w826-20261227.json).
pub const NEAREST_JOINT_REFERENCES: std::ops::RangeInclusive<usize> = 49..=51;
pub const RING_JOINT_REFERENCES: std::ops::RangeInclusive<usize> = 13..=20;

/// Position, in the actor's own pose frame, of the joint reference a particle
/// generator attaches to. `toward` is the point a 49..=51 selector measures from, in the frame
/// `root` maps the pose into; without it a selector cannot resolve and falls through to the table,
/// which yields the actor root.
pub fn attach_joint_position(
    world: &[Mat4],
    skeleton: &Skeleton,
    reference: usize,
    toward: Option<Vec3>,
    root: Affine3A,
) -> Option<Vec3> {
    let reference = match toward {
        Some(toward) if NEAREST_JOINT_REFERENCES.contains(&reference) => {
            nearest_ring_reference(world, skeleton, root, toward).unwrap_or(reference)
        }
        _ => reference,
    };
    standard_joint_world_position(world, skeleton, reference)
}

// The starting best distance of the reference's ring search (FFXiMain.dll 30261102_0, 0x1003ba20).
const RING_SEARCH_LIMIT: f32 = 16_777_215.0;

// FFXiMain.dll 30261102_0, 0x1003ba20, length at 0x1006d580: ring points and `toward` are
// compared in world space. The difference is f32, the length is f64 and only the kept best is
// rounded to f32. So the later of two equal distances wins when that rounding went up.
fn nearest_ring_reference(
    world: &[Mat4],
    skeleton: &Skeleton,
    root: Affine3A,
    toward: Vec3,
) -> Option<usize> {
    let mut best = RING_SEARCH_LIMIT;
    let mut nearest = None;
    for reference in RING_JOINT_REFERENCES {
        let Some(pos) = standard_joint_world_position(world, skeleton, reference) else {
            continue;
        };
        let [x, y, z] = (root.transform_point3(pos) - toward)
            .to_array()
            .map(f64::from);
        let distance = (x * x + y * y + z * z).sqrt();
        if distance < f64::from(best) {
            best = distance as f32;
            nearest = Some(reference);
        }
    }
    nearest
}

pub fn find_head_neck(skeleton: &Skeleton) -> Option<(usize, usize)> {
    let n = skeleton.joints.len();
    let lh = skeleton.references.get(126)?.index;
    let rh = skeleton.references.get(127)?.index;
    if lh >= n || rh >= n {
        return None;
    }

    let chain = |start: usize| -> Vec<usize> {
        let mut out = Vec::new();
        let mut j = Some(start);
        while let Some(i) = j {
            if out.contains(&i) {
                break;
            }
            out.push(i);
            j = skeleton.joints[i].parent;
        }
        out
    };
    let lh_chain = chain(lh);
    let rh_chain = chain(rh);
    let lh_set: std::collections::HashSet<usize> = lh_chain.iter().copied().collect();
    let rh_set: std::collections::HashSet<usize> = rh_chain.iter().copied().collect();

    let chest = *rh_chain.iter().find(|j| lh_set.contains(j))?;

    let neck = (0..n).find(|&i| {
        skeleton.joints[i].parent == Some(chest) && !lh_set.contains(&i) && !rh_set.contains(&i)
    })?;

    // Non-PC skeletons can expose hand references (126/127) that resolve near
    // the root, putting `chest` at the hips so the subtree spans the whole body
    // — rotating that for head-look would tilt the entire actor. Require a tip.
    let subtree = neck_subtree(skeleton, neck);
    if subtree.len() * 2 > n {
        return None;
    }

    let mut child_count = vec![0usize; n];
    for jt in &skeleton.joints {
        if let Some(p) = jt.parent {
            if p < n {
                child_count[p] += 1;
            }
        }
    }
    let head = subtree
        .into_iter()
        .max_by_key(|&i| child_count[i])
        .unwrap_or(neck);

    Some((neck, head))
}

/// `root` and every joint composed under it when the pose was built with `parent_overrides` (the `(joint, new
/// parent)` pairs [`pose_world`] takes): an overridden joint hangs from its new parent, not its authored one.
pub fn composed_subtree(
    skeleton: &Skeleton,
    parent_overrides: &[(usize, usize)],
    root: usize,
) -> Vec<usize> {
    let parent_of = |joint: usize| {
        parent_overrides
            .iter()
            .find(|(child, _)| *child == joint)
            .map(|&(_, parent)| parent)
            .or_else(|| skeleton.joints.get(joint).and_then(|j| j.parent))
    };
    let mut out = vec![root];
    let mut next = 0;
    while next < out.len() {
        let current = out[next];
        for joint in 0..skeleton.joints.len() {
            if parent_of(joint) == Some(current) && !out.contains(&joint) {
                out.push(joint);
            }
        }
        next += 1;
    }
    out
}

pub fn neck_subtree(skeleton: &Skeleton, neck: usize) -> Vec<usize> {
    let mut out = vec![neck];
    let mut i = 0;
    while i < out.len() {
        let cur = out[i];
        for (c, joint) in skeleton.joints.iter().enumerate() {
            if joint.parent == Some(cur) {
                out.push(c);
            }
        }
        i += 1;
    }
    out
}

pub fn apply_head_look(pose: &mut [Mat4], neck: usize, subtree: &[usize], rot: Quat) {
    let Some(neck_mat) = pose.get(neck).copied() else {
        return;
    };
    let pivot = neck_mat.w_axis.truncate();
    let about_pivot =
        Mat4::from_translation(pivot) * Mat4::from_quat(rot) * Mat4::from_translation(-pivot);
    for &j in subtree {
        if let Some(m) = pose.get_mut(j) {
            *m = about_pivot * *m;
        }
    }
}

#[cfg(test)]
mod affine_tests;
#[cfg(test)]
mod rotation_cases;

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::datid::DatId;
    use ffxi_dat::skel::{Joint, JointReference, Skeleton};

    const IDENTITY_QUAT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

    fn joint(parent: Option<usize>, translation: [f32; 3]) -> Joint {
        Joint {
            rotation: IDENTITY_QUAT,
            translation,
            parent,
        }
    }

    fn skel(joints: Vec<Joint>) -> Skeleton {
        Skeleton {
            id: DatId::from_str("0000"),
            joints,
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        }
    }

    fn approx(a: Vec3, b: Vec3, eps: f32) -> bool {
        (a - b).length() < eps
    }

    fn jref(index: usize) -> JointReference {
        JointReference {
            index,
            rotation: [0.0; 3],
            position_offset: [0.0; 3],
        }
    }

    #[test]
    fn find_head_neck_isolates_neck_and_face_hub() {
        let mut s = skel(vec![
            joint(None, [0.0; 3]),
            joint(Some(0), [0.0; 3]),
            joint(Some(1), [0.0; 3]),
            joint(Some(2), [0.0; 3]),
            joint(Some(3), [0.0; 3]),
            joint(Some(4), [0.0; 3]),
            joint(Some(4), [0.0; 3]),
            joint(Some(2), [0.0; 3]),
            joint(Some(7), [0.0; 3]),
            joint(Some(2), [0.0; 3]),
            joint(Some(9), [0.0; 3]),
        ]);

        s.references = (0..128)
            .map(|i| match i {
                126 => jref(10),
                127 => jref(8),
                _ => jref(0),
            })
            .collect();

        assert_eq!(find_head_neck(&s), Some((3, 4)));
        let mut sub = neck_subtree(&s, 3);
        sub.sort_unstable();
        assert_eq!(sub, vec![3, 4, 5, 6]);
    }

    #[test]
    fn find_head_neck_none_without_hand_references() {
        let s = skel(vec![joint(None, [0.0; 3]), joint(Some(0), [0.0; 3])]);
        assert_eq!(find_head_neck(&s), None);
    }

    #[test]
    fn find_head_neck_rejects_whole_body_subtree() {
        // root, hips(1), a long chain 2..8 under the hips, and hands 9/10 off
        // the hips: chest=1, neck=2, whose subtree is 7 of 11 joints (> half).
        let mut s = skel(vec![
            joint(None, [0.0; 3]),
            joint(Some(0), [0.0; 3]),
            joint(Some(1), [0.0; 3]),
            joint(Some(2), [0.0; 3]),
            joint(Some(3), [0.0; 3]),
            joint(Some(4), [0.0; 3]),
            joint(Some(5), [0.0; 3]),
            joint(Some(6), [0.0; 3]),
            joint(Some(7), [0.0; 3]),
            joint(Some(1), [0.0; 3]),
            joint(Some(1), [0.0; 3]),
        ]);
        s.references = (0..128)
            .map(|i| match i {
                126 => jref(9),
                127 => jref(10),
                _ => jref(0),
            })
            .collect();
        assert_eq!(find_head_neck(&s), None);
    }

    #[test]
    fn apply_head_look_rotates_subtree_about_neck_pivot() {
        let neck = 0usize;
        let mut pose = vec![
            Mat4::from_translation(Vec3::new(1.0, 0.0, 0.0)),
            Mat4::from_translation(Vec3::new(1.0, 0.0, 1.0)),
        ];
        apply_head_look(
            &mut pose,
            neck,
            &[0, 1],
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
        );
        let head_t = pose[1].w_axis.truncate();
        assert!(
            approx(head_t, Vec3::new(2.0, 0.0, 0.0), 1e-4),
            "got {head_t:?}"
        );

        assert!(approx(
            pose[0].w_axis.truncate(),
            Vec3::new(1.0, 0.0, 0.0),
            1e-4
        ));
    }

    #[test]
    fn bind_only_two_bone_chain_translation_adds() {
        let s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [5.0, 0.0, 0.0]),
            joint(Some(1), [2.0, 0.0, 0.0]),
        ]);
        let world = pose_world(&s, |_| None, RootTransform::identity(), &[]);

        let root_t = world[0].transform_point3(Vec3::ZERO);
        let child_t = world[1].transform_point3(Vec3::ZERO);
        let gc_t = world[2].transform_point3(Vec3::ZERO);
        assert!(approx(root_t, Vec3::new(0.0, 0.0, 0.0), 1e-4));
        assert!(approx(child_t, Vec3::new(5.0, 0.0, 0.0), 1e-4));
        assert!(approx(gc_t, Vec3::new(7.0, 0.0, 0.0), 1e-4));
    }

    #[test]
    fn to_mat4_equals_decomposed_srt() {
        let r = Quat::from_rotation_y(0.7);
        let t = Vec3::new(1.0, 2.0, 3.0);
        let s = Vec3::new(2.0, 3.0, 4.0);
        let jt = JointTransform::from_srt(s, r, t, PosePolicy::DIRECT_AFFINE);
        let m = jt.to_mat4();

        let expected = Mat4::from_scale_rotation_translation(s, r, t);
        assert!((m - expected).abs_diff_eq(Mat4::ZERO, 1e-6));

        assert!(approx(m.col(3).truncate(), t, 1e-6));
    }

    #[test]
    fn root_anim_rotation_propagates_to_child() {
        let s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [1.0, 0.0, 0.0]),
        ]);
        let yaw = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let anim = move |i: usize| {
            if i == 0 {
                Some(KeyFrameTransform {
                    rotation: [yaw.x, yaw.y, yaw.z, yaw.w],
                    translation: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                })
            } else {
                None
            }
        };
        let world = pose_world(&s, anim, RootTransform::identity(), &[]);
        let child_t = world[1].transform_point3(Vec3::ZERO);

        assert!(approx(child_t, Vec3::new(0.0, 0.0, -1.0), 1e-4));
    }

    /// A pose record's rotation is consumed as a unit quaternion, never as a scale. A blend stores retail's raw
    /// weighted sum (`merge_layer_rotation`, FFXiMain.dll retail-2026-09 RVA 0x33220, no normalisation), so mid-fade
    /// those four floats are short and that length would reach the joint chain as basis scale instead of rotation:
    /// measured on shipped Hume clips at 0.548 of settled size mid-crossfade, everything below the bone following.
    #[test]
    fn a_short_blended_rotation_rotates_without_scaling() {
        let s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [1.0, 0.0, 0.0]),
        ]);
        // A yaw-90 quaternion multiplied by 0.5 — the kind of short record a blend produces.
        let half = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * 0.5;
        let anim = move |i: usize| {
            (i == 0).then_some(KeyFrameTransform {
                rotation: [half.x, half.y, half.z, half.w],
                translation: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            })
        };
        let world = pose_world(&s, anim, RootTransform::identity(), &[]);

        for (joint, m) in world.iter().enumerate() {
            for axis in 0..3 {
                let len = m.col(axis).truncate().length();
                assert!(
                    (len - 1.0).abs() < 1e-4,
                    "joint {joint} basis vector {axis} has length {len}; a short quaternion scaled the bone (|q|^2 = {})",
                    half.length_squared(),
                );
            }
        }
        // The rotation itself still applies: yaw 90 takes +X to -Z.
        assert!(approx(
            world[1].transform_point3(Vec3::ZERO),
            Vec3::new(0.0, 0.0, -1.0),
            1e-4
        ));
    }

    #[test]
    fn authored_raw_rotation_survives_layer_merge_until_pose_consumption() {
        use ffxi_dat::skel_anim::SkeletonAnimation;
        let clip = SkeletonAnimation {
            id: DatId::from_str("raw0"),
            num_joints: 1,
            num_frames: 2,
            key_frame_duration: 1.0,
            channel_markers: Default::default(),
            key_frame_sets: std::collections::HashMap::from([(
                0,
                vec![
                    KeyFrameTransform::default(),
                    KeyFrameTransform {
                        rotation: [1.0, 0.0, 0.0, 0.0],
                        ..Default::default()
                    },
                ],
            )]),
        };
        let sampled = clip.get_joint_transform(0, 0.25).unwrap();
        assert_eq!(sampled.rotation, [0.25, 0.0, 0.0, 0.75]);
        let composed =
            crate::animation::merge_layer_rotation(sampled.rotation, [0.0, 1.0, 0.0, 0.0], 0.5);
        assert_eq!(composed, [0.125, 0.5, 0.0, 0.375]);
        let skeleton = skel(vec![joint(None, [0.0; 3]), joint(Some(0), [1.0, 0.0, 0.0])]);
        let world = pose_world(
            &skeleton,
            |i| {
                (i == 0).then_some(KeyFrameTransform {
                    rotation: composed,
                    ..sampled
                })
            },
            RootTransform::identity(),
            &[],
        );
        for matrix in &world {
            for axis in 0..3 {
                assert!((matrix.col(axis).truncate().length() - 1.0).abs() < 1e-5);
            }
        }
        assert!(approx(
            world[1].transform_point3(Vec3::ZERO),
            Vec3::new(-3.0 / 13.0, 4.0 / 13.0, -12.0 / 13.0),
            1e-5
        ));
    }

    #[test]
    fn nonfinite_sampled_rotations_use_normalized_native_bind_fallback() {
        let mut skeleton = skel(vec![joint(None, [0.0; 3]), joint(Some(0), [1.0, 0.0, 0.0])]);
        skeleton.joints[0].rotation = [0.0, 0.0, 0.5, 0.5];
        for rotation in [[f32::NAN, 0.0, 0.0, 1.0], [f32::INFINITY, 0.0, 0.0, 1.0]] {
            let mut world = Vec::new();
            PoseComposition {
                root: RootTransform::identity(),
                parent_overrides: &[],
                mount: None,
                policy: PosePolicy {
                    nonfinite_rotation: NonfiniteRotationPolicy::BindOrIdentity,
                    ..PosePolicy::DIRECT_AFFINE
                },
            }
            .pose_into(&mut world, &mut PoseScratch::default(), &skeleton, |i| {
                (i == 0).then_some(KeyFrameTransform {
                    rotation,
                    ..Default::default()
                })
            })
            .unwrap();
            assert!(world.iter().all(|matrix| matrix.is_finite()));
            assert!(approx(world[1].transform_point3(Vec3::ZERO), Vec3::Y, 1e-5));
        }
    }

    #[test]
    fn zero_sampled_rotation_consumes_as_identity_with_nonidentity_bind() {
        let mut skeleton = skel(vec![joint(None, [0.0; 3]), joint(Some(0), [1.0, 0.0, 0.0])]);
        skeleton.joints[0].rotation = [0.0, 0.0, 0.5, 0.5];
        let world = pose_world(
            &skeleton,
            |i| {
                (i == 0).then_some(KeyFrameTransform {
                    rotation: [0.0; 4],
                    ..Default::default()
                })
            },
            RootTransform::identity(),
            &[],
        );
        assert!(approx(world[1].transform_point3(Vec3::ZERO), Vec3::X, 1e-5));
    }

    #[test]
    fn final_pose_normalizes_after_sample_and_bind_composition() {
        let mut skeleton = skel(vec![joint(None, [0.0; 3]), joint(Some(0), [1.0, 0.0, 0.0])]);
        skeleton.joints[0].rotation = [0.0, 0.0, 0.5, 0.5];
        for keyed in [false, true] {
            let world = pose_world(
                &skeleton,
                |i| (keyed && i == 0).then_some(KeyFrameTransform::default()),
                RootTransform::identity(),
                &[],
            );
            assert!(approx(world[1].transform_point3(Vec3::ZERO), Vec3::Y, 1e-5));
            for matrix in world {
                for axis in 0..3 {
                    assert!((matrix.col(axis).truncate().length() - 1.0).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn final_rotations_match_recorded_original_outputs() {
        for case in super::rotation_cases::CASES {
            let consumed =
                consume_pose_rotation(case.sample, case.bind, NonfiniteRotationPolicy::Propagate)
                    .to_array();
            for (actual, expected) in consumed.into_iter().zip(case.consumed) {
                assert!((actual - expected).abs() <= 1e-5);
            }
            let mut skeleton = skel(vec![joint(None, [0.0; 3])]);
            skeleton.joints[0].rotation = case.bind;
            let world = pose_world(
                &skeleton,
                |_| {
                    Some(KeyFrameTransform {
                        rotation: case.sample,
                        ..Default::default()
                    })
                },
                RootTransform::identity(),
                &[],
            );
            for (actual, expected) in world[0].to_cols_array().into_iter().zip(case.matrix) {
                assert!((actual - expected).abs() <= 1e-5);
            }
        }
    }

    #[test]
    fn final_pose_keeps_small_finite_half_turns() {
        let skeleton = skel(vec![joint(None, [0.0; 3]), joint(Some(0), [1.0, 0.0, 0.0])]);
        for magnitude in [1e-30, 1e-8, 0.5, 1.0, 1e30] {
            let world = pose_world(
                &skeleton,
                |i| {
                    (i == 0).then_some(KeyFrameTransform {
                        rotation: [0.0, magnitude, 0.0, 0.0],
                        ..Default::default()
                    })
                },
                RootTransform::identity(),
                &[],
            );
            assert!(approx(
                world[1].transform_point3(Vec3::ZERO),
                -Vec3::X,
                1e-5
            ));
        }
    }

    #[test]
    fn finite_record_magnitudes_do_not_change_composed_direction() {
        let magnitudes = [f32::from_bits(1), 1e-30, 1e-8, 0.5, 1.0, 1e30, f32::MAX];
        for sample_magnitude in magnitudes {
            for bind_magnitude in magnitudes {
                let rotation = consume_pose_rotation(
                    [0.0, sample_magnitude, 0.0, 0.0],
                    [0.0, 0.0, bind_magnitude, bind_magnitude],
                    NonfiniteRotationPolicy::Propagate,
                );
                assert!(rotation.is_finite());
                assert!((rotation.length() - 1.0).abs() < 1e-5);
                assert!(approx(rotation * Vec3::X, Vec3::Y, 1e-5));
            }
        }
    }

    #[test]
    fn root_facing_rotates_child_about_y() {
        let s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [1.0, 0.0, 0.0]),
        ]);
        let root = RootTransform {
            facing_dir: std::f32::consts::FRAC_PI_2,
            tilt: Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        let world = pose_world(&s, |_| None, root, &[]);
        let child_t = world[1].transform_point3(Vec3::ZERO);

        assert!(approx(child_t, Vec3::new(0.0, 0.0, -1.0), 1e-4));
    }

    #[test]
    fn root_scale_scales_child_position() {
        let s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [2.0, 0.0, 0.0]),
        ]);
        let root = RootTransform {
            facing_dir: 0.0,
            tilt: Quat::IDENTITY,
            scale: Vec3::splat(3.0),
        };
        let world = pose_world(&s, |_| None, root, &[]);
        let child_t = world[1].transform_point3(Vec3::ZERO);
        assert!(approx(child_t, Vec3::new(6.0, 0.0, 0.0), 1e-4));
    }

    #[test]
    fn multi_pass_terminates_with_child_index_below_parent() {
        let s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(2), [5.0, 0.0, 0.0]),
            joint(Some(0), [3.0, 0.0, 0.0]),
        ]);
        let world = pose_world(&s, |_| None, RootTransform::identity(), &[]);
        let p2 = world[2].transform_point3(Vec3::ZERO);
        let c1 = world[1].transform_point3(Vec3::ZERO);
        assert!(approx(p2, Vec3::new(3.0, 0.0, 0.0), 1e-4));

        assert!(approx(c1 - p2, Vec3::new(5.0, 0.0, 0.0), 1e-4));
    }

    #[test]
    fn parent_override_copies_new_parent_position() {
        let s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [9.0, 0.0, 0.0]),
            joint(Some(0), [1.0, 0.0, 0.0]),
        ]);
        let world = pose_world(&s, |_| None, RootTransform::identity(), &[(2, 1)]);
        let hand = world[1].transform_point3(Vec3::ZERO);
        let handle = world[2].transform_point3(Vec3::ZERO);
        assert!(approx(hand, Vec3::new(9.0, 0.0, 0.0), 1e-4));

        assert!(approx(handle, hand, 1e-4));
    }

    #[test]
    fn a_rider_moves_as_a_whole_until_its_seat_point_rests_on_the_mount() {
        let mut s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [0.0, -1.0, 0.0]),
            joint(Some(1), [0.0, 0.0, 2.0]),
        ]);
        let root = RootTransform {
            scale: Vec3::splat(0.5),
            ..RootTransform::identity()
        };
        let mount = MountAttach {
            seat: Vec3::new(3.0, -4.0, 5.0),
            turn: 0.0,
        };
        let on_foot = pose_world_mounted(&s, |_| None, root, &[], None);
        assert_eq!(
            pose_world_mounted(&s, |_| None, root, &[], Some(mount)),
            on_foot,
            "a skeleton with no seat point stays in place"
        );

        let seat_point = ffxi_dat::skel::standard_position::RIDER_SEAT;
        s.references.resize(
            seat_point + 1,
            JointReference {
                index: 1,
                rotation: [0.0; 3],
                position_offset: [0.0, 0.25, 0.0],
            },
        );
        let mounted = pose_world_mounted(&s, |_| None, root, &[], Some(mount));
        let rested = standard_joint_world_position(&mounted, &s, seat_point).unwrap();
        assert!(approx(rested, mount.seat, 1e-4), "{rested}");
        let shift = mounted[0].w_axis - on_foot[0].w_axis;
        for (seated, standing) in mounted.iter().zip(&on_foot) {
            assert!((seated.w_axis - standing.w_axis - shift).length() < 1e-4);
            assert_eq!(seated.x_axis, standing.x_axis);
        }
    }

    #[test]
    fn no_mount_leaves_joint_2_using_bind() {
        let s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [0.0, 0.0, 0.0]),
            joint(Some(1), [4.0, 0.0, 0.0]),
        ]);
        let world = pose_world_mounted(&s, |_| None, RootTransform::identity(), &[], None);
        let j2 = world[2].transform_point3(Vec3::ZERO);
        assert!(approx(j2, Vec3::new(4.0, 0.0, 0.0), 1e-4));
    }

    #[test]
    fn pose_world_into_with_reused_scratch_matches_fresh() {
        let big = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [5.0, 0.0, 0.0]),
            joint(Some(1), [2.0, 0.0, 0.0]),
        ]);
        let small = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [1.0, 2.0, 3.0]),
        ]);

        let mut out = Vec::new();
        let mut scratch = PoseScratch::default();
        for s in [&big, &small, &big] {
            pose_world_into(
                &mut out,
                &mut scratch,
                s,
                |_| None,
                RootTransform::identity(),
                &[(1, 0)],
            )
            .unwrap();
            let fresh = pose_world(s, |_| None, RootTransform::identity(), &[(1, 0)]);
            assert_eq!(out, fresh, "reused scratch must not leak prior pose state");
        }
    }

    #[test]
    fn rotate270_axis_and_sign() {
        assert_eq!(
            rotate270(Vec3::new(1.0, 2.0, 3.0)),
            Vec3::new(-3.0, 2.0, 1.0)
        );
    }

    #[test]
    fn root_anim_vertical_translation_is_preserved() {
        let s = skel(vec![joint(None, [0.0, 0.0, 0.0])]);
        let anim = |i: usize| {
            (i == 0).then_some(KeyFrameTransform {
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [1.0, 5.0, 2.0],
                scale: [1.0, 1.0, 1.0],
            })
        };
        let world = pose_world(&s, anim, RootTransform::identity(), &[]);
        let root_t = world[0].transform_point3(Vec3::ZERO);
        assert!(
            approx(root_t, Vec3::new(-2.0, 5.0, 1.0), 1e-4),
            "root should retain every sampled translation component: {root_t}",
        );
    }

    #[test]
    fn non_root_anim_vertical_translation_preserved() {
        let s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [0.0, 0.0, 0.0]),
        ]);
        let anim = |i: usize| {
            (i == 1).then_some(KeyFrameTransform {
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [0.0, 5.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            })
        };
        let world = pose_world(&s, anim, RootTransform::identity(), &[]);
        let child_t = world[1].transform_point3(Vec3::ZERO);
        assert!(
            approx(child_t, Vec3::new(0.0, 5.0, 0.0), 1e-4),
            "child = {child_t}"
        );
    }

    #[test]
    fn nameplate_locator_uses_static_translation_without_bone_pose_or_facing() {
        use ffxi_dat::skel::standard_position::ABOVE_HEAD;
        let mut skeleton = skel(vec![joint(None, [30.0, -40.0, 50.0])]);
        skeleton.references.resize(
            ABOVE_HEAD + 1,
            JointReference {
                index: 0,
                rotation: [0.0; 3],
                position_offset: [1.0, -4.0, 5.0],
            },
        );
        let expected = Vec3::new(2.0, -12.0, 20.0);
        let scale = Vec3::new(2.0, 3.0, 4.0);
        for facing_dir in [0.0, 1.0, 2.0] {
            let world = pose_world(
                &skeleton,
                |_| {
                    Some(KeyFrameTransform {
                        rotation: [0.0, 0.0, 0.0, 1.0],
                        translation: [100.0, 200.0, 300.0],
                        scale: [2.0, 2.0, 2.0],
                    })
                },
                RootTransform {
                    facing_dir,
                    scale,
                    ..RootTransform::identity()
                },
                &[],
            );
            assert_ne!(
                standard_joint_world_position(&world, &skeleton, ABOVE_HEAD),
                Some(expected)
            );
            assert_eq!(nameplate_locator_offset(&skeleton, scale), Some(expected));
        }
        skeleton.references[ABOVE_HEAD].index = usize::MAX;
        assert_eq!(nameplate_locator_offset(&skeleton, scale), Some(expected));
    }

    #[test]
    fn nameplate_joint_offset_is_the_bind_position_of_the_joint() {
        let s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [0.0, -1.0, 0.5]),
            joint(Some(1), [0.25, -0.5, 0.0]),
        ]);
        let p = nameplate_joint_offset(&s, 2, Vec3::ONE).unwrap();
        assert!(approx(p, Vec3::new(0.25, -1.5, 0.5), 1e-4));
        let p = nameplate_joint_offset(&s, 2, Vec3::splat(2.0)).unwrap();
        assert!(approx(p, Vec3::new(0.5, -3.0, 1.0), 1e-4));
        assert_eq!(nameplate_joint_offset(&s, 3, Vec3::ONE), None);
    }

    #[test]
    fn nameplate_locator_missing_or_nonfinite_is_unavailable() {
        use ffxi_dat::skel::standard_position::ABOVE_HEAD;
        let mut skeleton = skel(vec![]);
        assert_eq!(nameplate_locator_offset(&skeleton, Vec3::ONE), None);
        skeleton.references.resize(
            ABOVE_HEAD + 1,
            JointReference {
                index: 0,
                rotation: [0.0; 3],
                position_offset: [0.0, f32::NAN, 0.0],
            },
        );
        assert_eq!(nameplate_locator_offset(&skeleton, Vec3::ONE), None);
    }

    #[test]
    fn standard_joint_world_position_applies_offset() {
        let mut s = skel(vec![
            joint(None, [0.0, 0.0, 0.0]),
            joint(Some(0), [10.0, 0.0, 0.0]),
        ]);

        s.references.push(JointReference {
            index: 1,
            rotation: [0.0, 0.0, 0.0],
            position_offset: [0.0, 1.0, 0.0],
        });
        let world = pose_world(&s, |_| None, RootTransform::identity(), &[]);
        let p = standard_joint_world_position(&world, &s, 0).unwrap();
        assert!(approx(p, Vec3::new(10.0, 1.0, 0.0), 1e-4));

        assert!(standard_joint_world_position(&world, &s, 5).is_none());
    }

    const RING_HEIGHT: f32 = -1.1;
    const REFERENCE_TABLE_LEN: usize = 128;
    const ABOVE_HEAD_HEIGHT: f32 = -1.81;

    /// Posed positions, not raw offsets, so the fixture root stays unrotated: transcribed from
    /// the retail HumeM skeleton (ROM/27/82.DAT directory `hm_s`, skeleton `hum_`); references
    /// 13..20 sit on joint 0 around a torso-sized, front/back-asymmetric ellipse at
    /// `RING_HEIGHT`, 49..53 carry a zero offset. The real-DAT test
    /// `real_dat_retail_skeleton_resolves_the_nearest_joint_selector_onto_its_ring` holds this
    /// table to the install.
    const RETAIL_RING_POSITIONS: [[f32; 3]; 8] = [
        [0.24, RING_HEIGHT, 0.0],
        [0.2, RING_HEIGHT, -0.2],
        [0.0, RING_HEIGHT, -0.32],
        [-0.14, RING_HEIGHT, -0.14],
        [-0.17, RING_HEIGHT, 0.0],
        [-0.14, RING_HEIGHT, 0.14],
        [0.0, RING_HEIGHT, 0.32],
        [0.2, RING_HEIGHT, 0.2],
    ];

    fn ringed_skel() -> Skeleton {
        let mut s = skel(vec![joint(None, [0.0, 0.0, 0.0])]);
        s.references = (0..REFERENCE_TABLE_LEN).map(jref_at_root).collect();
        s.references[ffxi_dat::skel::standard_position::ABOVE_HEAD].position_offset =
            [0.0, ABOVE_HEAD_HEIGHT, 0.0];
        for (offset, reference) in RETAIL_RING_POSITIONS.iter().zip(RING_JOINT_REFERENCES) {
            s.references[reference].position_offset = *offset;
        }
        s
    }

    fn jref_at_root(_: usize) -> JointReference {
        JointReference {
            index: 0,
            rotation: [0.0; 3],
            position_offset: [0.0; 3],
        }
    }

    const OTHER_ACTOR_REACH: f32 = 20.0;

    fn ring_positions(world: &[Mat4], s: &Skeleton) -> Vec<Vec3> {
        RING_JOINT_REFERENCES
            .map(|r| standard_joint_world_position(world, s, r).unwrap())
            .collect()
    }

    /// Nearest-of-eight as a projection rather than a distance: with the other actor at R*dir,
    /// |p - R*dir|^2 = |p|^2 - 2R(p.dir) + R^2, so for R far outside the ring the nearest
    /// point is the one reaching furthest along `dir`.
    fn most_forward_ring_point(world: &[Mat4], s: &Skeleton, dir: Vec3) -> Vec3 {
        ring_positions(world, s)
            .into_iter()
            .max_by(|a, b| a.dot(dir).total_cmp(&b.dot(dir)))
            .unwrap()
    }

    /// The eight authored ring directions plus off-axis ones, so the selector is exercised
    /// where the answer is not simply the ring point it points at.
    fn other_actor_bearings() -> Vec<Vec3> {
        (0..16)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 16.0;
                Vec3::new(a.cos(), 0.0, a.sin())
            })
            .collect()
    }

    fn assert_selector_tracks_the_other_actor(world: &[Mat4], s: &Skeleton) {
        for dir in other_actor_bearings() {
            let expected = most_forward_ring_point(world, s, dir);
            assert!(
                expected.dot(dir) > 0.0,
                "the struck side must face the other actor: {dir:?} -> {expected:?}"
            );
            for reference in NEAREST_JOINT_REFERENCES {
                assert_eq!(
                    attach_joint_position(
                        world,
                        s,
                        reference,
                        Some(dir * OTHER_ACTOR_REACH),
                        Affine3A::IDENTITY
                    ),
                    Some(expected),
                    "reference {reference} toward {dir:?}"
                );
            }
        }
    }

    #[test]
    fn nearest_joint_reference_picks_the_ring_point_facing_the_other_actor() {
        let s = ringed_skel();
        let world = pose_world(&s, |_| None, RootTransform::identity(), &[]);
        assert_selector_tracks_the_other_actor(&world, &s);
    }

    #[test]
    fn nearest_joint_reference_without_a_second_actor_falls_back_to_the_root() {
        let s = ringed_skel();
        let world = pose_world(&s, |_| None, RootTransform::identity(), &[]);
        for reference in NEAREST_JOINT_REFERENCES {
            assert_eq!(
                attach_joint_position(&world, &s, reference, None, Affine3A::IDENTITY),
                Some(Vec3::ZERO),
                "reference {reference}"
            );
        }
    }

    #[test]
    fn ordinary_joint_references_ignore_the_nearest_selector() {
        use ffxi_dat::skel::standard_position::ABOVE_HEAD;
        let s = ringed_skel();
        let world = pose_world(&s, |_| None, RootTransform::identity(), &[]);
        let toward = Vec3::new(0.0, 0.0, OTHER_ACTOR_REACH);
        assert_eq!(
            attach_joint_position(&world, &s, ABOVE_HEAD, Some(toward), Affine3A::IDENTITY),
            Some(Vec3::new(0.0, ABOVE_HEAD_HEIGHT, 0.0))
        );
    }

    #[test]
    fn attach_joint_ring_turns_with_the_actor() {
        let s = ringed_skel();
        for facing_dir in [0.0, 0.5, 1.0, 2.0, 3.0] {
            let world = pose_world(
                &s,
                |_| None,
                RootTransform {
                    facing_dir,
                    ..RootTransform::identity()
                },
                &[],
            );
            assert_selector_tracks_the_other_actor(&world, &s);
        }
    }

    const LEFT_RING: usize = 16;
    const RIGHT_RING: usize = 18;
    const MIRRORED_SIDE: f32 = 0.3;
    const MIRRORED_BACK: f32 = 0.4;
    const FAR_RING: [f32; 3] = [10.0, 0.0, 0.0];

    /// Every ring point far away except references 16 and 18, mirrored across x at `height`.
    fn mirrored_pair_skel(height: f32) -> Skeleton {
        let mut s = ringed_skel();
        for reference in RING_JOINT_REFERENCES {
            s.references[reference].position_offset = FAR_RING;
        }
        s.references[LEFT_RING].position_offset = [-MIRRORED_SIDE, height, MIRRORED_BACK];
        s.references[RIGHT_RING].position_offset = [MIRRORED_SIDE, height, MIRRORED_BACK];
        s
    }

    fn nearest_in(s: &Skeleton, root: Affine3A, toward: Vec3) -> Option<usize> {
        let world = pose_world(s, |_| None, RootTransform::identity(), &[]);
        nearest_ring_reference(&world, s, root, toward)
    }

    #[test]
    fn an_equal_distance_goes_to_the_later_point_only_when_the_kept_best_rounded_up() {
        // sqrt(0.3^2 + h^2 + 0.4^2) rounds up to f32 for h = 0.7 and down for h = 0.5.
        for (height, expected) in [(-0.7, RIGHT_RING), (-0.5, LEFT_RING)] {
            let s = mirrored_pair_skel(height);
            assert_eq!(
                nearest_in(&s, Affine3A::IDENTITY, Vec3::ZERO),
                Some(expected),
                "height {height}"
            );
        }
    }

    #[test]
    fn a_source_off_the_axis_takes_the_point_on_its_side() {
        for height in [-0.7, -0.5] {
            let s = mirrored_pair_skel(height);
            for (side, expected) in [(-0.05, LEFT_RING), (0.05, RIGHT_RING)] {
                assert_eq!(
                    nearest_in(&s, Affine3A::IDENTITY, Vec3::new(side, 0.0, 0.0)),
                    Some(expected),
                    "height {height} side {side}"
                );
            }
        }
    }

    #[test]
    fn a_rotated_actor_is_measured_in_world_space() {
        let s = mirrored_pair_skel(-0.7);
        let root = Affine3A::from_translation(Vec3::new(-176.5, 30.0, -311.7))
            * Affine3A::from_rotation_y(std::f32::consts::FRAC_PI_2);
        for (reference, side) in [(LEFT_RING, -1.0), (RIGHT_RING, 1.0)] {
            let toward = root.transform_point3(Vec3::new(2.0 * side, 0.0, MIRRORED_BACK));
            assert_eq!(nearest_in(&s, root, toward), Some(reference));
        }
    }

    /// The retail HumeM skeleton (ROM/27/82.DAT directory `hm_s`, skeleton `hum_`; the same
    /// skeleton kuluu-render's `melee_hit_chain_flattens_to_target_attached_sparks` walks): posed,
    /// it puts the j1=49 attach (the ROM/0/0.DAT hit sparks g010/g011/g013) on the ring point
    /// nearest the attacker, not the actor root that reference 49's own table entry resolves to.

    #[test]
    fn real_dat_retail_skeleton_resolves_the_nearest_joint_selector_onto_its_ring() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(ffxi_dat::file_ids::HUME_M_SKELETON_FILE) else {
            eprintln!("SKIP: skeleton file unresolvable");
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            eprintln!("SKIP: skeleton file unreadable");
            return;
        };
        let dir = ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes);
        let Some(s) = dir.collect_skeletons().into_iter().next() else {
            eprintln!("SKIP: no skeleton chunk");
            return;
        };
        let world = pose_world(&s, |_| None, RootTransform::identity(), &[]);

        for reference in NEAREST_JOINT_REFERENCES {
            assert_eq!(
                standard_joint_world_position(&world, &s, reference),
                Some(Vec3::ZERO),
                "retail reference {reference} is a selector, not a placed point"
            );
        }
        for (ring, pos) in RING_JOINT_REFERENCES.zip(ring_positions(&world, &s)) {
            assert!(
                pos.length() > 0.0,
                "retail ring reference {ring} is unplaced"
            );
        }
        let fixture = ringed_skel();
        let fixture_world = pose_world(&fixture, |_| None, RootTransform::identity(), &[]);
        for (retail, transcribed) in ring_positions(&world, &s)
            .into_iter()
            .zip(ring_positions(&fixture_world, &fixture))
        {
            assert!(
                approx(retail, transcribed, 1e-4),
                "the fixture above must stay a transcription of the retail ring: {retail:?} vs {transcribed:?}"
            );
        }

        assert_selector_tracks_the_other_actor(&world, &s);
    }

    /// A joint no live clip keys composes from its own bind data, not from whatever motion happened to
    /// write it last: retail's reset pass clears every pose-scratch record before sampling (`FFXiMain.dll
    /// retail-2026-09` RVA 0x1A463..0x1A4B5), so a finished clip cannot leave its rotation in the skeleton.
    /// Inheriting it instead is what pinned an upper body to one old battle pose forever.
    #[test]
    fn an_unkeyed_joint_composes_from_bind_not_from_history() {
        use crate::animation::{BonePoseScratch, LoopParams, SkeletonAnimationCoordinator};
        use ffxi_dat::skel_anim::{KeyFrameTransform, SkeletonAnimation};

        // A rig whose weapon joint (1) binds far from anywhere a clip puts it, so a bind-pose snap
        // shows up as a world-matrix jump. Joint 0 is keyed identically by both clips, which makes
        // any change in the weapon's world matrix come from its own local transform alone.
        let skel = skel(vec![
            joint(None, [0.0; 3]),
            joint(Some(0), [9.5, -9.5, 9.5]),
        ]);
        let keyed = |x: f32| KeyFrameTransform {
            rotation: IDENTITY_QUAT,
            translation: [x, 0.0, 0.0],
            scale: [1.0; 3],
        };
        let clip = |id: &str, joints: &[u32]| SkeletonAnimation {
            id: DatId::from_str(id),
            num_joints: skel.joints.len(),
            num_frames: 3,
            key_frame_duration: 1.0,
            channel_markers: Default::default(),
            key_frame_sets: joints.iter().map(|j| (*j, vec![keyed(4.0); 3])).collect(),
        };
        let once = || LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: false,
        };

        let mut coord = SkeletonAnimationCoordinator::new();
        let mut scratch = BonePoseScratch::new();

        // The battle clip keys both joints: the weapon joint lands at its authored hand offset.
        coord.register_animation(clip("wpaa", &[0, 1]), once(), None, |_| true);
        coord.sample_pose(skel.joints.len(), &mut scratch);
        let before = pose_world(
            &skel,
            |joint| scratch.get(joint),
            RootTransform::identity(),
            &[],
        );

        // The next clip is sparse and keys only joint 0.
        coord.clear();
        coord.register_animation(clip("wpab", &[0]), once(), None, |_| true);
        coord.sample_pose(skel.joints.len(), &mut scratch);
        assert!(
            scratch.get(1).is_none(),
            "joint 1 kept a record no live layer keyed"
        );
        let after = pose_world(
            &skel,
            |joint| scratch.get(joint),
            RootTransform::identity(),
            &[],
        );

        // Teeth: `after` must match the same rig posed with joint 1 never keyed at all, and must differ
        // from what the finished clip left behind.
        let mut coord2 = SkeletonAnimationCoordinator::new();
        coord2.register_animation(clip("wpab", &[0]), once(), None, |_| true);
        let from_bind = pose_world(
            &skel,
            |joint| coord2.get_joint_transform(joint),
            RootTransform::identity(),
            &[],
        );
        assert_eq!(
            after[1], from_bind[1],
            "an unkeyed joint must compose exactly as one that was never keyed"
        );
        assert_ne!(
            after[1], before[1],
            "the finished clip's rotation is still in the skeleton"
        );
    }
}

#[cfg(test)]
mod policy_tests;

#[cfg(test)]
mod graph_tests;
