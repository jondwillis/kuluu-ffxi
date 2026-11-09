mod chain_cases;

use super::*;
use ffxi_dat::datid::DatId;
use ffxi_dat::skel::{Joint, Skeleton};
use ffxi_dat::skel_anim::JointChannelMarkers;
use ffxi_dat::skel_mesh::SkelMesh;

fn admission(allowed: &[bool]) -> MotionAdmission {
    let skeleton = Skeleton {
        id: DatId::from_str("test"),
        joints: allowed
            .iter()
            .map(|_| Joint {
                parent: None,
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [0.0; 3],
            })
            .collect(),
        references: Vec::new(),
        bounding_boxes: Vec::new(),
        look_at_limits: Vec::new(),
    };
    MotionAdmission::from_resources(
        &skeleton,
        &[SkelMesh {
            id: DatId::from_str("test"),
            meshes: Vec::new(),
            occlude_type: 0,
            motion_membership: Some(
                allowed
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &yes)| yes.then_some(i as u16))
                    .collect(),
            ),
        }],
    )
    .unwrap()
}

fn clip(role: usize, joints: &[u32], translation: f32, rotation: [f32; 4]) -> SkeletonAnimation {
    SkeletonAnimation {
        id: DatId::from_str(&format!("tst{role}")),
        num_joints: 3,
        num_frames: 2,
        key_frame_duration: 1.0,
        key_frame_sets: joints
            .iter()
            .map(|&joint| {
                (
                    joint,
                    vec![
                        KeyFrameTransform {
                            rotation,
                            translation: [translation, translation + 1.0, translation + 2.0],
                            scale: [1.0; 3],
                        };
                        2
                    ],
                )
            })
            .collect(),
        channel_markers: Default::default(),
    }
}

fn node(clip: &SkeletonAnimation, weight: f32, influence: f32) -> MotionNode<'_> {
    MotionNode {
        clip: Some(clip),
        frame: 0.0,
        sample_weight: weight,
        influence,
    }
}

fn assert_translation(frame: &MotionFrame, expected: [[f32; 3]; 3]) {
    for (bone, expected) in expected.into_iter().enumerate() {
        let actual = frame.record(bone).unwrap().translation;
        for (actual, expected) in actual.into_iter().zip(expected) {
            assert!(
                (actual - expected).abs() <= 1e-5,
                "{actual} != {expected} at bone {bone}"
            );
        }
    }
}

fn identity() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

#[test]
fn prepared_incoming_flags_preserve_only_persistent_admission() {
    let base = clip(4, &[0, 1, 2], 40.0, identity());
    let five = clip(5, &[0, 1, 2], 50.0, identity());
    let six = clip(6, &[0, 1, 2], 60.0, identity());
    let base = [node(&base, 1.0, 1.0)];
    let five = [node(&five, 1.0, 0.25)];
    let six = [node(&six, 1.0, 0.5)];
    let mut frame = MotionFrame::default();
    for (incoming, &outcome) in PREPARED_INDICES.iter().enumerate() {
        let expected = PREPARED_OUTCOMES[outcome];
        let admitted = incoming & 0x80 != 0;
        frame
            .sample(
                &admission(&[admitted; 3]),
                [&[], &[], &[], &[], &base, &five, &six],
            )
            .unwrap();
        assert_translation(&frame, [expected; 3]);
        for bone in 0..3 {
            assert_eq!(frame.writer(bone), admitted.then_some(6));
        }
    }
}

#[test]
fn ordered_overlays_match_recorded_prepared_probes() {
    let base = clip(4, &[0, 1, 2], 40.0, identity());
    let five = clip(5, &[0, 1], 50.0, [1.0, 0.0, 0.0, 0.0]);
    let six = clip(6, &[1, 2], 60.0, [0.0, 1.0, 0.0, 0.0]);
    let base = [node(&base, 1.0, 1.0)];
    let mut frame = MotionFrame::default();
    for &(masks, mix5, mix6, translations, rotations) in PROBES {
        let allowed = masks.map(|m| m & 0x80 != 0);
        let five = [node(&five, 1.0, mix5)];
        let six = [node(&six, 1.0, mix6)];
        frame
            .sample(
                &admission(&allowed),
                [&[], &[], &[], &[], &base, &five, &six],
            )
            .unwrap();
        assert_translation(&frame, translations);
        for (bone, rotation) in rotations.into_iter().enumerate() {
            for (actual, expected) in frame
                .record(bone)
                .unwrap()
                .rotation
                .into_iter()
                .zip(rotation)
            {
                assert!((actual - expected).abs() <= 1e-5);
            }
        }
    }
}

