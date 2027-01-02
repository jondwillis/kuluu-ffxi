//! Read-only start and end times of the routines that run on actors, so a trial can pair them
//! with the reference's routine task list (`scripts/reference_scheduler_names.py`).
//!
//! A routine that [`ActiveScheduler`](super::ActiveScheduler) flattened into its caller has no
//! entry of its own, so its span comes from the caller's [`RoutineCall`](super::RoutineCall)
//! list. A spell or item task graph records no calls; only its own entry is listed.

use std::collections::{HashMap, HashSet, VecDeque};

use bevy::prelude::*;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::frame_clock::ROUTINE_FPS;

use super::ActiveSchedulers;

/// The most spans kept after their routine has left its actor.
pub const PAST_SPAN_CAPACITY: usize = 4096;

/// One routine's run. Times are app-clock seconds of the update that first saw the state.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutineSpan {
    pub name: [u8; 4],
    /// The calling routine, for a routine flattened into its caller.
    pub parent: Option<[u8; 4]>,
    /// The running entry this span belongs to; a called routine shares its caller's.
    pub instance: u64,
    pub owner: Entity,
    /// The owner's server id, when it is a world entity.
    pub owner_id: Option<u32>,
    pub started_secs: f64,
    /// `None` while the routine is live. A routine of no authored length ends as it starts.
    pub ended_secs: Option<f64>,
}

/// `call` indexes the entry's call list; `None` is the entry itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct SpanKey {
    instance: u64,
    call: Option<usize>,
}

#[derive(Resource, Debug, Default)]
pub struct RoutineCensus {
    /// Spans whose entry is still on its actor, ended or not.
    tracked: HashMap<SpanKey, RoutineSpan>,
    past: VecDeque<RoutineSpan>,
}

impl RoutineCensus {
    /// Every kept span, oldest start first.
    pub fn spans(&self) -> Vec<RoutineSpan> {
        let mut spans: Vec<_> = self
            .past
            .iter()
            .chain(self.tracked.values())
            .cloned()
            .collect();
        spans.sort_by(|a, b| {
            a.started_secs
                .total_cmp(&b.started_secs)
                .then(a.instance.cmp(&b.instance))
                .then(a.name.cmp(&b.name))
        });
        spans
    }

    fn see(&mut self, key: SpanKey, live: bool, now: f64, start: impl FnOnce() -> RoutineSpan) {
        let span = self.tracked.entry(key).or_insert_with(start);
        if !live && span.ended_secs.is_none() {
            span.ended_secs = Some(now);
        }
    }

    /// Ends and files the spans of every entry that is no longer running.
    fn retire_all_but(&mut self, running: &HashSet<u64>, now: f64) {
        let past = &mut self.past;
        self.tracked.retain(|key, span| {
            if running.contains(&key.instance) {
                return true;
            }
            let mut span = span.clone();
            span.ended_secs.get_or_insert(now);
            past.push_back(span);
            false
        });
        while self.past.len() > PAST_SPAN_CAPACITY {
            self.past.pop_front();
        }
    }
}

