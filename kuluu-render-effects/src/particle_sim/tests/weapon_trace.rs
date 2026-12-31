//! The ribbon of a weapon trace stage on a posed actor: where it draws and each way it ends
//! (docs/charts/effects-stages-and-commands-ignored.md).

use super::*;
use crate::ffxi_particle_material::DepthSortAnchor;
use crate::scheduler_runtime::{ActionAssets, ActiveSchedulers, RoutineWeaponTracePlugin};
use ffxi_dat::scheduler::{StageKind, TraceFade, WeaponTraceStage};
use ffxi_dat::weapon_trace::{TraceSample, WeaponTrace};
use kuluu_render_actors::cutscene_actor_state::EventActorReleased;
use kuluu_render_actors::despawn_sequence::{ActorDespawnSequence, DespawnPhase, SeenAlive};
use kuluu_render_actors::ffxi_actor_render::{FfxiRenderRoot, PopTeardown};
use kuluu_render_core::snapshot::EventLog;

const OUTER: Vec3 = Vec3::new(1.0, -2.0, 3.0);
const ACTOR_AT: Vec3 = Vec3::new(10.0, 0.0, -5.0);
const COLOR: [u8; 4] = [128, 128, 128, 64];
/// Three samples from frame 0 at one motion frame for each tick.
const DRAWN_AFTER: usize = 3;

/// A blade that stands still at [`OUTER`].
fn still_trace() -> WeaponTrace {
    let sample = TraceSample {
        outer: OUTER.to_array(),
        inner: Vec3::ZERO.to_array(),
    };
    WeaponTrace::new(30, 0, 30, vec![sample; 3])
}

fn trace_app() -> App {
    let mut app = particle_app();
    app.init_resource::<Time>()
        .init_resource::<EventLog>()
        .add_plugins(RoutineWeaponTracePlugin);
    app
}

fn updates(app: &mut App, count: usize) {
    for _ in 0..count {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 30.0));
        app.update();
    }
}

/// Starts the ribbon of trace `b0a?` on `actor`.
fn start(app: &mut App, actor: Entity, outer_alpha_fade: f32) {
    let mut stage = particle_stage(*b"b0a?");
    stage.stage.duration_frames = 60;
    let fade = TraceFade {
        outer_alpha: outer_alpha_fade,
        inner_alpha: outer_alpha_fade,
        ..Default::default()
    };
    stage.stage.kind = StageKind::WeaponTrace(WeaponTraceStage::new(COLOR, COLOR, false, 0, fade));
    app.world_mut().write_message(SchedulerStageEvent {
        identity: Default::default(),
        actor,
        target: None,
        stage,
        scheduler: *b"main",
    });
}

fn blade_actor(app: &mut App) -> Entity {
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let actor = spawn_posed_actor(app, &skeleton, &pose, ACTOR_AT);
    app.world_mut().entity_mut(actor).insert(ActionAssets {
        weapon_traces: vec![(*b"b0a0", std::sync::Arc::new(still_trace()))],
        ..Default::default()
    });
    actor
}

/// An actor whose ribbon does not fade and is drawn.
fn drawn_ribbon() -> (App, Entity) {
    let mut app = trace_app();
    let actor = blade_actor(&mut app);
    start(&mut app, actor, 0.0);
    updates(&mut app, DRAWN_AFTER);
    assert_eq!(visible(&mut app).len(), 1);
    (app, actor)
}

/// The sort anchor of each ribbon that draws.
fn visible(app: &mut App) -> Vec<Vec3> {
    app.world_mut()
        .query::<(&DepthSortAnchor, &Visibility)>()
        .iter(app.world())
        .filter(|(_, visibility)| **visibility != Visibility::Hidden)
        .map(|(anchor, _)| anchor.0)
        .collect()
}

fn ribbons(app: &mut App) -> usize {
    app.world_mut()
        .query::<&DepthSortAnchor>()
        .iter(app.world())
        .count()
}

#[test]
fn a_ribbon_draws_at_the_blade_and_stays_there() {
    let mut app = trace_app();
    let actor = blade_actor(&mut app);
    start(&mut app, actor, 0.0);
    updates(&mut app, DRAWN_AFTER - 1);
    assert_eq!((ribbons(&mut app), visible(&mut app).len()), (1, 0));
    updates(&mut app, 1);
    let turned = Vec3::new(OUTER.z, OUTER.y, -OUTER.x);
    let blade = ACTOR_AT + kuluu_render_core::coords::ffxi_to_bevy_basis() * turned;
    let drawn = visible(&mut app);
    assert!(drawn[0].abs_diff_eq(blade, 1e-4), "{drawn:?} {blade}");

    app.world_mut()
        .get_mut::<Transform>(actor)
        .unwrap()
        .translation += Vec3::X * 20.0;
    updates(&mut app, 1);
    assert_eq!(visible(&mut app), drawn);
}

