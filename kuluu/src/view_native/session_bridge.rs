//! The native session bridge: spawning the session for the launcher's
//! selection, publishing it as [`NativeSource`] and its command and event
//! channels, and detaching the agent socket when the game phase ends.
//! Sockets, protocol reducers and reliable state delivery stay in
//! kuluu-session.

use super::chocobo_race_data::ChocoboRaceDataStore;
use super::*;

/// Owns attaching and detaching the native session bridge.
pub struct SessionBridgePlugin;

impl Plugin for SessionBridgePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppPhase::Connecting), bridge_connecting)
            .add_systems(OnExit(AppPhase::InGame), detach_native_source);
        #[cfg(unix)]
        app.add_systems(OnExit(AppPhase::InGame), clear_agent_session_on_exit);
    }
}

/// Spawns the session for the launcher's pending selection and hands the
/// window to the in-game phase. The debug-control handle and the
/// stair-capture drive channel are inserted whether or not their listeners
/// run, so the focus-less GUI driving and the input path can depend on them
/// with no socket or env var present. Viewer screenshot commands land on the
/// shared debug-control handle, not the session. A relogin in the same
/// window hands the live agent socket the new session's channels.
fn bridge_connecting(
    mut commands: Commands,
    mut pending: ResMut<PendingConnect>,
    runtime: Res<launcher_ui::RuntimeHandle>,
    server: Res<launcher_ui::ServerInfo>,
    ports: Res<SessionPorts>,
    relay: Res<RelayListen>,
    #[cfg(unix)] agent: Res<AgentListen>,
    #[cfg(unix)] mut agent_swap: Option<ResMut<AgentSessionSwap>>,
    dat_root_res: Res<DatRootRes>,
    dev_event_release: Option<Res<DevEventRelease>>,
    race_data: Option<Res<ChocoboRaceDataStore>>,
    style_lock: Option<Res<super::style_lock::StyleLockRecordHandle>>,
    job_mastery: Option<Res<super::client_options::JobMasteryRecordHandle>>,
    background_aspect: Option<Res<super::event_aspect::BackgroundAspectHandle>>,
    mut next_phase: ResMut<NextState<AppPhase>>,
    mut err: ResMut<LoginErrorMsg>,
) {
    let Some(selection) = pending.0.take() else {
        err.0 = "internal: AppPhase::Connecting entered without PendingConnect".into();
        next_phase.set(AppPhase::Launcher);
        return;
    };

    let playonline_session = selection
        .initial_state
        .auth
        .is_playonline()
        .then(|| selection.initial_state.auth.clone());
    // Event scripts read the Casting Time pane through this shared readout.
    let casting_time = kuluu_render::hud::preparation_gauge::EventCastingTimeReadout::default();
    commands.insert_resource(casting_time.clone());
    // Event scripts read the music player through this shared readout.
    let music = kuluu_render::audio::EventMusicReadout::default();
    commands.insert_resource(music.clone());
    // The renderer publishes the zone collision here for the session's event scripts.
    let event_ground = kuluu_session::event_ground::EventGroundSlot::default();
    commands.insert_resource(event_ground::EventGroundHandle(event_ground.clone()));
    let cfg = kuluu_session::session::Config {
        server: server.server.clone(),
        map_host_override: ports.map_host_override.clone(),
        auth_port: ports.auth_port,
        data_port: ports.data_port,
        view_port: ports.view_port,
        search_port: ports.search_port,
        user: selection.user,
        password: selection.password,
        char_selection: kuluu_session::session::CharSelection::Id(selection.char_id),
        initial_state: Some(selection.initial_state),
        playonline_session,

        event_end: event_end_policy(dev_event_release.is_some()),
        dat_root: dat_root_res.0.clone(),
        casting_time: casting_time.0.clone(),
        music: music.0,
        event_ground,
        style_lock: style_lock
            .map(|record| record.0.clone())
            .unwrap_or_default(),
        job_mastery: job_mastery
            .map(|record| record.0.clone())
            .unwrap_or_default(),
        background_aspect: background_aspect
            .map(|record| record.0.clone())
            .unwrap_or_default(),
        chocobo_race_data: race_data.map(|data| data.0.clone()),
    };

    let _guard = runtime.0.enter();
    let (
        SessionHandle {
            state_rx,
            cmd_tx,
            event_tx,
            entity_changes_rx,
            session_task: _,
            folder_task: _,
        },
        action_receipts,
    ) = spawn_session_with_reactor_and_action_receipts(cfg, ReactorConfig::player());

    let debug_ctrl = kuluu_session::debug_control::DebugControl::new_shared();
    commands.insert_resource(DebugControlHandle(debug_ctrl.clone()));

    #[cfg(feature = "relay")]
    if let Some(addr) = relay.0 {
        let state_rx_relay = state_rx.clone();
        let event_tx_relay = event_tx.clone();
        let cmd_tx_relay = cmd_tx.clone();
        let debug_ctrl_relay = Some(debug_ctrl.clone());
        runtime.0.spawn(async move {
            if let Err(err) = kuluu_session::relay::serve(
                addr,
                state_rx_relay,
                event_tx_relay,
                cmd_tx_relay,
                debug_ctrl_relay,
            )
            .await
            {
                tracing::warn!(error = %err, "relay listener exited");
            }
        });
    }
    #[cfg(not(feature = "relay"))]
    let _ = relay;

    let stair_drive = std::sync::Arc::new(std::sync::Mutex::new(
        crate::view_native::input::StairDrive::default(),
    ));
    commands.insert_resource(crate::view_native::input::StairDriveHandle(
        stair_drive.clone(),
    ));
    if let Ok(spec) = std::env::var("FFXI_STAIR_DRIVE") {
        let addr: std::net::SocketAddr = spec.parse().unwrap_or_else(|_| {
            let port: u16 = spec.trim_start_matches(':').parse().unwrap_or(9537);
            std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, port))
        });
        let drive = stair_drive.clone();
        runtime.0.spawn(async move {
            crate::view_native::input::serve_stair_drive(addr, drive).await;
        });
    }

    #[cfg(unix)]
    if let Some(arg) = agent.0.clone() {
        let pause = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        commands.insert_resource(crate::view_native::AgentPaused(pause.clone()));
        let channels = kuluu_session::agent_socket::SessionChannels {
            cmd_tx: cmd_tx.clone(),
            event_tx: event_tx.clone(),
            pause: Some(pause),
            debug_ctrl: Some(debug_ctrl.clone()),
        };
        match agent_swap.as_mut() {
            Some(swap) => {
                if swap.0.send(Some(channels)).is_err() {
                    tracing::warn!("agent socket listener gone; new session not served");
                }
            }
            None => {
                let listen = kuluu_session::agent_socket::resolve_listen(&arg);
                let (swap_tx, swap_rx) = tokio::sync::watch::channel(Some(channels));
                commands.insert_resource(AgentSessionSwap(swap_tx));
                runtime.0.spawn(async move {
                    if let Err(err) =
                        kuluu_session::agent_socket::serve_dynamic(listen, swap_rx).await
                    {
                        tracing::warn!(error = %err, "agent socket listener exited");
                    }
                });
            }
        }
    }

    commands.insert_resource(NativeSource::with_action_receipts(
        &runtime.0,
        state_rx,
        action_receipts,
        entity_changes_rx,
    ));
    commands.insert_resource(CommandTx(cmd_tx));

    commands.insert_resource(SessionEventTx(event_tx));

    next_phase.set(AppPhase::InGame);
}

