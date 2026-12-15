use super::prepared_motion_tests::{actor_with_membership, clip, role};
use super::*;
use crate::actor_motion::{
    ActorMotionClockPlugin, ActorMotionSystems, PlatformMotionClockPlugin, SharedMotionClock,
};
use crate::actor_pose::{ActorPosePlugin, ActorPosePlugins, MotionProducer};
use ffxi_actor::motion_clock::CappedClockSettings;
use ffxi_actor::motion_queue::MotionRequest;

fn app(producer: MotionProducer, platform_clock: bool) -> App {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<FfxiSkinRegistry>();
    let group = ActorPosePlugins.build().set(ActorPosePlugin {
        producer,
        ..Default::default()
    });
    if platform_clock {
        app.add_plugins(
            group
                .set(ActorMotionClockPlugin {
                    capped: Some(CappedClockSettings::default()),
                    initial_timestamp: 0,
                })
                .enable::<PlatformMotionClockPlugin>(),
        );
    } else {
        app.add_plugins(group);
    }
    app.add_systems(
        Update,
        tick_ffxi_render_actors.in_set(ActorMotionSystems::Pose),
    );
    app
}

/// An actor that already carries native chooser state, as a spawn path that posed it once would.
fn actor_with_legacy_idle(membership: Option<Vec<u16>>) -> FfxiRenderActor {
    let mut actor = actor_with_membership(membership);
    actor
        .coordinator
        .register_idle_animation_eager((*clip("idl0")).clone());
    actor
}

fn owner(app: &App, entity: Entity) -> &FfxiRenderActor {
    app.world().get::<FfxiRenderActor>(entity).unwrap()
}

fn sequence(app: &App) -> Option<u64> {
    app.world()
        .resource::<SharedMotionClock>()
        .publication()
        .map(|publication| publication.sequence)
}

#[test]
fn native_selection_never_hands_an_actor_to_the_prepared_owner() {
    let mut app = app(MotionProducer::Native, false);
    let entity = app
        .world_mut()
        .spawn(actor_with_legacy_idle(Some(vec![0])))
        .id();
    app.update();
    let actor = owner(&app, entity);
    assert!(actor.prepared_motions().is_none());
    assert!(actor.baseline_rejection().is_none());
    assert!(actor.coordinator.animations[0].is_some());
}

#[test]
fn baseline_selection_owns_each_actor_before_its_first_pose_pass() {
    let mut app = app(MotionProducer::Baseline, false);
    let entity = app
        .world_mut()
        .spawn(actor_with_legacy_idle(Some(vec![0])))
        .id();
    app.update();
    let actor = owner(&app, entity);
    assert!(actor.prepared_motions().is_some());
    assert!(actor.coordinator.animations.iter().all(Option::is_none));
    assert!(!actor.is_pose_idle());

    // Model or equipment replacement re-inserts the component on the same entity.
    let old = clip("old0");
    let weak = Arc::downgrade(&old);
    app.world_mut()
        .get_mut::<FfxiRenderActor>(entity)
        .unwrap()
        .prepared_motions_mut()
        .unwrap()
        .register(MotionRequest::new(role(0), old))
        .unwrap();
    app.world_mut()
        .entity_mut(entity)
        .insert(actor_with_legacy_idle(Some(vec![0])));
    assert!(weak.upgrade().is_none());
    app.update();
    let actor = owner(&app, entity);
    assert_eq!(actor.prepared_motions().unwrap().nodes(role(0)).len(), 0);
    assert!(actor.coordinator.animations.iter().all(Option::is_none));

    // Clear, disconnect and zone-out despawn actors; a respawn starts with a fresh owner.
    app.world_mut().despawn(entity);
    app.update();
    let next = app
        .world_mut()
        .spawn(actor_with_legacy_idle(Some(vec![0])))
        .id();
    app.update();
    assert!(owner(&app, next).prepared_motions().is_some());
    assert!(owner(&app, next)
        .coordinator
        .animations
        .iter()
        .all(Option::is_none));
}