/// Its host runs it after the routine tick, the control stages and the stage starts of the same
/// update.
pub fn record_routine_census(
    time: Res<Time>,
    mut census: ResMut<RoutineCensus>,
    q: Query<(Entity, &ActiveSchedulers)>,
    q_world: Query<&WorldEntity>,
) {
    let now = time.elapsed_secs_f64();
    let mut running = HashSet::new();
    for (owner, scheds) in &q {
        let owner_id = q_world.get(owner).ok().map(|world| world.id);
        for sched in &scheds.routines {
            running.insert(sched.instance);
            let frame = sched.current_frame();
            let span = |name, parent| RoutineSpan {
                name,
                parent,
                instance: sched.instance,
                owner,
                owner_id,
                started_secs: now,
                ended_secs: None,
            };
            let own_end = sched
                .calls
                .iter()
                .filter(|call| call.parent.is_none())
                .map(|call| call.end_frame)
                .max();
            let live = match own_end {
                _ if sched.holds_clock_gate() => true,
                Some(end) => frame < end,
                None => {
                    !(sched.finished() && sched.elapsed * ROUTINE_FPS >= sched.end_frame() as f32)
                }
            };
            let key = SpanKey {
                instance: sched.instance,
                call: None,
            };
            census.see(key, live, now, || span(sched.name, None));
            for (index, call) in sched.calls.iter().enumerate() {
                if call.parent.is_none()
                    || frame < call.start_frame
                    || sched.branches.admitted(&call.guards) != Some(true)
                {
                    continue;
                }
                let key = SpanKey {
                    instance: sched.instance,
                    call: Some(index),
                };
                census.see(key, frame < call.end_frame, now, || {
                    span(call.name, call.parent)
                });
            }
        }
    }
    census.retire_all_but(&running, now);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::routine_timeline::{ActiveScheduler, RoutineLookup};
    use ffxi_dat::scheduler::{Scheduler, SchedulerStage, StageKind, TimedStage};
    use kuluu_render_core::components::WorldEntity;

    const PARENT: [u8; 4] = *b"d1s1";
    const CHILD: [u8; 4] = *b"d1kl";
    const OWNER_ID: u32 = 17;
    // The parent calls the child on its own last frame, as zone 133 `d1s1` does. The child's
    // stage sits 6 frames past the 4 birth ticks a called routine has already run.
    const CALL_FRAME: u32 = 15;
    const CHILD_STAGE_FRAME: u32 = 10;
    const CHILD_END_FRAME: u32 = 21;

    fn stage(kind: StageKind, raw_type: u8, id: [u8; 4], frame: u32) -> TimedStage {
        TimedStage {
            frame,
            stage: SchedulerStage {
                clock_window: None,
                hand_off_to: None,
                routine_call: 0,
                kind,
                raw_type,
                stage_words: 4,
                delay_frames: 0,
                duration_frames: 0,
                id,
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
                control_flow: None,
                random_group: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
            },
        }
    }

    fn parent_with_call() -> ActiveScheduler {
        let schedulers = [
            Scheduler {
                name: PARENT,
                stages: vec![
                    stage(StageKind::Particle, 0x02, *b"up11", 0),
                    stage(StageKind::SubRoutine, 0x03, CHILD, CALL_FRAME),
                ],
            },
            Scheduler {
                name: CHILD,
                stages: vec![stage(
                    StageKind::Particle,
                    0x02,
                    *b"up20",
                    CHILD_STAGE_FRAME,
                )],
            },
        ];
        ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(&schedulers), &PARENT)
            .expect("parent")
    }

    fn census_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<RoutineCensus>()
            .add_systems(Update, record_routine_census);
        app
    }

    fn step(app: &mut App, actor: Entity, host_secs: f32, routine_frame: u32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(host_secs));
        if let Some(mut scheds) = app.world_mut().get_mut::<ActiveSchedulers>(actor) {
            // Half a frame past the boundary, so the float clock reads this frame.
            scheds.routines[0].elapsed = (routine_frame as f32 + 0.5) / ROUTINE_FPS;
        }
        app.update();
    }

    fn row(app: &App, name: [u8; 4]) -> Option<RoutineSpan> {
        app.world()
            .resource::<RoutineCensus>()
            .spans()
            .into_iter()
            .find(|span| span.name == name)
    }

    #[test]
    fn a_running_routine_is_live_and_an_ended_one_carries_its_span() {
        let mut app = census_app();
        let actor = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: OWNER_ID,
                    act_index: 1,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
                ActiveSchedulers::one(parent_with_call()),
            ))
            .id();

        step(&mut app, actor, 1.0, 0);
        let parent = row(&app, PARENT).expect("started routine is listed");
        assert_eq!(parent.owner, actor);
        assert_eq!(parent.owner_id, Some(OWNER_ID));
        assert_eq!(parent.parent, None);
        assert_eq!(parent.started_secs, 1.0);
        assert_eq!(parent.ended_secs, None);
        assert!(row(&app, CHILD).is_none(), "the call has not run yet");

        step(&mut app, actor, 0.25, CALL_FRAME);
        let child = row(&app, CHILD).expect("called routine is listed");
        assert_eq!(child.parent, Some(PARENT));
        assert_eq!(child.started_secs, 1.25);
        assert_eq!(child.ended_secs, None);
        assert_eq!(row(&app, PARENT).unwrap().ended_secs, Some(1.25));

        step(&mut app, actor, 0.25, CHILD_END_FRAME);
        assert_eq!(row(&app, CHILD).unwrap().ended_secs, Some(1.5));

        app.world_mut()
            .entity_mut(actor)
            .remove::<ActiveSchedulers>();
        step(&mut app, actor, 0.25, 0);
        assert_eq!(row(&app, PARENT).unwrap().ended_secs, Some(1.25));
        assert_eq!(row(&app, CHILD).unwrap().started_secs, 1.25);
        assert_eq!(app.world().resource::<RoutineCensus>().spans().len(), 2);
    }

    #[test]
    fn the_action_context_ends_when_the_last_called_routine_has_waited_its_records() {
        let mut routines = ActiveSchedulers::one(parent_with_call());
        // Past the caller's own last record, the called routine still waits.
        let last = CALL_FRAME + CHILD_STAGE_FRAME - 4;
        routines.routines[0].elapsed = (last as f32 - 0.5) / ROUTINE_FPS;
        assert!(routines.holds_action_context());
        routines.routines[0].elapsed = (last as f32 + 0.5) / ROUTINE_FPS;
        assert!(!routines.holds_action_context());
    }

    #[test]
    fn a_stopped_routine_ends_when_it_leaves_its_actor() {
        let mut app = census_app();
        let actor = app
            .world_mut()
            .spawn(ActiveSchedulers::one(parent_with_call()))
            .id();
        step(&mut app, actor, 1.0, 0);
        app.world_mut()
            .entity_mut(actor)
            .remove::<ActiveSchedulers>();
        step(&mut app, actor, 0.5, 0);
        let parent = row(&app, PARENT).unwrap();
        assert_eq!(parent.owner_id, None);
        assert_eq!(parent.ended_secs, Some(1.5));
    }
}
