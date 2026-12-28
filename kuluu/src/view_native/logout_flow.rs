//! Logout and shutdown flow (kuluu-next-7m8.29).
//!
//! [`LogoutFlowPlugin`] owns the [`LogoutRequested`] intent and the disconnect
//! outcome: a clean `/logout` resumes the character list, `/shutdown` writes the
//! single `AppExit`, and a forced disconnect returns to the launcher front with an
//! error toast. `/exit` writes [`ExitNowRequested`]; the plugin sends the final
//! ReqLogout and Disconnect, then the `AppExit`. Optional observers such as the
//! enhanced countdown banner read the intent and never send commands or exit the app.
//!
//! A `/shutdown` the player has not cancelled also closes the client when the server ends
//! the session some other way, e.g. a dropped link or a server that removes the character
//! without the shutdown reply ([`PendingShutdown`]).
//!
//! [`LogoutRequested`]: kuluu_render::logout_flow::LogoutRequested
use bevy::prelude::*;
use kuluu_render::{EventLog, SceneState};
use kuluu_session::state::{AgentCommand, ReqLogoutKind};
use kuluu_snapshot::{Stage as WireStage, ViewerEvent};

use super::connection_lost::{ConnectionLost, LostLink};
use super::input::CommandTx;
use super::launcher_ui::LoginErrorMsg;
use super::AppPhase;

/// Registers the logout intents, the `/exit` handler, and the InGame disconnect watcher.
pub struct LogoutFlowPlugin;

impl Plugin for LogoutFlowPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<kuluu_render::logout_flow::LogoutRequested>()
            .add_message::<ExitNowRequested>()
            .init_resource::<PendingShutdown>()
            .add_systems(
                Update,
                (
                    exit_now,
                    (track_pending_shutdown, return_to_launcher_on_disconnect)
                        .chain()
                        .run_if(in_state(AppPhase::InGame)),
                ),
            );
    }
}

/// `/exit`: request shutdown and close the window now, without the server countdown.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitNowRequested;

/// Sends ReqLogout and Disconnect over the one command channel, then writes
/// `AppExit`. The session transmits before it reads again, so the server learns
/// we are leaving rather than seeing a dropped link. A full or absent channel
/// still exits: the server then sees the link drop. The run loop arms the exit
/// watchdog when it observes the `AppExit`.
fn exit_now(
    mut requests: MessageReader<ExitNowRequested>,
    cmd_tx: Option<Res<CommandTx>>,
    mut exit: MessageWriter<AppExit>,
) {
    if requests.read().count() == 0 {
        return;
    }
    send_final_requests(cmd_tx.as_deref());
    exit.write_default();
}

/// The closing ReqLogout and Disconnect, so the server sees the player leave. A
/// full or absent channel sends nothing and the server sees the link drop.
pub(crate) fn send_final_requests(cmd_tx: Option<&CommandTx>) {
    if let Some(cmd_tx) = cmd_tx {
        let _ = cmd_tx.0.try_send(AgentCommand::ReqLogout {
            kind: ReqLogoutKind::ShutdownOn,
        });
        let _ = cmd_tx.0.try_send(AgentCommand::Disconnect);
    }
}

/// Present while an ending dialog owns the screen after the session closed. The
/// disconnect watcher leaves the scene in place; the owner then exits the process.
#[derive(Resource, Debug, Default)]
pub(crate) struct SessionEndHold;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DisconnectKind {
    /// A clean `/logout`: the account session is retained, so the launcher
    /// resumes the character list.
    Clean,

    /// A clean `/shutdown`: the client closes rather than returning to the
    /// launcher front (issue #156 differentiated the destinations; Kuluu's
    /// launcher front is a login screen, so shutdown exits the app instead).
    Shutdown,

    /// The server went silent past the session's no-packet timeout. The client
    /// shows the connection-lost notice, then returns to the launcher front.
    Timeout,

    /// A forced / unexpected disconnect: the launcher front with an error toast.
    Forced,
}

/// Margin by which an unconfirmed `/shutdown` outlasts the session's no-packet timeout.
const UNCONFIRMED_SHUTDOWN_MARGIN_SECS: f64 = 30.0;

