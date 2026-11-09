use super::*;
use ffxi_dat::skel::{Joint, JointReference};

fn skeleton(parents: &[Option<usize>]) -> Skeleton {
    Skeleton {
        id: DatId::from_str("test"),
        joints: parents
            .iter()
            .map(|&parent| Joint {
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [0.0; 3],
                parent,
            })
            .collect(),
        references: Vec::new(),
        bounding_boxes: Vec::new(),
        look_at_limits: Vec::new(),
    }
}

fn resource(membership: Option<Vec<u16>>) -> SkelMesh {
    SkelMesh {
        id: DatId::from_str("test"),
        meshes: Vec::new(),
        occlude_type: 0,
        motion_membership: membership,
    }
}

#[test]
fn subsets_references_and_fresh_snapshots() {
    for root_parent in [None, Some(0)] {
        let mut skel = skeleton(&[root_parent, Some(0), Some(0), Some(2)]);
        skel.references = vec![
            JointReference {
                index: 0,
                rotation: [0.0; 3],
                position_offset: [0.0; 3]
            };
            128
        ];
        for selected in [0, 1, 2, 3] {
            skel.references[standard_position::LEFT_HAND].index = selected;
            for subset in 0u16..16 {
                let membership: Vec<_> = (0..4).filter(|i| subset & (1 << i) != 0).collect();
                let resources = [
                    resource(Some(membership.clone())),
                    resource(Some(membership)),
                ];
                let mut expected = (0..4).map(|i| subset & (1 << i) != 0).collect::<Vec<_>>();
                if selected != 0 {
                    expected[selected] = true;
                }
                if expected[3] {
                    expected[2] = true;
                }
                if expected[1] || expected[2] {
                    expected[0] = true;
                }
                assert_eq!(
                    MotionAdmission::from_resources(&skel, &resources)
                        .unwrap()
                        .allowed(),
                    expected
                );
            }
        }
        skel.references.clear();
        let previous = MotionAdmission::from_resources(&skel, &[resource(Some(vec![3]))]).unwrap();
        let replaced = MotionAdmission::from_resources(&skel, &[resource(Some(vec![1]))]).unwrap();
        assert_eq!(previous.allowed(), [true, false, true, true]);
        assert_eq!(replaced.allowed(), [true, true, false, false]);
        assert_eq!(
            MotionAdmission::from_resources(&skel, &[])
                .unwrap()
                .allowed(),
            [false; 4]
        );
    }
}

#[test]
fn invalid_inputs_fail_without_partial_snapshot() {
    let skel = skeleton(&[None, Some(2), Some(1)]);
    assert_eq!(
        MotionAdmission::from_resources(&skel, &[resource(None)]),
        Err(MotionAdmissionError::UnsupportedResource {
            resource: 0,
            id: DatId::from_str("test")
        })
    );
    assert_eq!(
        MotionAdmission::from_resources(&skel, &[resource(Some(vec![3]))]),
        Err(MotionAdmissionError::InvalidJoint {
            index: 3,
            joint_count: 3
        })
    );
    assert_eq!(
        MotionAdmission::from_resources(&skel, &[resource(Some(vec![1]))]),
        Err(MotionAdmissionError::CyclicParent { index: 1 })
    );
    let skel = skeleton(&[None, Some(9)]);
    assert_eq!(
        MotionAdmission::from_resources(&skel, &[resource(Some(vec![1]))]),
        Err(MotionAdmissionError::InvalidJoint {
            index: 9,
            joint_count: 2
        })
    );
}

#[test]
fn native_guard_handles_reordered_ancestry_and_nonroot_self_cycles() {
    let skel = skeleton(&[None, Some(2), Some(0)]);
    assert_eq!(
        MotionAdmission::from_resources(&skel, &[resource(Some(vec![1]))])
            .unwrap()
            .allowed(),
        [true; 3]
    );
    let skel = skeleton(&[None, Some(1)]);
    assert_eq!(
        MotionAdmission::from_resources(&skel, &[resource(Some(vec![1]))]),
        Err(MotionAdmissionError::CyclicParent { index: 1 })
    );
}

#[test]
fn selected_references_validate_and_both_contribute() {
    let mut skel = skeleton(&[None, Some(0), Some(0)]);
    skel.references = vec![
        JointReference {
            index: 0,
            rotation: [0.0; 3],
            position_offset: [0.0; 3]
        };
        128
    ];
    skel.references[standard_position::LEFT_HAND].index = 1;
    skel.references[standard_position::RIGHT_HAND].index = 2;
    assert_eq!(
        MotionAdmission::from_resources(&skel, &[])
            .unwrap()
            .allowed(),
        [true; 3]
    );
    skel.references[standard_position::RIGHT_HAND].index = 3;
    assert_eq!(
        MotionAdmission::from_resources(&skel, &[]),
        Err(MotionAdmissionError::InvalidJoint {
            index: 3,
            joint_count: 3
        })
    );
}

