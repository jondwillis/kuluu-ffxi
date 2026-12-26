//! Stages 0x72 and 0x0F from running routines to [`ScreenAdd`] and [`ScreenFade`]: one owner
//! applies each stage once, whichever cue started the routine.

use super::*;
use crate::cutscene_control::test_support::{
    screen_add_routine, screen_color_routine, FADE_FRAMES, FADE_IN_DEST, WHITE_ADD,
};
use crate::cutscene_control::{
    apply_screen_add_stages, apply_screen_fade_stages, drain_cutscene_events, tick_screen_fade,
    FadeProgram, FadeStep, ScreenAdd, ScreenAddStage, ScreenColourCueKind, ScreenColourCueLog,
    ScreenFade, ScreenFadeStage,
};
use kuluu_snapshot::{CutsceneActor, CutsceneCue, ViewerEvent};

const SELF_ID: u32 = 1;
const FRAME: std::time::Duration = std::time::Duration::from_micros(16_667);

/// The cutscene dispatch, DAT load, routine clock and screen colour owner, with a local player.
fn screen_add_app(root: Option<Arc<ffxi_dat::DatRoot>>) -> App {
    bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
    let mut app = App::new();
    app.add_message::<CutsceneMotionDone>()
        .add_message::<SchedulerStageEvent>()
        .add_message::<ScreenAddStage>()
        .add_message::<ScreenFadeStage>()
        .init_resource::<Time>()
        .init_resource::<kuluu_render_core::snapshot::EventLog>()
        .init_resource::<kuluu_render_core::snapshot::SceneState>()
        .init_resource::<kuluu_render_core::cutscene_mode::CutsceneMode>()
        .init_resource::<crate::cutscene_control::FadePrograms>()
        .init_resource::<crate::cutscene_control::ScreenFade>()
        .init_resource::<crate::cutscene_control::FrameFade>()
        .init_resource::<ScreenAdd>()
        .init_resource::<ScreenColourCueLog>()
        .init_resource::<crate::cutscene_control::EventNameOverrides>()
        .init_resource::<kuluu_render_core::entity_table::EntityTable>()
        .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
        .init_resource::<ActionDatCache>()
        .init_resource::<CutsceneCameraTasks>()
        .init_resource::<kuluu_render_core::view_camera::CameraMode>()
        .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
        .insert_resource(ActionDatRoot(root));
    let player = app
        .world_mut()
        .spawn((
            Transform::default(),
            WorldEntity {
                id: SELF_ID,
                act_index: 72,
                kind: kuluu_snapshot::EntityKind::Pc,
            },
            IsSelf,
        ))
        .id();
    app.world_mut()
        .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
        .set_self_id(Some(SELF_ID));
    app.world_mut()
        .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
        .by_id
        .insert(SELF_ID, player);
    app.add_systems(
        Update,
        (
            adopt_action_dat_root.run_if(resource_exists_and_changed::<ActionDatRoot>),
            drain_cutscene_events,
            (dispatch_cutscene_motion, poll_action_dat_tasks).chain(),
            tick_active_schedulers,
            screen_add_stage::emit_screen_add_stages,
            screen_add_stage::emit_screen_fade_stages,
            apply_screen_add_stages,
            apply_screen_fade_stages,
            tick_screen_fade,
        )
            .chain(),
    );
    app
}

fn push(app: &mut App, event: ViewerEvent) {
    app.world_mut()
        .resource_mut::<kuluu_render_core::snapshot::EventLog>()
        .push(event);
}

fn step(app: &mut App) {
    app.world_mut().resource_mut::<Time>().advance_by(FRAME);
    app.update();
}

fn logged_stages(app: &App) -> Vec<([u8; 4], [f32; 3], f32)> {
    app.world()
        .resource::<ScreenColourCueLog>()
        .entries()
        .filter_map(|c| match c.kind {
            ScreenColourCueKind::AddStage {
                dest,
                duration_secs,
            } => Some((c.tag, dest, duration_secs)),
            _ => None,
        })
        .collect()
}

/// Each stage applied over the next `frames` frames, as `(frame, routine, dest, duration_secs)`.
fn applied_stages(app: &mut App, frames: u32) -> Vec<(u32, [u8; 4], [f32; 3], f32)> {
    let mut seen = logged_stages(app).len();
    let mut out = Vec::new();
    for frame in 0..frames {
        // A zone routine loads its DAT on a task; frame counts must not race that load.
        #[cfg(not(target_arch = "wasm32"))]
        super::tests::await_action_dat_loads(app);
        step(app);
        let stages = logged_stages(app);
        for (tag, dest, duration_secs) in stages.iter().skip(seen).copied() {
            out.push((frame, tag, dest, duration_secs));
        }
        seen = stages.len();
    }
    out
}

