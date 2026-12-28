use super::*;
use crate::actor_motion::{
    ActorMotionClockPlugin, MotionClockReadings, PreparedMotionError, SharedMotionClock,
};
use crate::actor_pose::ActorPosePlugins;
use ffxi_actor::motion_clock::{
    CappedClockSettings, CappedMotionClock, ClockReadings, MotionTimestamp,
};
use ffxi_actor::motion_queue::{MotionRequest, MotionRole};
use ffxi_dat::skel::Joint;

pub(super) fn actor_with_membership(membership: Option<Vec<u16>>) -> FfxiRenderActor {
    let skeleton = Skeleton {
        id: DatId::from_str("test"),
        joints: vec![Joint {
            parent: None,
            rotation: Quat::IDENTITY.to_array(),
            translation: [0.0; 3],
        }],
        references: Vec::new(),
        bounding_boxes: Vec::new(),
        look_at_limits: Vec::new(),
    };
    let mut loaded = empty_loaded_actor(skeleton, None);
    loaded.skel_meshes = vec![SkelMesh {
        id: DatId::from_str("test"),
        meshes: Vec::new(),
        occlude_type: 0,
        motion_membership: membership,
    }];
    make_render_actor(&loaded, 0, Vec::new(), 42, 0.0, 1.0)
}
pub(super) fn clip(id: &str) -> Arc<SkeletonAnimation> {
    Arc::new(SkeletonAnimation {
        id: DatId::from_str(id),
        num_joints: 1,
        num_frames: 5,
        key_frame_duration: 1.0,
        key_frame_sets: [(
            0,
            (0..5)
                .map(|key| KeyFrameTransform {
                    translation: [key as f32, 0.0, 0.0],
                    rotation: Quat::from_rotation_y(key as f32 * 0.1).to_array(),
                    ..Default::default()
                })
                .collect(),
        )]
        .into(),
        channel_markers: HashMap::new(),
    })
}
pub(super) fn role(index: usize) -> MotionRole {
    MotionRole::try_from(index).unwrap()
}
fn register(actor: &mut FfxiRenderActor, animation: Arc<SkeletonAnimation>) {
    actor
        .prepared_motions_mut()
        .unwrap()
        .register(MotionRequest::new(role(0), animation))
        .unwrap();
}
fn app(clock: bool) -> App {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<FfxiSkinRegistry>();
    if clock {
        app.add_plugins(ActorPosePlugins);
    }
    app.add_systems(
        Update,
        tick_ffxi_render_actors.in_set(crate::actor_motion::ActorMotionSystems::Pose),
    );
    app
}
fn publish(app: &mut App, clock: &mut CappedMotionClock, millis: u32) {
    let t = MotionTimestamp(millis);
    let frame = clock
        .publish(
            ClockReadings {
                sample: t,
                budget: t,
                reset: t,
            },
            CappedClockSettings::default(),
        )
        .unwrap();
    app.world_mut()
        .resource_mut::<SharedMotionClock>()
        .publish_external(frame)
        .unwrap();
}
fn key(actor: &FfxiRenderActor) -> f32 {
    actor
        .prepared_motions()
        .unwrap()
        .nodes(role(0))
        .next()
        .unwrap()
        .key_clock
}

