//! The counter swing. A model's `cnt0` routine names no motion: its first stage
//! ([`COUNTER_SWING_OPCODE`]) starts one of the actor's own counter routines, chosen when the
//! stage runs.
//!
//! FFXiMain.dll 30261102_0, stage handler VA 0x1005A854: a still actor starts `cni0`. A moving
//! monster, or a moving actor in free run, starts `cnf0`. Any other moving actor starts the
//! routine for its movement bucket: `cnf0`, `cnr0`, `cnb0` or `cnl0`. The name resolves on that
//! actor, with no second choice when the model lacks it.

use super::*;
use ffxi_actor::actor_state::{movement_direction, Direction};
use ffxi_dat::scheduler::COUNTER_SWING_OPCODE;
use kuluu_render_actors::combat_stance::{EntityMotion, MotionSample};
use kuluu_render_core::components::WorldEntity;
use kuluu_snapshot::EntityKind;

const STILL: [u8; 4] = *b"cni0";
const FRONT: [u8; 4] = *b"cnf0";
const RIGHT: [u8; 4] = *b"cnr0";
const BACK: [u8; 4] = *b"cnb0";
const LEFT: [u8; 4] = *b"cnl0";

/// The counter routine of an actor of `kind` in motion state `sample`. An actor in free run turns
/// its body onto its travel, so its bucket is already the front one.
fn counter_routine(kind: EntityKind, sample: Option<&MotionSample>) -> [u8; 4] {
    let Some(sample) = sample.filter(|s| s.moving) else {
        return STILL;
    };
    if matches!(kind, EntityKind::Mob | EntityKind::Pet) {
        return FRONT;
    }
    match movement_direction(sample.forward_component, sample.strafe_component) {
        Direction::None | Direction::Forward => FRONT,
        Direction::Right => RIGHT,
        Direction::Backward => BACK,
        Direction::Left => LEFT,
    }
}

/// Starts the counter routine each fired counter-swing stage chooses, on the stage's own actor and
/// aimed at the stage's target.
pub(super) fn dispatch_counter_swing_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    motion: Res<EntityMotion>,
    q_world: Query<&WorldEntity>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut q_active: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    global: Option<Res<GlobalEffectDir>>,
    mut commands: Commands,
) {
    for ev in events.read() {
        if ev.stage.stage.raw_type != COUNTER_SWING_OPCODE {
            continue;
        }
        let Ok(world) = q_world.get(ev.actor) else {
            continue;
        };
        let routine = counter_routine(world.kind, motion.by_id.get(&world.id));
        run_child_routine_on(
            ev.actor,
            &routine,
            ev.target,
            &q_children,
            &q_render,
            &mut q_active,
            &mut pending_inserts,
            global.as_deref(),
            &mut commands,
        );
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_active, &mut commands);
}

#[cfg(test)]
mod tests {
    use super::super::caster_link_tests::{end, record, scheduler};
    use super::*;
    use ffxi_dat::scheduler::StageKind;

    const MOB: u32 = 7;

    fn sample(forward: f32, strafe: f32) -> MotionSample {
        MotionSample {
            last_pos: Vec3::ZERO,
            speed: forward.hypot(strafe),
            forward_component: forward,
            strafe_component: strafe,
            last_heading_rad: 0.0,
            heading_rate: 0.0,
            smooth_vx: 0.0,
            smooth_vz: 0.0,
            moving: forward != 0.0 || strafe != 0.0,
        }
    }

    #[test]
    fn a_still_actor_counters_in_place_and_a_player_counters_along_its_travel() {
        let pick = |kind, forward, strafe| counter_routine(kind, Some(&sample(forward, strafe)));
        assert_eq!(counter_routine(EntityKind::Mob, None), STILL);
        assert_eq!(pick(EntityKind::Pc, 0.0, 0.0), STILL);
        assert_eq!(pick(EntityKind::Pc, 5.0, 0.0), FRONT);
        assert_eq!(pick(EntityKind::Pc, 0.0, 5.0), RIGHT);
        assert_eq!(pick(EntityKind::Pc, -5.0, 0.0), BACK);
        assert_eq!(pick(EntityKind::Pc, 0.0, -5.0), LEFT);
    }

