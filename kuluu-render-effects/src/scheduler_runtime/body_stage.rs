//! The stages that set a value of the routine's actor
//! (docs/charts/effects-stages-and-commands-ignored.md, "Body stages").

use bevy::prelude::*;
use ffxi_dat::scheduler::{BodyStage, StageKind};

use super::SchedulerStageEvent;

/// Marks a tracked actor whose model load and return from hiding start no auto-run generator.
/// Its routines still start them. It stays over a model change and goes with the actor.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoRunStartsOff;

/// Applies each [`BodyStage`] to the actor of its routine.
///
/// The auto-run starts of a model come before its `init` routine, so this runs after them: the
/// first model of an actor always starts its effects, whatever its `init` sets.
pub fn apply_body_stages(mut events: MessageReader<SchedulerStageEvent>, mut commands: Commands) {
    for ev in events.read() {
        let StageKind::Body(stage) = ev.stage.stage.kind else {
            continue;
        };
        let mut actor = commands.entity(ev.actor);
        match stage {
            BodyStage::AutoRunStarts { off: true } => actor.try_insert(AutoRunStartsOff),
            BodyStage::AutoRunStarts { off: false } => actor.try_remove::<AutoRunStartsOff>(),
        };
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
}