/// A routine running on an actor drives the colour through its own stage 0x72: no cue table
/// names its DAT.
#[test]
fn a_running_routine_with_a_0x72_drives_the_added_colour() {
    let mut app = screen_add_app(None);
    let player = app
        .world()
        .resource::<kuluu_render_actors::scene::TrackedEntities>()
        .by_id[&SELF_ID];
    let routine = screen_add_routine(*b"sn01", WHITE_ADD, 30);
    let active = ActiveScheduler::from_routine(
        &RoutineLookup::new().with_dat(std::slice::from_ref(&routine)),
        b"sn01",
    )
    .expect("routine");
    app.world_mut()
        .entity_mut(player)
        .insert(ActiveSchedulers::one(active));
    for _ in 0..15 {
        step(&mut app);
    }
    let mid = app.world().resource::<ScreenAdd>().color()[0];
    assert!(mid > 0.3 && mid < 0.7, "halfway up the ramp: {mid}");
    for _ in 0..20 {
        step(&mut app);
    }
    assert_eq!(app.world().resource::<ScreenAdd>().color(), [1.0; 3]);
}

fn real_root() -> Option<Arc<ffxi_dat::DatRoot>> {
    ffxi_dat::archive::open_test_install().map(Arc::new)
}

/// Zone 31 cs 15 starts `who1` out of DAT 30905 (ROM/62/111): its one 0x72 ramps the added
/// colour to full white over 60 frames, applied once, and the colour latches.
#[test]
fn real_dat_who1_cue_whitens_the_screen_once() {
    let Some(root) = real_root() else {
        return;
    };
    let mut app = screen_add_app(Some(root));
    push(&mut app, ViewerEvent::CutsceneStarted { event_id: 15 });
    push(
        &mut app,
        ViewerEvent::Cutscene {
            cue: CutsceneCue::Scheduler {
                dat_id: 30_905,
                actor: CutsceneActor::LocalPlayer,
                partner: CutsceneActor::LocalPlayer,
                tag: *b"who1",
                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
            },
        },
    );
    let stages = applied_stages(&mut app, 300);
    assert_eq!(stages.len(), 1, "who1 applies its 0x72 once: {stages:?}");
    assert_eq!(stages[0].2, [1.0; 3]);
    assert_eq!(stages[0].3, 1.0, "60 frames");
    assert_eq!(app.world().resource::<ScreenAdd>().color(), [1.0; 3]);
    let cue = app
        .world()
        .resource::<ScreenColourCueLog>()
        .entries()
        .find(|c| matches!(c.kind, ScreenColourCueKind::Scheduler { .. }))
        .copied()
        .expect("the cue is logged");
    assert!(cue.applied);
}

/// Zone 31 cs 15's scene routines (ROM3/0/33): `sn01` adds a dim grey over 230 frames, and
/// `hikd` adds a warm grey over 10 frames, then takes it away over 50 frames 10 frames later.
#[test]
fn real_dat_zone_31_scene_routines_drive_the_added_colour() {
    let Some(root) = real_root() else {
        return;
    };
    let mut app = screen_add_app(Some(root));
    push(&mut app, ViewerEvent::CutsceneStarted { event_id: 15 });
    let zone_cue = |key| ViewerEvent::Cutscene {
        cue: CutsceneCue::ZoneScheduler {
            key,
            actor: CutsceneActor::LocalPlayer,
            partner: CutsceneActor::LocalPlayer,
            zone_id: 31,
        },
    };

    push(&mut app, zone_cue(*b"sn01"));
    let sn01 = applied_stages(&mut app, 600);
    assert_eq!(sn01.len(), 1, "sn01: {sn01:?}");
    assert!(
        sn01[0].0 > 60,
        "sn01 adds after its leading routines: {sn01:?}"
    );
    let grey = f32::from(0x14_u8) / 255.0;
    assert!(
        sn01[0].2.iter().all(|&c| (c - grey).abs() < 1e-4),
        "{sn01:?}"
    );
    assert!((sn01[0].3 - 230.0 / ROUTINE_FPS).abs() < 1e-4);

    push(&mut app, zone_cue(*b"hikd"));
    let hikd = applied_stages(&mut app, 200);
    assert_eq!(hikd.len(), 2, "hikd: {hikd:?}");
    let warm = f32::from(0x58_u8) / 255.0;
    assert!((hikd[0].2[0] - warm).abs() < 1e-4, "{hikd:?}");
    assert!((hikd[0].3 - 10.0 / ROUTINE_FPS).abs() < 1e-4);
    assert_eq!(hikd[1].2, [0.0; 3]);
    assert!((hikd[1].3 - 50.0 / ROUTINE_FPS).abs() < 1e-4);
    assert!(
        (9..=11).contains(&(hikd[1].0 - hikd[0].0)),
        "the second stage fires 10 frames after the first: {hikd:?}"
    );
}

