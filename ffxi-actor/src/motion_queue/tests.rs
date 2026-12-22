use super::*;
use ffxi_dat::skel::{Joint, Skeleton};
use ffxi_dat::skel_anim::{JointChannelMarkers, KeyFrameTransform};
use ffxi_dat::skel_mesh::SkelMesh;
use std::collections::HashMap;

fn role(index: usize) -> MotionRole {
    MotionRole::try_from(index).unwrap()
}
fn clip(name: &str, extent: usize, rate: f32) -> Arc<SkeletonAnimation> {
    Arc::new(SkeletonAnimation {
        id: DatId::from_str(name),
        num_joints: 0,
        num_frames: extent + 1,
        key_frame_duration: rate,
        key_frame_sets: HashMap::new(),
        channel_markers: HashMap::new(),
    })
}
fn request(role_index: usize, clip: Arc<SkeletonAnimation>) -> MotionRequest {
    MotionRequest {
        incoming_duration: 4.0,
        outgoing_duration: 4.0,
        ..MotionRequest::new(role(role_index), clip)
    }
}
fn tick(queue: &mut MotionQueue, delta: f32) {
    queue
        .update(OriginalMotionDelta::new(delta).unwrap(), true)
        .unwrap();
}
fn one(queue: &MotionQueue, role_index: usize) -> MotionNodeState {
    queue.nodes(role(role_index)).next().unwrap()
}
fn admission() -> MotionAdmission {
    let skeleton = Skeleton {
        id: DatId::from_str("test"),
        joints: vec![Joint {
            parent: None,
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0; 3],
        }],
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
            motion_membership: Some(vec![0]),
        }],
    )
    .unwrap()
}

#[test]
fn role_bound_is_seven() {
    assert!(MotionRole::try_from(6).is_ok());
    assert!(MotionRole::try_from(7).is_err());
}

#[test]
fn logical_delta_clamps_without_selecting_host_timing() {
    for supplied in [0.0, 0.5, 1.0] {
        assert_eq!(OriginalMotionDelta::new(supplied).unwrap().effective(), 1.0);
    }
    assert_eq!(OriginalMotionDelta::new(2.0).unwrap().effective(), 2.0);
    for bad in [-1.0, f32::NAN, f32::INFINITY] {
        assert!(OriginalMotionDelta::new(bad).is_err());
    }
}

#[test]
fn finite_count_is_consumed_once_per_update() {
    for speed in [-2.0, 2.0] {
        let mut queue = MotionQueue::default();
        let mut input = request(5, clip("cor0", 1, 1.0));
        input.loops = 2;
        input.speed = speed;
        queue.register(input).unwrap();
        tick(&mut queue, 8.0);
        let state = one(&queue, 5);
        assert_eq!(state.remaining_loops, 1);
        assert_eq!(state.key_clock, 0.0);
        assert_eq!(state.speed, speed);
        tick(&mut queue, 8.0);
        let state = one(&queue, 5);
        assert_eq!(state.remaining_loops, -1);
        assert_eq!(state.key_clock, 0.0);
    }
}

#[test]
fn fixed_key_step_ignores_speed_but_not_readiness_or_clock_gate() {
    let mut queue = MotionQueue::default();
    let mut input = request(5, clip("idl1", 2, 1.0));
    input.speed = 0.0;
    let id = queue.register(input).unwrap();
    tick(&mut queue, 0.5);
    assert_eq!(one(&queue, 5).key_clock, 1.0);
    queue.set_ready(id, false);
    tick(&mut queue, 2.0);
    assert_eq!(one(&queue, 5).key_clock, 1.0);
    queue.set_ready(id, true);
    queue
        .update(OriginalMotionDelta::new(2.0).unwrap(), false)
        .unwrap();
    assert_eq!(one(&queue, 5).key_clock, 1.0);
    tick(&mut queue, 2.0);
    assert_eq!(one(&queue, 5).key_clock, 0.0);
}

