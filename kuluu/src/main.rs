#![allow(clippy::type_complexity, clippy::too_many_arguments)]

#[cfg(feature = "relay")]
use kuluu_session::state;
use kuluu_session::{agent_io, auth_client, lobby_client, reactor, session};

use anyhow::{self, bail, Context, Result};
use clap::{Parser, Subcommand};
#[cfg(feature = "native-window")]
use kuluu::overlay_store;
#[cfg(feature = "relay")]
use kuluu_session::relay;

#[derive(Debug, Parser)]
#[command(name = "kuluu", about = "Agent-drivable FFXI client (LSB/Phoenix).")]
struct Args {
    #[arg(long, default_value = "127.0.0.1")]
    server: String,

    #[arg(long, default_value_t = ffxi_proto::login::LOGIN_AUTH_PORT)]
    auth_port: u16,

    #[arg(long, default_value = "json")]
    auth_flavor: auth_client::AuthFlavor,

    #[arg(long)]
    xiloader_version: Option<String>,

    #[arg(long, default_value_t = ffxi_proto::login::LOGIN_DATA_PORT)]
    data_port: u16,

    #[arg(long, default_value_t = ffxi_proto::login::LOGIN_VIEW_PORT)]
    view_port: u16,

    /// Search-server port for auction browse and history.
    #[arg(long, default_value_t = kuluu_session::search_client::SEARCH_PORT)]
    search_port: u16,

    #[arg(long)]
    map_host_override: Option<String>,

    #[cfg(feature = "relay")]
    #[arg(long, value_parser = kuluu_session::relay::parse_relay_listen)]
    relay_listen: Option<std::net::SocketAddr>,

    #[cfg(unix)]
    #[arg(long)]
    agent_listen: Option<String>,

    #[arg(long)]
    require_dat: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Manage the FFXI installs kuluu loads.
    Install {
        #[command(subcommand)]
        action: kuluu::ffxi_client::cli::Action,
    },

    /// Register this binary as a non-Steam shortcut (Steam Deck Game Mode).
    SteamShortcut {
        #[command(subcommand)]
        action: kuluu::steam_shortcut::cli::Action,
    },

    Provision {
        user: String,
        password: String,
    },

    CreateChar {
        user: String,
        password: String,
        name: String,
        race: u8,
        job: u8,
        nation: u8,
        size: u8,
        face: u8,
        /// Skip the opening new-character cutscene. Sent only to a server that advertises it.
        #[arg(long, default_value_t = false)]
        skip_intro_cs: bool,
    },

    Play {
        user: Option<String>,
        password: Option<String>,
        char_name: Option<String>,

        /// Select this exact character, including when credentials come from a private file.
        #[arg(long, conflicts_with = "char_name")]
        character: Option<String>,

        #[arg(long)]
        headless: bool,

        /// Open the window without taking focus, so launching does not pull the
        /// user out of a full-screen app. The window still has to stay
        /// un-occluded for macOS to keep rendering it.
        #[arg(long)]
        unfocused: bool,

        /// Start with BGM and sound effects muted.
        #[arg(long)]
        mute: bool,
    },

    #[cfg(feature = "native-window")]
    ModelViewer {
        #[arg(long)]
        race: Option<u8>,

        #[arg(long)]
        face: Option<u8>,

        #[arg(long)]
        head: Option<String>,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        hands: Option<String>,
        #[arg(long)]
        legs: Option<String>,
        #[arg(long)]
        feet: Option<String>,
        #[arg(long)]
        main: Option<String>,
        #[arg(long)]
        sub: Option<String>,
        #[arg(long)]
        ranged: Option<String>,

        #[arg(long)]
        model_id: Option<String>,

        #[arg(long)]
        clip: Option<String>,
    },
}