#[test]
fn node_weight_boundaries_match_recorded_transitions() {
    let base = clip(4, &[0, 1, 2], 40.0, identity());
    let incoming_base = clip(4, &[0, 1, 2], 80.0, identity());
    let first = clip(5, &[0, 1], 50.0, identity());
    let second = clip(5, &[1, 2], 80.0, identity());
    let mut frame = MotionFrame::default();
    for &(overlay, weight, expected) in TRANSITIONS {
        if overlay {
            let base = [node(&base, 1.0, 1.0)];
            let five = [node(&first, 1.0, 0.25), node(&second, weight, 0.75)];
            frame
                .sample(
                    &admission(&[true; 3]),
                    [&[], &[], &[], &[], &base, &five, &[]],
                )
                .unwrap();
        } else {
            let base = [node(&base, 1.0, 1.0), node(&incoming_base, weight, 1.0)];
            frame
                .sample(
                    &admission(&[true; 3]),
                    [&[], &[], &[], &[], &base, &[], &[]],
                )
                .unwrap();
        }
        assert_translation(&frame, expected);
    }
}

fn mark_rotations(clip: &mut SkeletonAnimation) {
    for &joint in clip.key_frame_sets.keys() {
        clip.channel_markers.insert(
            joint,
            JointChannelMarkers {
                rotation: [true, false, false, false],
                ..Default::default()
            },
        );
    }
}

#[test]
fn rejected_nodes_preserve_recorded_fallback() {
    let base = clip(4, &[0, 1, 2], 40.0, identity());
    let base = [node(&base, 1.0, 1.0)];
    let mut frame = MotionFrame::default();
    for &(reject_first, reject_second, expected) in REJECTIONS {
        let mut first = clip(5, &[0, 1], 50.0, identity());
        let mut second = clip(5, &[1, 2], 80.0, identity());
        if reject_first {
            mark_rotations(&mut first);
        }
        if reject_second {
            mark_rotations(&mut second);
        }
        let five = [node(&first, 1.0, 0.25), node(&second, 0.5, 0.75)];
        frame
            .sample(
                &admission(&[true; 3]),
                [&[], &[], &[], &[], &base, &five, &[]],
            )
            .unwrap();
        assert_translation(&frame, expected);
    }
    let low = clip(0, &[0, 1, 2], 10.0, identity());
    let mut high = clip(4, &[0, 1, 2], 40.0, identity());
    let mut overlay = clip(5, &[0, 1, 2], 50.0, identity());
    mark_rotations(&mut high);
    mark_rotations(&mut overlay);
    let low = [node(&low, 1.0, 1.0)];
    let high = [node(&high, 1.0, 1.0)];
    let overlay = [node(&overlay, 1.0, 1.0)];
    frame
        .sample(
            &admission(&[true; 3]),
            [&low, &[], &[], &[], &high, &overlay, &[]],
        )
        .unwrap();
    assert_translation(&frame, [[10.0, 11.0, 12.0]; 3]);
    for bone in 0..3 {
        assert_eq!(frame.writer(bone), Some(0));
    }
}