#[test]
fn baseline_rejection_suppresses_legacy_composition() {
    let mut app = app(MotionProducer::Baseline, false);
    let entity = app.world_mut().spawn(actor_with_legacy_idle(None)).id();
    app.update();
    let actor = owner(&app, entity);
    assert!(actor.prepared_motions().is_none());
    assert!(actor.baseline_rejection().is_some());
    assert!(actor.coordinator.animations.iter().all(Option::is_none));
    assert!(!actor.is_pose_idle());

    // A native registration after the rejection is never advanced or composed.
    let pose = actor.world_pose.clone();
    app.world_mut()
        .get_mut::<FfxiRenderActor>(entity)
        .unwrap()
        .coordinator
        .register_idle_animation_eager((*clip("idl0")).clone());
    for _ in 0..3 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(100));
        app.update();
    }
    let actor = owner(&app, entity);
    let legacy = actor.coordinator.animations[0]
        .as_ref()
        .and_then(|slot| slot.current_animation.as_ref())
        .unwrap();
    assert_eq!(legacy.total_life_time, 0.0);
    assert_eq!(actor.world_pose, pose);
    assert_eq!(actor.last_clip, None);

    // An explicit return to native ownership clears the rejection; baseline selection then
    // evaluates the same resources again on the next pass.
    app.world_mut()
        .get_mut::<FfxiRenderActor>(entity)
        .unwrap()
        .disable_prepared_motion();
    assert!(owner(&app, entity).baseline_rejection().is_none());
    app.update();
    assert!(owner(&app, entity).baseline_rejection().is_some());
}

#[test]
fn platform_clock_publishes_once_per_frame_and_survives_queue_reset() {
    let mut app = app(MotionProducer::Baseline, true);
    let entity = app
        .world_mut()
        .spawn(actor_with_membership(Some(vec![0])))
        .id();
    // The divisor of two holds publication until two sixtieths of a second have passed.
    let pause = || std::thread::sleep(std::time::Duration::from_millis(40));
    pause();
    app.update();
    let first = sequence(&app).expect("the platform reading publishes");
    app.world_mut()
        .get_mut::<FfxiRenderActor>(entity)
        .unwrap()
        .prepared_motions_mut()
        .unwrap()
        .register(MotionRequest::new(role(0), clip("idl0")))
        .unwrap();
    pause();
    app.update();
    assert_eq!(sequence(&app), Some(first + 1));
    let actor = owner(&app, entity);
    let advanced = actor
        .prepared_motions()
        .unwrap()
        .nodes(role(0))
        .next()
        .unwrap()
        .key_clock;
    assert!(advanced > 0.0);
    assert!(actor.prepared_motion_error().is_none());

    // A zone change resets the actor's queue; the process-wide clock keeps its history.
    reset_actor_pose_state(
        &mut app.world_mut().get_mut::<FfxiRenderActor>(entity).unwrap(),
        1.0,
        None,
    );
    assert_eq!(
        owner(&app, entity)
            .prepared_motions()
            .unwrap()
            .nodes(role(0))
            .len(),
        0
    );
    assert_eq!(sequence(&app), Some(first + 1));
    pause();
    app.update();
    assert_eq!(sequence(&app), Some(first + 2));
}

#[test]
fn baseline_selection_requires_a_motion_clock() {
    let result = std::panic::catch_unwind(|| {
        let mut app = App::new();
        app.add_plugins(ActorPosePlugin {
            producer: MotionProducer::Baseline,
            ..Default::default()
        });
        app.finish();
    });
    assert!(result.is_err());
    let result = std::panic::catch_unwind(|| {
        let mut app = App::new();
        app.add_plugins(
            ActorPosePlugins
                .build()
                .enable::<PlatformMotionClockPlugin>(),
        );
        app.finish();
    });
    assert!(result.is_err());
}

#[test]
fn viewer_baseline_selection_composes_the_platform_clock() {
    let mut app = App::new();
    app.add_plugins(
        crate::ViewerCorePlugin::<()>::default()
            .with_motion_producer(MotionProducer::Baseline)
            .actor_pose_plugins(),
    );
    app.finish();
    assert!(app.is_plugin_added::<PlatformMotionClockPlugin>());
    let mut native = App::new();
    native.add_plugins(crate::ViewerCorePlugin::<()>::default().actor_pose_plugins());
    native.finish();
    assert!(!native.is_plugin_added::<PlatformMotionClockPlugin>());
}

#[test]
fn launch_selection_parses_and_reaches_the_viewer_core() {
    assert_eq!("native".parse(), Ok(MotionProducer::Native));
    assert_eq!("baseline".parse(), Ok(MotionProducer::Baseline));
    assert!("Baseline".parse::<MotionProducer>().is_err());
    let viewer = crate::ViewerPlugins::<()>::default();
    assert_eq!(viewer.motion_producer, MotionProducer::Native);
    let viewer = viewer.with_motion_producer(MotionProducer::Baseline);
    assert_eq!(viewer.motion_producer, MotionProducer::Baseline);
}
