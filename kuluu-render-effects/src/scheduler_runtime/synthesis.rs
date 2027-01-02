//! The crafter's synthesis element effect (docs/synthesis-effect-spec-20261221.md).
//!
//! s2c 0x030 names an element and the result the server already chose. The reference runs a
//! small state machine on the crafter while the animation byte stays at synth (44):
//!
//! 1. the model's own `res0` routine (the kneel) runs to its end;
//! 2. routine `frst` of effect file `0x1330 + effect` runs: the work motion and the
//!    circling element bands. If the animation byte leaves 44 first, routine `stcr` of the
//!    same file stops it and the machine ends;
//! 3. when `frst` ends, routine `ednn`, `edmm` or `edxx` of that file runs for result kind
//!    0, 1 or 2 (a failure, an NQ product and an HQ product);
//! 4. when it ends, the machine ends.
//!
//! The file is the one s2c 0x03A type 1 loads, so the existing routine cache serves it.

use super::*;

/// Base of the effect file id: file `EFFECT_FILE_BASE + effect` for an effect below 100.
const EFFECT_FILE_BASE: u32 = 0x1330;

/// The end routine of result kind 0, 1 and 2. A higher kind names none in the reference table.
const END_ROUTINES: [[u8; 4]; 3] = [*b"ednn", *b"edmm", *b"edxx"];

/// Seconds the machine waits for a routine it started to appear, before it gives up. A file that
/// the install lacks never starts the routine.
const START_GRACE_SECS: f32 = 8.0;

/// Starts the synthesis element effect on each
/// [`kuluu_snapshot::ViewerEvent::SynthesisEffectStarted`]. Needs [`SchedulerRuntimePlugin`],
/// which owns the routine cache. The wasm build has no routine cache, so there the plugin does
/// nothing.
pub struct SynthesisEffectPlugin;

impl Plugin for SynthesisEffectPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            dispatch_synthesis_effects
                .after(dispatch_level_up)
                .before(dispatch_cutscene_motion),
        );
        #[cfg(target_arch = "wasm32")]
        let _ = app;
    }
}

/// The effect file of `effect`, or `None` past the range the reference maps with this base.
pub(super) fn effect_file_id(effect: i16) -> Option<u32> {
    u32::try_from(effect)
        .ok()
        .filter(|e| *e < 100)
        .map(|e| EFFECT_FILE_BASE + e)
}

/// The end routine for the result kind, or `None` when the reference table names none.
pub(super) fn end_routine(kind: i8) -> Option<[u8; 4]> {
    usize::try_from(kind)
        .ok()
        .and_then(|k| END_ROUTINES.get(k))
        .copied()
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// `res0` runs until `until`.
    Kneeling { until: f32 },
    /// `frst` was deferred at `since`; `seen` once it appeared in the actor's routines.
    Working { since: f32, seen: bool },
    /// The end routine was deferred at `since`.
    Ending { since: f32, seen: bool },
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy)]
struct Crafter {
    file: u32,
    kind: i8,
    phase: Phase,
}

#[cfg(not(target_arch = "wasm32"))]
/// What one frame does to one crafter's machine.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Keep(Phase),
    Defer(Phase, [u8; 4]),
    /// Defer the routine and end the machine.
    Finish([u8; 4]),
    End,
}

