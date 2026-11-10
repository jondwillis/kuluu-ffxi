use super::*;
use ffxi_dat::{datid::DatId, skel::Joint};

fn rig(parents: &[Option<usize>]) -> Skeleton {
    Skeleton {
        id: DatId::from_str("test"),
        joints: parents
            .iter()
            .map(|&parent| Joint {
                parent,
                rotation: Quat::IDENTITY.to_array(),
                translation: [1.0, 2.0, 3.0],
            })
            .collect(),
        references: Vec::new(),
        bounding_boxes: Vec::new(),
        look_at_limits: Vec::new(),
    }
}

#[test]
fn invalid_effective_graph_has_typed_outcome_and_no_old_or_partial_matrices() {
    let cases = [
        (
            rig(&[None, Some(7)]),
            vec![],
            PoseGraphError::ParentOutOfRange {
                child: 1,
                parent: 7,
                joints: 2,
            },
        ),
        (
            rig(&[None, Some(1)]),
            vec![],
            PoseGraphError::UnresolvedCycle { joint: 1 },
        ),
        (
            rig(&[None, Some(2), Some(1)]),
            vec![],
            PoseGraphError::UnresolvedCycle { joint: 1 },
        ),
        (
            rig(&[None, Some(0)]),
            vec![(1, 8)],
            PoseGraphError::ParentOutOfRange {
                child: 1,
                parent: 8,
                joints: 2,
            },
        ),
        (
            rig(&[None, Some(0)]),
            vec![(4, 0)],
            PoseGraphError::OverrideChildOutOfRange {
                child: 4,
                joints: 2,
            },
        ),
        (
            rig(&[None, Some(0)]),
            vec![(0, 1)],
            PoseGraphError::UnresolvedCycle { joint: 0 },
        ),
    ];
    let mut scratch = PoseScratch::default();
    let mut out = vec![Mat4::from_translation(Vec3::splat(999.0)); 20];
    for policy in [PosePolicy::ACTOR_BASELINE, PosePolicy::DIRECT_AFFINE] {
        for (skeleton, overrides, expected) in &cases {
            let outcome = PoseComposition {
                root: RootTransform::identity(),
                parent_overrides: overrides,
                mount: None,
                policy,
            }
            .pose_into(&mut out, &mut scratch, skeleton, |_| None);
            assert_eq!(outcome, Err(*expected));
            assert_eq!(scratch.last_error(), Some(*expected));
            assert!(out.is_empty(), "invalid composition published matrices");
        }
    }
}

#[test]
fn graph_failure_recovers_with_reused_storage_and_effective_override_precedence() {
    let valid = rig(&[None, Some(2), Some(0)]);
    let invalid = rig(&[None, Some(1), Some(0)]);
    let mut scratch = PoseScratch::default();
    let mut out = Vec::new();
    pose_world_into(
        &mut out,
        &mut scratch,
        &valid,
        |_| None,
        RootTransform::identity(),
        &[],
    )
    .unwrap();
    let expected = out.clone();
    let capacities = (
        out.capacity(),
        scratch.jt.capacity(),
        scratch.override_parent.capacity(),
    );
    assert!(pose_world_into(
        &mut out,
        &mut scratch,
        &invalid,
        |_| None,
        RootTransform::identity(),
        &[]
    )
    .is_err());
    pose_world_into(
        &mut out,
        &mut scratch,
        &valid,
        |_| None,
        RootTransform::identity(),
        &[],
    )
    .unwrap();
    assert_eq!(out, expected);
    assert_eq!(scratch.last_error(), None);
    assert_eq!(
        capacities,
        (
            out.capacity(),
            scratch.jt.capacity(),
            scratch.override_parent.capacity()
        )
    );
    pose_world_into(
        &mut out,
        &mut scratch,
        &invalid,
        |_| None,
        RootTransform::identity(),
        &[(1, 99), (1, 0)],
    )
    .unwrap();
    let empty = rig(&[]);
    pose_world_into(
        &mut out,
        &mut scratch,
        &empty,
        |_| None,
        RootTransform::identity(),
        &[],
    )
    .unwrap();
    assert!(out.is_empty());
    assert_eq!(scratch.last_error(), None);
}