#[test]
fn repeated_clear_and_drop_release_owned_clips_once() {
    let asset = clip("idl0", 12, 0.3);
    let weak = Arc::downgrade(&asset);
    let mut queue = MotionQueue::default();
    for _ in 0..5 {
        queue.register(request(5, asset.clone())).unwrap();
    }
    assert_eq!(Arc::strong_count(&asset), 6);
    drop(asset);
    assert!(weak.upgrade().is_some());
    queue.clear();
    queue.clear();
    assert!(weak.upgrade().is_none());
    assert_eq!(
        queue
            .drain_events()
            .filter(|e| matches!(e, MotionQueueEvent::NodeRemoved { .. }))
            .count(),
        5
    );
    let asset = clip("idl0", 12, 0.3);
    let weak = Arc::downgrade(&asset);
    queue.register(request(0, asset)).unwrap();
    drop(queue);
    assert!(weak.upgrade().is_none());
}

#[test]
fn invalid_registration_preserves_queue_and_identity() {
    let asset = clip("idl0", 12, 0.3);
    let mut queue = MotionQueue::default();
    let first = queue.register(request(0, asset.clone())).unwrap();
    for value in [-1.0, f32::NAN, f32::INFINITY] {
        let mut input = request(0, asset.clone());
        input.incoming_duration = value;
        assert!(queue.register(input).is_err());
        assert_eq!(queue.nodes(role(0)).len(), 1);
    }
    let second = queue.register(request(0, asset.clone())).unwrap();
    assert_eq!(second.0, first.0 + 1);
    assert_eq!(Arc::strong_count(&asset), 3);
    let mut input = request(0, clip("bad0", 0, 1.0));
    assert!(queue.register(input).is_err());
    input = request(0, clip("bad0", 2, 0.0));
    assert!(queue.register(input).is_err());
}

#[test]
fn unavailable_successors_retain_their_literal_frame_position() {
    let mut old = (*clip("old0", 1, 1.0)).clone();
    old.num_joints = 1;
    old.key_frame_sets.insert(
        0,
        vec![
            KeyFrameTransform {
                translation: [3.0, 0.0, 0.0],
                ..Default::default()
            };
            2
        ],
    );
    let mut queue = MotionQueue::default();
    queue.register(request(0, Arc::new(old))).unwrap();
    let mut next = request(0, clip("new0", 1, 1.0));
    next.ready = false;
    next.incoming_duration = 1.0;
    queue.register(next).unwrap();
    tick(&mut queue, 1.0);
    assert_eq!(queue.nodes(role(0)).len(), 1);
    let mut frame = MotionFrame::default();
    queue.sample(&admission(), &mut frame).unwrap();
    assert_eq!(frame.record(0).unwrap().translation, [0.0; 3]);
    assert_eq!(frame.writer(0), None);
}

#[test]
fn raw_partial_records_survive_without_a_writer_claim() {
    let mut asset = (*clip("part", 2, 1.0)).clone();
    asset.num_joints = 1;
    asset.key_frame_sets.insert(
        0,
        vec![
            KeyFrameTransform {
                rotation: [0.125, 0.25, 0.375, 0.5],
                translation: [1.0, 2.0, 3.0],
                scale: [2.0, 3.0, 4.0]
            };
            3
        ],
    );
    asset.channel_markers.insert(
        0,
        JointChannelMarkers {
            translation: [true, false, false],
            ..Default::default()
        },
    );
    let mut queue = MotionQueue::default();
    queue.register(request(4, Arc::new(asset))).unwrap();
    let mut frame = MotionFrame::default();
    queue.sample(&admission(), &mut frame).unwrap();
    assert!(frame.get(0).is_none());
    assert_eq!(frame.record(0).unwrap().rotation, [0.125, 0.25, 0.375, 0.5]);
    assert_eq!(frame.record(0).unwrap().scale, [1.0; 3]);
}