#[cfg(not(target_arch = "wasm32"))]
/// One transition. `working` says the actor runs `frst`, `ending` that it runs the end routine,
/// and `synth` that its animation byte is still synth.
fn advance(c: &Crafter, now: f32, synth: bool, working: bool, ending: bool) -> Step {
    match c.phase {
        Phase::Kneeling { until } if now < until => Step::Keep(c.phase),
        Phase::Kneeling { .. } if !synth => Step::End,
        Phase::Kneeling { .. } => Step::Defer(
            Phase::Working {
                since: now,
                seen: false,
            },
            *b"frst",
        ),
        Phase::Working { since, seen } => {
            let seen = seen || working;
            if working && !synth {
                Step::Finish(*b"stcr")
            } else if working || (!seen && now - since < START_GRACE_SECS) {
                Step::Keep(Phase::Working { since, seen })
            } else if !synth {
                Step::Finish(*b"stcr")
            } else if let Some(end) = end_routine(c.kind) {
                Step::Defer(
                    Phase::Ending {
                        since: now,
                        seen: false,
                    },
                    end,
                )
            } else {
                Step::End
            }
        }
        Phase::Ending { since, seen } => {
            let seen = seen || ending;
            if ending || (!seen && now - since < START_GRACE_SECS) {
                Step::Keep(Phase::Ending { since, seen })
            } else {
                Step::End
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn runs(scheds: Option<&ActiveSchedulers>, name: &[u8; 4]) -> bool {
    scheds.is_some_and(|s| s.routines.iter().any(|r| &r.name == name && !r.finished()))
}

#[cfg(not(target_arch = "wasm32"))]
/// Seconds the model's own `res0` routine lasts, 0 when the model has none.
fn kneel_secs(
    entity: Entity,
    q_children: &Query<&Children>,
    q_render: &Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) -> f32 {
    let Some(routines) = actor_render_routines(entity, q_children, q_render) else {
        return 0.0;
    };
    let lookup = RoutineLookup::new().with_actor(routines);
    ActiveScheduler::effects_only(&lookup, b"res0")
        .map_or(0.0, |r| r.end_frame() as f32 / ROUTINE_FPS)
}

#[cfg(not(target_arch = "wasm32"))]
/// Runs each crafter's machine. A crafter the scene no longer tracks (a zone change, a
/// disconnect or a despawn) drops its machine. A new event for the same actor replaces it.
fn dispatch_synthesis_effects(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    time: Res<Time>,
    q_children: Query<&Children>,
    mut renders: ParamSet<(
        Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
        Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    )>,
    q_active: Query<&ActiveSchedulers>,
    mut cache: ResMut<ActionDatCache>,
    mut crafters: Local<HashMap<u32, Crafter>>,
    mut last_seen: Local<u64>,
) {
    let now = time.elapsed_secs();
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::SynthesisEffectStarted {
            actor_id,
            effect,
            kind,
            ..
        } = *ev
        else {
            continue;
        };
        let (Some(file), Some(&entity)) = (effect_file_id(effect), tracked.by_id.get(&actor_id))
        else {
            continue;
        };
        crafters.insert(
            actor_id,
            Crafter {
                file,
                kind,
                phase: Phase::Kneeling {
                    until: now + kneel_secs(entity, &q_children, &renders.p0()),
                },
            },
        );
    }
    let mut ended = Vec::new();
    let mut standing = Vec::new();
    for (&id, crafter) in crafters.iter_mut() {
        let Some(&entity) = tracked.by_id.get(&id) else {
            ended.push(id);
            continue;
        };
        let synth = if scene.snapshot.self_char_id == Some(id) {
            scene.snapshot.self_server_status
        } else {
            scene
                .snapshot
                .entities
                .iter()
                .find(|e| e.id == id)
                .map_or(0, |e| e.animation)
        } == ffxi_proto::decode::animation::SYNTH;
        let scheds = q_active.get(entity).ok();
        let ending = match crafter.phase {
            Phase::Ending { .. } => end_routine(crafter.kind).is_some_and(|n| runs(scheds, &n)),
            _ => false,
        };
        let step = advance(crafter, now, synth, runs(scheds, b"frst"), ending);
        let defer = |cache: &mut ActionDatCache, routine: [u8; 4]| {
            cache.defer(
                crafter.file,
                PendingActionDispatch::Routine {
                    actor_id: id,
                    target_id: id,
                    routine,
                    duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                    cutscene_actor: None,
                    fit_motion: false,
                    motion_key: None,
                    no_action_request: false,
                    event_hidden_at_start: None,
                    waist_file: None,
                },
            );
        };
        match step {
            Step::Keep(phase) => crafter.phase = phase,
            Step::Defer(phase, routine) => {
                defer(&mut cache, routine);
                crafter.phase = phase;
            }
            Step::Finish(routine) => {
                defer(&mut cache, routine);
                ended.push(id);
                standing.push(entity);
            }
            Step::End => {
                ended.push(id);
                standing.push(entity);
            }
        }
    }
    for id in ended {
        crafters.remove(&id);
    }
    // The reference starts the model's `res2` (the stand-up) when the machine ends. Kuluu's rest
    // pose plays it, but only once the work motion that `frst` left holding no longer owns the pose.
    let mut render_actors = renders.p1();
    for entity in standing {
        let Ok(children) = q_children.get(entity) else {
            continue;
        };
        for child in children.iter() {
            if let Ok(mut actor) = render_actors.get_mut(child) {
                actor.release_held_motion();
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod synthesis_tests {
    use super::*;

    fn crafter(kind: i8, phase: Phase) -> Crafter {
        Crafter {
            file: 0x1341,
            kind,
            phase,
        }
    }

    #[test]
    fn effect_files_follow_the_type_1_base() {
        assert_eq!(effect_file_id(0x11), Some(4929));
        assert_eq!(effect_file_id(0x12), Some(4930));
        assert_eq!(effect_file_id(-1), None);
        assert_eq!(effect_file_id(100), None);
    }

    #[test]
    fn each_result_kind_picks_its_end_routine() {
        assert_eq!(end_routine(0), Some(*b"ednn"));
        assert_eq!(end_routine(1), Some(*b"edmm"));
        assert_eq!(end_routine(2), Some(*b"edxx"));
        assert_eq!(end_routine(3), None);
        assert_eq!(end_routine(-1), None);
    }

    #[test]
    fn the_work_routine_starts_after_the_kneel() {
        let c = crafter(1, Phase::Kneeling { until: 2.0 });
        assert_eq!(advance(&c, 1.0, true, false, false), Step::Keep(c.phase));
        assert!(matches!(
            advance(&c, 2.0, true, false, false),
            Step::Defer(Phase::Working { .. }, name) if &name == b"frst"
        ));
        assert_eq!(advance(&c, 2.0, false, false, false), Step::End);
    }

    #[test]
    fn a_result_while_working_stops_the_effect() {
        let c = crafter(
            1,
            Phase::Working {
                since: 0.0,
                seen: true,
            },
        );
        assert_eq!(advance(&c, 5.0, false, true, false), Step::Finish(*b"stcr"));
        assert!(matches!(
            advance(&c, 5.0, true, true, false),
            Step::Keep(Phase::Working { .. })
        ));
    }

    #[test]
    fn the_end_routine_follows_the_work_routine() {
        let c = crafter(
            2,
            Phase::Working {
                since: 0.0,
                seen: true,
            },
        );
        assert!(matches!(
            advance(&c, 9.0, true, false, false),
            Step::Defer(Phase::Ending { .. }, name) if &name == b"edxx"
        ));
        let none = crafter(
            3,
            Phase::Working {
                since: 0.0,
                seen: true,
            },
        );
        assert_eq!(advance(&none, 9.0, true, false, false), Step::End);
    }

    #[test]
    fn the_machine_waits_for_a_routine_it_started_then_gives_up() {
        let working = crafter(
            1,
            Phase::Working {
                since: 0.0,
                seen: false,
            },
        );
        assert!(matches!(
            advance(&working, 1.0, true, false, false),
            Step::Keep(_)
        ));
        assert_eq!(
            advance(&working, START_GRACE_SECS + 1.0, true, false, false),
            Step::Defer(
                Phase::Ending {
                    since: START_GRACE_SECS + 1.0,
                    seen: false
                },
                *b"edmm"
            )
        );
        let ending = crafter(
            1,
            Phase::Ending {
                since: 0.0,
                seen: true,
            },
        );
        assert!(matches!(
            advance(&ending, 3.0, true, false, true),
            Step::Keep(_)
        ));
        assert_eq!(advance(&ending, 3.0, true, false, false), Step::End);
    }

    /// Runs the machine at `step` seconds a frame, with `res0` lasting `kneel` seconds and `frst`
    /// `work` seconds once started. Returns the time the end routine is deferred.
    fn end_routine_start(kneel: f32, work: f32, step: f32) -> f32 {
        let mut c = crafter(1, Phase::Kneeling { until: kneel });
        let mut work_end = f32::MAX;
        let mut now = 0.0;
        loop {
            let working = now < work_end && matches!(c.phase, Phase::Working { .. });
            match advance(&c, now, true, working, false) {
                Step::Keep(p) => c.phase = p,
                Step::Defer(p, name) if &name == b"frst" => {
                    c.phase = p;
                    work_end = now + work;
                }
                Step::Defer(_, name) => {
                    assert_eq!(&name, b"edmm");
                    return now;
                }
                other => panic!("unexpected {other:?}"),
            }
            now += step;
        }
    }

    #[test]
    fn the_end_routine_starts_when_the_kneel_and_the_work_routine_have_run() {
        // Routine lengths of the Wind file in routine frames: `res0` 145 and `frst` 630.
        let (kneel, work) = (145.0 / 60.0, 630.0 / 60.0);
        let start = end_routine_start(kneel, work, 1.0 / 60.0);
        assert!((start - (kneel + work)).abs() < 0.05, "{start}");
    }

    fn app_with(tracked: &[u32]) -> App {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<ActionDatCache>()
            .init_resource::<Time>()
            .add_plugins(SynthesisEffectPlugin);
        for &id in tracked {
            let crafter: kuluu_snapshot::Entity = serde_json::from_value(serde_json::json!({
                "id": id, "act_index": 1, "kind": "pc", "name": "Crafter",
                "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": null,
                "bt_target_id": 0, "animation": ffxi_proto::decode::animation::SYNTH
            }))
            .expect("a minimal crafter entity");
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .entities
                .push(crafter);
            let entity = app.world_mut().spawn(Transform::default()).id();
            app.world_mut()
                .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
                .by_id
                .insert(id, entity);
        }
        app
    }

    fn start(app: &mut App, actor_id: u32, effect: i16) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::SynthesisEffectStarted {
                actor_id,
                effect,
                kind: 1,
                timer: 0,
            });
        app.update();
    }

    fn crafters_running(app: &App) -> usize {
        // The machine's state is a system-local; the observable result is the deferred file.
        app.world().resource::<ActionDatCache>().pending.len()
    }

    #[test]
    fn an_untracked_crafter_or_an_unknown_element_starts_nothing() {
        let mut app = app_with(&[7]);
        start(&mut app, 99, 0x11);
        start(&mut app, 7, 200);
        app.update();
        assert_eq!(crafters_running(&app), 0);
    }

    #[test]
    fn a_tracked_crafter_defers_the_work_routine_of_its_element_file() {
        let mut app = app_with(&[7]);
        start(&mut app, 7, 0x12);
        app.update();
        let cache = app.world().resource::<ActionDatCache>();
        assert!(matches!(
            cache.pending.as_slice(),
            [(4930, PendingActionDispatch::Routine { actor_id: 7, target_id: 7, routine, .. })]
                if routine == b"frst"
        ));
    }
}
