//! The close that follows an event-opened object's `open` routine.
//!
//! The treasure-box model's `open` routine ends on a Motion stage with a loop count of 0,
//! which an event routine holds without a limit. The model also carries a `clos` routine
//! whose Motion blends back to idle. The Shami's Trove events (Port Jeuno 452 and 453) emit
//! only the `open` cue, and the reference closes the lid again within about 12 s, so the
//! `open` routine's end has to start `clos` or the lid stays open for the rest of the visit.
//! Whether the reference starts `clos` at the routine's end or on a timer is not yet
//! observed; the routine's own length is about 7 s.

use super::*;

/// The routine an event cue starts to open an object.
const OPEN: [u8; 4] = *b"open";
/// The routine that returns an opened object to its closed idle pose.
const CLOSE: [u8; 4] = *b"clos";

/// Starts the actor's own `clos` routine when its event-started `open` routine finishes
/// while the open pose is still held. An actor with no `clos` routine, or whose hold already
/// ended, is left alone.
#[cfg(not(target_arch = "wasm32"))]
pub fn close_opened_objects(
    mut done: MessageReader<CutsceneMotionDone>,
    tracked: Res<crate::scene::TrackedEntities>,
    table: Res<crate::entity_table::EntityTable>,
    q_children: Query<&Children>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
) {
    for finished in done.read() {
        if finished.key != OPEN {
            continue;
        }
        let Some(actor_id) = cutscene_actor_server_id(table.self_id(), finished.actor) else {
            continue;
        };
        let Some(&entity) = tracked.by_id.get(&actor_id) else {
            continue;
        };
        let holds_open_pose = q_children.get(entity).is_ok_and(|children| {
            children.iter().any(|child| {
                q_render
                    .get(child)
                    .is_ok_and(|actor| actor.holds_unlimited_motion())
            })
        });
        if !holds_open_pose {
            continue;
        }
        let Some(routines) = actor_render_routines(entity, &q_children, &q_render) else {
            continue;
        };
        let Some(mut close) =
            ActiveScheduler::from_routine(&RoutineLookup::new().with_actor(routines), &CLOSE)
        else {
            continue;
        };
        // An event routine, so its start marker releases the open hold. Its finish is not a
        // cue the event waits on.
        close.cutscene_motion_actor = Some(finished.actor);
        close.done_reported = true;
        queue_active_scheduler(entity, close, &mut q_scheds, &mut pending_inserts);
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use ffxi_dat::datid::DatId;
    use ffxi_dat::scheduler::{SchedulerStage, StageKind, TimedStage};

    const CHEST_ID: u32 = 17_784_992;
    const CHEST: kuluu_snapshot::CutsceneActor = kuluu_snapshot::CutsceneActor::Entity {
        server_id: CHEST_ID,
    };
    const OPEN_HOLD: [u8; 4] = *b"op1?";

    fn marker() -> TimedStage {
        TimedStage {
            frame: 0,
            stage: SchedulerStage {
                kind: StageKind::StartRoutineMarker,
                raw_type: 0x01,
                stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                delay_frames: 0,
                duration_frames: 0,
                id: ffxi_dat::scheduler::NO_STAGE_ID,
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                model_transform: None,
                follow_points: None,
                screen_color: None,
                actor_fade: None,
                idle_transition_time: None,
                flinch_duration: None,
                defend_pose: None,
                model_visibility: None,
                actor_rotation: None,
                turn_toward_step_degrees: None,
                animation_mode: None,
                hand: None,
                spell_effect: None,
                sound_range: None,
                hand_off_to: None,
                control_flow: None,
                random_group: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
            },
        }
    }

    fn model_routines(names: &[[u8; 4]]) -> HashMap<DatId, Scheduler> {
        names
            .iter()
            .map(|&name| {
                (
                    DatId::from_name(&name),
                    Scheduler {
                        name,
                        stages: vec![marker()],
                    },
                )
            })
            .collect()
    }

    fn chest_app(routines: &[[u8; 4]], holding: bool) -> (App, Entity) {
        let mut app = App::new();
        app.add_message::<CutsceneMotionDone>()
            .init_resource::<crate::entity_table::EntityTable>()
            .init_resource::<crate::scene::TrackedEntities>()
            .add_systems(Update, close_opened_objects);
        let mut render = crate::ffxi_actor_render::render_actor_with_routines_for_test(
            CHEST_ID,
            model_routines(routines),
        );
        if holding {
            render.begin_event_motion(
                DatId::from_name(&OPEN_HOLD),
                crate::ffxi_actor_render::CompletionMotion {
                    local_clips: &[],
                    duration_frames: 2.0,
                    max_loops: 0,
                    transition_in: crate::ffxi_actor_render::HalfFrames::ZERO,
                    transition_out: crate::ffxi_actor_render::HalfFrames::ZERO,
                },
            );
        }
        let chest = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: CHEST_ID,
                    act_index: 1,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
                Transform::default(),
            ))
            .id();
        app.world_mut().spawn((render, ChildOf(chest)));
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(CHEST_ID, chest);
        (app, chest)
    }

    fn finish(app: &mut App, key: [u8; 4]) {
        app.world_mut()
            .resource_mut::<Messages<CutsceneMotionDone>>()
            .write(CutsceneMotionDone { actor: CHEST, key });
        app.update();
    }

    fn running(app: &App, chest: Entity) -> Vec<[u8; 4]> {
        app.world()
            .get::<ActiveSchedulers>(chest)
            .map(|s| s.routine_names().collect())
            .unwrap_or_default()
    }

    #[test]
    fn a_finished_open_routine_starts_clos_on_the_held_chest() {
        let (mut app, chest) = chest_app(&[OPEN, CLOSE], true);
        finish(&mut app, OPEN);
        assert_eq!(running(&app, chest), [CLOSE]);
        let close = &app.world().get::<ActiveSchedulers>(chest).unwrap().routines[0];
        assert!(close.cutscene_motion_actor.is_some(), "an event routine");
    }

    #[test]
    fn other_finished_routines_start_nothing() {
        let (mut app, chest) = chest_app(&[OPEN, CLOSE], true);
        finish(&mut app, *b"s000");
        assert!(running(&app, chest).is_empty());
    }

    #[test]
    fn a_model_with_no_clos_routine_is_left_alone() {
        let (mut app, chest) = chest_app(&[OPEN], true);
        finish(&mut app, OPEN);
        assert!(running(&app, chest).is_empty());
    }

    #[test]
    fn a_hold_that_already_ended_starts_nothing() {
        let (mut app, chest) = chest_app(&[OPEN, CLOSE], false);
        finish(&mut app, OPEN);
        assert!(running(&app, chest).is_empty());
    }
}