/// Latches the screen black, as a departure fade leaves it before a scene's own fade-in.
fn latch_black(app: &mut App) {
    app.world_mut()
        .resource_mut::<ScreenFade>()
        .start(&FadeProgram {
            steps: vec![FadeStep {
                start_secs: 0.0,
                duration_secs: 0.0,
                dest: [0.0, 0.0, 0.0, 1.0],
            }],
        });
    step(app);
    assert!(app.world().resource::<ScreenFade>().opacity() >= 1.0);
}

fn fade_stage_count(app: &App) -> usize {
    app.world()
        .resource::<ScreenColourCueLog>()
        .entries()
        .filter(|c| matches!(c.kind, ScreenColourCueKind::FadeStage { .. }))
        .count()
}

/// A routine of any DAT but the fade DAT drives the screen tint through its own stage 0x0F.
#[test]
fn a_running_routine_with_a_0x0f_fades_the_screen_in() {
    let mut app = screen_add_app(None);
    latch_black(&mut app);
    let player = app
        .world()
        .resource::<kuluu_render_actors::scene::TrackedEntities>()
        .by_id[&SELF_ID];
    let routine = screen_color_routine(*b"fi60", FADE_IN_DEST);
    let active = ActiveScheduler::from_routine(
        &RoutineLookup::new().with_dat(std::slice::from_ref(&routine)),
        b"fi60",
    )
    .expect("routine");
    app.world_mut()
        .entity_mut(player)
        .insert(ActiveSchedulers::one(active));
    for _ in 0..u32::from(FADE_FRAMES) / 2 {
        step(&mut app);
    }
    let mid = app.world().resource::<ScreenFade>().opacity();
    assert!(mid > 0.2 && mid < 0.8, "halfway through the fade: {mid}");
    for _ in 0..u32::from(FADE_FRAMES) {
        step(&mut app);
    }
    assert!(app.world().resource::<ScreenFade>().is_clear());
    assert_eq!(fade_stage_count(&app), 1, "the stage applies once");
}

/// Southern San d'Oria [S] cs 155 starts `fi60` out of event DAT 57176 (ROM/231/56) after the
/// fade DAT's `fdo1` has latched the screen black. Its one 0x0F drives the tint back to identity
/// over 60 frames, so the scene shots show.
#[test]
fn real_dat_cs155_fi60_fades_the_opening_in() {
    let Some(root) = real_root() else {
        return;
    };
    let mut app = screen_add_app(Some(root));
    push(&mut app, ViewerEvent::CutsceneStarted { event_id: 155 });
    latch_black(&mut app);
    push(
        &mut app,
        ViewerEvent::Cutscene {
            cue: CutsceneCue::Scheduler {
                dat_id: 57_176,
                actor: CutsceneActor::LocalPlayer,
                partner: CutsceneActor::LocalPlayer,
                tag: *b"fi60",
                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
            },
        },
    );
    for _ in 0..180 {
        #[cfg(not(target_arch = "wasm32"))]
        super::tests::await_action_dat_loads(&app);
        step(&mut app);
    }
    let stage = app
        .world()
        .resource::<ScreenColourCueLog>()
        .entries()
        .find_map(|c| match c.kind {
            ScreenColourCueKind::FadeStage { duration_secs, .. } => Some(duration_secs),
            _ => None,
        })
        .expect("fi60 applies its 0x0F");
    assert!(
        (stage - 60.0 / ROUTINE_FPS).abs() < 1e-4,
        "60 frames: {stage}"
    );
    assert!(app.world().resource::<ScreenFade>().is_clear());
}
