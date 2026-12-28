//! The close that follows an event-opened object's `open` routine.
//!
//! The treasure-box model's `open` routine ends on a Motion stage with a loop count of 0,
//! which an event routine holds without a limit. The model also carries a `clos` routine
//! whose Motion blends back to idle. The Shami's Trove events (Port Jeuno 452 and 453) emit
//! only the `open` cue. In the paired trial the reference starts the close about 3.1 to
//! 3.4 s after the Talk and the lid is shut by 3.3 to 3.8 s, well before the roughly 7 s
//! `open` routine finishes. Kuluu's event ends 2.4 to 3.2 s after the Talk, so the close
//! follows the event's end, not the routine's end. The reference code path that calls
//! `clos` has not been read; the event-end trigger is the best fit to those timings.

use super::*;

/// The routine that returns an opened object to its closed idle pose.
const CLOSE: [u8; 4] = *b"clos";

/// Starts the `clos` routine on every tracked actor that still holds an event-held open pose
/// when the event ends. An actor with no `clos` routine, or whose hold already ended, is left
/// alone.
///
/// Runs before `release_cutscene_actors`: that system drops the held pose of an actor with no
/// running event routine, so the close has to be in place first. It is queued as an event
/// routine so the release leaves it running and its start marker releases the hold itself.
#[cfg(not(target_arch = "wasm32"))]
pub fn close_opened_objects(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut cursor: Local<u64>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let ended = ((*cursor).max(first_global)..total).any(|g| {
        matches!(
            events.recent[(g - first_global) as usize],
            kuluu_snapshot::ViewerEvent::CutsceneEnded
        )
    });
    *cursor = total;
    if !ended {
        return;
    }
    for (&server_id, &entity) in &tracked.by_id {
        let holds_open_pose = q_children.get(entity).is_ok_and(|children| {
            children.iter().any(|child| {
                q_render
                    .get(child)
                    .is_ok_and(|actor| actor.holds_event_motion())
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
        close.cutscene_motion_actor = Some(kuluu_snapshot::CutsceneActor::Entity { server_id });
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
    const OPEN: [u8; 4] = *b"open";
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
                afterimage: None,
                actor_fade: None,
                idle_transition_time: None,
                flinch_duration: None,
                flinch_blend: None,
                knockback: None,
                defend_pose: None,
                model_visibility: None,
                look: None,
                death_motion_file_scope: None,
                actor_rotation: None,
                turn_toward_step_degrees: None,
                overlay: None,
                animation_mode: None,
                hand: None,
                spell_effect: None,
                light_multiplier: None,
                sound_range: None,
                clock_window: None,
                hand_off_to: None,
                target_height: None,
                routine_call: 0,
                control_flow: None,
                random_group: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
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
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .add_systems(Update, close_opened_objects);
        let mut render =
            kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test(
                CHEST_ID,
                model_routines(routines),
            );
        if holding {
            render.begin_event_motion(
                DatId::from_name(&OPEN_HOLD),
                kuluu_render_actors::ffxi_actor_render::CompletionMotion {
                    local_clips: &[],
                    duration_frames: 2.0,
                    max_loops: 0,
                    transition_in: kuluu_render_actors::ffxi_actor_render::HalfFrames::ZERO,
                    transition_out: kuluu_render_actors::ffxi_actor_render::HalfFrames::ZERO,
                    clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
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
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(CHEST_ID, chest);
        (app, chest)
    }

    fn push(app: &mut App, event: kuluu_snapshot::ViewerEvent) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(event);
        app.update();
    }

    fn running(app: &App, chest: Entity) -> Vec<[u8; 4]> {
        app.world()
            .get::<ActiveSchedulers>(chest)
            .map(|s| s.routine_names().collect())
            .unwrap_or_default()
    }

    #[test]
    fn the_event_end_starts_clos_on_the_held_chest() {
        let (mut app, chest) = chest_app(&[OPEN, CLOSE], true);
        push(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        assert_eq!(running(&app, chest), [CLOSE]);
        let close = &app.world().get::<ActiveSchedulers>(chest).unwrap().routines[0];
        assert!(close.cutscene_motion_actor.is_some(), "an event routine");
    }

    #[test]
    fn the_close_waits_for_the_event_to_end() {
        let (mut app, chest) = chest_app(&[OPEN, CLOSE], true);
        app.update();
        push(
            &mut app,
            kuluu_snapshot::ViewerEvent::EntityRemoved { id: 1 },
        );
        assert!(running(&app, chest).is_empty());
    }

    #[test]
    fn an_event_end_is_consumed_once() {
        let (mut app, chest) = chest_app(&[OPEN, CLOSE], true);
        push(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.world_mut()
            .get_mut::<ActiveSchedulers>(chest)
            .unwrap()
            .routines
            .clear();
        app.update();
        assert!(running(&app, chest).is_empty());
    }

    #[test]
    fn a_model_with_no_clos_routine_is_left_alone() {
        let (mut app, chest) = chest_app(&[OPEN], true);
        push(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        assert!(running(&app, chest).is_empty());
    }

    #[test]
    fn a_hold_that_already_ended_starts_nothing() {
        let (mut app, chest) = chest_app(&[OPEN, CLOSE], false);
        push(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        assert!(running(&app, chest).is_empty());
    }
}