/// How long a `/shutdown` with no countdown yet stays pending. A server that removes the
/// character at once sends no countdown, and the link then ends by the session's
/// no-packet timeout, so the request must stay pending past that timeout. A request the
/// server rejects also sends none.
fn unconfirmed_shutdown_secs() -> f64 {
    kuluu_session::net_health::MAP_SILENCE_TIMEOUT.as_secs_f64() + UNCONFIRMED_SHUTDOWN_MARGIN_SECS
}

/// The player's `/shutdown`, from its request until the server cancels it or the session
/// ends. The disconnect watcher closes the client on any disconnect while it is pending.
#[derive(Resource, Debug, Default)]
pub(crate) struct PendingShutdown {
    /// Real time of the request.
    requested_at: Option<f64>,
    /// The server sent a shutdown countdown for this request.
    countdown_seen: bool,
}

impl PendingShutdown {
    fn is_pending(&self) -> bool {
        self.requested_at.is_some()
    }
}

/// Arms [`PendingShutdown`] on a `/shutdown` start and disarms it on a `/logout` start,
/// on a countdown that the server cancels while the session lives, and when an
/// unconfirmed request times out. A disconnect leaves it for the watcher.
fn track_pending_shutdown(
    mut requests: MessageReader<kuluu_render::logout_flow::LogoutRequested>,
    scene: Option<Res<SceneState>>,
    time: Res<Time<Real>>,
    mut pending: ResMut<PendingShutdown>,
) {
    let now = time.elapsed_secs_f64();
    if let Some(request) = requests.read().last() {
        *pending = PendingShutdown {
            requested_at: request.shutdown.then_some(now),
            countdown_seen: false,
        };
    }
    let Some(requested_at) = pending.requested_at else {
        return;
    };
    let Some(scene) = scene else { return };
    if scene.snapshot.stage == WireStage::Disconnected {
        return;
    }
    match scene.snapshot.logout_countdown {
        Some(countdown) if countdown.shutdown => pending.countdown_seen = true,
        _ if pending.countdown_seen => *pending = PendingShutdown::default(),
        _ if now - requested_at > unconfirmed_shutdown_secs() => {
            *pending = PendingShutdown::default();
        }
        _ => {}
    }
}

/// Inserted when a session ends and the player stays signed in, so the
/// launcher re-auths and skips the login/server-select screen. The value says
/// which screen that sign-in opens.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResumeSignIn {
    /// A clean `/logout`: the title Config Logout Destination decides.
    AfterLogout,
    /// OK on the connection-lost notice: the default sign-in landing.
    AfterConnectionLost,
}

/// Which silence ended the link, or `None` for every other reason.
fn lost_link(reason: &str) -> Option<LostLink> {
    if reason.starts_with("no server packets") {
        Some(LostLink::ServerSilent)
    } else if reason.starts_with("no login reply") {
        Some(LostLink::LoginUnanswered)
    } else {
        None
    }
}

fn classify_disconnect_reason(reason: &str) -> DisconnectKind {
    if reason.starts_with("server logout state=") {
        DisconnectKind::Clean
    } else if reason.starts_with("server shutdown state=") {
        DisconnectKind::Shutdown
    } else if lost_link(reason).is_some() {
        DisconnectKind::Timeout
    } else {
        DisconnectKind::Forced
    }
}