#[test]
fn a_stage_without_its_trace_starts_nothing() {
    let mut app = trace_app();
    let actor = blade_actor(&mut app);
    app.world_mut().entity_mut(actor).remove::<ActionAssets>();
    start(&mut app, actor, 0.0);
    updates(&mut app, 1);
    assert_eq!(ribbons(&mut app), 0);
}

#[test]
fn an_actor_without_a_pose_holds_the_ribbon() {
    let mut app = trace_app();
    let actor = app.world_mut().spawn(Transform::IDENTITY).id();
    app.world_mut().entity_mut(actor).insert(ActionAssets {
        weapon_traces: vec![(*b"b0a0", std::sync::Arc::new(still_trace()))],
        ..Default::default()
    });
    start(&mut app, actor, 0.0);
    updates(&mut app, 2 * DRAWN_AFTER);
    assert_eq!((ribbons(&mut app), visible(&mut app).len()), (1, 0));
}

#[test]
fn a_faded_ribbon_goes() {
    let mut app = trace_app();
    let actor = blade_actor(&mut app);
    start(&mut app, actor, 16.0);
    updates(&mut app, DRAWN_AFTER);
    assert_eq!(ribbons(&mut app), 1);
    updates(&mut app, 4);
    assert_eq!(ribbons(&mut app), 0);
}

// The reference links the ribbon to its actor and not to the routine.
#[test]
fn a_ribbon_outlives_its_routine() {
    let (mut app, actor) = drawn_ribbon();
    app.world_mut()
        .entity_mut(actor)
        .remove::<(ActiveSchedulers, ActionAssets)>();
    updates(&mut app, 5);
    assert_eq!(visible(&mut app).len(), 1);
}

#[test]
fn a_ribbon_goes_with_its_actor() {
    let (mut app, actor) = drawn_ribbon();
    app.world_mut().entity_mut(actor).despawn();
    updates(&mut app, 1);
    assert_eq!(ribbons(&mut app), 0);
}

#[test]
fn a_ribbon_goes_when_the_model_changes() {
    let (mut app, actor) = drawn_ribbon();
    let model = app.world_mut().spawn_empty().id();
    app.world_mut()
        .entity_mut(actor)
        .insert(FfxiRenderRoot(model));
    updates(&mut app, 1);
    assert_eq!(ribbons(&mut app), 0);
}

#[test]
fn a_ribbon_goes_when_a_dead_mob_disappears() {
    let (mut app, actor) = drawn_ribbon();
    let at = |phase| ActorDespawnSequence {
        elapsed: 0.0,
        phase,
    };
    app.world_mut()
        .entity_mut(actor)
        .insert((SeenAlive, at(DespawnPhase::Fade)));
    updates(&mut app, 1);
    assert_eq!(ribbons(&mut app), 1);
    app.world_mut()
        .entity_mut(actor)
        .insert(at(DespawnPhase::Disappeared));
    updates(&mut app, 1);
    assert_eq!(ribbons(&mut app), 0);
}

#[test]
fn a_ribbon_goes_when_its_actor_pops_or_an_event_releases_it() {
    let (mut app, actor) = drawn_ribbon();
    app.world_mut().entity_mut(actor).insert(PopTeardown);
    updates(&mut app, 1);
    assert_eq!(ribbons(&mut app), 0);

    let (mut app, actor) = drawn_ribbon();
    app.world_mut().entity_mut(actor).insert(EventActorReleased);
    updates(&mut app, 1);
    assert_eq!(ribbons(&mut app), 0);
}

#[test]
fn a_zone_change_or_a_disconnect_ends_every_ribbon() {
    use kuluu_snapshot::ViewerEvent;
    for event in [
        ViewerEvent::ZoneChanged {
            from: Some(1),
            to: 2,
        },
        ViewerEvent::Disconnected {
            reason: String::new(),
        },
    ] {
        let (mut app, _) = drawn_ribbon();
        app.world_mut().resource_mut::<EventLog>().push(event);
        updates(&mut app, 1);
        assert_eq!(ribbons(&mut app), 0);
    }
}