fn main() -> Result<()> {
    rustls::crypto::ring::default_provider()
        .install_default()
        .expect("failed to install rustls default crypto provider");

    let cli_args = std::env::args_os().collect::<Vec<_>>();
    #[cfg(feature = "native-window")]
    let cli_args = if cli_args.len() == 1 {
        cli_args.into_iter().chain(["play".into()]).collect()
    } else {
        cli_args
    };
    let mut args = Args::parse_from(cli_args);
    apply_character(&mut args, std::env::var("KULUU_CHARACTER").ok());
    apply_local_credentials(&mut args)?;

    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));

    // Held for the lifetime of main so the chrome layer flushes its
    // trace-<n>.json when the app exits cleanly (close the window / Esc out —
    // a hard kill skips the flush).
    #[cfg(feature = "trace")]
    let _trace_guard = {
        use tracing_subscriber::layer::SubscriberExt;
        use tracing_subscriber::util::SubscriberInitExt;
        // include_args: without it every ECS system span is named bare "system"
        // and per-system attribution is impossible (learned from a 7.3GB
        // unusable trace, 2026-07).
        let (chrome_layer, guard) = tracing_chrome::ChromeLayerBuilder::new()
            .include_args(true)
            .build();
        tracing_subscriber::registry()
            .with(env_filter)
            .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
            .with(chrome_layer)
            .init();
        guard
    };
    #[cfg(not(feature = "trace"))]
    tracing_subscriber::fmt()
        .with_writer(log_writer())
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .with_env_filter(env_filter)
        .init();
    kuluu::platform::PlatformProfile::current().log_rejected_override();

    if let Command::Install { action } = &args.command {
        return kuluu::ffxi_client::cli::run(action).map_err(|e| anyhow::anyhow!(e));
    }
    if let Command::SteamShortcut { action } = &args.command {
        return kuluu::steam_shortcut::cli::run(action);
    }

    match kuluu::ffxi_client::export(&kuluu::launcher_store::load().settings) {
        Ok(located) => tracing::info!(
            path = %located.path.display(),
            source = %located.source,
            "FFXI client install selected"
        ),
        Err(unresolved) => tracing::warn!(%unresolved, "no FFXI client install selected"),
    }

    let mut auth = auth_client::AuthClient::with_flavor_and_version(
        args.server.clone(),
        args.auth_port,
        args.auth_flavor,
        args.xiloader_version.as_deref(),
    );

    if let Ok(pin) = std::env::var("KULUU_CERT_SHA256") {
        anyhow::ensure!(
            args.server == "127.0.0.1",
            "Local certificate pin requires loopback"
        );
        let pin: [u8; 32] = hex::decode(pin)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("Invalid certificate fingerprint length"))?;
        let spki = hex::decode(
            std::env::var("KULUU_CERT_SPKI").context("Missing certificate public key")?,
        )?;
        auth.config = kuluu_session::pinned_tls::make_client_config(pin, spki);
    }

    let mut rt_builder = tokio::runtime::Builder::new_multi_thread();
    rt_builder.enable_all();
    // A busy main thread must not starve the session network loop: at the
    // default class macOS parks these workers on E-cores under host load, and
    // a stalled keepalive lets the map server drop the session after 60 s.
    #[cfg(feature = "native-window")]
    rt_builder.on_thread_start(|| {
        kuluu::view_native::qos::classify_current_thread(
            kuluu::view_native::qos::ThreadClass::AsyncCompute,
        );
    });
    let rt = rt_builder.build().context("building tokio runtime")?;

    #[cfg(feature = "native-window")]
    if matches!(
        args.command,
        Command::Play {
            headless: false,
            ..
        }
    ) {
        let result = run_gui_main_thread(&rt, args, auth);
        drop(rt);
        kuluu::view_native::exit_watchdog::mark(
            kuluu::view_native::exit_watchdog::Stage::RuntimeDropped,
        );
        kuluu::view_native::exit_watchdog::mark(
            kuluu::view_native::exit_watchdog::Stage::MainReturning,
        );
        kuluu::view_native::exit_watchdog::note_complete();
        return result;
    }
    #[cfg(feature = "native-window")]
    if matches!(args.command, Command::ModelViewer { .. }) {
        return run_model_viewer_main_thread(args);
    }

    rt.block_on(async move { run_command_async(args, auth).await })
}

