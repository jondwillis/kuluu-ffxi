//! The actor that a target stage acts on while two routines run on one caster.

use super::*;
use bevy::ecs::system::RunSystemOnce;

#[test]
fn a_target_stage_acts_on_its_own_routines_target_before_the_casters_first_one() {
    let mut world = World::new();
    let victim = world.spawn_empty().id();
    let caster = world.spawn(ActionTarget(Some(victim))).id();
    for (routine_target, expected) in [(Some(caster), caster), (None, victim)] {
        let event = SchedulerStageEvent {
            identity: Default::default(),
            actor: caster,
            target: routine_target,
            stage: tests::stage(0, StageKind::FlinchOnTarget, 0, *b"flin"),
            scheduler: *b"main",
        };
        let acted_on = world
            .run_system_once(
                move |q_scheds: Query<&ActiveSchedulers>, q_target: Query<&ActionTarget>| {
                    stage_action_target(&event, &q_scheds, &q_target)
                },
            )
            .unwrap();
        assert_eq!(acted_on, Some(expected));
    }
}
