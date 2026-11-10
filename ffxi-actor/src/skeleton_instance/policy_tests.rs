use super::*;
use ffxi_dat::datid::DatId;
use ffxi_dat::skel::Joint;

fn rig() -> Skeleton {
    Skeleton {
        id: DatId::from_str("test"),
        joints: (0usize..3)
            .map(|i| Joint {
                parent: (i > 0).then_some(i.saturating_sub(1)),
                rotation: Quat::IDENTITY.to_array(),
                translation: [0.0; 3],
            })
            .collect(),
        references: Vec::new(),
        bounding_boxes: Vec::new(),
        look_at_limits: Vec::new(),
    }
}

#[test]
fn sampled_root_y_reaches_the_hierarchy() {
    let skeleton = rig();
    let records = [KeyFrameTransform {
        translation: [1.0, 5.0, 2.0],
        ..Default::default()
    }; 3];
    let pose = pose_world(
        &skeleton,
        |i| Some(records[i]),
        RootTransform::identity(),
        &[],
    );
    assert!(pose[0]
        .w_axis
        .truncate()
        .abs_diff_eq(Vec3::new(-2.0, 5.0, 1.0), 1e-5));
}

#[test]
fn actor_dispatch_scales_the_completed_world_basis() {
    let skeleton = rig();
    let records = [
        KeyFrameTransform::default(),
        KeyFrameTransform {
            scale: [2.0, 3.0, 4.0],
            ..Default::default()
        },
        KeyFrameTransform {
            rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2).to_array(),
            ..Default::default()
        },
    ];
    let mut pose = Vec::new();
    PoseComposition {
        root: RootTransform::identity(),
        parent_overrides: &[],
        mount: None,
        policy: PosePolicy::ACTOR_BASELINE,
    }
    .pose_into(&mut pose, &mut PoseScratch::default(), &skeleton, |i| {
        Some(records[i])
    })
    .unwrap();
    assert!(
        pose[2]
            .x_axis
            .truncate()
            .abs_diff_eq(Vec3::new(0.0, 2.0, 0.0), 1e-5),
        "{:?}",
        pose[2]
    );
}

fn compose(
    skeleton: &Skeleton,
    records: &[KeyFrameTransform],
    root: RootTransform,
    policy: PosePolicy,
    overrides: &[(usize, usize)],
    mount: Option<MountAttach>,
) -> Vec<Mat4> {
    let mut out = Vec::new();
    PoseComposition {
        root,
        parent_overrides: overrides,
        mount,
        policy,
    }
    .pose_into(&mut out, &mut PoseScratch::default(), skeleton, |i| {
        records.get(i).copied()
    })
    .unwrap();
    out
}

#[test]
fn vertical_lock_is_explicit_and_keeps_bind_offsets() {
    let mut skeleton = rig();
    skeleton.joints[0].translation = [0.5, 2.0, 1.0];
    let records = [KeyFrameTransform {
        translation: [1.0, 5.0, 2.0],
        ..Default::default()
    }; 3];
    for hierarchy in [
        HierarchyComposition::ActorDispatch,
        HierarchyComposition::DirectAffine,
    ] {
        let preserved = compose(
            &skeleton,
            &records,
            RootTransform::identity(),
            PosePolicy {
                hierarchy,
                vertical_root: VerticalRootMotion::Preserve,
            },
            &[],
            None,
        );
        let locked = compose(
            &skeleton,
            &records,
            RootTransform::identity(),
            PosePolicy {
                hierarchy,
                vertical_root: VerticalRootMotion::Lock,
            },
            &[],
            None,
        );
        assert!(preserved[0]
            .w_axis
            .truncate()
            .abs_diff_eq(Vec3::new(-3.0, 7.0, 1.5), 1e-5));
        assert!(locked[0]
            .w_axis
            .truncate()
            .abs_diff_eq(Vec3::new(-3.0, 2.0, 1.5), 1e-5));
        for (a, b) in preserved.iter().zip(&locked) {
            assert!((a.w_axis.y - b.w_axis.y - 5.0).abs() < 1e-5);
        }
    }
}