#[test]
fn base_presence_resource_readiness_and_overlay_scratch_cleanup() {
    let all = admission(&[true; 3]);
    let mut frame = MotionFrame::default();
    let empty = clip(4, &[], 40.0, identity());
    let full = clip(4, &[0, 1, 2], 40.0, identity());
    let overlay = clip(5, &[0, 1, 2], 50.0, identity());
    let empty = [node(&empty, 1.0, 1.0)];
    let full = [node(&full, 1.0, 1.0)];
    let overlay = [node(&overlay, 1.0, 1.0)];
    frame
        .sample(&all, [&[], &[], &[], &[], &[], &overlay, &[]])
        .unwrap();
    assert_translation(&frame, [[0.0; 3]; 3]);
    assert_eq!(frame.writer(0), None);
    frame
        .sample(&all, [&[], &[], &[], &[], &empty, &overlay, &[]])
        .unwrap();
    assert_translation(&frame, [[50.0, 51.0, 52.0]; 3]);
    let unavailable = [MotionNode {
        clip: None,
        frame: 0.0,
        sample_weight: 1.0,
        influence: 0.5,
    }];
    let half = [MotionNode {
        influence: 0.5,
        ..overlay[0]
    }];
    frame
        .sample(&all, [&[], &[], &[], &[], &unavailable, &half, &[]])
        .unwrap();
    assert_translation(&frame, [[25.0, 25.5, 26.0]; 3]);
    frame
        .sample(&all, [&[], &[], &[], &[], &full, &unavailable, &[]])
        .unwrap();
    assert_translation(&frame, [[40.0, 41.0, 42.0]; 3]);
    let changed = clip(5, &[1], 70.0, identity());
    let changed = [node(&changed, 1.0, 1.0)];
    frame
        .sample(&all, [&[], &[], &[], &[], &full, &changed, &[]])
        .unwrap();
    assert_translation(
        &frame,
        [[40.0, 41.0, 42.0], [70.0, 71.0, 72.0], [40.0, 41.0, 42.0]],
    );
    frame
        .sample(
            &admission(&[true, false, true]),
            [&[], &[], &[], &[], &full, &changed, &[]],
        )
        .unwrap();
    assert!(frame.get(1).is_none());
    assert_eq!(frame.record(1).unwrap().translation, [0.0; 3]);
    frame
        .sample(&admission(&[false]), [&[], &[], &[], &[], &full, &[], &[]])
        .unwrap();
    assert_eq!(frame.bone_count(), 1);
    assert!(frame.record(1).is_none());
}

#[test]
fn raw_dynamic_quaternions_compose_without_early_normalization() {
    let mut base = clip(4, &[0, 1, 2], 0.0, identity());
    for records in base.key_frame_sets.values_mut() {
        records[1].rotation = [1.0, 0.0, 0.0, 0.0];
    }
    let overlay = clip(5, &[0, 1, 2], 0.0, [0.0, 1.0, 0.0, 0.0]);
    let overlay = [node(&overlay, 1.0, 0.5)];
    let mut frame = MotionFrame::default();
    let node = [MotionNode {
        frame: 0.25,
        ..node(&base, 1.0, 1.0)
    }];
    frame
        .sample(
            &admission(&[true; 3]),
            [&[], &[], &[], &[], &node, &overlay, &[]],
        )
        .unwrap();
    for bone in 0..3 {
        assert_eq!(frame.get(bone).unwrap().rotation, [0.125, 0.5, 0.0, 0.375]);
    }
}

#[test]
fn validation_clears_previous_output() {
    let clip = clip(0, &[0, 1, 2], 10.0, identity());
    let valid = [node(&clip, 1.0, 1.0)];
    let mut frame = MotionFrame::default();
    let all = admission(&[true; 3]);
    for invalid in [
        MotionNode {
            frame: f32::NAN,
            ..valid[0]
        },
        MotionNode {
            sample_weight: f32::INFINITY,
            ..valid[0]
        },
        MotionNode {
            influence: f32::NAN,
            ..valid[0]
        },
        MotionNode {
            frame: -1.0,
            ..valid[0]
        },
    ] {
        frame
            .sample(&all, [&valid, &[], &[], &[], &[], &[], &[]])
            .unwrap();
        assert!(frame.get(0).is_some());
        assert_eq!(
            frame.sample(&all, [&[invalid], &[], &[], &[], &[], &[], &[]]),
            Err(InvalidMotionNode { role: 0, node: 0 })
        );
        assert!(frame.get(0).is_none());
        assert_eq!(frame.record(0).unwrap().translation, [0.0; 3]);
    }
}

#[test]
fn descending_base_roles_claim_only_their_successful_bones() {
    let clips: Vec<_> = (0..5)
        .map(|role| {
            clip(
                role,
                &(role as u32..5).collect::<Vec<_>>(),
                (role + 1) as f32 * 10.0,
                identity(),
            )
        })
        .collect();
    let nodes: Vec<_> = clips.iter().map(|clip| [node(clip, 1.0, 1.0)]).collect();
    let mut frame = MotionFrame::default();
    frame
        .sample(
            &admission(&[true; 5]),
            [
                &nodes[0],
                &nodes[1],
                &nodes[2],
                &nodes[3],
                &nodes[4],
                &[],
                &[],
            ],
        )
        .unwrap();
    for bone in 0..5 {
        assert_eq!(frame.writer(bone), Some(bone));
        assert_eq!(
            frame.get(bone).unwrap().translation[0],
            (bone + 1) as f32 * 10.0
        );
    }
}