fn resolve_dat_root(require_dat: bool) -> Result<Option<std::sync::Arc<ffxi_dat::DatRoot>>> {
    match ffxi_dat::DatRoot::from_env_or_default() {
        Ok(root) => {
            #[cfg(feature = "native-window")]
            overlay_store::apply_saved(&root);
            tracing::info!(
                source = %root.root().display(),
                overlays = root.overlays().len(),
                client = %root.profile(),
                "loaded FFXI DAT install"
            );
            if !root.profile().is_known() {
                tracing::warn!(
                    client = %root.profile(),
                    "FFXI client build is not in ffxi_dat::client_profile::KNOWN_CLIENTS; \
                     DAT layouts are probed, not verified"
                );
            }
            Ok(Some(std::sync::Arc::new(root)))
        }
        Err(err) if require_dat => Err(anyhow::anyhow!(
            "--require-dat is set but no DAT install was found: {err}"
        )),
        Err(err) => {
            tracing::warn!(
                error = %err,
                "no FFXI DAT install reachable; static NPC names will render as '?'. \
                 Put an install at vendor/game-files/ or set FFXI_DAT_PATH (see README \
                 'Getting the game files'); pass --require-dat to fail fast."
            );
            Ok(None)
        }
    }
}

/// Run the selected subcommand. The relay path has no entity-change
/// translator, so the event folder's change batches are drained but not
/// consumed; and the relay path is headless, so screenshot requests have no
/// DebugControl to land on (relay::serve takes None for it).
async fn run_command_async(args: Args, auth: auth_client::AuthClient) -> Result<()> {
    match args.command {
        Command::Install { .. } | Command::SteamShortcut { .. } => {
            unreachable!("handled before the runtime starts")
        }
        Command::Provision { user, password } => {
            auth.ensure_account(&user, &password)
                .await
                .context("account provisioning")?;
            tracing::info!(
                cert_sha256 = ?auth.verifier.fingerprint_hex(),
                "account ensured"
            );
        }
        Command::CreateChar {
            user,
            password,
            name,
            race,
            job,
            nation,
            size,
            face,
            skip_intro_cs,
        } => {
            auth.ensure_account(&user, &password).await.ok();
            let session = auth.login(&user, &password).await.context("login")?;
            let lobby =
                lobby_client::LobbyClient::new(args.server.clone(), args.data_port, args.view_port);
            let spec = lobby_client::CharCreateSpec {
                name: name.clone(),
                race,
                job,
                nation,
                size,
                face,
                world_name: String::new(),
                gold_world_pass: String::new(),
                skip_intro_cs: u8::from(skip_intro_cs),
            };
            lobby
                .create_character(&session, &spec)
                .await
                .context("character creation")?;
            tracing::info!(char_name = %name, race, job, nation, skip_intro_cs, "character created");
        }
        Command::Play {
            user,
            password,
            char_name,
            headless,
            ..
        } => {
            if !headless {
                bail!(
                    "this build has no GUI window (compiled without --features native-window); \
                     pass --headless to run the stdio agent session, or rebuild with the feature"
                );
            }
            let dat_root = resolve_dat_root(args.require_dat)?;
            let lobby =
                lobby_client::LobbyClient::new(args.server.clone(), args.data_port, args.view_port);

            let (user, password, char_id, _char_name, initial_state) =
                match (user, password, char_name) {
                    (Some(u), Some(p), Some(name)) => {
                        let session = auth
                            .login(&u, &p)
                            .await
                            .context("auth precheck (play direct mode)")?;
                        let handle = lobby
                            .open(&session)
                            .await
                            .context("opening lobby (play direct mode)")?;
                        let slot = handle
                            .chars()
                            .iter()
                            .find(|c| c.name == name)
                            .cloned()
                            .ok_or_else(|| {
                                anyhow::anyhow!(
                                    "no character named '{name}' on account '{u}' (have: {:?})",
                                    handle
                                        .chars()
                                        .iter()
                                        .map(|c| c.name.as_str())
                                        .collect::<Vec<_>>()
                                )
                            })?;
                        let mut key3 = [0u8; 20];
                        for (i, b) in key3.iter_mut().enumerate() {
                            *b = ((i as u8).wrapping_mul(kuluu::launcher::KEY3_MUL))
                                ^ kuluu::launcher::KEY3_XOR;
                        }
                        let handoff = handle
                            .select(slot.char_id, &slot.name, key3)
                            .await
                            .context("lobby select (play direct mode)")?;
                        let initial_state = session::InitialState {
                            auth: session,
                            handoff,
                        };
                        (u, p, slot.char_id, slot.name, initial_state)
                    }
                    (u, p, n) => {
                        let defaults = kuluu::launcher::Defaults {
                            user: u,
                            password: p,
                            char_name: n,
                        };
                        let sel = kuluu::launcher::run(&args.server, &auth, &lobby, defaults)
                            .await
                            .context("interactive launcher")?;
                        (
                            sel.user,
                            sel.password,
                            sel.char_id,
                            sel.char_name,
                            sel.initial_state,
                        )
                    }
                };

            let playonline_session = initial_state
                .auth
                .is_playonline()
                .then(|| initial_state.auth.clone());
            let cfg = session::Config {
                server: args.server.clone(),
                map_host_override: args.map_host_override.clone(),
                auth_port: args.auth_port,
                data_port: args.data_port,
                view_port: args.view_port,
                search_port: args.search_port,
                user,
                password,
                char_selection: session::CharSelection::Id(char_id),
                initial_state: Some(initial_state),
                playonline_session,

                event_end: session::EventEndPolicy::Immediate,
                casting_time: Default::default(),
                music: Default::default(),
                event_ground: Default::default(),
                style_lock: Default::default(),
                job_mastery: Default::default(),
                background_aspect: Default::default(),
                chocobo_race_data: Some(Default::default()),
                dat_root: dat_root.clone(),
            };
            let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel(64);
            let (event_tx, event_rx) = kuluu_session::event_bus::EventSender::channel(1024);
            let session_task = tokio::spawn(reactor::run(
                cfg,
                cmd_rx,
                event_tx.clone(),
                reactor::ReactorConfig::agent(),
            ));
            let agent_task = tokio::spawn(agent_io::run(cmd_tx.clone(), event_rx));

            #[cfg(unix)]
            if let Some(arg) = args
                .agent_listen
                .clone()
                .or_else(|| std::env::var("FFXI_AGENT_LISTEN").ok())
            {
                let listen = kuluu_session::agent_socket::resolve_listen(&arg);
                let sock_cmd_tx = cmd_tx.clone();
                let sock_event_tx = event_tx.clone();
                tokio::spawn(async move {
                    if let Err(err) = kuluu_session::agent_socket::serve(
                        listen,
                        sock_cmd_tx,
                        sock_event_tx,
                        None,
                        None,
                    )
                    .await
                    {
                        tracing::warn!(error = %err, "agent socket listener exited");
                    }
                });
            }

            #[cfg(feature = "relay")]
            if let Some(addr) = args.relay_listen {
                if let Err(err) = relay::preflight_bind(addr) {
                    eprintln!("error: {err:#}");
                    eprintln!("hint: pass `--relay-listen auto` to let the OS assign a free port,",);
                    eprintln!("      or pick a different `host:port`.");
                    std::process::exit(2);
                }
            }

            #[cfg(feature = "relay")]
            let _relay_keepalive = if let Some(addr) = args.relay_listen {
                let (state_tx, state_rx) =
                    tokio::sync::watch::channel(state::SessionState::default());
                let folder_rx = event_tx.subscribe_fold();
                let (changes_tx, _entity_changes_rx) = tokio::sync::mpsc::unbounded_channel();
                let _folder =
                    tokio::spawn(session::run_event_folder(folder_rx, state_tx, changes_tx));
                let relay_event_tx = event_tx.clone();
                let relay_cmd_tx = cmd_tx.clone();
                tokio::spawn(async move {
                    if let Err(err) =
                        relay::serve(addr, state_rx, relay_event_tx, relay_cmd_tx, None).await
                    {
                        tracing::warn!(error = %err, "relay listener exited");
                    }
                });
                Some(_folder)
            } else {
                None
            };

            tokio::select! {
                r = session_task => r??,
                r = agent_task => r??,
            }
        }
        #[cfg(feature = "native-window")]
        Command::ModelViewer { .. } => {
            unreachable!(
                "ModelViewer is dispatched on the main thread by \
                 run_model_viewer_main_thread; it must not reach the tokio runtime body"
            );
        }
    }

    Ok(())
}

