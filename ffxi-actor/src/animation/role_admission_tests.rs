use super::*;
use std::cell::Cell;

fn clip(role: u32) -> SkeletonAnimation {
    SkeletonAnimation {
        id: DatId::from_str(&format!("idl{role}")),
        num_joints: 1,
        num_frames: 2,
        key_frame_duration: 1.0,
        key_frame_sets: [(0, vec![KeyFrameTransform::default(); 2])].into(),
        channel_markers: Default::default(),
    }
}

#[test]
fn observed_roles_reject_suffix_seven_before_allocation_or_callback() {
    for role in [7, 8, 9] {
        let mut coordinator = SkeletonAnimationCoordinator::new();
        let called = Cell::new(false);
        assert!(!coordinator.register_animation(
            clip(role),
            LoopParams::low_priority_loop(),
            None,
            |_| {
                called.set(true);
                true
            },
        ));
        assert!(!called.get());
        assert_eq!(coordinator.occupied_slots(), 0);
    }
}

#[test]
fn explicit_eighth_role_preserves_registration_clamping_and_sampling() {
    for role in 0..=9 {
        let admission = AnimationRoleAdmission::NativeEight;
        let mut coordinator = SkeletonAnimationCoordinator::with_role_admission(admission);
        assert!(coordinator.register_animation(
            clip(role),
            LoopParams::low_priority_loop(),
            None,
            |_| true
        ));
        assert_eq!(coordinator.occupied_slots(), 1 << role.min(7));
        assert_eq!(
            coordinator.sample_joint_by_slot(0).unwrap().0,
            role.min(7) as usize
        );
        coordinator.clear();
        assert_eq!(coordinator.occupied_slots(), 0);
        assert_eq!(coordinator.role_admission(), admission);
    }
}

#[test]
fn baseline_admits_all_seven_roles_and_rejects_each_idle_path() {
    for role in 0..7 {
        let mut coordinator = SkeletonAnimationCoordinator::new();
        assert!(coordinator.register_idle_animation(clip(role), false));
        assert_eq!(coordinator.occupied_slots(), 1 << role);
    }
    for role in [7, 8, 9] {
        let mut coordinator = SkeletonAnimationCoordinator::new();
        assert!(!coordinator.register_idle_animation(clip(role), false));
        assert!(!coordinator.register_idle_animation_eager(clip(role)));
        assert!(!coordinator.register_idle_animation_matched(clip(role), 0.0, 4.0));
        coordinator.register_locomotion_animation(clip(role), 1.0, 4.0);
        coordinator.set_current_playback_rate(clip(role).id, 2.0);
        assert_eq!(coordinator.occupied_slots(), 0);
        assert!(coordinator.sample_joint(0).is_none());
    }
}

#[test]
fn explicit_eighth_role_preserves_playback_matched_holds_and_live_retarget() {
    let mut coordinator =
        SkeletonAnimationCoordinator::with_role_admission(AnimationRoleAdmission::NativeEight);
    assert!(coordinator.register_idle_animation_eager(clip(7)));
    coordinator.set_current_playback_rate(clip(7).id, 2.0);
    assert_eq!(
        coordinator.animations[7]
            .as_ref()
            .unwrap()
            .current_animation
            .as_ref()
            .unwrap()
            .playback_rate,
        2.0
    );
    coordinator.register_locomotion_animation(clip(8), 0.5, 4.0);
    coordinator.update(1.0);
    let transition = coordinator.animations[7]
        .as_ref()
        .unwrap()
        .transition
        .as_ref()
        .unwrap();
    assert!(AnimationSnapshot::from_transition(transition)
        .get_joint_transform(0)
        .is_none());
    assert!(AnimationSnapshot::from_transition_with_admission(
        transition,
        AnimationRoleAdmission::NativeEight
    )
    .get_joint_transform(0)
    .is_some());
    assert!(coordinator.register_idle_animation_matched(clip(9), 0.5, 4.0));
    assert!(coordinator.animations[7]
        .as_ref()
        .unwrap()
        .transition
        .is_some());
    coordinator.clear();
    let mut scratch = BonePoseScratch::default();
    coordinator.sample_pose(1, &mut scratch);
    assert!(scratch.get(0).is_none() && scratch.writer(0).is_none());
}

#[test]
fn snapshot_factories_and_facing_admission_keep_excluded_roles_out() {
    let seventh = clip(7);
    assert!(AnimationSnapshot::of_layers([&seventh])
        .get_joint_transform(0)
        .is_none());
    let enhanced = AnimationSnapshot::of_layers_with_admission(
        [&seventh],
        AnimationRoleAdmission::NativeEight,
    );
    assert!(enhanced.get_joint_transform(0).is_some());
    let context = SkeletonAnimationContext::new(seventh, LoopParams::low_priority_loop(), None);
    assert!(AnimationSnapshot::from_context(&context)
        .get_joint_transform(0)
        .is_none());
    assert!(AnimationSnapshot::from_context_with_admission(
        &context,
        AnimationRoleAdmission::NativeEight
    )
    .get_joint_transform(0)
    .is_some());
    let params = TransitionParams {
        facing: Some(enhanced),
        turn_toward_target: true,
        ..Default::default()
    };
    let called = Cell::new(false);
    let mut baseline = SkeletonAnimationCoordinator::new();
    assert!(!baseline.register_animation(
        clip(0),
        LoopParams::low_priority_loop(),
        Some(params.clone()),
        |_| {
            called.set(true);
            true
        }
    ));
    assert!(!called.get() && baseline.occupied_slots() == 0);
    let mut native =
        SkeletonAnimationCoordinator::with_role_admission(AnimationRoleAdmission::NativeEight);
    assert!(native.register_animation(
        clip(0),
        LoopParams::low_priority_loop(),
        Some(params),
        |_| true
    ));
}

#[test]
fn admitted_overlay_roles_override_resource_suffix_through_sampling_and_snapshots() {
    for role in [5, 6] {
        let mut owner =
            SkeletonAnimator::with_role_admission(role, AnimationRoleAdmission::ObservedSeven);
        owner.set_next_animation(
            SkeletonAnimationContext::new(clip(7), LoopParams::low_priority_loop(), None),
            None,
        );
        let context = owner.current_animation.as_ref().unwrap();
        assert_eq!(context.sampling_role, role);
        assert!(owner.get_joint_transform(0).is_some());
        let snapshot = AnimationSnapshot::from_context(context);
        assert_eq!(snapshot.source_roles, 1 << role);
        assert!(snapshot.get_joint_transform(0).is_some());
    }
}

#[test]
fn raw_context_tooling_keeps_its_sampling_and_completion_contract() {
    let mut context = SkeletonAnimationContext::new(
        clip(7),
        LoopParams {
            num_loops: Some(1),
            ..LoopParams::low_priority_loop()
        },
        None,
    );
    assert!(context.get_joint_transform(0).is_some());
    context.advance(10.0);
    assert!(context.is_done_looping());
    assert!(context.get_joint_transform(0).is_some());
}