#[test]
fn direct_key_sampling_preserves_marked_lower_key_selection() {
    let mut asset = (*clip("mark", 16, 0.3)).clone();
    asset.num_joints = 1;
    asset.key_frame_sets.insert(
        0,
        (0..17)
            .map(|key| KeyFrameTransform {
                rotation: [key as f32, 0.0, 0.0, 1.0],
                ..Default::default()
            })
            .collect(),
    );
    asset.channel_markers.insert(
        0,
        JointChannelMarkers {
            rotation: [false, true, false, false],
            ..Default::default()
        },
    );
    let key = 15.0;
    let context = key / asset.key_frame_duration;
    assert_eq!((context * asset.key_frame_duration).floor(), 14.0);
    let original_coordinate = crate::channel_sampling::initial_sample_key(
        &asset,
        0,
        key,
        5,
        KeyFrameTransform::default(),
    )
    .unwrap();
    let round_trip = crate::channel_sampling::initial_sample(
        &asset,
        0,
        context,
        5,
        KeyFrameTransform::default(),
    )
    .unwrap();
    assert_eq!(original_coordinate.record.rotation[0], 15.0);
    assert_eq!(round_trip.record.rotation[0], 14.0);
}

#[test]
fn body_notifications_and_overlay_retirement_have_separate_owners() {
    for role_index in [0, 2, 3, 5, 6] {
        let mut queue = MotionQueue::default();
        let mut input = request(role_index, clip("once", 1, 1.0));
        input.loops = 1;
        input.outgoing_duration = 0.0;
        queue.register(input).unwrap();
        queue.drain_events().for_each(drop);
        tick(&mut queue, 2.0);
        let completion: Vec<_> = queue.drain_events().collect();
        assert_eq!(
            completion
                .iter()
                .filter(|e| matches!(e, MotionQueueEvent::BodyCompleted { .. }))
                .count(),
            usize::from(role_index < 3)
        );
        tick(&mut queue, 1.0);
        assert_eq!(
            queue.nodes(role(role_index)).len(),
            usize::from(role_index < 3)
        );
    }
}

#[test]
fn reset_discards_old_notifications_and_releases_model_resources() {
    let asset = clip("cor0", 1, 1.0);
    let weak = Arc::downgrade(&asset);
    let mut queue = MotionQueue::default();
    let mut input = request(0, asset);
    input.loops = 1;
    let old = queue.register(input).unwrap();
    tick(&mut queue, 2.0);
    queue.reset();
    assert!(queue.drain_events().next().is_none());
    assert!(weak.upgrade().is_none());
    let next = queue.register(request(0, clip("new0", 1, 1.0))).unwrap();
    assert_ne!(old, next);
    assert!(!queue.set_ready(old, false));
}

#[test]
fn invalid_arithmetic_is_reported_without_publishing_a_nonfinite_clock() {
    let mut queue = MotionQueue::default();
    let mut tiny = request(0, clip("idle", 1, 1.0));
    tiny.incoming_duration = f32::from_bits(1);
    assert!(queue.register(tiny).is_err());
    assert_eq!(queue.nodes(role(0)).len(), 0);
    let mut input = request(5, clip("huge", 1, f32::MAX));
    input.speed = f32::MAX;
    let id = queue.register(input).unwrap();
    assert_eq!(
        queue.update(OriginalMotionDelta::new(1.0).unwrap(), true),
        Err(QueueError::ClockOverflow(id))
    );
    assert_eq!(one(&queue, 5).key_clock, 0.0);
}

mod replay;

#[test]
fn an_endless_node_told_to_end_holds_the_end_of_its_current_loop() {
    let mut queue = MotionQueue::default();
    let id = queue.register(request(0, clip("at00", 4, 1.0))).unwrap();
    tick(&mut queue, 2.0);
    queue.end_after_current_loop(id);
    for _ in 0..20 {
        tick(&mut queue, 2.0);
    }
    let node = one(&queue, 0);
    assert_eq!((node.remaining_loops, node.speed), (-1, 0.0));
}