#[test]
fn named_requests_require_prepared_ownership_and_run_before_pose() {
    use crate::actor_motion::ActorMotionSystems;
    use ffxi_actor::named_motion::{
        MotionDirectory, MotionResource, MotionSource, NamedMotionPolicy, NamedMotionRequest,
        NamedMotionSources,
    };
    let animation = clip("idl0");
    let mut actor = actor_with_membership(Some(vec![0]));
    let resources = [MotionResource {
        clip: animation.clone(),
        role: role(0),
    }];
    let directories = [MotionDirectory {
        resources: &resources,
    }];
    let sources = NamedMotionSources {
        fallback: Some(MotionSource {
            ready: true,
            directories: &directories,
        }),
        ..Default::default()
    };
    let request = NamedMotionRequest::new(DatId::from_str("idl?"));
    assert!(actor
        .request_prepared_motion(&request, &sources, NamedMotionPolicy::default())
        .is_none());
    assert!(actor.prepared_motions().is_none());
    actor.enable_prepared_motion().unwrap();
    let mut control = actor_with_membership(Some(vec![0]));
    control.enable_prepared_motion().unwrap();
    let mut app = app(true);
    let named = app.world_mut().spawn(actor).id();
    let direct = app.world_mut().spawn(control).id();
    let mut submissions = 0;
    app.add_systems(
        Update,
        (move |mut actors: Query<&mut FfxiRenderActor>| {
            if submissions == 2 {
                return;
            }
            submissions += 1;
            let resources = [MotionResource {
                clip: animation.clone(),
                role: role(0),
            }];
            let directories = [MotionDirectory {
                resources: &resources,
            }];
            let sources = NamedMotionSources {
                fallback: Some(MotionSource {
                    ready: true,
                    directories: &directories,
                }),
                ..Default::default()
            };
            let mut request = NamedMotionRequest::new(DatId::from_str("idl?"));
            request.incoming_duration = 4.0;
            let result = actors
                .get_mut(named)
                .unwrap()
                .request_prepared_motion(&request, &sources, NamedMotionPolicy::default())
                .unwrap();
            assert_eq!(result.attempted_roles, 1);
            assert_eq!(result.registered.len(), 1);
            assert!(result.errors.is_empty());
            let mut request = MotionRequest::new(role(0), animation.clone());
            request.incoming_duration = 4.0;
            actors
                .get_mut(direct)
                .unwrap()
                .prepared_motions_mut()
                .unwrap()
                .register(request)
                .unwrap();
        })
        .in_set(ActorMotionSystems::Requests),
    );
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    publish(&mut app, &mut clock, 34);
    app.update();
    assert_eq!(key(app.world().get::<FfxiRenderActor>(named).unwrap()), 1.0);
    app.update();
    assert_eq!(
        app.world()
            .get::<FfxiRenderActor>(named)
            .unwrap()
            .prepared_motions()
            .unwrap()
            .nodes(role(0))
            .len(),
        2
    );
    publish(&mut app, &mut clock, 68);
    app.update();
    let named = app.world().get::<FfxiRenderActor>(named).unwrap();
    let direct = app.world().get::<FfxiRenderActor>(direct).unwrap();
    assert_eq!(named.world_pose, direct.world_pose);
    assert_eq!(
        named.prepared_frame().unwrap().record(0).unwrap().rotation,
        direct.prepared_frame().unwrap().record(0).unwrap().rotation
    );
    assert!(named.coordinator.animations.iter().all(Option::is_none));
    assert!(named.prepared_motion_error().is_none());
}

#[test]
fn runtime_publication_is_shared_and_render_updates_do_not_double_advance() {
    let mut app = app(true);
    let mut actors = Vec::new();
    let animation = clip("idl0");
    for _ in 0..2 {
        let mut actor = actor_with_membership(Some(vec![0]));
        actor
            .coordinator
            .register_idle_animation_eager((*animation).clone());
        actor.enable_prepared_motion().unwrap();
        assert!(actor.coordinator.animations.iter().all(Option::is_none));
        register(&mut actor, animation.clone());
        actors.push(app.world_mut().spawn(actor).id());
    }
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    publish(&mut app, &mut clock, 34);
    app.update();
    for entity in &actors {
        let actor = app.world().get::<FfxiRenderActor>(*entity).unwrap();
        assert_eq!(key(actor), 1.0);
        assert_eq!(
            actor
                .prepared_frame()
                .unwrap()
                .record(0)
                .unwrap()
                .translation[0],
            1.0
        );
        assert_eq!(actor.world_pose[0].transform_point3(Vec3::ZERO).x, 0.0);
        assert!(actor.world_pose[0]
            .transform_vector3(Vec3::Z)
            .abs_diff_eq(Quat::from_rotation_y(0.1) * Vec3::Z, 1e-6));
        assert!(actor.coordinator.animations.iter().all(Option::is_none));
        assert!(actor.prepared_motion_error().is_none());
    }
    app.update();
    app.update();
    assert_eq!(
        key(app.world().get::<FfxiRenderActor>(actors[0]).unwrap()),
        1.0
    );
    publish(&mut app, &mut clock, 68);
    app.update();
    for entity in &actors {
        assert_eq!(
            key(app.world().get::<FfxiRenderActor>(*entity).unwrap()),
            2.0
        );
    }
    let shared = app
        .world()
        .resource::<SharedMotionClock>()
        .publication()
        .unwrap()
        .sequence;
    app.world_mut().despawn(actors[0]);
    app.update();
    assert_eq!(
        app.world()
            .resource::<SharedMotionClock>()
            .publication()
            .unwrap()
            .sequence,
        shared
    );
    assert_eq!(
        key(app.world().get::<FfxiRenderActor>(actors[1]).unwrap()),
        2.0
    );
}