#[test]
fn external_root_scale_precedes_sampled_root_rotation() {
    let mut skeleton = rig();
    skeleton.joints[0].translation = [0.25, 1.0, 0.5];
    let records = [KeyFrameTransform {
        rotation: Quat::from_rotation_z(0.7).to_array(),
        translation: [0.2, 0.3, 0.4],
        ..Default::default()
    }; 3];
    let root = RootTransform {
        facing_dir: 0.4,
        skew: 0.2,
        slope_oriented: true,
        scale: Vec3::new(2.0, 3.0, 4.0),
    };
    let external = Mat4::from_scale_rotation_translation(
        root.scale,
        Quat::from_rotation_y(0.4) * Quat::from_rotation_z(0.2),
        Vec3::ZERO,
    );
    let local = Mat4::from_rotation_translation(
        Quat::from_array(records[0].rotation),
        Vec3::new(-0.9, 1.3, 0.45),
    );
    for policy in [PosePolicy::ACTOR_BASELINE, PosePolicy::DIRECT_AFFINE] {
        let actual = compose(&skeleton, &records, root, policy, &[], None);
        assert!(actual[0].abs_diff_eq(external * local, 1e-5));
    }
}

#[test]
fn scratch_reuse_never_retains_scale_or_root_policy() {
    let skeleton = rig();
    let records = [KeyFrameTransform {
        translation: [0.0, 1.0, 0.0],
        scale: [-2.0, 0.0, 3.0],
        ..Default::default()
    }; 3];
    let mut scratch = PoseScratch::default();
    let mut out = Vec::new();
    for policy in [
        PosePolicy::ACTOR_BASELINE,
        PosePolicy::DIRECT_AFFINE,
        PosePolicy {
            hierarchy: HierarchyComposition::ActorDispatch,
            vertical_root: VerticalRootMotion::Lock,
        },
        PosePolicy::ACTOR_BASELINE,
    ] {
        PoseComposition {
            root: RootTransform::identity(),
            parent_overrides: &[],
            mount: None,
            policy,
        }
        .pose_into(&mut out, &mut scratch, &skeleton, |i| Some(records[i]))
        .unwrap();
        assert_eq!(
            out,
            compose(
                &skeleton,
                &records,
                RootTransform::identity(),
                policy,
                &[],
                None
            )
        );
    }
    let empty = Skeleton {
        joints: Vec::new(),
        ..skeleton
    };
    PoseComposition {
        root: RootTransform::identity(),
        parent_overrides: &[],
        mount: None,
        policy: PosePolicy::ACTOR_BASELINE,
    }
    .pose_into(&mut out, &mut scratch, &empty, |_| None)
    .unwrap();
    assert!(out.is_empty());
}

#[test]
fn native_mount_and_override_boundaries_reset_cumulative_scale() {
    let skeleton = rig();
    let records = [KeyFrameTransform {
        scale: [2.0, 3.0, 4.0],
        translation: [0.0, 1.0, 0.0],
        ..Default::default()
    }; 3];
    for policy in [PosePolicy::ACTOR_BASELINE, PosePolicy::DIRECT_AFFINE] {
        let overridden = compose(
            &skeleton,
            &records,
            RootTransform::identity(),
            policy,
            &[(2, 1)],
            None,
        );
        assert_eq!(overridden[2].w_axis, overridden[1].w_axis);
        assert!((overridden[2].x_axis.length() - 2.0).abs() < 1e-5);
        let mounted = compose(
            &skeleton,
            &records,
            RootTransform::identity(),
            policy,
            &[],
            Some(MountAttach {
                mount_joint_world: Vec3::new(3.0, 4.0, 5.0),
                facing_dir: std::f32::consts::FRAC_PI_2,
                rider_rotation: 0.0,
            }),
        );
        assert!(mounted[2]
            .w_axis
            .truncate()
            .abs_diff_eq(Vec3::new(3.0, 4.0, 5.0), 1e-5));
        assert!((mounted[2].x_axis.length() - 1.0).abs() < 1e-5);
    }
}