#[cfg(feature = "native-window")]
fn run_gui_main_thread(
    rt: &tokio::runtime::Runtime,
    args: Args,
    auth: auth_client::AuthClient,
) -> Result<()> {
    #[cfg(feature = "relay")]
    let relay_listen = args.relay_listen;
    #[cfg(not(feature = "relay"))]
    let relay_listen: Option<std::net::SocketAddr> = None;
    #[cfg(unix)]
    let agent_listen = args
        .agent_listen
        .clone()
        .or_else(|| std::env::var("FFXI_AGENT_LISTEN").ok());

    #[cfg(feature = "relay")]
    if let Some(addr) = relay_listen {
        if let Err(err) = relay::preflight_bind(addr) {
            eprintln!("error: {err:#}");
            eprintln!("hint: pass `--relay-listen auto` to let the OS assign a free port,");
            eprintln!("      or pick a different `host:port`.");
            std::process::exit(2);
        }
    }
    let args_require_dat = args.require_dat;
    let Args {
        server,
        auth_port,
        data_port,
        view_port,
        search_port,
        map_host_override,
        command,
        ..
    } = args;
    let Command::Play {
        user,
        password,
        char_name,
        unfocused,
        mute,
        ..
    } = command
    else {
        unreachable!("dispatched only when args.command is Command::Play (GUI mode)");
    };

    let direct_mode_autostart = user.is_some() && password.is_some() && char_name.is_some();

    let defaults = kuluu::launcher::Defaults {
        user,
        password,
        char_name,
    };

    let lobby = lobby_client::LobbyClient::new(server.clone(), data_port, view_port);

    let dat_root = resolve_dat_root(args_require_dat)?;

    kuluu::view_native::run(kuluu::view_native::NativeRunArgs {
        server,
        ports: kuluu::view_native::SessionPorts {
            auth_port,
            data_port,
            view_port,
            search_port,
            map_host_override,
        },
        auth: std::sync::Arc::new(auth),
        lobby: std::sync::Arc::new(lobby),
        defaults,
        direct_mode_autostart,
        runtime: rt.handle().clone(),
        relay_listen,
        #[cfg(unix)]
        agent_listen,
        dat_root,
        unfocused,
        mute,
    })
    .context("native viewer")
}