#[test]
fn unclaimed_partial_base_record_remains_distinct_from_ownership() {
    let mut clip = clip(4, &[0], 10.0, [0.3, 0.4, 0.5, 0.6]);
    clip.channel_markers.insert(
        0,
        JointChannelMarkers {
            translation: [true, false, false],
            ..Default::default()
        },
    );
    let nodes = [node(&clip, 1.0, 1.0)];
    let mut frame = MotionFrame::default();
    frame
        .sample(&admission(&[true]), [&[], &[], &[], &[], &nodes, &[], &[]])
        .unwrap();
    assert_eq!(frame.writer(0), None);
    assert!(frame.get(0).is_none());
    let raw = frame.record(0).unwrap();
    assert_eq!(raw.translation, [0.0; 3]);
    assert_eq!(raw.rotation, [0.3, 0.4, 0.5, 0.6]);
}

#[test]
fn dynamic_records_match_recorded_original_curves() {
    let mut frame = MotionFrame::default();
    for &(antipodal, time, expected) in DYNAMIC {
        let mut base = clip(4, &[0, 1, 2], 0.0, identity());
        let end = if antipodal {
            [0.0, 0.0, 0.0, -1.0]
        } else {
            [1.0, 0.0, 0.0, 0.0]
        };
        for keys in base.key_frame_sets.values_mut() {
            keys[1].rotation = end;
        }
        let nodes = [MotionNode {
            frame: time,
            ..node(&base, 1.0, 1.0)
        }];
        frame
            .sample(
                &admission(&[true; 3]),
                [&[], &[], &[], &[], &nodes, &[], &[]],
            )
            .unwrap();
        for bone in 0..3 {
            for (actual, expected) in frame.get(bone).unwrap().rotation.into_iter().zip(expected) {
                assert!((actual - expected).abs() <= 1e-5);
            }
        }
    }
}

#[test]
fn unavailable_chain_keeps_its_ready_successor() {
    let clip = clip(4, &[0], 10.0, identity());
    let valid = node(&clip, 1.0, 1.0);
    let missing = MotionNode {
        clip: None,
        ..valid
    };
    let mut frame = MotionFrame::default();
    frame
        .sample(
            &admission(&[true]),
            [&[], &[], &[], &[], &[missing, valid], &[], &[]],
        )
        .unwrap();
    assert_eq!(frame.get(0).unwrap().translation, [10.0, 11.0, 12.0]);
    assert_eq!(frame.writer(0), Some(4));
}

#[test]
fn unavailable_predecessor_does_not_promote_zero_weight_successor() {
    let base = clip(4, &[0, 1, 2], 40.0, identity());
    let overlay = clip(5, &[1, 2], 80.0, identity());
    let base = [node(&base, 1.0, 1.0)];
    let chain = [
        MotionNode {
            clip: None,
            ..node(&overlay, 1.0, 0.25)
        },
        node(&overlay, 0.0, 0.75),
    ];
    let mut frame = MotionFrame::default();
    frame
        .sample(
            &admission(&[true; 3]),
            [&[], &[], &[], &[], &base, &chain, &[]],
        )
        .unwrap();
    assert_translation(&frame, [[40.0, 41.0, 42.0]; 3]);
    assert_eq!(frame.writer(1), Some(4));
}

#[test]
fn unavailable_full_successor_still_suppresses_its_predecessor() {
    let base = clip(4, &[0, 1, 2], 40.0, identity());
    let overlay = clip(5, &[0, 1], 50.0, identity());
    let base = [node(&base, 1.0, 1.0)];
    let chain = [
        node(&overlay, 1.0, 0.25),
        MotionNode {
            clip: None,
            ..node(&overlay, 1.0, 0.75)
        },
    ];
    let mut frame = MotionFrame::default();
    frame
        .sample(
            &admission(&[true; 3]),
            [&[], &[], &[], &[], &base, &chain, &[]],
        )
        .unwrap();
    assert_translation(&frame, [[40.0, 41.0, 42.0]; 3]);
}

