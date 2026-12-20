use super::*;
use crate::actor_pose::{ActorPosePlugin, ActorPosePlugins};
use bevy::app::PluginGroup;

fn clip(id: &str) -> SkeletonAnimation {
    SkeletonAnimation {
        id: DatId::from_str(id),
        num_joints: 1,
        num_frames: 4,
        key_frame_duration: 1.0,
        key_frame_sets: [(0, vec![KeyFrameTransform::default(); 4])].into(),
        channel_markers: Default::default(),
    }
}

fn actor() -> FfxiRenderActor {
    render_actor_with_skeleton_clips(
        42,
        vec![
            clip("idl0"),
            clip("idl6"),
            clip("idl7"),
            clip("idl8"),
            clip("idl9"),
        ],
    )
}

#[test]
fn composition_binds_roles_before_initial_idle_and_bookkeeping() {
    for admission in [
        AnimationRoleAdmission::ObservedSeven,
        AnimationRoleAdmission::NativeEight,
    ] {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<FfxiSkinRegistry>();
        app.add_plugins(ActorPosePlugins.build().set(ActorPosePlugin {
            role_admission: admission,
            ..Default::default()
        }));
        app.add_systems(Update, tick_ffxi_render_actors);
        let id = app.world_mut().spawn(actor()).id();
        app.update();
        let observed = app.world().get::<FfxiRenderActor>(id).unwrap();
        assert_eq!(observed.role_admission(), admission);
        let expected = if admission == AnimationRoleAdmission::NativeEight {
            0xc1
        } else {
            0x41
        };
        assert_eq!(observed.coordinator.occupied_slots(), expected);
        assert_eq!(
            observed.registered_slots[7].is_some(),
            admission == AnimationRoleAdmission::NativeEight
        );
        assert_eq!(observed.pending_idle_registrations[7], None);
        app.world_mut().despawn(id);
        app.update();
        assert!(app.world().get_entity(id).is_err());
        let replacement = app.world_mut().spawn(actor()).id();
        app.update();
        let replacement = app.world().get::<FfxiRenderActor>(replacement).unwrap();
        assert_eq!(replacement.role_admission(), admission);
        assert_eq!(replacement.coordinator.occupied_slots(), expected);
    }
}

#[test]
fn omitted_role_plugin_selects_seven_roles_and_rejected_pending_never_registers() {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<FfxiSkinRegistry>();
    app.add_systems(Update, tick_ffxi_render_actors);
    let id = app.world_mut().spawn(actor()).id();
    app.update();
    let observed = app.world().get::<FfxiRenderActor>(id).unwrap();
    assert_eq!(
        observed.role_admission(),
        AnimationRoleAdmission::ObservedSeven
    );
    assert_eq!(observed.coordinator.occupied_slots(), 0x41);
    let mut coordinator = SkeletonAnimationCoordinator::new();
    let mut registered = [None; 8];
    let mut pending = [None; 8];
    pending[7] = Some((DatId::from_str("idl7"), false));
    retry_idle_registrations(
        &mut coordinator,
        &[clip("idl7")],
        &[],
        &mut registered,
        &mut pending,
    );
    assert_eq!(coordinator.occupied_slots(), 0);
    assert_eq!(registered, [None; 8]);
    assert_eq!(pending, [None; 8]);
}

#[test]
fn late_role_change_preserves_playheads_held_records_and_bookkeeping() {
    let mut actor = actor();
    actor
        .configure_role_admission(AnimationRoleAdmission::NativeEight)
        .unwrap();
    advance_actor_pose_standalone(&mut actor, 0.5, None);
    for role in [0, 6, 7] {
        actor
            .coordinator
            .register_locomotion_animation(clip(&format!("wlk{role}")), 0.75, 4.0);
    }
    actor.coordinator.update(0.5);
    let state = |actor: &FfxiRenderActor| {
        [0, 6, 7].map(|role| {
            let animator = actor.coordinator.animations[role].as_ref().unwrap();
            let transition = animator.transition.as_ref().unwrap();
            let sample = transition.get_joint_transform(0).unwrap();
            (
                animator.current_animation.as_ref().unwrap().current_frame,
                transition.progress(),
                sample.rotation,
                sample.translation,
                sample.scale,
            )
        })
    };
    let before = state(&actor);
    let registered = actor.registered_slots;
    let pending = actor.pending_idle_registrations;
    let current = actor.current_clip;
    assert_eq!(
        actor.configure_role_admission(AnimationRoleAdmission::NativeEight),
        Ok(())
    );
    assert_eq!(before, state(&actor));
    assert_eq!(
        actor.configure_role_admission(AnimationRoleAdmission::ObservedSeven),
        Err(RoleAdmissionChangeError {
            current: AnimationRoleAdmission::NativeEight,
            requested: AnimationRoleAdmission::ObservedSeven,
        })
    );
    assert_eq!(before, state(&actor));
    assert_eq!(registered, actor.registered_slots);
    assert_eq!(pending, actor.pending_idle_registrations);
    assert_eq!(current, actor.current_clip);
    actor.clear_motion_owner();
    assert!(actor.coordinator.animations.iter().all(Option::is_none));
    assert_eq!(actor.registered_slots, [None; 8]);
    assert_eq!(actor.pending_idle_registrations, [None; 8]);
    assert!(actor
        .configure_role_admission(AnimationRoleAdmission::ObservedSeven)
        .is_err());
    let mut replacement = self::actor();
    replacement
        .configure_role_admission(AnimationRoleAdmission::ObservedSeven)
        .unwrap();
    advance_actor_pose_standalone(&mut replacement, 0.5, None);
    assert_eq!(replacement.coordinator.occupied_slots(), 0x41);
}

#[test]
fn system_surfaces_a_late_conflict_without_advancing_the_old_owner() {
    let mut actor = actor();
    actor
        .configure_role_admission(AnimationRoleAdmission::NativeEight)
        .unwrap();
    advance_actor_pose_standalone(&mut actor, 0.5, None);
    let before = actor.coordinator.animations[7]
        .as_ref()
        .unwrap()
        .current_animation
        .as_ref()
        .unwrap()
        .current_frame;
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<FfxiSkinRegistry>();
    app.add_plugins(ActorPosePlugin::default());
    app.add_systems(Update, tick_ffxi_render_actors);
    let id = app.world_mut().spawn(actor).id();
    let mut unrelated = self::actor();
    unrelated.world_id = 43;
    let unrelated = app.world_mut().spawn(unrelated).id();
    app.update();
    assert_eq!(
        app.world()
            .get::<FfxiRenderActor>(unrelated)
            .unwrap()
            .coordinator
            .occupied_slots(),
        0x41
    );
    let actor = app.world().get::<FfxiRenderActor>(id).unwrap();
    assert_eq!(actor.role_admission(), AnimationRoleAdmission::NativeEight);
    assert_eq!(
        actor.coordinator.animations[7]
            .as_ref()
            .unwrap()
            .current_animation
            .as_ref()
            .unwrap()
            .current_frame,
        before
    );
}