#[cfg(unix)]
fn clear_agent_session_on_exit(agent_swap: Option<Res<AgentSessionSwap>>) {
    if let Some(swap) = agent_swap {
        if swap.0.send(None).is_err() {
            tracing::debug!("agent socket listener already gone");
        }
    }
}

/// Leaving the game phase drops the session's [`NativeSource`]; its drop
/// aborts the translator task, so no frame from the old session reaches the
/// launcher or the next session. Ingest only runs while the resource exists.
fn detach_native_source(mut commands: Commands) {
    commands.remove_resource::<NativeSource>();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn systems_named(
        app: &mut App,
        schedule: impl bevy::ecs::schedule::ScheduleLabel,
        name: &str,
    ) -> usize {
        app.world_mut().schedule_scope(schedule, |world, schedule| {
            schedule.initialize(world).unwrap();
            schedule
                .systems()
                .unwrap()
                .filter(|(_, system)| system.name().as_string().ends_with(name))
                .count()
        })
    }

    /// The plugin is the one attach owner; without it nothing spawns a session.
    #[test]
    fn the_plugin_owns_the_bridge_attach() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .init_schedule(OnEnter(AppPhase::Connecting))
            .init_schedule(OnExit(AppPhase::InGame))
            .add_plugins(SessionBridgePlugin);
        assert_eq!(
            systems_named(&mut app, OnEnter(AppPhase::Connecting), "bridge_connecting"),
            1
        );
        assert_eq!(
            systems_named(&mut app, OnExit(AppPhase::InGame), "detach_native_source"),
            1
        );

        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .init_schedule(OnEnter(AppPhase::Connecting));
        assert_eq!(
            systems_named(&mut app, OnEnter(AppPhase::Connecting), "bridge_connecting"),
            0
        );
    }
}