#[test]
fn frame_root_scale_is_unit_despite_authored_scale_channels() {
    let mut clip = clip(0, &[0, 1, 2], 10.0, identity());
    for keys in clip.key_frame_sets.values_mut() {
        for record in keys {
            record.scale = [2.0, 3.0, 4.0];
        }
    }
    let nodes = [node(&clip, 1.0, 1.0)];
    let mut frame = MotionFrame::default();
    frame
        .sample(
            &admission(&[true; 3]),
            [&nodes, &[], &[], &[], &[], &[], &[]],
        )
        .unwrap();
    assert_eq!(frame.record(0).unwrap().scale, [1.0; 3]);
    assert_eq!(frame.record(1).unwrap().scale, [2.0, 3.0, 4.0]);
}

#[test]
fn first_overlay_node_samples_even_with_zero_stored_weight() {
    let base = clip(4, &[0, 1, 2], 40.0, identity());
    let first = clip(5, &[0, 1, 2], 50.0, identity());
    let second = clip(5, &[0, 1, 2], 80.0, identity());
    let base = [node(&base, 1.0, 1.0)];
    let overlay = [node(&first, 0.0, 0.25), node(&second, 0.5, 0.75)];
    let mut frame = MotionFrame::default();
    let all = admission(&[true; 3]);
    frame
        .sample(&all, [&[], &[], &[], &[], &base, &overlay, &[]])
        .unwrap();
    assert_translation(&frame, [[49.375, 50.375, 51.375]; 3]);
    frame
        .sample(&all, [&[], &[], &[], &[], &base, &overlay[1..], &[]])
        .unwrap();
    assert_translation(&frame, [[55.0, 56.0, 57.0]; 3]);
    let six = clip(6, &[0, 1, 2], 50.0, identity());
    let six = [node(&six, 1.0, 1.0)];
    frame
        .sample(&all, [&[], &[], &[], &[], &base, &[], &six])
        .unwrap();
    assert_translation(&frame, [[50.0, 51.0, 52.0]; 3]);
    for bone in 0..3 {
        assert_eq!(frame.writer(bone), Some(6));
    }
}

