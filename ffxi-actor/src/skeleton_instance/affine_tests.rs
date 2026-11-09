use super::*;
use ffxi_dat::datid::DatId;
use ffxi_dat::skel::Joint;

fn rig(parents: &[Option<usize>]) -> Skeleton {
    Skeleton {
        id: DatId::from_str("test"),
        joints: parents
            .iter()
            .enumerate()
            .map(|(index, &parent)| Joint {
                parent,
                rotation: Quat::IDENTITY.to_array(),
                translation: if index == 0 {
                    [0.0; 3]
                } else {
                    [0.2 * index as f32, 0.3, -0.1]
                },
            })
            .collect(),
        references: Vec::new(),
        bounding_boxes: Vec::new(),
        look_at_limits: Vec::new(),
    }
}

fn record(rotation: Quat, scale: Vec3) -> KeyFrameTransform {
    KeyFrameTransform {
        rotation: rotation.to_array(),
        scale: scale.to_array(),
        ..Default::default()
    }
}

fn local(skeleton: &Skeleton, records: &[KeyFrameTransform], index: usize) -> Mat4 {
    let bind = &skeleton.joints[index];
    let record = records[index];
    let rotation =
        (Quat::from_array(record.rotation) * Quat::from_array(bind.rotation)).normalize();
    let translation = Vec3::from_array(bind.translation) + Vec3::from_array(record.translation);
    Mat4::from_scale_rotation_translation(
        if index == 0 {
            Vec3::ONE
        } else {
            Vec3::from_array(record.scale)
        },
        rotation,
        if index == 0 {
            rotate270(translation)
        } else {
            translation
        },
    )
}

#[test]
fn recorded_rotated_children_preserve_nonuniform_parent_basis() {
    let mut skeleton = rig(&[None, Some(0), Some(1)]);
    skeleton.joints[1].translation = [1.0, 0.0, 0.0];
    skeleton.joints[2].translation = [0.0, 2.0, 0.0];
    for case in ORIGINAL {
        let records = [
            KeyFrameTransform::default(),
            record(Quat::IDENTITY, Vec3::new(2.0, 3.0, 4.0)),
            record(Quat::from_array(case.rotation), Vec3::ONE),
        ];
        let world = pose_world(
            &skeleton,
            |index| Some(records[index]),
            RootTransform::identity(),
            &[],
        );
        for (actual, expected) in world.into_iter().zip(case.matrices) {
            assert!(
                actual.abs_diff_eq(Mat4::from_cols_array(&expected), 1e-5),
                "{actual:?} != {expected:?}"
            );
        }
    }
}

