//! The stages that set a value of the routine's actor
//! (docs/charts/effects-stages-and-commands-ignored.md, "Body stages").

use bevy::prelude::*;
use ffxi_dat::scheduler::{BodyStage, StageKind};
use kuluu_render_actors::ffxi_actor_render::FfxiRenderRoot;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::nameplate_locator::{AnchorLift, MarkerPoint};

use super::{ActiveSchedulers, SchedulerStageEvent};

/// Marks a tracked actor whose model load and return from hiding start no auto-run generator.
/// Its routines still start them. It stays over a model change and goes with the actor.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoRunStartsOff;

/// Marks a tracked actor whose next death runs `1ead` in place of `dead`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecondDeathRoutine;

/// Marks a tracked actor whose landing feet all make a step, also in a pose without travel.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ForcedSteps {
    frames_left: f32,
    /// The routine that ran the stage.
    routine: u64,
}

/// Ends each [`ForcedSteps`] with its stage, or earlier with its routine.
pub fn end_forced_steps(
    time: Res<Time>,
    mut steps: Query<(Entity, &mut ForcedSteps, Option<&ActiveSchedulers>)>,
    mut commands: Commands,
) {
    for (entity, mut forced, routines) in &mut steps {
        forced.frames_left -= time.delta_secs() * ROUTINE_FPS;
        let runs = routines.is_some_and(|routines| routines.runs_instance(forced.routine));
        if forced.frames_left <= 0.0 || !runs {
            commands.entity(entity).try_remove::<ForcedSteps>();
        }
    }
}

/// Applies each [`BodyStage`] to the actor of its routine.
///
/// The auto-run starts of a model come before its `init` routine, so this runs after them: the
/// first model of an actor always starts its effects, whatever its `init` sets.
pub fn apply_body_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_root: Query<&FfxiRenderRoot>,
    mut commands: Commands,
) {
    for ev in events.read() {
        let StageKind::Body(stage) = ev.stage.stage.kind else {
            continue;
        };
        let mut actor = commands.entity(ev.actor);
        match stage {
            BodyStage::AutoRunStarts { off: true } => {
                actor.try_insert(AutoRunStartsOff);
            }
            BodyStage::AutoRunStarts { off: false } => {
                actor.try_remove::<AutoRunStartsOff>();
            }
            BodyStage::MarkerReference(reference) => {
                if let Ok(root) = q_root.get(ev.actor) {
                    actor.try_insert(MarkerPoint {
                        reference,
                        root: root.0,
                        offset: None,
                    });
                }
            }
            BodyStage::AnchorLift(value) => {
                actor.try_insert(AnchorLift {
                    rise: -value.get(),
                    frames_left: ev.stage.stage.duration_u32() as f32,
                    routine: ev.identity.routine_instance,
                });
            }
            BodyStage::DeathRoutine { second: true } => {
                actor.try_insert(SecondDeathRoutine);
            }
            BodyStage::DeathRoutine { second: false } => {
                actor.try_remove::<SecondDeathRoutine>();
            }
            BodyStage::ForcedSteps => {
                actor.try_insert(ForcedSteps {
                    frames_left: ev.stage.stage.duration_u32() as f32,
                    routine: ev.identity.routine_instance,
                });
            }
            // The model load reads the size from `init`, the only routine that sets it.
            BodyStage::Size(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::scheduler::{Scheduler, SCHEDULER_HEADER_LEN};

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_systems(Update, apply_body_stages);
        let actor = app.world_mut().spawn_empty().id();
        (app, actor)
    }

    fn fire(app: &mut App, actor: Entity, opcode: u8, duration: i16, value: u32) {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[opcode, 3, 0, 0, 0, 0]);
        body.extend_from_slice(&duration.to_le_bytes());
        body.extend_from_slice(&value.to_le_bytes());
        let stage = Scheduler::parse(*b"init", &body).unwrap().stages[0];
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: None,
            stage,
            scheduler: *b"init",
        });
        app.update();
    }

    #[test]
    fn the_auto_run_flag_lasts_until_a_stage_clears_it() {
        const AUTO_RUN_STARTS: u8 = 0x9A;
        let (mut app, actor) = app();
        let off = |app: &App| app.world().get::<AutoRunStartsOff>(actor).is_some();
        fire(&mut app, actor, AUTO_RUN_STARTS, 0, 1);
        assert!(off(&app));
        app.update();
        assert!(off(&app));
        fire(&mut app, actor, AUTO_RUN_STARTS, 0, 0);
        assert!(!off(&app));
    }

    #[test]
    fn the_marker_and_lift_stages_set_the_anchors_of_their_actor() {
        const MARKER_REFERENCE: u8 = 0x9E;
        const ANCHOR_LIFT: u8 = 0xB4;
        let (mut app, actor) = app();
        fire(&mut app, actor, MARKER_REFERENCE, 0, 30);
        assert!(app.world().get::<MarkerPoint>(actor).is_none(), "no model");
        let root = app.world_mut().spawn_empty().id();
        app.world_mut()
            .entity_mut(actor)
            .insert(FfxiRenderRoot(root));
        fire(&mut app, actor, MARKER_REFERENCE, 0, 30);
        let point = app.world().get::<MarkerPoint>(actor).unwrap();
        assert_eq!((point.reference, point.root), (30, root));
        fire(&mut app, actor, ANCHOR_LIFT, 600, (-1.5f32).to_bits());
        let lift = app.world().get::<AnchorLift>(actor).unwrap();
        assert_eq!((lift.rise, lift.frames_left), (1.5, 600.0));
    }

    #[test]
    fn the_death_choice_stays_and_forced_steps_end_with_their_routine() {
        const DEATH_ROUTINE: u8 = 0xAC;
        const FORCED_STEPS: u8 = 0xBC;
        let (mut app, actor) = app();
        app.init_resource::<Time>();
        fire(&mut app, actor, DEATH_ROUTINE, 0, 1);
        fire(&mut app, actor, FORCED_STEPS, 436, 0);
        assert!(app.world().get::<SecondDeathRoutine>(actor).is_some());
        assert!(app.world().get::<ForcedSteps>(actor).is_some());
        app.add_systems(Update, end_forced_steps);
        app.update();
        assert!(app.world().get::<ForcedSteps>(actor).is_none());
        fire(&mut app, actor, DEATH_ROUTINE, 0, 0);
        assert!(app.world().get::<SecondDeathRoutine>(actor).is_none());
    }
}