// Normalized original outputs. Raw mask values occur only in this verification adapter.
const PREPARED_OUTCOMES: [[f32; 3]; 2] = [
    [0.0, 0.0, 0.0],
    [
        f32::from_bits(0x424d0000),
        f32::from_bits(0x42510000),
        f32::from_bits(0x42550000),
    ],
];
const PREPARED_INDICES: [usize; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
];
type RecordedProbe = ([u8; 3], f32, f32, [[f32; 3]; 3], [[f32; 4]; 3]);
const PROBES: &[RecordedProbe] = &[
    (
        [0, 0, 0],
        0.0,
        0.0,
        [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
        [
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    ),
    (
        [0, 0, 0],
        f32::from_bits(0x3e800000),
        0.0,
        [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
        [
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    ),
    (
        [0, 0, 0],
        f32::from_bits(0x3f000000),
        f32::from_bits(0x3f000000),
        [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
        [
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    ),
    (
        [0, 0, 0],
        1.0,
        1.0,
        [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
        [
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    ),
    (
        [128, 128, 128],
        0.0,
        0.0,
        [[40.0, 41.0, 42.0], [40.0, 41.0, 42.0], [40.0, 41.0, 42.0]],
        [
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    ),
    (
        [128, 128, 128],
        f32::from_bits(0x3e800000),
        0.0,
        [
            [
                f32::from_bits(0x422a0000),
                f32::from_bits(0x422e0000),
                f32::from_bits(0x42320000),
            ],
            [
                f32::from_bits(0x422a0000),
                f32::from_bits(0x422e0000),
                f32::from_bits(0x42320000),
            ],
            [40.0, 41.0, 42.0],
        ],
        [
            [
                f32::from_bits(0x3e800000),
                0.0,
                0.0,
                f32::from_bits(0x3f400000),
            ],
            [
                f32::from_bits(0x3e800000),
                0.0,
                0.0,
                f32::from_bits(0x3f400000),
            ],
            [0.0, 0.0, 0.0, 1.0],
        ],
    ),
    (
        [128, 128, 128],
        f32::from_bits(0x3f000000),
        f32::from_bits(0x3f000000),
        [
            [45.0, 46.0, 47.0],
            [
                f32::from_bits(0x42520000),
                f32::from_bits(0x42560000),
                f32::from_bits(0x425a0000),
            ],
            [50.0, 51.0, 52.0],
        ],
        [
            [
                f32::from_bits(0x3f000000),
                0.0,
                0.0,
                f32::from_bits(0x3f000000),
            ],
            [
                f32::from_bits(0x3e800000),
                f32::from_bits(0x3f000000),
                0.0,
                f32::from_bits(0x3e800000),
            ],
            [
                0.0,
                f32::from_bits(0x3f000000),
                0.0,
                f32::from_bits(0x3f000000),
            ],
        ],
    ),
    (
        [128, 128, 128],
        1.0,
        1.0,
        [[50.0, 51.0, 52.0], [60.0, 61.0, 62.0], [60.0, 61.0, 62.0]],
        [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
        ],
    ),
];
const TRANSITIONS: &[(bool, f32, [[f32; 3]; 3])] = &[
    (
        false,
        0.0,
        [[40.0, 41.0, 42.0], [40.0, 41.0, 42.0], [40.0, 41.0, 42.0]],
    ),
    (
        true,
        0.0,
        [
            [
                f32::from_bits(0x422a0000),
                f32::from_bits(0x422e0000),
                f32::from_bits(0x42320000),
            ],
            [
                f32::from_bits(0x422a0000),
                f32::from_bits(0x422e0000),
                f32::from_bits(0x42320000),
            ],
            [40.0, 41.0, 42.0],
        ],
    ),
    (
        false,
        f32::from_bits(0x38d1b716),
        [[40.0, 41.0, 42.0], [40.0, 41.0, 42.0], [40.0, 41.0, 42.0]],
    ),
    (
        true,
        f32::from_bits(0x38d1b716),
        [
            [
                f32::from_bits(0x422a0083),
                f32::from_bits(0x422e0083),
                f32::from_bits(0x42320083),
            ],
            [
                f32::from_bits(0x422a0083),
                f32::from_bits(0x422e0083),
                f32::from_bits(0x42320083),
            ],
            [40.0, 41.0, 42.0],
        ],
    ),
    (
        false,
        f32::from_bits(0x38d1b717),
        [
            [
                f32::from_bits(0x42200419),
                f32::from_bits(0x42240419),
                f32::from_bits(0x42280419),
            ],
            [
                f32::from_bits(0x42200419),
                f32::from_bits(0x42240419),
                f32::from_bits(0x42280419),
            ],
            [
                f32::from_bits(0x42200419),
                f32::from_bits(0x42240419),
                f32::from_bits(0x42280419),
            ],
        ],
    ),
    (
        true,
        f32::from_bits(0x38d1b717),
        [
            [
                f32::from_bits(0x422a0083),
                f32::from_bits(0x422e0083),
                f32::from_bits(0x42320083),
            ],
            [
                f32::from_bits(0x422a0148),
                f32::from_bits(0x422e0148),
                f32::from_bits(0x42320148),
            ],
            [
                f32::from_bits(0x4248020c),
                f32::from_bits(0x424c020c),
                f32::from_bits(0x4250020c),
            ],
        ],
    ),
    (
        false,
        f32::from_bits(0x38d1b718),
        [
            [
                f32::from_bits(0x42200419),
                f32::from_bits(0x42240419),
                f32::from_bits(0x42280419),
            ],
            [
                f32::from_bits(0x42200419),
                f32::from_bits(0x42240419),
                f32::from_bits(0x42280419),
            ],
            [
                f32::from_bits(0x42200419),
                f32::from_bits(0x42240419),
                f32::from_bits(0x42280419),
            ],
        ],
    ),
    (
        true,
        f32::from_bits(0x38d1b718),
        [
            [
                f32::from_bits(0x422a0083),
                f32::from_bits(0x422e0083),
                f32::from_bits(0x42320083),
            ],
            [
                f32::from_bits(0x422a0148),
                f32::from_bits(0x422e0148),
                f32::from_bits(0x42320148),
            ],
            [
                f32::from_bits(0x4248020c),
                f32::from_bits(0x424c020c),
                f32::from_bits(0x4250020c),
            ],
        ],
    ),
    (
        false,
        f32::from_bits(0x3e800000),
        [[50.0, 51.0, 52.0], [50.0, 51.0, 52.0], [50.0, 51.0, 52.0]],
    ),
    (
        true,
        f32::from_bits(0x3e800000),
        [
            [
                f32::from_bits(0x422f0000),
                f32::from_bits(0x42330000),
                f32::from_bits(0x42370000),
            ],
            [
                f32::from_bits(0x423a4000),
                f32::from_bits(0x423e4000),
                f32::from_bits(0x42424000),
            ],
            [55.0, 56.0, 57.0],
        ],
    ),
    (
        false,
        f32::from_bits(0x3f000000),
        [[60.0, 61.0, 62.0], [60.0, 61.0, 62.0], [60.0, 61.0, 62.0]],
    ),
    (
        true,
        f32::from_bits(0x3f000000),
        [
            [45.0, 46.0, 47.0],
            [
                f32::from_bits(0x42520000),
                f32::from_bits(0x42560000),
                f32::from_bits(0x425a0000),
            ],
            [60.0, 61.0, 62.0],
        ],
    ),
    (
        false,
        f32::from_bits(0x3f7fffff),
        [[80.0, 81.0, 82.0], [80.0, 81.0, 82.0], [80.0, 81.0, 82.0]],
    ),
    (
        true,
        f32::from_bits(0x3f7fffff),
        [
            [
                f32::from_bits(0x423e0000),
                f32::from_bits(0x42420000),
                f32::from_bits(0x42460000),
            ],
            [70.0, 71.0, 72.0],
            [70.0, 71.0, 72.0],
        ],
    ),
    (
        false,
        1.0,
        [[80.0, 81.0, 82.0], [80.0, 81.0, 82.0], [80.0, 81.0, 82.0]],
    ),
    (
        true,
        1.0,
        [[40.0, 41.0, 42.0], [70.0, 71.0, 72.0], [70.0, 71.0, 72.0]],
    ),
];
const REJECTIONS: &[(bool, bool, [[f32; 3]; 3])] = &[
    (
        true,
        false,
        [[40.0, 41.0, 42.0], [60.0, 61.0, 62.0], [60.0, 61.0, 62.0]],
    ),
    (
        false,
        true,
        [[45.0, 46.0, 47.0], [45.0, 46.0, 47.0], [40.0, 41.0, 42.0]],
    ),
    (
        true,
        true,
        [[40.0, 41.0, 42.0], [40.0, 41.0, 42.0], [40.0, 41.0, 42.0]],
    ),
];
const DYNAMIC: &[(bool, f32, [f32; 4])] = &[
    (false, 0.0, [0.0, 0.0, 0.0, 1.0]),
    (
        false,
        f32::from_bits(0x3e800000),
        [
            f32::from_bits(0x3e800000),
            0.0,
            0.0,
            f32::from_bits(0x3f400000),
        ],
    ),
    (
        false,
        f32::from_bits(0x3f000000),
        [
            f32::from_bits(0x3f000000),
            0.0,
            0.0,
            f32::from_bits(0x3f000000),
        ],
    ),
    (
        false,
        f32::from_bits(0x3f400000),
        [
            f32::from_bits(0x3f400000),
            0.0,
            0.0,
            f32::from_bits(0x3e800000),
        ],
    ),
    (false, 1.0, [1.0, 0.0, 0.0, 0.0]),
    (true, 0.0, [0.0, 0.0, 0.0, 1.0]),
    (true, f32::from_bits(0x3e800000), [0.0, 0.0, 0.0, 1.0]),
    (true, f32::from_bits(0x3f000000), [0.0, 0.0, 0.0, 1.0]),
    (true, f32::from_bits(0x3f400000), [0.0, 0.0, 0.0, 1.0]),
    (true, 1.0, [0.0, 0.0, 0.0, -1.0]),
];

#[test]
fn recorded_unavailable_chains_match_original_frames() {
    let admitted = admission(&[true; 3]);
    let mut frame = MotionFrame::default();
    let threshold = 0.0001f32;
    let successor_weights = [
        0.0,
        f32::from_bits(threshold.to_bits() - 1),
        threshold,
        f32::from_bits(threshold.to_bits() + 1),
        0.25,
        0.5,
        f32::from_bits(1.0f32.to_bits() - 1),
        1.0,
    ];
    let base_clip = clip(4, &[0, 1, 2], 40.0, identity());
    let lower_clip = clip(0, &[0, 1, 2], 10.0, identity());
    let base = [node(&base_clip, 1.0, 1.0)];
    let lower = [node(&lower_clip, 1.0, 1.0)];
    let mut case = 0;
    for role in 0..7 {
        let clips: Vec<_> = [[0, 1], [1, 2], [0, 2]]
            .iter()
            .enumerate()
            .map(|(position, keys)| {
                let mut rotation = [0.0; 4];
                rotation[position] = 1.0;
                let mut clip = clip(role, keys, 50.0 + 30.0 * position as f32, rotation);
                for keys in clip.key_frame_sets.values_mut() {
                    for record in keys {
                        record.scale = [
                            1.0 + position as f32 * 0.25,
                            2.0 + position as f32 * 0.25,
                            3.0 + position as f32 * 0.25,
                        ];
                    }
                }
                clip
            })
            .collect();
        for count in [2usize, 3] {
            let middle_weights: &[f32] = if count == 2 { &[0.0] } else { &[0.25, 1.0] };
            for first in [0.0, 0.25, 1.0] {
                for &middle in middle_weights {
                    for last in successor_weights {
                        for availability in 0..3usize.pow(count as u32) {
                            let weights = if count == 2 {
                                vec![first, last]
                            } else {
                                vec![first, middle, last]
                            };
                            let nodes: Vec<_> = weights
                                .into_iter()
                                .enumerate()
                                .map(|(position, weight)| {
                                    // Both unavailable states keep a node position while exposing no clip to the compositor.
                                    let state = availability
                                        / 3usize.pow((count - 1 - position) as u32)
                                        % 3;
                                    MotionNode {
                                        clip: (state == 0).then_some(&clips[position]),
                                        frame: 0.0,
                                        sample_weight: weight,
                                        influence: [0.25, 0.75, 0.5][position],
                                    }
                                })
                                .collect();
                            let mut layers: MotionLayers<'_> = [&[]; 7];
                            layers[role] = &nodes;
                            if role >= 5 {
                                layers[4] = &base;
                            } else if role > 0 {
                                layers[0] = &lower;
                            }
                            frame.sample(&admitted, layers).unwrap();
                            let (indices, expected_claims) =
                                chain_cases::OUTCOMES[chain_cases::CASE_OUTCOMES[case] as usize];
                            for bone in 0..3 {
                                let actual = frame.record(bone).unwrap();
                                for (component, actual) in actual
                                    .rotation
                                    .into_iter()
                                    .chain(actual.translation)
                                    .chain(actual.scale)
                                    .enumerate()
                                {
                                    let expected = chain_cases::VALUES
                                        [indices[bone * 10 + component] as usize];
                                    assert!((actual-expected).abs() <= 1e-5, "case {case}, bone {bone}, component {component}: {actual} != {expected}");
                                }
                                let expected_claim = expected_claims & (1 << bone) != 0;
                                // Overlay preparation clears transient claims without discarding the base writer.
                                let actual_claim = if role >= 5 {
                                    frame.overlay_written[bone]
                                } else {
                                    frame.written[bone]
                                };
                                assert_eq!(
                                    actual_claim, expected_claim,
                                    "case {case}, bone {bone}"
                                );
                                let expected_writer = if role >= 5 {
                                    Some(if expected_claim { role } else { 4 })
                                } else if !expected_claim {
                                    None
                                } else {
                                    let translation =
                                        chain_cases::VALUES[indices[bone * 10 + 4] as usize];
                                    Some(if role > 0 && translation == 10.0 {
                                        0
                                    } else {
                                        role
                                    })
                                };
                                assert_eq!(
                                    frame.writer(bone),
                                    expected_writer,
                                    "case {case}, bone {bone}"
                                );
                            }
                            let mut records = [KeyFrameTransform::default(); 3];
                            let mut written = [false; 3];
                            let influence = sample_chain(
                                role,
                                &nodes,
                                &[true; 3],
                                &[false; 3],
                                &mut records,
                                &mut written,
                            );
                            let expected_influence = chain_cases::VALUES[indices[30] as usize];
                            assert!(
                                (influence - expected_influence).abs() <= 1e-6,
                                "case {case}: {influence} != {expected_influence}"
                            );
                            case += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(case, chain_cases::CASE_OUTCOMES.len());
}