#[test]
fn omission_reports_missing_clock_without_legacy_fallback() {
    let mut app = app(false);
    let mut actor = actor_with_membership(Some(vec![0]));
    actor.enable_prepared_motion().unwrap();
    register(&mut actor, clip("idl0"));
    let entity = app.world_mut().spawn(actor).id();
    app.update();
    let actor = app.world().get::<FfxiRenderActor>(entity).unwrap();
    assert_eq!(
        actor.prepared_motion_error(),
        Some(&PreparedMotionError::MissingClock)
    );
    assert_eq!(key(actor), 0.0);
    assert!(actor.coordinator.animations.iter().all(Option::is_none));
}

#[test]
fn admission_failure_preserves_the_native_owner() {
    let mut actor = actor_with_membership(None);
    actor
        .coordinator
        .register_idle_animation_eager((*clip("idl0")).clone());
    assert!(actor.enable_prepared_motion().is_err());
    assert!(actor.prepared_motions().is_none());
    assert!(actor.coordinator.animations[0].is_some());
}

#[test]
fn reset_and_deactivation_release_requests_and_preserve_shared_time() {
    let mut app = app(true);
    let animation = clip("idl0");
    let weak = Arc::downgrade(&animation);
    let mut actor = actor_with_membership(Some(vec![0]));
    actor.enable_prepared_motion().unwrap();
    register(&mut actor, animation.clone());
    drop(animation);
    let entity = app.world_mut().spawn(actor).id();
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    publish(&mut app, &mut clock, 34);
    app.update();
    let sequence = app
        .world()
        .resource::<SharedMotionClock>()
        .publication()
        .unwrap()
        .sequence;
    let mut actor = app.world_mut().get_mut::<FfxiRenderActor>(entity).unwrap();
    reset_actor_pose_state(&mut actor, 1.0, None);
    assert!(weak.upgrade().is_none());
    assert_eq!(actor.prepared_motions().unwrap().nodes(role(0)).len(), 0);
    assert_eq!(actor.world_pose[0], Mat4::IDENTITY);
    register(&mut actor, clip("idl0"));
    actor.disable_prepared_motion();
    assert!(actor.prepared_motions().is_none());
    assert!(actor.prepared_motion_error().is_none());
    assert_eq!(
        app.world()
            .resource::<SharedMotionClock>()
            .publication()
            .unwrap()
            .sequence,
        sequence
    );
}

