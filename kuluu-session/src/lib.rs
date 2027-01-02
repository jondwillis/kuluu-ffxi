#![allow(clippy::type_complexity)]

pub mod action_receipts;
pub mod agent_codec;
pub mod agent_io;
#[cfg(unix)]
pub mod agent_socket;
mod area_line;
pub mod auction;
pub mod auth_binary;
pub mod auth_client;
pub mod background_aspect_record;
pub mod blue_magic_sources;
pub mod chat_sources;
mod chocobet_refresh;
pub mod config_dir;
pub mod debug_control;
pub mod delivery_box;
pub mod entity_query;
pub mod event_bus;
pub mod event_dialog;
pub mod event_ground;
mod event_model_loader;
mod event_motion_loader;
pub mod fish_ranking;
pub mod fishing;
pub mod furnishing;
pub mod goal_store;
pub mod inbound_injection;
pub mod job_mastery_record;
pub mod jump_ruling;
pub mod local_menu;
mod raw_text;
pub mod style_lock_record;
#[cfg(test)]
mod test_support;

pub mod event_trace;
pub mod lobby_client;
pub mod lobby_wire;
pub mod map_client;
pub mod message_store;
pub mod motion_trace;
pub mod net_health;
pub mod pol_inhouse;
pub mod reactor;
pub mod scene;
pub mod search_client;
pub mod search_record;
mod self_monster;
pub mod server_message;
pub mod session;
pub mod state;
pub mod supervisor;
pub mod tls;
pub mod unimplemented;

pub mod wire_translate;
mod zone_songs;

#[cfg(feature = "relay")]
pub mod relay;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

pub struct SessionHandle {
    pub state_rx: watch::Receiver<state::SessionState>,
    pub cmd_tx: mpsc::Sender<state::AgentCommand>,
    pub event_tx: event_bus::EventSender,
    /// Drained entity-change batches for the translator's delta path: one
    /// batch per state-mutating event, in fold order. The native viewer hands
    /// this to NativeSource; unused here.
    pub entity_changes_rx: mpsc::UnboundedReceiver<state::EntityChanges>,
    pub session_task: JoinHandle<anyhow::Result<()>>,
    pub folder_task: JoinHandle<()>,
}

pub fn spawn_session(cfg: session::Config) -> SessionHandle {
    spawn_session_inner(cfg, None, false).0
}

pub fn spawn_session_with_reactor(
    cfg: session::Config,
    reactor_cfg: reactor::ReactorConfig,
) -> SessionHandle {
    spawn_session_inner(cfg, Some(reactor_cfg), false).0
}

/// Starts a session with immutable action facts from its authoritative fold.
/// Lag or closure invalidates pending consumer eligibility; these facts do not establish original admission.
pub fn spawn_session_with_action_receipts(
    cfg: session::Config,
) -> (SessionHandle, action_receipts::ActionReceiptReceiver) {
    let (handle, receipts) = spawn_session_inner(cfg, None, true);
    (handle, receipts.expect("requested action receipt source"))
}

/// The reactor variant of [`spawn_session_with_action_receipts`], with the same receipt and loss contracts.
pub fn spawn_session_with_reactor_and_action_receipts(
    cfg: session::Config,
    reactor_cfg: reactor::ReactorConfig,
) -> (SessionHandle, action_receipts::ActionReceiptReceiver) {
    let (handle, receipts) = spawn_session_inner(cfg, Some(reactor_cfg), true);
    (handle, receipts.expect("requested action receipt source"))
}

fn spawn_session_inner(
    cfg: session::Config,
    reactor_cfg: Option<reactor::ReactorConfig>,
    with_receipts: bool,
) -> (
    SessionHandle,
    Option<action_receipts::ActionReceiptReceiver>,
) {
    let (cmd_tx, cmd_rx) = mpsc::channel(64);
    let event_tx = event_bus::EventSender::new(1024);
    // The event folder's state formats client-composed lines with the
    // install's item wording, so it needs the DAT root just like the reactor's.
    let folder_state = state::SessionState {
        item_wording: event_dialog::ItemWording::new(cfg.dat_root.clone()),
        ..state::SessionState::default()
    };
    let (state_tx, state_rx) = watch::channel(folder_state);
    let (changes_tx, entity_changes_rx) = mpsc::unbounded_channel();
    let (event_rx_for_folder, receipt_tx, receipt_rx) = if with_receipts {
        let (input, tx, rx) = action_receipts::subscribe(&event_tx, 1024);
        (input, Some(tx), Some(rx))
    } else {
        (event_tx.subscribe_fold(), None, None)
    };
    let session_task = match reactor_cfg {
        Some(reactor_cfg) => tokio::spawn(reactor::run(cfg, cmd_rx, event_tx.clone(), reactor_cfg)),
        None => tokio::spawn(session::run(cfg, cmd_rx, event_tx.clone())),
    };
    let folder_task = tokio::spawn(session::run_event_folder_with_action_receipts(
        event_rx_for_folder,
        state_tx,
        changes_tx,
        receipt_tx,
    ));
    (
        SessionHandle {
            state_rx,
            cmd_tx,
            event_tx,
            entity_changes_rx,
            session_task,
            folder_task,
        },
        receipt_rx,
    )
}

pub mod pinned_tls;
