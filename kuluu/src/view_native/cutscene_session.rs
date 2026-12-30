//! The native side of the cutscene stack: the renderer's finish report for
//! cutscene motion routines, and the event-control release when the game phase
//! ends. The event VM parks its WAIT* on a pending hold until the report
//! releases it (the session's deadline sweep is the last-resort release for
//! stopped routines and sessions that run no renderer at all).

use bevy::prelude::*;
use kuluu_render::hud::event_text_roll::EventTextRollEnded;
use kuluu_render::scheduler_runtime::{CutsceneMotionDone, TEXT_ROLL_HOLD_KEY};

use super::input::CommandTx;
use super::AppPhase;
use kuluu_session::state::{AgentCommand, CutsceneActor};

/// Reports cutscene motion completion to the session and releases event
/// control at the session boundary. Pairs with `kuluu_render::CutscenePlugins`.
pub struct CutsceneSessionPlugin;

impl Plugin for CutsceneSessionPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<EventTextRollEnded>()
            .add_systems(
                Update,
                (
                    report_cutscene_motion_done_system.after(kuluu_render::chase_camera_system),
                    report_text_roll_end_system,
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                OnExit(AppPhase::InGame),
                kuluu_render::cutscene::release_cutscene_control,
            );
    }
}

/// The report carries kuluu-snapshot's actor copy; the command wants
/// kuluu-session's. Same shape, both resolved against the running event's
/// entity before the cue crossed the boundary.
fn session_actor(actor: kuluu_snapshot::CutsceneActor) -> CutsceneActor {
    match actor {
        kuluu_snapshot::CutsceneActor::LocalPlayer => CutsceneActor::LocalPlayer,
        kuluu_snapshot::CutsceneActor::Entity { server_id } => CutsceneActor::Entity { server_id },
    }
}

pub fn report_cutscene_motion_done_system(
    cmd_tx: Res<CommandTx>,
    mut done: MessageReader<CutsceneMotionDone>,
) {
    for CutsceneMotionDone { actor, key } in done.read() {
        let _ = cmd_tx.0.try_send(AgentCommand::CutsceneMotionDone {
            actor: session_actor(*actor),
            key: *key,
        });
    }
}

/// The roll's end report releases the event's 0x71 case 0x53 wait.
pub fn report_text_roll_end_system(
    cmd_tx: Res<CommandTx>,
    mut ended: MessageReader<EventTextRollEnded>,
) {
    for EventTextRollEnded in ended.read() {
        let _ = cmd_tx.0.try_send(AgentCommand::CutsceneMotionDone {
            actor: CutsceneActor::LocalPlayer,
            key: TEXT_ROLL_HOLD_KEY,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::cutscene::{CutsceneMode, EventNameOverrides, ScreenFade};
    use kuluu_render::hud_hide::HudHidden;

    fn app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .add_message::<CutsceneMotionDone>()
            .insert_resource(CommandTx(tx))
            .init_resource::<CutsceneMode>()
            .init_resource::<ScreenFade>()
            .init_resource::<EventNameOverrides>()
            .init_resource::<HudHidden>()
            .add_plugins(CutsceneSessionPlugin);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        (app, rx)
    }

    #[test]
    fn a_motion_finish_reaches_the_session() {
        let (mut app, mut rx) = app();
        app.world_mut().write_message(CutsceneMotionDone {
            actor: kuluu_snapshot::CutsceneActor::Entity { server_id: 7 },
            key: *b"walk",
        });
        app.update();
        match rx.try_recv() {
            Ok(AgentCommand::CutsceneMotionDone { actor, key }) => {
                assert_eq!(actor, CutsceneActor::Entity { server_id: 7 });
                assert_eq!(key, *b"walk");
            }
            other => panic!("expected CutsceneMotionDone, got {other:?}"),
        }
    }

    #[test]
    fn leaving_the_game_releases_event_control_but_not_a_manual_hide() {
        let (mut app, _rx) = app();
        {
            let world = app.world_mut();
            let mut mode = world.resource_mut::<CutsceneMode>();
            mode.active = true;
            mode.camera_locked = true;
            *world.resource_mut::<HudHidden>() = HudHidden {
                manual: true,
                cutscene: true,
                zoning: false,
                mog_house_exit: false,
                zone_load: false,
            };
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert_eq!(
            *app.world().resource::<CutsceneMode>(),
            CutsceneMode::default()
        );
        let hidden = app.world().resource::<HudHidden>();
        assert!(hidden.manual && !hidden.cutscene);
    }
}