/// Disconnect watcher: returns the app to the launcher once the wire reports
/// Disconnected. A Clean logout re-arms the character-list resume. A
/// Shutdown (/shutdown) still runs the state transition so the OnExit(InGame)
/// teardown fires, then the AppExit the winit loop observes after this frame
/// ends the process. A forced disconnect during a [`PendingShutdown`] counts as
/// a Shutdown: the player asked to quit.
fn return_to_launcher_on_disconnect(
    mut commands: Commands,
    scene: Option<Res<SceneState>>,
    events: Option<Res<EventLog>>,
    mut err: ResMut<LoginErrorMsg>,
    mut next_phase: ResMut<NextState<AppPhase>>,
    mut exit: MessageWriter<AppExit>,
    mut pending: ResMut<PendingShutdown>,
    hold: Option<Res<SessionEndHold>>,
) {
    if hold.is_some() {
        return;
    }
    let Some(scene) = scene else { return };
    if scene.snapshot.stage != WireStage::Disconnected {
        return;
    }

    let reason = events.as_ref().and_then(|log| {
        log.recent.iter().rev().find_map(|e| match e {
            ViewerEvent::Disconnected { reason } => Some(reason.as_str()),
            _ => None,
        })
    });
    let mut kind = reason.map_or(DisconnectKind::Forced, classify_disconnect_reason);
    let requested_shutdown = pending.is_pending();
    if matches!(kind, DisconnectKind::Forced | DisconnectKind::Timeout) && requested_shutdown {
        kind = DisconnectKind::Shutdown;
    }
    *pending = PendingShutdown::default();

    if kind == DisconnectKind::Timeout {
        tracing::info!(
            ?reason,
            "disconnect-watcher: connection lost, showing notice"
        );
        commands.insert_resource(SessionEndHold);
        let link = reason.and_then(lost_link).unwrap_or_default();
        commands.insert_resource(ConnectionLost::new(link));
        return;
    }
    if matches!(kind, DisconnectKind::Forced) && err.0.is_empty() {
        err.0 = "Disconnected from server. Press Esc to return to login.".into();
    }
    match kind {
        DisconnectKind::Clean => {
            commands.insert_resource(ResumeSignIn::AfterLogout);
        }
        DisconnectKind::Shutdown => {
            exit.write_default();
        }
        DisconnectKind::Forced | DisconnectKind::Timeout => {}
    }
    tracing::info!(
        ?kind,
        ?reason,
        requested_shutdown,
        "disconnect-watcher: returning AppPhase to Launcher"
    );
    next_phase.set(AppPhase::Launcher);
}

#[cfg(test)]
mod tests {
    use super::{classify_disconnect_reason, DisconnectKind};

    #[test]
    fn silence_classified_timeout() {
        assert_eq!(
            classify_disconnect_reason("no server packets for 90s"),
            DisconnectKind::Timeout
        );
        assert_eq!(
            classify_disconnect_reason("agent requested"),
            DisconnectKind::Forced
        );
    }

    #[test]
    fn server_logout_classified_clean() {
        assert_eq!(
            classify_disconnect_reason("server logout state=1"),
            DisconnectKind::Clean
        );
        assert_eq!(
            classify_disconnect_reason("server logout state=2"),
            DisconnectKind::Clean
        );
    }

    /// The /shutdown flavor must classify as Shutdown, distinct from Clean:
    /// the watcher closes the client on Shutdown and resumes the character
    /// list only on Clean.
    #[test]
    fn server_shutdown_classified_shutdown() {
        assert_eq!(
            classify_disconnect_reason("server shutdown state=1"),
            DisconnectKind::Shutdown
        );
        assert_eq!(
            classify_disconnect_reason("server shutdown state=2"),
            DisconnectKind::Shutdown
        );
    }

    #[test]
    fn timeout_kick_agent_classified_forced() {
        assert_eq!(
            classify_disconnect_reason("connection reset"),
            DisconnectKind::Forced
        );
        assert_eq!(
            classify_disconnect_reason("agent requested disconnect"),
            DisconnectKind::Forced
        );
        assert_eq!(classify_disconnect_reason(""), DisconnectKind::Forced);
    }

    #[cfg(test)]
    mod watcher {
        use super::super::{
            return_to_launcher_on_disconnect, AppPhase, ConnectionLost, LoginErrorMsg, LostLink,
            PendingShutdown, ResumeSignIn, SessionEndHold,
        };
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        use kuluu_render::{EventLog, SceneState};
        use kuluu_snapshot::{Stage, ViewerEvent};

        fn watcher_app(reason: &str) -> App {
            let mut app = App::new();
            let mut scene = SceneState::default();
            scene.snapshot.stage = Stage::Disconnected;
            app.insert_resource(scene);
            let mut log = EventLog::default();
            log.recent.push_back(ViewerEvent::Disconnected {
                reason: reason.into(),
            });
            app.insert_resource(log);
            app.init_resource::<LoginErrorMsg>();
            app.init_resource::<PendingShutdown>();
            app.insert_resource(NextState::<AppPhase>::default());
            app
        }