#[test]
fn capped_clock_preparation_runs_before_pose_and_rejects_duplicate_inputs() {
    let mut app = app(false);
    app.add_plugins(ActorMotionClockPlugin {
        capped: Some(CappedClockSettings::default()),
        initial_timestamp: 0,
    });
    let mut actor = actor_with_membership(Some(vec![0]));
    actor.enable_prepared_motion().unwrap();
    register(&mut actor, clip("idl0"));
    let entity = app.world_mut().spawn(actor).id();
    let t = MotionTimestamp(34);
    let reading = ClockReadings {
        sample: t,
        budget: t,
        reset: t,
    };
    let mut input = app.world_mut().resource_mut::<MotionClockReadings>();
    input.submit(reading).unwrap();
    assert!(input.submit(reading).is_err());
    app.update();
    assert_eq!(
        key(app.world().get::<FfxiRenderActor>(entity).unwrap()),
        1.0
    );
    let t = MotionTimestamp(35);
    app.world_mut()
        .resource_mut::<MotionClockReadings>()
        .submit(ClockReadings {
            sample: t,
            budget: t,
            reset: t,
        })
        .unwrap();
    app.update();
    assert_eq!(
        key(app.world().get::<FfxiRenderActor>(entity).unwrap()),
        1.0
    );
    assert_eq!(
        app.world().resource::<SharedMotionClock>().error(),
        Some(crate::actor_motion::ClockDriverError::Timing(
            ffxi_actor::motion_clock::ClockError::PacingRequired
        ))
    );
}

#[test]
fn prepared_raw_records_reach_the_final_pose_without_writer_claims() {
    use ffxi_dat::skel_anim::JointChannelMarkers;
    let mut app = app(true);
    let mut actor = actor_with_membership(Some(vec![0]));
    actor.enable_prepared_motion().unwrap();
    let mut animation = (*clip("cor4")).clone();
    animation.channel_markers.insert(
        0,
        JointChannelMarkers {
            translation: [true, false, false],
            ..Default::default()
        },
    );
    for record in animation.key_frame_sets.get_mut(&0).unwrap() {
        record.rotation = [0.5, 0.0, 0.0, 1.0];
    }
    actor
        .prepared_motions_mut()
        .unwrap()
        .register(MotionRequest::new(role(4), Arc::new(animation)))
        .unwrap();
    let entity = app.world_mut().spawn(actor).id();
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    publish(&mut app, &mut clock, 34);
    app.update();
    let actor = app.world().get::<FfxiRenderActor>(entity).unwrap();
    assert_eq!(actor.prepared_frame().unwrap().writer(0), None);
    assert_eq!(
        actor.prepared_frame().unwrap().record(0).unwrap().rotation,
        [0.5, 0.0, 0.0, 1.0]
    );
    assert_ne!(actor.world_pose[0], Mat4::IDENTITY);
}

#[test]
fn clock_omission_preserves_matrix_plugin_and_native_actors() {
    let mut app = app(false);
    app.add_plugins(ActorPosePlugins.build().disable::<ActorMotionClockPlugin>());
    assert!(!app.world().contains_resource::<SharedMotionClock>());
    let entity = app
        .world_mut()
        .spawn(actor_with_membership(Some(vec![0])))
        .id();
    app.update();
    assert_eq!(
        app.world()
            .get::<FfxiRenderActor>(entity)
            .unwrap()
            .pose_policy(),
        PosePolicy::ACTOR_BASELINE
    );
}

#[test]
fn actor_clock_gate_preserves_clock_but_allows_weight_retirement() {
    let mut app = app(true);
    let mut actor = actor_with_membership(Some(vec![0]));
    actor.enable_prepared_motion().unwrap();
    register(&mut actor, clip("idl0"));
    let mut request = MotionRequest::new(role(0), clip("ded0"));
    request.incoming_duration = 4.0;
    actor
        .prepared_motions_mut()
        .unwrap()
        .register(request)
        .unwrap();
    actor.set_prepared_motion_clock_allowed(false);
    let entity = app.world_mut().spawn(actor).id();
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    publish(&mut app, &mut clock, 34);
    app.update();
    let actor = app.world().get::<FfxiRenderActor>(entity).unwrap();
    let states: Vec<_> = actor.prepared_motions().unwrap().nodes(role(0)).collect();
    assert!(states.iter().all(|node| node.key_clock == 0.0));
    assert_eq!(states[1].sample_weight, 0.5);
    assert!(!actor.is_pose_idle());
    let mut actor = app.world_mut().get_mut::<FfxiRenderActor>(entity).unwrap();
    actor.set_prepared_motion_clock_allowed(true);
    publish(&mut app, &mut clock, 68);
    app.update();
    let actor = app.world().get::<FfxiRenderActor>(entity).unwrap();
    assert_eq!(key(actor), 1.0);
}