#[test]
fn full_affine_products_match_independent_hierarchy_expectations() {
    let scales = [
        Vec3::ONE,
        Vec3::splat(2.0),
        Vec3::new(2.0, 3.0, 4.0),
        Vec3::ZERO,
        Vec3::new(0.0, 2.0, 3.0),
        Vec3::new(-2.0, 3.0, 4.0),
    ];
    for parents in [
        [None, Some(0), Some(1), Some(2)],
        [None, Some(0), Some(1), Some(1)],
    ] {
        let skeleton = rig(&parents);
        for scale in scales {
            for root in [0.0, 0.6] {
                for parent in [0.0, 0.4] {
                    for child in [0.0, 0.65, std::f32::consts::FRAC_PI_2] {
                        let records = [
                            record(Quat::from_rotation_y(root), Vec3::ONE),
                            record(Quat::from_rotation_x(parent), scale),
                            record(Quat::from_rotation_z(child), Vec3::ONE),
                            record(Quat::from_rotation_y(0.7), Vec3::new(1.1, 0.8, 1.2)),
                        ];
                        let world = pose_world(
                            &skeleton,
                            |index| Some(records[index]),
                            RootTransform::identity(),
                            &[],
                        );
                        let mut expected = [Mat4::IDENTITY; 4];
                        for index in 0..4 {
                            expected[index] = parents[index]
                                .map_or(local(&skeleton, &records, index), |parent| {
                                    expected[parent] * local(&skeleton, &records, index)
                                });
                            assert!(world[index].is_finite());
                            assert!(
                                world[index].abs_diff_eq(expected[index], 1e-5),
                                "scale {scale:?}, bone {index}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn parent_override_keeps_native_rotation_only_policy_with_affine_parent() {
    let skeleton = rig(&[None, Some(0), Some(1), Some(0), Some(3)]);
    for parent_scale in [Vec3::new(2.0, 3.0, 4.0), Vec3::ZERO] {
        let root = Quat::from_rotation_y(0.3);
        let parent = Quat::from_rotation_x(0.4);
        let child = Quat::from_rotation_z(0.65);
        let scale = Vec3::new(0.5, 1.2, 0.8);
        let records = [
            record(root, Vec3::ONE),
            record(parent, parent_scale),
            record(child, Vec3::ONE),
            record(Quat::from_rotation_x(1.3), scale),
            record(child, Vec3::ONE),
        ];
        let world = pose_world(
            &skeleton,
            |index| Some(records[index]),
            RootTransform::identity(),
            &[(3, 2)],
        );
        let inherited = local(&skeleton, &records, 0)
            * local(&skeleton, &records, 1)
            * local(&skeleton, &records, 2);
        let expected = Mat4::from_scale_rotation_translation(
            scale,
            root * parent * child,
            inherited.w_axis.truncate(),
        );
        assert!(world[2].abs_diff_eq(inherited, 1e-5));
        assert!(world[3].abs_diff_eq(expected, 1e-5));
        assert!(world[4].abs_diff_eq(expected * local(&skeleton, &records, 4), 1e-5));
    }
}

#[test]
fn mount_boundary_restarts_affine_composition_at_the_rider_hip() {
    let skeleton = rig(&[None, Some(0), Some(1), Some(2), Some(3)]);
    let records = [
        KeyFrameTransform::default(),
        record(Quat::from_rotation_x(0.3), Vec3::new(2.0, 3.0, 4.0)),
        record(Quat::from_rotation_y(1.0), Vec3::splat(9.0)),
        record(Quat::from_rotation_z(0.65), Vec3::new(2.0, 3.0, 4.0)),
        record(Quat::from_rotation_x(0.4), Vec3::ONE),
    ];
    let mount = MountAttach {
        mount_joint_world: Vec3::new(3.0, 4.0, 5.0),
        facing_dir: 0.6,
        rider_rotation: 0.2,
    };
    let world = pose_world_mounted(
        &skeleton,
        |index| Some(records[index]),
        RootTransform::identity(),
        &[],
        Some(mount),
    );
    let hip = Mat4::from_rotation_translation(
        Quat::from_rotation_y(
            mount.facing_dir - std::f32::consts::FRAC_PI_2 + mount.rider_rotation,
        ),
        mount.mount_joint_world,
    );
    assert!(world[2].abs_diff_eq(hip, 1e-5));
    assert!(world[3].abs_diff_eq(hip * local(&skeleton, &records, 3), 1e-5));
    assert!(world[4].abs_diff_eq(
        hip * local(&skeleton, &records, 3) * local(&skeleton, &records, 4),
        1e-5
    ));
}

#[test]
fn rigid_look_bend_preserves_affine_subtree_relationships() {
    let skeleton = rig(&[None, Some(0), Some(1), Some(2)]);
    let records = [
        KeyFrameTransform::default(),
        record(Quat::IDENTITY, Vec3::new(2.0, 3.0, 4.0)),
        record(Quat::from_rotation_z(0.65), Vec3::ONE),
        KeyFrameTransform::default(),
    ];
    let mut world = pose_world(
        &skeleton,
        |index| Some(records[index]),
        RootTransform::identity(),
        &[],
    );
    let before = world.clone();
    let relative = world[2].inverse() * world[3];
    crate::look_bend::rotate_about_pivot(
        &mut world,
        &skeleton,
        &[],
        2,
        Quat::from_rotation_y(0.4),
        1.0,
    );
    assert_eq!(world[1], before[1]);
    assert!((world[2].inverse() * world[3]).abs_diff_eq(relative, 1e-5));
    for bone in [2, 3] {
        let a = before[bone];
        let b = world[bone];
        assert!((a.x_axis.dot(a.y_axis) - b.x_axis.dot(b.y_axis)).abs() < 1e-5);
        assert!((a.x_axis.length_squared() - b.x_axis.length_squared()).abs() < 1e-5);
    }
}

#[test]
fn affine_look_attachment_frame_has_a_unit_rotation() {
    let mut skeleton = rig(&[None, Some(0), Some(1)]);
    skeleton.references.push(ffxi_dat::skel::JointReference {
        index: 2,
        rotation: [0.0; 3],
        position_offset: [0.2, 0.1, 0.0],
    });
    let records = [
        KeyFrameTransform::default(),
        record(Quat::IDENTITY, Vec3::new(2.0, 3.0, 4.0)),
        record(Quat::from_rotation_z(0.65), Vec3::ONE),
    ];
    let world = pose_world(
        &skeleton,
        |index| Some(records[index]),
        RootTransform::identity(),
        &[],
    );
    let frame = crate::look_bend::attach_frame(&world, &skeleton, 0).unwrap();
    assert!(
        (frame.rotation.length_squared() - 1.0).abs() < 1e-5,
        "rotation length squared {}",
        frame.rotation.length_squared()
    );
}

#[test]
fn native_matrix_rotation_guard_preserves_direction_and_rejects_degeneracy() {
    for matrix in [
        Mat4::from_rotation_y(0.3),
        Mat4::from_scale_rotation_translation(
            Vec3::new(2.0, 3.0, 4.0),
            Quat::from_rotation_y(0.3),
            Vec3::ONE,
        ),
        Mat4::from_scale(Vec3::new(2.0, 3.0, 4.0)) * Mat4::from_rotation_z(0.65),
        Mat4::from_scale_rotation_translation(
            Vec3::new(-2.0, 3.0, 4.0),
            Quat::from_rotation_y(0.3),
            Vec3::ONE,
        ),
    ] {
        let raw = matrix.to_scale_rotation_translation().1;
        let actual = crate::look_bend::unit_rotation_from_matrix(matrix).unwrap();
        assert!(actual.is_normalized());
        assert!(actual.dot(raw.normalize()).abs() > 1.0 - 1e-6);
        if raw.is_normalized() {
            assert_eq!(actual, raw);
        }
    }
    let mut nonfinite = Mat4::IDENTITY;
    nonfinite.x_axis.x = f32::NAN;
    for matrix in [
        Mat4::ZERO,
        Mat4::from_scale(Vec3::new(0.0, 2.0, 3.0)),
        nonfinite,
        Mat4::from_scale(Vec3::new(1e-30, 1e30, 1.0)),
    ] {
        assert!(crate::look_bend::unit_rotation_from_matrix(matrix).is_none());
    }
}

#[test]
fn malformed_attachment_authored_values_provide_no_frame() {
    let mut skeleton = rig(&[None]);
    skeleton.references.push(ffxi_dat::skel::JointReference {
        index: 0,
        rotation: [f32::NAN, 0.0, 0.0],
        position_offset: [0.0; 3],
    });
    assert!(crate::look_bend::attach_frame(&[Mat4::IDENTITY], &skeleton, 0).is_none());
    skeleton.references[0].rotation = [0.0; 3];
    skeleton.references[0].position_offset = [f32::INFINITY, 0.0, 0.0];
    assert!(crate::look_bend::attach_frame(&[Mat4::IDENTITY], &skeleton, 0).is_none());
}

struct OriginalAffineCase {
    rotation: [f32; 4],
    matrices: [[f32; 16]; 3],
}

// Recorded ordinary matrices from docs/skeletal-pose-consumption-observations.json.
const ORIGINAL: [OriginalAffineCase; 2] = [
    OriginalAffineCase {
        rotation: [
            f32::from_bits(0x00000000),
            f32::from_bits(0x00000000),
            f32::from_bits(0x3f3504f3),
            f32::from_bits(0x3f3504f3),
        ],
        matrices: [
            [
                f32::from_bits(0x3f800000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
            ],
            [
                f32::from_bits(0x40000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x40400000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x40800000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
            ],
            [
                f32::from_bits(0x339302ae),
                f32::from_bits(0x403fffff),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0xbfffffff),
                f32::from_bits(0x33dc8405),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x40800000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
                f32::from_bits(0x40c00000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
            ],
        ],
    },
    OriginalAffineCase {
        rotation: [
            f32::from_bits(0x3f3504f3),
            f32::from_bits(0x00000000),
            f32::from_bits(0x00000000),
            f32::from_bits(0x3f3504f3),
        ],
        matrices: [
            [
                f32::from_bits(0x3f800000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
            ],
            [
                f32::from_bits(0x40000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x40400000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x40800000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
            ],
            [
                f32::from_bits(0x40000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x33dc8405),
                f32::from_bits(0x407fffff),
                f32::from_bits(0x00000000),
                f32::from_bits(0x00000000),
                f32::from_bits(0xc03fffff),
                f32::from_bits(0x341302ae),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
                f32::from_bits(0x40c00000),
                f32::from_bits(0x00000000),
                f32::from_bits(0x3f800000),
            ],
        ],
    },
];