        #[test]
        fn an_ending_hold_keeps_the_scene_and_the_app_open() {
            let mut app = watcher_app("agent requested disconnect");
            app.insert_resource(SessionEndHold);
            app.world_mut()
                .run_system_once(return_to_launcher_on_disconnect)
                .unwrap();
            assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 0);
            assert!(app.world().resource::<LoginErrorMsg>().0.is_empty());
        }

        #[test]
        fn shutdown_disconnect_closes_the_client() {
            let mut app = watcher_app("server shutdown state=1");
            app.world_mut()
                .run_system_once(return_to_launcher_on_disconnect)
                .unwrap();
            assert_eq!(
                app.world().resource::<Messages<AppExit>>().len(),
                1,
                "/shutdown must close the client"
            );
            assert!(
                app.world().get_resource::<ResumeSignIn>().is_none(),
                "/shutdown must not resume the character list"
            );
        }

        #[test]
        fn logout_disconnect_resumes_the_character_list() {
            let mut app = watcher_app("server logout state=1");
            app.world_mut()
                .run_system_once(return_to_launcher_on_disconnect)
                .unwrap();
            assert_eq!(
                app.world().resource::<Messages<AppExit>>().len(),
                0,
                "/logout must keep the app open"
            );
            assert!(
                app.world().get_resource::<ResumeSignIn>().is_some(),
                "/logout must resume the character list"
            );
        }