#[test]
fn capped_driver_has_exclusive_publication_ownership() {
    let mut app = app(false);
    app.add_plugins(ActorMotionClockPlugin {
        capped: Some(CappedClockSettings::default()),
        initial_timestamp: 0,
    });
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    let t = MotionTimestamp(34);
    let frame = clock
        .publish(
            ClockReadings {
                sample: t,
                budget: t,
                reset: t,
            },
            CappedClockSettings::default(),
        )
        .unwrap();
    assert_eq!(
        app.world_mut()
            .resource_mut::<SharedMotionClock>()
            .publish_external(frame),
        Err(crate::actor_motion::PublicationError::CappedDriverOwnsPublication)
    );
}

#[test]
fn model_replacement_releases_old_requests_and_rebuilds_admission() {
    let mut app = app(true);
    let animation = clip("idl0");
    let weak = Arc::downgrade(&animation);
    let mut actor = actor_with_membership(Some(vec![0]));
    actor.enable_prepared_motion().unwrap();
    register(&mut actor, animation);
    let entity = app.world_mut().spawn(actor).id();
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    publish(&mut app, &mut clock, 34);
    app.update();
    let sequence = app
        .world()
        .resource::<SharedMotionClock>()
        .publication()
        .unwrap()
        .sequence;
    app.world_mut()
        .entity_mut(entity)
        .insert(actor_with_membership(None));
    assert!(weak.upgrade().is_none());
    assert!(app
        .world_mut()
        .get_mut::<FfxiRenderActor>(entity)
        .unwrap()
        .enable_prepared_motion()
        .is_err());
    app.world_mut()
        .entity_mut(entity)
        .insert(actor_with_membership(Some(vec![0])));
    let mut actor = app.world_mut().get_mut::<FfxiRenderActor>(entity).unwrap();
    actor.enable_prepared_motion().unwrap();
    assert_eq!(
        actor.prepared_motions_mut().unwrap().drain_events().count(),
        0
    );
    register(&mut actor, clip("new0"));
    app.update();
    let actor = app.world().get::<FfxiRenderActor>(entity).unwrap();
    assert_eq!(key(actor), 1.0);
    assert_eq!(actor.last_clip, Some(DatId::from_str("new0")));
    assert_eq!(
        app.world()
            .resource::<SharedMotionClock>()
            .publication()
            .unwrap()
            .sequence,
        sequence
    );
}

// A skill routine starts two Motion stages on one frame for the two halves of a model: Final Exam's
// `mot1` starts `wz10` (body) and `wz11` (six extra bones) together.
#[test]
fn motion_stages_of_one_family_on_one_frame_keep_both_clips() {
    let local: Vec<SkeletonAnimation> = ["wz10", "wz11", "wz20"]
        .into_iter()
        .map(|id| (*clip(id)).clone())
        .collect();
    let local_clips: &[SkeletonAnimation] = &local;
    let stage = || CompletionMotion {
        local_clips,
        duration_frames: 80.0,
        max_loops: 1,
        transition_in: HalfFrames::ZERO,
        transition_out: HalfFrames::ZERO,
        clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
    };
    let held = |actor: &FfxiRenderActor| {
        let mut ids: Vec<String> = actor.action_clips.iter().map(|c| c.id.as_str()).collect();
        ids.sort();
        (actor.active_action_clip().map(|id| id.as_str()), ids)
    };

    let mut actor = actor_with_membership(Some(vec![0]));
    actor.begin_completion_motion(DatId::from_name(b"wz10"), stage());
    actor.begin_completion_motion(DatId::from_name(b"wz11"), stage());
    assert_eq!(
        held(&actor),
        (
            Some("wz1?".to_string()),
            vec!["wz10".to_string(), "wz11".to_string()]
        )
    );

    motion_selection::select_motion(&mut actor, 1.0, false, None);
    actor.begin_completion_motion(DatId::from_name(b"wz20"), stage());
    assert_eq!(
        held(&actor),
        (Some("wz20".to_string()), vec!["wz20".to_string()])
    );
}