#[cfg(feature = "native-window")]
fn run_model_viewer_main_thread(args: Args) -> Result<()> {
    let dat_root = resolve_dat_root(args.require_dat)?;
    let Command::ModelViewer {
        race,
        face,
        head,
        body,
        hands,
        legs,
        feet,
        main,
        sub,
        ranged,
        model_id,
        clip,
    } = args.command
    else {
        unreachable!("dispatched only when args.command is Command::ModelViewer");
    };
    kuluu::view_native::model_viewer::run(kuluu::view_native::model_viewer::ModelViewerArgs {
        dat_root,
        race,
        face,
        head,
        body,
        hands,
        legs,
        feet,
        main,
        sub,
        ranged,
        model_id,
        clip,
    })
    .context("model viewer")
}

fn apply_character(args: &mut Args, env_name: Option<String>) {
    if let Command::Play {
        char_name,
        character,
        ..
    } = &mut args.command
    {
        if let Some(name) = character.take() {
            *char_name = Some(name);
        } else if char_name.is_none() {
            *char_name = env_name.filter(|s| !s.is_empty());
        }
    }
}

/// Reuse the local launcher's private credential file without exposing secrets in argv.
fn apply_local_credentials(args: &mut Args) -> Result<()> {
    let Some(path) = std::env::var_os("KULUU_CREDENTIALS_FILE") else {
        return Ok(());
    };
    let Command::Play { user, password, .. } = &mut args.command else {
        return Ok(());
    };
    let file = std::fs::File::open(path).context("Cannot open private credential file")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        anyhow::ensure!(
            file.metadata()?.permissions().mode() & 0o077 == 0,
            "Credential file must be private"
        );
    }
    #[derive(serde::Deserialize)]
    struct Credentials {
        user: String,
        password: String,
    }
    let credentials: Credentials = serde_json::from_reader(file)
        .map_err(|_| anyhow::anyhow!("Invalid private credential file"))?;
    anyhow::ensure!(
        user.as_ref().is_none_or(|u| u == &credentials.user) || password.is_some(),
        "Explicit username conflicts with private credential account"
    );
    user.get_or_insert(credentials.user);
    password.get_or_insert(credentials.password);
    Ok(())
}