    #[test]
    fn a_moving_monster_always_takes_the_front_routine() {
        for (forward, strafe) in [(5.0, 0.0), (0.0, 5.0), (-5.0, 0.0), (0.0, -5.0)] {
            assert_eq!(
                counter_routine(EntityKind::Mob, Some(&sample(forward, strafe))),
                FRONT
            );
        }
    }

    #[derive(Resource, Default)]
    struct Clips(Vec<[u8; 4]>);

    fn capture_clips(mut reader: MessageReader<SchedulerStageEvent>, mut clips: ResMut<Clips>) {
        clips.0.extend(
            reader
                .read()
                .filter(|ev| ev.stage.stage.kind == StageKind::Motion)
                .map(|ev| ev.stage.stage.id),
        );
    }

    /// The damage callback starts `cnt0`, and `cnt0`'s stage starts `cni0`. The reference runs
    /// both in the callback's update (docs/charts/combat-counter-swing-start.md).
    #[test]
    fn a_started_cnt0_plays_the_counter_clip_in_the_same_update() {
        let routines: HashMap<_, _> = [
            scheduler(
                *b"cnt0",
                vec![
                    record(StageKind::Unknown, COUNTER_SWING_OPCODE, [0; 4], 0),
                    end(),
                ],
            ),
            scheduler(
                STILL,
                vec![record(StageKind::Motion, 0x05, *b"at0?", 0), end()],
            ),
        ]
        .into_iter()
        .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
        .collect();
        let cnt0 =
            ActiveScheduler::from_routine(&RoutineLookup::new().with_actor(&routines), b"cnt0")
                .expect("cnt0 compiles")
                .ticking_this_update();

        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<EntityMotion>()
            .init_resource::<Clips>()
            .add_systems(
                Update,
                (
                    tick_started_routines,
                    dispatch_counter_swing_stages,
                    tick_started_routines,
                    capture_clips,
                )
                    .chain(),
            );
        let mob = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: MOB,
                    act_index: 0,
                    kind: EntityKind::Mob,
                },
                ActiveSchedulers::many(vec![cnt0]),
            ))
            .id();
        app.world_mut().spawn((
            ChildOf(mob),
            kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test(
                MOB, routines,
            ),
        ));
        app.update();

        assert_eq!(app.world().resource::<Clips>().0, [*b"at0?"]);
    }

    /// The Orc's shape (ROM/6/109.DAT) less its sound links: `cnt0` holds the counter stage, and
    /// `cni0` and `cnf0` hold the clips.
    #[test]
    fn an_idle_monsters_cnt0_plays_the_clip_of_cni0() {
        let routines: HashMap<_, _> = [
            scheduler(
                *b"cnt0",
                vec![
                    record(StageKind::Unknown, COUNTER_SWING_OPCODE, [0; 4], 0),
                    end(),
                ],
            ),
            scheduler(
                STILL,
                vec![record(StageKind::Motion, 0x05, *b"at0?", 0), end()],
            ),
            scheduler(
                FRONT,
                vec![record(StageKind::Motion, 0x05, *b"atm?", 0), end()],
            ),
        ]
        .into_iter()
        .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
        .collect();
        let cnt0 =
            ActiveScheduler::from_routine(&RoutineLookup::new().with_actor(&routines), b"cnt0")
                .expect("cnt0 compiles");
        let stage = cnt0.stages[0];

        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .init_resource::<EntityMotion>()
            .add_systems(Update, dispatch_counter_swing_stages);
        let mob = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: MOB,
                    act_index: 0,
                    kind: EntityKind::Mob,
                },
                ActiveSchedulers::many(vec![cnt0]),
            ))
            .id();
        app.world_mut().spawn((
            ChildOf(mob),
            kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test(
                MOB, routines,
            ),
        ));
        app.world_mut().write_message(SchedulerStageEvent {
            identity: kuluu_render_actors::routine_timeline::RoutineStageIdentity {
                routine_instance: 0,
                stage_slot: 0,
            },
            actor: mob,
            target: None,
            stage,
            scheduler: *b"cnt0",
        });
        app.update();

        let running = &app.world().get::<ActiveSchedulers>(mob).unwrap().routines;
        let counter = running
            .iter()
            .find(|r| r.name == STILL)
            .expect("the counter stage starts cni0");
        assert_eq!(counter.stages[0].stage.kind, StageKind::Motion);
        assert!(running.iter().all(|r| r.name != FRONT));
    }
}