// Expected memberships and cumulative admission are recorded original outputs, not vertex-derived expectations.
#[test]
fn installed_resources_match_recorded_admission() {
    use ffxi_dat::resource_dir::ResourceDir;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let read = |file_id| {
        ResourceDir::from_bytes(
            std::fs::read(root.path_of(&root.resolve(file_id).unwrap())).unwrap(),
        )
    };
    type RecordedPart<'a> = (u32, &'a str, &'a [u16], &'a [usize]);
    {
        let skeleton = read(1572).collect_skeletons().remove(0);
        assert_eq!(skeleton.joints.len(), 30);
        let cases: &[RecordedPart] = &[
            (
                1572,
                "hh_p",
                &[
                    3, 7, 5, 8, 6, 9, 4, 11, 17, 12, 18, 13, 19, 21, 25, 22, 26, 23, 27, 28, 29,
                ],
                &[
                    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20, 21, 22, 23,
                    24, 25, 26, 27, 28, 29,
                ],
            ),
            (
                1572,
                "hh_h",
                &[15, 14],
                &[
                    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21,
                    22, 23, 24, 25, 26, 27, 28, 29,
                ],
            ),
            (
                1572,
                "hh_b",
                &[2],
                &[
                    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21,
                    22, 23, 24, 25, 26, 27, 28, 29,
                ],
            ),
        ];
        let mut parts = Vec::new();
        for &(file, name, membership, expected) in cases {
            let mut part = read(file)
                .collect_skel_meshes()
                .into_iter()
                .find(|m| m.id == DatId::from_str(name))
                .unwrap();
            assert_eq!(part.motion_membership.as_deref(), Some(membership));
            part.meshes.clear();
            parts.push(part);
            let admission = MotionAdmission::from_resources(&skeleton, &parts).unwrap();
            let actual: Vec<_> = admission
                .allowed()
                .iter()
                .enumerate()
                .filter_map(|(i, &yes)| yes.then_some(i))
                .collect();
            assert_eq!(actual, expected);
        }
    }
    {
        let skeleton = read(7072).collect_skeletons().remove(0);
        assert_eq!(skeleton.joints.len(), 94);
        let cases: &[RecordedPart] = &[
            (
                7080,
                "hh_h",
                &[50, 52, 56, 54, 58, 59, 57, 55, 51],
                &[
                    0, 1, 2, 48, 49, 50, 51, 52, 54, 55, 56, 57, 58, 59, 60, 63, 64, 65, 66, 68,
                    74, 77, 78, 79, 80, 85,
                ],
            ),
            (
                7112,
                "hf_d",
                &[52],
                &[
                    0, 1, 2, 48, 49, 50, 51, 52, 54, 55, 56, 57, 58, 59, 60, 63, 64, 65, 66, 68,
                    74, 77, 78, 79, 80, 85,
                ],
            ),
            (
                7368,
                "hh_b",
                &[25, 50, 79, 65, 49, 74, 60, 75, 61, 78, 64, 86, 72],
                &[
                    0, 1, 2, 25, 48, 49, 50, 51, 52, 54, 55, 56, 57, 58, 59, 60, 61, 63, 64, 65,
                    66, 68, 72, 74, 75, 77, 78, 79, 80, 85, 86,
                ],
            ),
            (
                7624,
                "hh_g",
                &[79, 65, 80, 66, 82, 69, 83, 70, 84, 71],
                &[
                    0, 1, 2, 25, 48, 49, 50, 51, 52, 54, 55, 56, 57, 58, 59, 60, 61, 63, 64, 65,
                    66, 68, 69, 70, 71, 72, 74, 75, 77, 78, 79, 80, 82, 83, 84, 85, 86,
                ],
            ),
            (
                7880,
                "hh_l",
                &[25, 34, 28, 35, 29, 33, 27],
                &[
                    0, 1, 2, 25, 26, 27, 28, 29, 32, 33, 34, 35, 48, 49, 50, 51, 52, 54, 55, 56,
                    57, 58, 59, 60, 61, 63, 64, 65, 66, 68, 69, 70, 71, 72, 74, 75, 77, 78, 79, 80,
                    82, 83, 84, 85, 86,
                ],
            ),
            (
                8136,
                "hh_f",
                &[35, 29, 36, 30, 37, 31, 34, 28],
                &[
                    0, 1, 2, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 48, 49, 50, 51,
                    52, 54, 55, 56, 57, 58, 59, 60, 61, 63, 64, 65, 66, 68, 69, 70, 71, 72, 74, 75,
                    77, 78, 79, 80, 82, 83, 84, 85, 86,
                ],
            ),
            (
                8392,
                "wep0",
                &[68],
                &[
                    0, 1, 2, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 48, 49, 50, 51,
                    52, 54, 55, 56, 57, 58, 59, 60, 61, 63, 64, 65, 66, 68, 69, 70, 71, 72, 74, 75,
                    77, 78, 79, 80, 82, 83, 84, 85, 86,
                ],
            ),
        ];
        let mut parts = Vec::new();
        for &(file, name, membership, expected) in cases {
            let mut part = read(file)
                .collect_skel_meshes()
                .into_iter()
                .find(|m| m.id == DatId::from_str(name))
                .unwrap();
            assert_eq!(part.motion_membership.as_deref(), Some(membership));
            part.meshes.clear();
            parts.push(part);
            let admission = MotionAdmission::from_resources(&skeleton, &parts).unwrap();
            let actual: Vec<_> = admission
                .allowed()
                .iter()
                .enumerate()
                .filter_map(|(i, &yes)| yes.then_some(i))
                .collect();
            assert_eq!(actual, expected);
        }
    }
    {
        let skeleton = read(7072).collect_skeletons().remove(0);
        assert_eq!(skeleton.joints.len(), 94);
        let cases: &[RecordedPart] = &[
            (
                7080,
                "hh_h",
                &[50, 52, 56, 54, 58, 59, 57, 55, 51],
                &[
                    0, 1, 2, 48, 49, 50, 51, 52, 54, 55, 56, 57, 58, 59, 60, 63, 64, 65, 66, 68,
                    74, 77, 78, 79, 80, 85,
                ],
            ),
            (
                7112,
                "hf_d",
                &[52],
                &[
                    0, 1, 2, 48, 49, 50, 51, 52, 54, 55, 56, 57, 58, 59, 60, 63, 64, 65, 66, 68,
                    74, 77, 78, 79, 80, 85,
                ],
            ),
            (
                7368,
                "hh_b",
                &[25, 50, 79, 65, 49, 74, 60, 75, 61, 78, 64, 86, 72],
                &[
                    0, 1, 2, 25, 48, 49, 50, 51, 52, 54, 55, 56, 57, 58, 59, 60, 61, 63, 64, 65,
                    66, 68, 72, 74, 75, 77, 78, 79, 80, 85, 86,
                ],
            ),
            (
                7624,
                "hh_g",
                &[79, 65, 80, 66, 82, 69, 83, 70, 84, 71],
                &[
                    0, 1, 2, 25, 48, 49, 50, 51, 52, 54, 55, 56, 57, 58, 59, 60, 61, 63, 64, 65,
                    66, 68, 69, 70, 71, 72, 74, 75, 77, 78, 79, 80, 82, 83, 84, 85, 86,
                ],
            ),
            (
                7880,
                "hh_l",
                &[25, 34, 28, 35, 29, 33, 27],
                &[
                    0, 1, 2, 25, 26, 27, 28, 29, 32, 33, 34, 35, 48, 49, 50, 51, 52, 54, 55, 56,
                    57, 58, 59, 60, 61, 63, 64, 65, 66, 68, 69, 70, 71, 72, 74, 75, 77, 78, 79, 80,
                    82, 83, 84, 85, 86,
                ],
            ),
            (
                8136,
                "hh_f",
                &[35, 29, 36, 30, 37, 31, 34, 28],
                &[
                    0, 1, 2, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 48, 49, 50, 51,
                    52, 54, 55, 56, 57, 58, 59, 60, 61, 63, 64, 65, 66, 68, 69, 70, 71, 72, 74, 75,
                    77, 78, 79, 80, 82, 83, 84, 85, 86,
                ],
            ),
            (
                8393,
                "wep0",
                &[3],
                &[
                    0, 1, 2, 3, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 48, 49, 50, 51,
                    52, 54, 55, 56, 57, 58, 59, 60, 61, 63, 64, 65, 66, 68, 69, 70, 71, 72, 74, 75,
                    77, 78, 79, 80, 82, 83, 84, 85, 86,
                ],
            ),
        ];
        let mut parts = Vec::new();
        for &(file, name, membership, expected) in cases {
            let mut part = read(file)
                .collect_skel_meshes()
                .into_iter()
                .find(|m| m.id == DatId::from_str(name))
                .unwrap();
            assert_eq!(part.motion_membership.as_deref(), Some(membership));
            part.meshes.clear();
            parts.push(part);
            let admission = MotionAdmission::from_resources(&skeleton, &parts).unwrap();
            let actual: Vec<_> = admission
                .allowed()
                .iter()
                .enumerate()
                .filter_map(|(i, &yes)| yes.then_some(i))
                .collect();
            assert_eq!(actual, expected);
        }
    }
}