/// Where log lines go. A terminal gets stderr. `KULUU_LOG_FILE` picks a path
/// on any platform; otherwise [`kuluu::platform::PlatformProfile::log_dir`]
/// may name a folder for `kuluu.log`. The file is replaced at each start.
#[cfg(not(feature = "trace"))]
fn log_writer() -> tracing_subscriber::fmt::writer::BoxMakeWriter {
    use tracing_subscriber::fmt::writer::BoxMakeWriter;
    let explicit = std::env::var_os("KULUU_LOG_FILE").map(std::path::PathBuf::from);
    let profile_file = || {
        kuluu::platform::PlatformProfile::current()
            .log_dir
            .as_ref()
            .map(|dir| dir.join("kuluu.log"))
    };
    match explicit.or_else(profile_file).map(std::fs::File::create) {
        Some(Ok(file)) => BoxMakeWriter::new(std::sync::Mutex::new(file)),
        _ => BoxMakeWriter::new(std::io::stderr),
    }
}

#[cfg(test)]
mod character_launch_tests {
    use super::*;

    #[test]
    fn named_character_needs_no_positional_credentials() {
        let mut args = Args::try_parse_from(["kuluu", "play", "--character", "Example"]).unwrap();
        apply_character(&mut args, Some("Environment".into()));
        let Command::Play {
            user,
            password,
            char_name,
            ..
        } = args.command
        else {
            panic!()
        };
        assert_eq!(char_name.as_deref(), Some("Example"));
        assert!(user.is_none() && password.is_none());
    }

    #[test]
    fn positional_character_overrides_environment() {
        let mut args =
            Args::try_parse_from(["kuluu", "play", "account", "secret", "Legacy"]).unwrap();
        apply_character(&mut args, Some("Environment".into()));
        let Command::Play { char_name, .. } = args.command else {
            panic!()
        };
        assert_eq!(char_name.as_deref(), Some("Legacy"));
        assert!(Args::try_parse_from([
            "kuluu",
            "play",
            "u",
            "p",
            "Legacy",
            "--character",
            "Named"
        ])
        .is_err());
    }

    #[test]
    fn environment_character_does_not_become_an_account_name() {
        let mut args = Args::try_parse_from(["kuluu", "play"]).unwrap();
        apply_character(&mut args, Some("Environment".into()));
        let Command::Play {
            user,
            password,
            char_name,
            ..
        } = args.command
        else {
            panic!()
        };
        assert_eq!(char_name.as_deref(), Some("Environment"));
        assert!(user.is_none() && password.is_none());
    }
}