        #[test]
        fn timeout_holds_the_scene_for_the_notice() {
            let mut app = watcher_app("no server packets for 90s");
            app.world_mut()
                .run_system_once(return_to_launcher_on_disconnect)
                .unwrap();
            assert!(app.world().get_resource::<SessionEndHold>().is_some());
            assert!(app.world().get_resource::<ConnectionLost>().is_some());
            assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 0);
            assert!(app.world().resource::<LoginErrorMsg>().0.is_empty());
        }

        #[test]
        fn an_unanswered_login_shows_its_own_notice() {
            for (reason, link) in [
                (
                    "no login reply from the map server for 120s",
                    LostLink::LoginUnanswered,
                ),
                ("no server packets for 90s", LostLink::ServerSilent),
            ] {
                let mut app = watcher_app(reason);
                app.world_mut()
                    .run_system_once(return_to_launcher_on_disconnect)
                    .unwrap();
                assert_eq!(app.world().resource::<ConnectionLost>().link(), link);
            }
        }

        #[test]
        fn forced_disconnect_stays_on_the_launcher_front() {
            let mut app = watcher_app("connection reset");
            app.world_mut()
                .run_system_once(return_to_launcher_on_disconnect)
                .unwrap();
            assert_eq!(
                app.world().resource::<Messages<AppExit>>().len(),
                0,
                "a forced disconnect must not close the client"
            );
            assert!(
                app.world().get_resource::<ResumeSignIn>().is_none(),
                "a forced disconnect must not resume the character list"
            );
            assert!(
                !app.world().resource::<LoginErrorMsg>().0.is_empty(),
                "a forced disconnect must keep its error toast"
            );
        }
    }

    /// The flow plugin composes with and without the optional countdown observer.
    mod composition {
        use super::super::{AppPhase, LoginErrorMsg, LogoutFlowPlugin};
        use bevy::prelude::*;
        use kuluu_render::logout_flow::LogoutRequested;
        use kuluu_render::{EventLog, SceneState};
        use kuluu_snapshot::{Stage, ViewerEvent};

        fn flow_app() -> App {
            let mut app = App::new();
            app.add_plugins(bevy::state::app::StatesPlugin)
                .init_state::<AppPhase>()
                .init_resource::<Time>()
                .init_resource::<Time<Real>>()
                .init_resource::<SceneState>()
                .init_resource::<EventLog>()
                .init_resource::<LoginErrorMsg>()
                .add_plugins(LogoutFlowPlugin);
            // The first real-time update only records its instant; later ones advance.
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .update_with_duration(std::time::Duration::ZERO);
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(AppPhase::InGame);
            app.update();
            app
        }

        fn disconnect(app: &mut App, reason: &str) {
            app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
            app.world_mut().resource_mut::<EventLog>().recent.push_back(
                ViewerEvent::Disconnected {
                    reason: reason.into(),
                },
            );
            app.update();
        }

        fn exits(app: &App) -> usize {
            app.world().resource::<Messages<AppExit>>().len()
        }

        fn set_countdown(app: &mut App, countdown: Option<u16>) {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .logout_countdown =
                countdown.map(|seconds_remaining| kuluu_snapshot::LogoutCountdown {
                    seconds_remaining,
                    shutdown: true,
                });
            app.update();
        }

        /// A server that drops the character without the shutdown reply.
        #[test]
        fn a_forced_disconnect_after_shutdown_closes_the_client() {
            let mut app = flow_app();
            app.world_mut()
                .write_message(LogoutRequested { shutdown: true });
            app.update();
            disconnect(&mut app, "no server packets for 90s");
            assert_eq!(exits(&app), 1, "the player asked to quit");
            assert!(
                app.world().resource::<LoginErrorMsg>().0.is_empty(),
                "a requested shutdown shows no login error"
            );
        }

        #[test]
        fn a_forced_disconnect_after_a_cancelled_shutdown_stays_on_the_launcher() {
            let mut app = flow_app();
            app.world_mut()
                .write_message(LogoutRequested { shutdown: true });
            app.update();
            set_countdown(&mut app, Some(30));
            set_countdown(&mut app, None);
            disconnect(&mut app, "connection reset");
            assert_eq!(exits(&app), 0);
            assert!(!app.world().resource::<LoginErrorMsg>().0.is_empty());
        }

        #[test]
        fn a_logout_after_shutdown_replaces_it() {
            let mut app = flow_app();
            app.world_mut()
                .write_message(LogoutRequested { shutdown: true });
            app.update();
            app.world_mut()
                .write_message(LogoutRequested { shutdown: false });
            app.update();
            disconnect(&mut app, "no server packets for 90s");
            assert_eq!(exits(&app), 0);
        }

        #[test]
        fn an_unconfirmed_shutdown_expires() {
            let mut app = flow_app();
            app.world_mut()
                .write_message(LogoutRequested { shutdown: true });
            app.update();
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .update_with_duration(std::time::Duration::from_secs(121));
            app.update();
            disconnect(&mut app, "no server packets for 90s");
            assert_eq!(exits(&app), 0);
        }

        /// A server that removes the character at once sends no countdown; the link
        /// then ends at the session's no-packet timeout, and the client still exits.
        #[test]
        fn an_unconfirmed_shutdown_outlasts_the_silence_timeout() {
            let mut app = flow_app();
            app.world_mut()
                .write_message(LogoutRequested { shutdown: true });
            app.update();
            let silence = kuluu_session::net_health::MAP_SILENCE_TIMEOUT;
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .update_with_duration(silence + std::time::Duration::from_secs(1));
            app.update();
            disconnect(&mut app, "no server packets for 90s");
            assert_eq!(exits(&app), 1);
        }

        #[test]
        fn a_running_countdown_keeps_the_shutdown_pending() {
            let mut app = flow_app();
            app.world_mut()
                .write_message(LogoutRequested { shutdown: true });
            app.update();
            set_countdown(&mut app, Some(30));
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .update_with_duration(std::time::Duration::from_secs(121));
            set_countdown(&mut app, Some(5));
            disconnect(&mut app, "connection reset");
            assert_eq!(exits(&app), 1);
        }

        #[test]
        fn shutdown_exits_without_the_countdown_plugin() {
            let mut app = flow_app();
            app.world_mut()
                .write_message(LogoutRequested { shutdown: true });
            app.update();
            assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 0);
            disconnect(&mut app, "server shutdown state=1");
            assert_eq!(
                app.world().resource::<Messages<AppExit>>().len(),
                1,
                "the flow plugin alone owns the shutdown exit"
            );
            #[cfg(feature = "enhanced-shutdown-counter")]
            assert!(
                app.world()
                    .get_resource::<kuluu_render::hud::logout_countdown::PendingLogoutRequest>()
                    .is_none(),
                "omitting the countdown plugin leaves no banner state"
            );
        }

        #[cfg(feature = "enhanced-shutdown-counter")]
        #[test]
        fn countdown_observes_one_request_and_never_exits() {
            use kuluu_render::hud::logout_countdown::{
                LogoutCountdownBanner, LogoutCountdownPlugin, LogoutRequestState,
                PendingLogoutRequest,
            };
            let mut app = App::new();
            app.add_plugins(bevy::state::app::StatesPlugin)
                .init_state::<AppPhase>()
                .init_resource::<Time>()
                .init_resource::<Time<Real>>()
                .init_resource::<SceneState>()
                .init_resource::<EventLog>()
                .init_resource::<LoginErrorMsg>()
                .init_resource::<kuluu_render::combat_stance::RestStance>()
                .add_message::<kuluu_render::ToastEvent>()
                .add_plugins(LogoutFlowPlugin)
                .add_plugins(LogoutCountdownPlugin {
                    spawn_schedule: OnEnter(AppPhase::InGame),
                });
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .update_with_duration(std::time::Duration::ZERO);
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(AppPhase::InGame);
            app.update();

            app.world_mut()
                .write_message(LogoutRequested { shutdown: true });
            app.update();
            assert!(matches!(
                app.world().resource::<PendingLogoutRequest>().state,
                LogoutRequestState::AwaitingTick { shutdown: true, .. }
            ));
            let banners = app
                .world_mut()
                .query_filtered::<(), With<LogoutCountdownBanner>>()
                .iter(app.world())
                .count();
            assert_eq!(banners, 1, "OnEnter(InGame) spawns one banner");
            assert_eq!(
                app.world().resource::<Messages<AppExit>>().len(),
                0,
                "the countdown observer never exits the app"
            );

            disconnect(&mut app, "server shutdown state=1");
            assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
        }
    }

    /// `/exit` sends its final requests before the exit, and still exits
    /// when the command channel is full or absent.
    mod exit_now {
        use super::super::{exit_now, ExitNowRequested};
        use crate::view_native::input::CommandTx;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        use kuluu_session::state::{AgentCommand, ReqLogoutKind};

        fn exit_app(cmd_tx: Option<CommandTx>) -> App {
            let mut app = App::new();
            app.add_message::<ExitNowRequested>();
            if let Some(cmd_tx) = cmd_tx {
                app.insert_resource(cmd_tx);
            }
            app
        }

        fn exits(app: &App) -> usize {
            app.world().resource::<Messages<AppExit>>().len()
        }

        #[test]
        fn no_request_sends_nothing() {
            let (tx, mut rx) = tokio::sync::mpsc::channel(4);
            let mut app = exit_app(Some(CommandTx(tx)));
            app.world_mut().run_system_once(exit_now).unwrap();
            assert!(rx.try_recv().is_err());
            assert_eq!(exits(&app), 0);
        }

        #[test]
        fn final_requests_precede_the_exit() {
            let (tx, mut rx) = tokio::sync::mpsc::channel(4);
            let mut app = exit_app(Some(CommandTx(tx)));
            app.world_mut().write_message(ExitNowRequested);
            app.world_mut().run_system_once(exit_now).unwrap();
            assert!(matches!(
                rx.try_recv(),
                Ok(AgentCommand::ReqLogout {
                    kind: ReqLogoutKind::ShutdownOn
                })
            ));
            assert!(matches!(rx.try_recv(), Ok(AgentCommand::Disconnect)));
            assert!(rx.try_recv().is_err(), "exactly two final requests");
            assert_eq!(exits(&app), 1, "one exit");
        }

        #[test]
        fn full_queue_still_exits() {
            let (tx, mut rx) = tokio::sync::mpsc::channel(1);
            tx.try_send(AgentCommand::Cancel).unwrap();
            let mut app = exit_app(Some(CommandTx(tx)));
            app.world_mut().write_message(ExitNowRequested);
            app.world_mut().run_system_once(exit_now).unwrap();
            assert!(matches!(rx.try_recv(), Ok(AgentCommand::Cancel)));
            assert!(rx.try_recv().is_err(), "dropped requests are not retried");
            assert_eq!(exits(&app), 1);
        }

        #[test]
        fn absent_session_still_exits() {
            let mut app = exit_app(None);
            app.world_mut().write_message(ExitNowRequested);
            app.world_mut().run_system_once(exit_now).unwrap();
            assert_eq!(exits(&app), 1);
        }
    }
}
