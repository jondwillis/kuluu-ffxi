//! The map session's steady-state loop: agent commands, the session and event
//! ticks, and inbound datagrams, from the end of the zone-in drain until the
//! connection ends.

use super::*;

/// After a zone-change LOGOUT the pinned reference keeps drawing the old zone before the screen
/// goes black: scene 0.56 s after the packet, black by 0.76-0.9 s
/// (docs/zone-out-hold-observation-b978-w41-20261223.json). The session waits this long before it
/// reports the zone change.
const ZONE_OUT_HOLD: std::time::Duration = std::time::Duration::from_millis(500);

/// From the 0x00B of a Mog House exit or floor change to the new connection's
/// login. The pinned reference put its first login datagram on the wire 2.76 to
/// 2.85 s after its last datagram on the old connection, and that last datagram
/// went about 0.4 s after the 0x00B. Kuluu sends nothing after the 0x00B, so it
/// counts from the 0x00B
/// (docs/zone-login-send-time-observation-implement-d433-w79-20261225.json).
const EXIT_LOGIN_AFTER_LOGOUT: std::time::Duration = std::time::Duration::from_millis(3200);

/// The pause before the login on a new map connection after any other zone
/// change. The reference waits longer on a walked zone line (same record), and
/// this value does not follow it.
const RECONNECT_LOGIN_PAUSE: std::time::Duration = std::time::Duration::from_millis(1500);

/// How long a new map connection waits before its login. `exit_login_at` is set
/// by a fading Mog House exit or floor change, and is never more than
/// [`EXIT_LOGIN_AFTER_LOGOUT`] ahead.
pub(super) fn login_pause(
    exit_login_at: Option<std::time::Instant>,
    now: std::time::Instant,
) -> std::time::Duration {
    exit_login_at.map_or(RECONNECT_LOGIN_PAUSE, |at| {
        at.saturating_duration_since(now)
    })
}

/// How long after its confirm a fading Mog House exit blocks a second one while
/// its answer is missing. The viewer releases its hold after the same span
/// (`ZONE_LINE_HOLD_TIMEOUT_SECS`). The reference was not observed here.
const MOG_EXIT_PENDING_LIMIT: std::time::Duration = std::time::Duration::from_secs(12);

/// A fading Mog House exit, from its confirm to its zone change or refusal.
#[derive(Debug, Clone, Copy)]
struct MogExit {
    confirmed_at: std::time::Instant,
    /// The door menu's request while its 0x05E waits for the black screen.
    unsent: Option<crate::state::MogHouseExit>,
}

impl MogExit {
    /// Takes the request once the screen is black and the periodic datagram is
    /// due. The reference sent its 0x05E 2.27 to 2.59 s after the confirm, after
    /// its door fade-out
    /// (docs/mog-house-transition-stage-times-paired-implement-d433-w62-20261225.json,
    /// `T0_to_0x05E`).
    fn take_request(
        &mut self,
        now: std::time::Instant,
        cadence: &send_cadence::SendCadence,
    ) -> Option<crate::state::MogHouseExit> {
        let black = std::time::Duration::from_secs_f32(kuluu_snapshot::MOG_HOUSE_EXIT_BLACK_SECS);
        if now.saturating_duration_since(self.confirmed_at) < black || !cadence.due(now) {
            return None;
        }
        self.unsent.take()
    }

    /// Whether the request is still unsent when the viewer gives the screen
    /// back, so that it must not leave any more.
    fn abandoned(&self, now: std::time::Instant) -> bool {
        self.unsent.is_some()
            && now.saturating_duration_since(self.confirmed_at) >= MOG_EXIT_PENDING_LIMIT
    }
}

/// How long to hold back the report of a zone change. `since_exit` is the time
/// since a fading Mog House exit was confirmed. That report empties the scene,
/// so it waits until the viewer's screen is black
/// (docs/mog-house-door-swing-kuluu-check-implement-084c-w39-20261224.json,
/// `kuluu_cause`).
fn zone_report_hold(since_exit: Option<std::time::Duration>) -> std::time::Duration {
    let black = std::time::Duration::from_secs_f32(kuluu_snapshot::MOG_HOUSE_EXIT_BLACK_SECS);
    since_exit.map_or(ZONE_OUT_HOLD, |since| {
        ZONE_OUT_HOLD.max(black.saturating_sub(since))
    })
}

mod character_commands;
mod commands;
mod event_commands;
mod trade_commands;

/// The position update's heading byte: the drawn facing the viewer published for this zone, else
/// the heading of the last `Move`. A facing from the zone just left does not carry over.
pub(super) fn position_heading(published: Option<(u16, u8)>, zone_id: u16, heading: u8) -> u8 {
    published
        .filter(|&(zone, _)| zone == zone_id)
        .map_or(heading, |(_, facing)| facing)
}

/// Where the loop goes after one select arm has run.
enum Flow {
    /// Run the end-of-iteration link checks, then wait for the next arm.
    Next,
    /// Wait for the next arm without the link checks.
    Continue,
    /// Leave the loop.
    Break,
}

/// The pinned-event release decision taken at the start of a tick.
struct EventEndRelease {
    watchdog_fires: bool,
    walked_away: bool,
    moved_during_event: bool,
    walk_dist: Option<f32>,
}

/// An outgoing request that waits for the next periodic send.
enum HeldPacket {
    Chat {
        kind: u8,
        text: String,
    },
    Fishing {
        mode: crate::state::FishingMode,
        para: i32,
        para2: i32,
    },
    Dress(crate::furnishing::MannequinDress),
}

/// The key the reference gives a c2s 0x03B: the mannequin's item slot, with the
/// Storage slot (equip), the equip slot plus one (unequip) or zero
/// (docs/charts/mog-house-mannequin-equip.md).
fn dress_key(dress: &crate::furnishing::MannequinDress) -> u16 {
    use crate::furnishing::DressKind;
    let low = match dress.kind {
        DressKind::Equip => dress.storage_slot,
        DressKind::Unequip => dress.equip_slot.wrapping_add(1),
        DressKind::UnequipAll => 0,
    };
    u16::from_be_bytes([dress.slot, low])
}

/// Holds a mannequin change for the periodic send. An unsent change with the
/// same key is overwritten in its place.
fn hold_dress(held: &mut Vec<HeldPacket>, dress: crate::furnishing::MannequinDress) {
    let key = dress_key(&dress);
    let unsent = held.iter_mut().find_map(|request| match request {
        HeldPacket::Dress(queued) if dress_key(queued) == key => Some(queued),
        _ => None,
    });
    match unsent {
        Some(queued) => *queued = dress,
        None => held.push(HeldPacket::Dress(dress)),
    }
}

/// Appends the held requests to the periodic datagram, in request order, once the
/// periodic send is due. The reference holds outgoing chat, fishing and
/// mannequin packets until that send, 0 to one interval after the request
/// (docs/fishing-release-send-static-trace-implement-0e8f-w23-20261224.json).
fn write_held_packets(
    held: &mut Vec<HeldPacket>,
    cadence: &send_cadence::SendCadence,
    now: std::time::Instant,
    sub_seq: &mut u16,
    self_char_id: u32,
    self_act_index: u16,
    payload: &mut Vec<u8>,
) {
    for request in cadence.take_held(held, now) {
        let packet = match request {
            HeldPacket::Chat { kind, text } => {
                let packet = build_subpacket_chat(*sub_seq, kind, &text);
                tracing::info!(
                    kind,
                    len = text.len(),
                    sub_seq = *sub_seq,
                    payload_bytes = packet.len(),
                    "chat send (0x0B5)"
                );
                packet
            }
            HeldPacket::Fishing { mode, para, para2 } => {
                let packet = build_subpacket_fishing(
                    *sub_seq,
                    self_char_id,
                    self_act_index,
                    mode,
                    para,
                    para2,
                );
                tracing::debug!(
                    target: "kuluu_session::fishing",
                    ?mode,
                    para,
                    para2,
                    packet = ?packet,
                    "fishing request sent"
                );
                packet
            }
            HeldPacket::Dress(dress) => build_subpacket_mannequin_dress(*sub_seq, dress),
        };
        payload.extend(packet);
        *sub_seq = sub_seq.wrapping_add(1);
    }
}

/// State the keepalive loop's select arms share for one map connection.
struct Keepalive<'a> {
    map: &'a mut MapClient,
    ctx: MapConnectionContext,
    pending_key_items_seen: &'a mut key_items::PendingKeyItemsSeen,
    chat_receipts: &'a mut ChatReceiptScope,
    sub_seq: u16,
    group_list_deferred: bool,
    zone_in_requests_deferred: bool,
    zone_hop: bool,
    event_end: EventEndPolicy,
    pending_in_zone: Option<InZoneAnnouncement>,
    autotranslate_names: ffxi_dat::autotranslate_names::InstalledNames,
    spell_table: Option<std::sync::Arc<ffxi_dat::spell_info::SpellTable>>,
    search_endpoint: crate::search_client::SearchEndpoint,
    /// Character ids the invitee searches answer with; the loop holds both ends.
    invitee_found_tx: mpsc::UnboundedSender<u32>,
    invitee_found_rx: mpsc::UnboundedReceiver<u32>,
    server_last_seq: u16,
    enterzone_seen: bool,
    config_flags: u32,
    self_race: Option<u8>,
    self_char_id: u32,
    character_name: String,
    event_tx: EventSender,
    receive: crate::net_health::ReceiveFreshness,
    last_item_stack: std::collections::HashMap<u8, std::time::Instant>,
    net_health: crate::net_health::NetHealth,
    last_net_emit: std::time::Instant,
    keepalive_send_failing: bool,
    zone_transition_sent: bool,
    zone_in_hold: ZoneInHold,
    walk_warning_sent: bool,
    resrdy_sent: bool,
    tick: tokio::time::Interval,
    last_tick_at: Option<std::time::Instant>,
    event_tick: tokio::time::Interval,
    reconnect_addr: Option<std::net::SocketAddr>,
    reconnect_via_zoneline: Option<u32>,
    /// When the reconnect after a fading Mog House exit sends its login.
    exit_login_at: Option<std::time::Instant>,
    terminal_disconnect: bool,
    last_reqlogout_shutdown: bool,
    pending_maprect: Option<(std::time::Instant, u32)>,
    mog_exit: Option<MogExit>,
    event_actor_load: Option<EventActorLoad>,
    pending_event_end_since: Option<std::time::Instant>,
    pending_event_end_anchor: Option<Vec3>,
    auto_event_end: Vec<(u32, u16, u16, u32)>,
    deferred_choice: Option<event_commands::DeferredChoice>,
    dialog_session: crate::event_dialog::DialogSession,
    local_menu: crate::local_menu::LocalMenuSession,
    dbox: crate::delivery_box::DeliveryBoxSession,
    auction: crate::auction::AuctionFlow,
    ah_search_inflight: std::sync::Arc<std::sync::atomic::AtomicBool>,
    awaiting_recipient: bool,
    event_text_reply: Option<String>,
    recipient_lookup: crate::delivery_box::RecipientLookup,
    locked_recipient: Option<String>,
    inv_mirror: std::collections::BTreeMap<u8, (u16, u32, bool)>,
    is_healing: bool,
    rest_send_gate: rest_send_gate::RestSendGate,
    status_query: status_query::StatusQuery,
    job_lock_off: job_lock_off::JobLockOff,
    last_job_choice: job_choice::LastJobChoice,
    moogle_hold: moogle_hold::MoogleHold,
    search_comment: [String; 3],
    /// The last sent comment and its type.
    search_comment_sent: Option<([String; 3], u32)>,
    inbound_injection: crate::inbound_injection::InboundInjection,
    login: crate::lobby_client::LoginMasks,
    last_keepalive_pos: Vec3,
    last_move_emission: Option<std::time::Instant>,
    send_cadence: send_cadence::SendCadence,
    /// Chat, fishing and mannequin requests that wait for the next periodic send.
    held_packets: Vec<HeldPacket>,
    trailing_own_request: trailing_request::TrailingOwnRequest,
    cursor_target_index: u16,
    /// The zone and heading byte of the viewer's last `PublishFacing`.
    published_facing: Option<(u16, u8)>,
    rubber_band_target: Option<Vec3>,
    last_rubber_band_step: std::time::Instant,
    zone_in_settle_until: std::time::Instant,
    zone_entry: ZoneEntry,
    cast_in_flight: Option<CastInFlight>,
    server_message: crate::server_message::ServerMessageFetch,
    server_message_request_pending: bool,
}

/// Wakes the session loop when the periodic send is due; never without a deadline.
async fn sleep_until_due(deadline: Option<std::time::Instant>) {
    match deadline {
        Some(at) => tokio::time::sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}

pub(super) async fn keepalive_loop(
    map: &mut MapClient,
    ctx: MapConnectionContext,
    start: KeepaliveStart,
    cmd_rx: &mut mpsc::Receiver<AgentCommand>,
    pending_key_items_seen: &mut key_items::PendingKeyItemsSeen,
    chat_receipts: &mut ChatReceiptScope,
) -> Result<MapOutcome> {
    let mut ka = Keepalive::start(map, ctx, start, pending_key_items_seen, chat_receipts).await;
    loop {
        let send_at = ka.send_cadence.deadline(ka.last_tick_at);
        let flow = tokio::select! {
            cmd = cmd_rx.recv() => ka.on_command(cmd).await?,
            Some(id) = ka.invitee_found_rx.recv() => ka.on_invitee_found(id).await?,
            _ = ka.event_tick.tick() => ka.on_event_tick().await?,
            _ = ka.tick.tick() => ka.on_tick().await?,
            _ = sleep_until_due(send_at) => ka.on_tick().await?,
            res = tokio::time::timeout(std::time::Duration::from_millis(50), ka.map.recv_decrypted()) => {
                ka.on_datagram(res).await?
            }
        };
        match flow {
            Flow::Next => {}
            Flow::Continue => continue,
            Flow::Break => break,
        }
        if ka.link_ended() {
            break;
        }
    }
    ka.finish()
}

impl<'a> Keepalive<'a> {
    /// Takes over the zone-in drain's context, replays its zone messages to the
    /// chat log, and sends the server message request unless zone-in is deferred.
    async fn start(
        map: &'a mut MapClient,
        mut ctx: MapConnectionContext,
        start: KeepaliveStart,
        pending_key_items_seen: &'a mut key_items::PendingKeyItemsSeen,
        chat_receipts: &'a mut ChatReceiptScope,
    ) -> Keepalive<'a> {
        let KeepaliveStart {
            mut sub_seq,
            group_list_deferred,
            zone_in_requests_deferred,
            zone_hop,
            event_end,
            pending_in_zone,
            autotranslate_names,
            spell_table,
            search_endpoint,
            request_server_message,
            login,
        } = start;
        let server_last_seq = ctx.server_last_seq;
        let enterzone_seen = ctx.enterzone_seen;
        let config_flags = ctx.config_flags;
        let self_race = ctx.self_race;
        let flood_zone_messages = std::mem::take(&mut ctx.flood_zone_messages);
        let self_char_id = ctx.self_char_id;
        let character_name = ctx.character_name.clone();
        let event_tx = ctx.event_tx.clone();
        // The drain's shop and Mog House flags do not carry into the keepalive loop.
        ctx.shop_session = ShopSession::default();
        ctx.was_in_mog_house = false;
        ctx.zoneline_spawn_fallback = None;
        let receive = crate::net_health::ReceiveFreshness::new(std::time::Instant::now());

        // ITEM_STACK is rate-limited server-side: a second sort of the same container
        // within 1s trips LSB's lightluggage counter and can force-logout the char
        // (vendor/server/src/map/packets/c2s/0x03a_item_stack.cpp GP_CLI_COMMAND_ITEM_STACK::process). Throttle here
        // so mashing the Sort key can never reach that.
        let last_item_stack: std::collections::HashMap<u8, std::time::Instant> =
            std::collections::HashMap::new();

        let net_health = crate::net_health::NetHealth::new();
        let last_net_emit = std::time::Instant::now();
        let keepalive_send_failing = false;

        let zone_transition_sent = false;
        let zone_in_hold = ZoneInHold::default();

        // One warn per pinned event when the player moves while it is held.
        let walk_warning_sent = false;

        let resrdy_sent = false;

        let mut tick = tokio::time::interval(SESSION_TICK_PERIOD);
        tick.tick().await;
        let last_tick_at: Option<std::time::Instant> = None;
        let event_tick = tokio::time::interval(EVENT_TICK_PERIOD);
        let reconnect_addr: Option<std::net::SocketAddr> = None;

        let reconnect_via_zoneline: Option<u32> = None;
        let exit_login_at: Option<std::time::Instant> = None;
        let terminal_disconnect = false;
        // The terminal 0x00B disconnect reason uses the last 0x0E7 request
        // to distinguish /shutdown from /logout. Default to logout when
        // the server disconnects us without a request.
        // Unverified lead (#156). Does the reference return to server
        // selection on /shutdown and character selection on /logout?
        let last_reqlogout_shutdown = false;

        let pending_maprect: Option<(std::time::Instant, u32)> = None;
        let mog_exit: Option<MogExit> = None;
        let event_actor_load: Option<EventActorLoad> = None;

        let pending_event_end_since: Option<std::time::Instant> = None;
        let pending_event_end_anchor: Option<Vec3> = None;

        // Events the VM produced no frame for (frameless completion, unimplemented
        // opcode, missing DAT): EVENT_END goes out on the next send tick so the
        // server doesn't hold the character InEvent behind an empty dialog.
        // (unique_no, act_index, event_id, end_para).
        let auto_event_end: Vec<(u32, u16, u16, u32)> = Vec::new();

        let mut dialog_session = crate::event_dialog::DialogSession::new(
            ctx.npc_name_resolver.root.clone(),
            character_name.clone(),
        );
        if let Some(race) = self_race {
            dialog_session.set_player_race(race);
        }
        dialog_session.set_casting_time_readout(ctx.casting_time.clone());
        dialog_session.set_background_aspect(ctx.background_aspect.clone());
        dialog_session.set_music_readout(ctx.music.clone());
        dialog_session.set_event_ground(ctx.event_ground.clone());
        dialog_session.set_event_work(ctx.event_work.clone());
        dialog_session.set_emote_files(ctx.emote_files.clone());
        dialog_session.set_chocobo_race_data(ctx.chocobo_race.0.clone());
        // The zone-in 0x00A reached the handlers before this loop began.
        dialog_session.set_zone_sub_no(ctx.current_zone_id, ctx.current_zone_sub_no);
        dialog_session.set_zone_songs(ctx.zone_songs);
        if let Some((game_time, at)) = ctx.vana_clock.anchor {
            dialog_session.sync_game_clock(ffxi_event::vm::ClientGameClock::synced(game_time, at));
        }

        for (opcode, body) in &flood_zone_messages {
            emit_zone_message_chat(
                *opcode,
                body,
                &mut dialog_session,
                ctx.current_zone_id,
                &ctx.name_cache,
                &event_tx,
            );
        }

        let local_menu = crate::local_menu::LocalMenuSession::new();

        let dbox = crate::delivery_box::DeliveryBoxSession::default();

        let auction = crate::auction::AuctionFlow::default();
        let ah_search_inflight = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

        // Delivery-box recipient entry: `awaiting_recipient` is set while the
        // name-entry frame is up (the next TextInput answers it);
        // `recipient_lookup` serializes 0x04D Queries so each PBX_RESULT
        // RecipientCheck settles only the name it answers (kuluu-next-2b4).
        let awaiting_recipient = false;
        // The reply to an event script's text-input window, held for the
        // `EndEventChoice` below that carries it into the event VM.
        let event_text_reply: Option<String> = None;
        let recipient_lookup = crate::delivery_box::RecipientLookup::default();
        // The recipient locked by a successful Query; the session injects it into
        // outgoing `Set` so the dedicated screen (and relay) never re-send it.
        let locked_recipient: Option<String> = None;

        // LOC_INVENTORY mirror for the delivery-box item picker:
        // slot -> (item_no, quantity, locked). Maintained inline from
        // ITEM_LIST/ITEM_ATTR/ITEM_NUM before they reach handle_sub_packet.
        let inv_mirror: std::collections::BTreeMap<u8, (u16, u32, bool)> =
            std::collections::BTreeMap::new();

        let is_healing = false;

        let search_comment: [String; 3] = Default::default();
        // The comment as last sent. The reference sent an unchanged comment
        // again only while it was empty.
        let search_comment_sent: Option<([String; 3], u32)> = None;
        let inbound_injection = crate::inbound_injection::InboundInjection::from_env();
        let last_keepalive_pos: Vec3 = ctx.self_pos.pos;

        let last_move_emission: Option<std::time::Instant> = None;
        let send_cadence = send_cadence::SendCadence::default();
        let trailing_own_request = trailing_request::TrailingOwnRequest::default();

        let cursor_target_index = 0;

        let rubber_band_target: Option<Vec3> = None;
        let last_rubber_band_step: std::time::Instant = std::time::Instant::now();

        let zone_in_settle_until = std::time::Instant::now() + ZONE_IN_SETTLE;
        let mut zone_entry = ZoneEntry::default();
        if ctx.self_pos_seeded {
            zone_entry.place(ctx.self_pos.pos, std::time::Instant::now());
        }

        // In-flight self action: gates re-issuing another action until `lock_until`,
        // and (for spells) drives the cast bar via Self Cast* events. Optimistic on
        // send; cleared by the timer, by movement (spell interrupt), or on a fresh
        // action. See ActionKind::{cast_bar, action_lock_ms}.
        let cast_in_flight: Option<CastInFlight> = None;

        let server_message = crate::server_message::ServerMessageFetch::default();
        // Sent with the zone-in requests; a deferred zone-in defers it too.
        let mut server_message_request_pending = request_server_message;
        if server_message_request_pending && !zone_in_requests_deferred {
            server_message_request_pending = false;
            let payload = build_subpacket_server_message_request(sub_seq, 0, 0);
            sub_seq = sub_seq.wrapping_add(1);
            if let Err(e) = map
                .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                .await
            {
                tracing::warn!(error = %e, "server message request send failed");
            }
        }

        let (invitee_found_tx, invitee_found_rx) = mpsc::unbounded_channel();

        Keepalive {
            map,
            ctx,
            pending_key_items_seen,
            chat_receipts,
            sub_seq,
            group_list_deferred,
            zone_in_requests_deferred,
            zone_hop,
            event_end,
            pending_in_zone,
            autotranslate_names,
            spell_table,
            search_endpoint,
            invitee_found_tx,
            invitee_found_rx,
            server_last_seq,
            enterzone_seen,
            config_flags,
            self_race,
            self_char_id,
            character_name,
            event_tx,
            receive,
            last_item_stack,
            net_health,
            last_net_emit,
            keepalive_send_failing,
            zone_transition_sent,
            zone_in_hold,
            walk_warning_sent,
            resrdy_sent,
            tick,
            last_tick_at,
            event_tick,
            reconnect_addr,
            reconnect_via_zoneline,
            exit_login_at,
            terminal_disconnect,
            last_reqlogout_shutdown,
            pending_maprect,
            mog_exit,
            event_actor_load,
            pending_event_end_since,
            pending_event_end_anchor,
            auto_event_end,
            deferred_choice: None,
            dialog_session,
            local_menu,
            dbox,
            auction,
            ah_search_inflight,
            awaiting_recipient,
            event_text_reply,
            recipient_lookup,
            locked_recipient,
            inv_mirror,
            is_healing,
            rest_send_gate: Default::default(),
            status_query: Default::default(),
            job_lock_off: Default::default(),
            last_job_choice: Default::default(),
            moogle_hold: moogle_hold::MoogleHold::new(std::time::Instant::now()),
            search_comment,
            search_comment_sent,
            inbound_injection,
            login,
            last_keepalive_pos,
            last_move_emission,
            send_cadence,
            held_packets: Vec::new(),
            trailing_own_request,
            cursor_target_index,
            published_facing: None,
            rubber_band_target,
            last_rubber_band_step,
            zone_in_settle_until,
            zone_entry,
            cast_in_flight,
            server_message,
            server_message_request_pending,
        }
    }

    /// Routes one agent command to its domain handler. A closed channel ends
    /// the loop.
    async fn on_command(&mut self, cmd: Option<AgentCommand>) -> Result<Flow> {
        if let Some(c) = cmd.as_ref() {
            tracing::debug!(variant = ?std::mem::discriminant(c), "cmd_rx recv");
        }
        // An open event text-input window takes the reply before the
        // recipient prompt and the other text consumers see it.
        let cmd = match cmd {
            Some(AgentCommand::TextInput { text }) if !self.awaiting_recipient => {
                match self.dialog_session.text_input_target() {
                    Some((event_id, act_index, event_num)) => {
                        self.event_text_reply = Some(text);
                        Some(AgentCommand::EndEventChoice {
                            event_id,
                            act_index,
                            event_num,
                            choice: 0,
                        })
                    }
                    None => Some(AgentCommand::TextInput { text }),
                }
            }
            other => other,
        };
        let cmd = match cmd {
            None => return Ok(Flow::Break),
            // Direct session callers bypass the reactor's boundary check.
            Some(c) if c.non_finite_field().is_some() => {
                let field = c.non_finite_field().unwrap_or_default();
                let _ = self
                    .event_tx
                    .send(crate::reactor::non_finite_rejection(field));
                return Ok(Flow::Next);
            }
            Some(cmd) => cmd,
        };
        match cmd {
            AgentCommand::GroundCorrection { .. }
            | AgentCommand::EventWalkResolved { .. }
            | AgentCommand::InjectInbound { .. }
            | AgentCommand::SetCursorTarget { .. }
            | AgentCommand::Move { .. }
            | AgentCommand::PublishFacing { .. }
            | AgentCommand::StopMove
            | AgentCommand::SetFps { .. } => self.movement_command(cmd).await,
            AgentCommand::EndEventBack
            | AgentCommand::EndEvent
            | AgentCommand::EventCancelInput
            | AgentCommand::PlaceFurniture { .. }
            | AgentCommand::SelectFurniture { .. }
            | AgentCommand::SwitchMannequinPane { .. }
            | AgentCommand::EndEventChoice { .. } => self.event_command(cmd).await,
            AgentCommand::Disconnect | AgentCommand::ReqLogout { .. } | AgentCommand::Snapshot => {
                self.session_command(cmd).await
            }
            AgentCommand::Chat { .. }
            | AgentCommand::Tell { .. }
            | AgentCommand::CustomMenuRespond { .. }
            | AgentCommand::GmTellAnswer { .. } => self.chat_command(cmd).await,
            AgentCommand::Action { .. }
            | AgentCommand::Emote { .. }
            | AgentCommand::RequestEmoteList
            | AgentCommand::RequestMapMarkers
            | AgentCommand::RollDice { .. }
            | AgentCommand::Jump
            | AgentCommand::SitChair { .. }
            | AgentCommand::Volunteer { .. } => self.action_command(cmd).await,
            AgentCommand::WidescanRequest
            | AgentCommand::WidescanTrack { .. }
            | AgentCommand::WidescanEnd
            | AgentCommand::RequestMapGroup
            | AgentCommand::FishingRequest { .. }
            | AgentCommand::Fish
            | AgentCommand::FishingInput { .. }
            | AgentCommand::ReturnToHomePoint
            | AgentCommand::Follow { .. }
            | AgentCommand::Engage { .. }
            | AgentCommand::BattleStatusApplied { .. }
            | AgentCommand::SetTargetLock { .. }
            | AgentCommand::PathTo { .. }
            | AgentCommand::Cancel
            | AgentCommand::Entities { .. }
            | AgentCommand::BankWhenFull { .. } => self.field_command(cmd).await,
            AgentCommand::GuildShopList { .. }
            | AgentCommand::GuildSell { .. }
            | AgentCommand::ShopBuy { .. }
            | AgentCommand::ShopSellCancel
            | AgentCommand::CloseShop
            | AgentCommand::ShopSellReq { .. }
            | AgentCommand::ShopSellConfirm { .. } => self.shop_command(cmd).await,
            AgentCommand::OpenBazaar { .. }
            | AgentCommand::BuyBazaarItem { .. }
            | AgentCommand::CloseBazaar
            | AgentCommand::BeginBazaarPricing
            | AgentCommand::SetBazaarPrice { .. }
            | AgentCommand::OpenOwnBazaar
            | AgentCommand::SetBazaarMessage { .. } => self.bazaar_command(cmd).await,
            AgentCommand::AhBrowse { .. }
            | AgentCommand::AhHistory { .. }
            | AgentCommand::AhBid { .. }
            | AgentCommand::AhSell { .. }
            | AgentCommand::AhSellConfirm
            | AgentCommand::AhSalesStatus
            | AgentCommand::AhWindowClosed
            | AgentCommand::AhCancelSale { .. } => self.auction_command(cmd).await,
            AgentCommand::NpcTrade { .. }
            | AgentCommand::TradeRequest { .. }
            | AgentCommand::TradeRespond { .. }
            | AgentCommand::TradeSetSlot { .. }
            | AgentCommand::Synthesize { .. } => self.trade_command(cmd).await,
            AgentCommand::SetConfigFlag { .. }
            | AgentCommand::SetChatFilters { .. }
            | AgentCommand::SetSearchCommentLine { .. }
            | AgentCommand::RegisterSearchComment { .. }
            | AgentCommand::SubmitSearchComment { .. }
            | AgentCommand::RequestServerMessage
            | AgentCommand::SetJobMasteryDisplay { .. } => self.settings_command(cmd).await,
            AgentCommand::PartyInvite { .. }
            | AgentCommand::AllianceInvite { .. }
            | AgentCommand::PartyRequest { .. }
            | AgentCommand::PartyRequestDelete { .. }
            | AgentCommand::PartyRequestSearch { .. }
            | AgentCommand::PartySeekerSearch { .. }
            | AgentCommand::SetPartyLanguages { .. }
            | AgentCommand::PlayerComment { .. }
            | AgentCommand::PartyRespond { .. }
            | AgentCommand::PartyLeave
            | AgentCommand::PartyBreakup
            | AgentCommand::PartyKick { .. }
            | AgentCommand::PartyLeader { .. }
            | AgentCommand::PartyQuartermaster { .. }
            | AgentCommand::PartyLottery
            | AgentCommand::AllianceQuartermaster { .. }
            | AgentCommand::PartyRequestRemove { .. }
            | AgentCommand::PartyLevelSync { .. }
            | AgentCommand::AllianceLeader { .. }
            | AgentCommand::AllianceKick { .. }
            | AgentCommand::AllianceLeave
            | AgentCommand::AllianceBreakup
            | AgentCommand::PartyMemberList
            | AgentCommand::PartyPollPropose { .. }
            | AgentCommand::PartyPollVote { .. }
            | AgentCommand::LinkshellName { .. }
            | AgentCommand::LinkshellEquip { .. }
            | AgentCommand::LinkshellUnequip { .. }
            | AgentCommand::LinkshellCreatePearl { .. }
            | AgentCommand::Translate { .. }
            | AgentCommand::LinkshellMessage { .. }
            | AgentCommand::LinkshellSetMessage { .. }
            | AgentCommand::LinkshellMessageLevel { .. }
            | AgentCommand::LinkshellSetRank { .. }
            | AgentCommand::LinkshellKick { .. }
            | AgentCommand::LinkshellRoster { .. }
            | AgentCommand::PlayerSearch { .. }
            | AgentCommand::PlayerCriterionSearch { .. }
            | AgentCommand::PlayerRefinedSearch { .. }
            | AgentCommand::PlayerMonstrositySearch { .. }
            | AgentCommand::PlayerSearchEmptyList { .. }
            | AgentCommand::PlayerSearchIds { .. }
            | AgentCommand::MuteListSearch { .. }
            | AgentCommand::AssistModeration { .. }
            | AgentCommand::BlacklistEdit { .. }
            | AgentCommand::SetUnityChat { .. }
            | AgentCommand::LinkRequestCancel { .. } => self.social_command(cmd).await,
            AgentCommand::CancelBuff { .. }
            | AgentCommand::CheckTarget { .. }
            | AgentCommand::RemoveObjective { .. }
            | AgentCommand::SetObjective { .. }
            | AgentCommand::ClaimObjective { .. }
            | AgentCommand::RequestConquest
            | AgentCommand::RequestCurrencies { .. }
            | AgentCommand::ItemSearch { .. }
            | AgentCommand::RequestCharacterStatus { .. }
            | AgentCommand::SpendMerit { .. }
            | AgentCommand::RequestJobPoints
            | AgentCommand::SpendJobPoint { .. }
            | AgentCommand::RequestAlterEgoPoints
            | AgentCommand::RequestCelestite
            | AgentCommand::RequestAbilityList
            | AgentCommand::RequestUnityRankings
            | AgentCommand::RequestRoeTotals
            | AgentCommand::ReportSupportOpened
            | AgentCommand::ReportSupport { .. }
            | AgentCommand::DeleteGmAnswer
            | AgentCommand::RequestRescue
            | AgentCommand::RegisterCelestite { .. }
            | AgentCommand::SpendAlterEgoPoint { .. }
            | AgentCommand::SetMeritMode { .. }
            | AgentCommand::Heal { .. }
            | AgentCommand::Sit { .. } => self.status_command(cmd).await,
            AgentCommand::StyleLock { .. }
            | AgentCommand::StyleLockSet { .. }
            | AgentCommand::Equip { .. }
            | AgentCommand::EquipSet { .. }
            | AgentCommand::CheckEquipSetPiece { .. }
            | AgentCommand::EditAutomatonSet { .. }
            | AgentCommand::RemoveAllAutomatonAttachments { .. }
            | AgentCommand::EditBlueMagicSet { .. }
            | AgentCommand::EditMonstrosity { .. } => self.equipment_command(cmd).await,
            AgentCommand::StackInventory { .. }
            | AgentCommand::MoveItem { .. }
            | AgentCommand::DropItem { .. }
            | AgentCommand::UseItem { .. }
            | AgentCommand::MazeTabulaCommit { .. }
            | AgentCommand::TreasureLot { .. }
            | AgentCommand::TreasurePass { .. } => self.inventory_command(cmd).await,
            AgentCommand::TextInput { .. }
            | AgentCommand::DeliveryBox { .. }
            | AgentCommand::DeliveryTake { .. } => self.delivery_command(cmd).await,
            AgentCommand::ReportSubArea { .. }
            | AgentCommand::CutsceneMotionDone { .. }
            | AgentCommand::ChainResultReleased { .. }
            | AgentCommand::ZoneArrivalReady
            | AgentCommand::ZoneInPlacementRelease
            | AgentCommand::RequestZoneChange { .. }
            | AgentCommand::MogHouseExit { .. }
            | AgentCommand::ChangeJob { .. }
            | AgentCommand::MarkKeyItemsSeen { .. }
            | AgentCommand::OpenMogMenu
            | AgentCommand::OpenMogMenuRow { .. }
            | AgentCommand::DebugDrive { .. }
            | AgentCommand::DebugHeights
            | AgentCommand::Screenshot { .. }
            | AgentCommand::ParticleCensus { .. }
            | AgentCommand::SelectTarget { .. }
            | AgentCommand::MotionTrace { .. }
            | AgentCommand::EventTrace { .. } => self.zone_command(cmd).await,
        }
    }

    async fn on_event_tick(&mut self) -> Result<Flow> {
        self.feed_due_choice(std::time::Instant::now()).await?;
        // The participant load runs on the event tick: a request leaves
        // within one event frame of its time, and the event begins on
        // the frame its start pass ends rather than on the coarser
        // session tick.
        let mut began_this_tick = false;
        if let Some(mut load) = self.event_actor_load.take() {
            // The reference does not begin the zone-in event, its walk or its own-actor
            // admission until both holds end.
            let held = load.zone_in.is_some() && self.zone_in_walk_held();
            self.zone_in_hold.walk_held = held;
            let step =
                if load.zone_in.unwrap_or(load.trigger.event_zone) != self.ctx.current_zone_id {
                    EventLoadStep::Dropped
                } else if held {
                    EventLoadStep::Waiting
                } else if let Some(own) = self.ctx.self_act_index {
                    load.set_step_period(self.send_cadence.interval());
                    load.step(std::time::Instant::now(), own, |index| {
                        entity_present(&self.ctx.kind_cache, index)
                    })
                } else {
                    EventLoadStep::Waiting
                };
            let own_present = !held
                && self
                    .ctx
                    .self_act_index
                    .is_some_and(|own| entity_present(&self.ctx.kind_cache, own));
            if load.take_own_admission(own_present, step == EventLoadStep::Ready) {
                tracing::debug!(own_present, "own actor admitted to the event");
                self.ctx.cutscene.push(
                    crate::event_dialog::ResolvedCue::Scene(
                        crate::state::CutsceneCue::EventParticipant {
                            server_id: self.self_char_id,
                        },
                    ),
                    &self.event_tx,
                );
            }
            match step {
                EventLoadStep::Request(index) => {
                    tracing::debug!(index, zone_in = ?load.zone_in, "event participant request");
                    self.event_actor_load = Some(load);
                    // This datagram takes the place of the periodic one, so it carries the
                    // position as the periodic one does.
                    let mut payload = Vec::new();
                    self.write_position(&mut payload);
                    payload.extend(build_subpacket_actor_request(self.sub_seq, index));
                    self.sub_seq = self.sub_seq.wrapping_add(1);
                    match self
                        .map
                        .send_encrypted(
                            &payload,
                            datagram_header_id(self.sub_seq),
                            self.server_last_seq,
                        )
                        .await
                    {
                        Ok(()) => self
                            .send_cadence
                            .sent(std::time::Instant::now(), self.map.unacked_datagrams()),
                        Err(e) => {
                            tracing::warn!(error = %e, "event participant request send failed");
                        }
                    }
                }
                EventLoadStep::Waiting => self.event_actor_load = Some(load),
                EventLoadStep::Ready
                    if self.zone_in_hold.holds(
                        load.zone_in.is_some(),
                        self.event_end.player_driven(),
                        is_unplaced(self.ctx.self_pos.pos),
                    ) =>
                {
                    // Every participant is present; the viewer has not reported its arrival.
                    self.event_actor_load = Some(load);
                }
                EventLoadStep::Ready => {
                    tracing::debug!(zone_in = ?load.zone_in, "event participants present");
                    if load.zone_in.is_some() {
                        self.ctx.mog.zone_in_event = None;
                    }
                    self.dialog_session
                        .set_start_server_cancel(load.server_cancel);
                    self.dialog_session
                        .set_player_position(event_transport::event_position(self.ctx.self_pos));
                    begin_server_event(
                        &mut self.dialog_session,
                        load.trigger,
                        &mut self.ctx,
                        &mut self.auto_event_end,
                    );
                    began_this_tick = true;
                }
                EventLoadStep::Dropped => {
                    // A load that outlived its zone never begins; the event
                    // mode it opened ends with it.
                    self.ctx.cutscene.end(
                        crate::event_dialog::EventSessionExit::Cancelled,
                        &self.event_tx,
                    );
                }
            }
        }
        // Once no event draws the player, it is drawn at its own position.
        if self.dialog_session.take_drawn_release() {
            let _ = self
                .event_tx
                .send(AgentEvent::SelfDrawnPositionChanged { pos: None });
        }
        // The server takes this state only while the event is still open, so it
        // goes before the tick that can end the event.
        self.send_event_sub_area_reports().await;
        // The delivery-box session owns the service state. The menu stack and
        // selection context have no surfaced owner here, so those two facts
        // read as clear until their providers exist.
        let delivery = crate::delivery_box::DeliveryReadinessFacts {
            service_present: true,
            service_idle: self.dbox.is_idle(),
            no_blocking_menu: true,
            no_pending_selection: true,
            local_player_present: self.ctx.self_act_index.is_some(),
            local_actor_allows_delivery: true,
        }
        .readiness();
        self.dialog_session.set_delivery_readiness(delivery);
        // Before the event tick, so a failed fetch is read in the same pass.
        inbound_services::fish_ranking_tick(
            self.map,
            &mut self.sub_seq,
            self.server_last_seq,
            &mut self.dialog_session,
        )
        .await;
        // Carry a scene holding on a timed wait (0x1C/0x6F). Without
        // this the VM runs a ctx.cutscene to its end in the tick the player
        // answers, and every cue lands on one frame.
        drive_event_tick(
            self.map,
            &mut self.sub_seq,
            self.server_last_seq,
            &mut self.dialog_session,
            &mut self.ctx,
            &self.event_tx,
            began_this_tick,
        )
        .await?;
        Ok(Flow::Next)
    }

    async fn on_tick(&mut self) -> Result<Flow> {
        self.tick_housekeeping().await;
        let release = self.event_end_release();
        let mut payload = Vec::new();
        let mut resrdy_in_payload = false;
        self.tick_zone_in(&mut payload, &mut resrdy_in_payload)
            .await;
        self.tick_event_end(&mut payload, release);
        let key_item_updates = self.tick_position(&mut payload);
        self.tick_mog_exit(&mut payload);
        self.tick_trailing_own_request(&mut payload);
        self.tick_partial_actor_requests(&mut payload);
        self.tick_status_query(&mut payload);
        self.tick_job_lock_off(&mut payload);
        self.tick_moogle_hold();
        self.tick_held_packets(&mut payload);
        self.tick_delivery(&mut payload);
        let requests_in_payload = self.tick_event_requests(&mut payload);
        self.send_tick_payload(
            payload,
            resrdy_in_payload,
            requests_in_payload,
            key_item_updates,
        )
        .await;
        Ok(Flow::Next)
    }

    /// Timers that run every session tick before the outgoing datagram is built:
    /// tick lateness, recast, level-up and bid-result releases, recipient Query
    /// expiry, the cast bar, network health and the map-rect reply timeout.
    async fn tick_housekeeping(&mut self) {
        // A tick that fires long after its slot means this task was not
        // scheduled: OS starvation or a blocked worker, not a quiet link.
        let now = std::time::Instant::now();
        if let Some(prev) = self.last_tick_at.replace(now) {
            let late = now
                .saturating_duration_since(prev)
                .saturating_sub(SESSION_TICK_PERIOD);
            if late > std::time::Duration::from_secs(1) {
                tracing::warn!(
                    late_ms = late.as_millis() as u64,
                    "keepalive tick fired late"
                );
            }
        }
        self.ctx.spell_recasts.publish(std::time::Instant::now());
        self.chat_receipts.level_ups_mut().release(
            std::time::Instant::now(),
            |id| self.ctx.kind_cache.contains_key(&id),
            &self.event_tx,
        );
        self.ctx
            .treasure_pool
            .release_chat(std::time::Instant::now(), &self.event_tx);
        self.ctx
            .chain_lines
            .release_expired(std::time::Instant::now(), &self.event_tx);
        if let Some(ev) = self.auction.release_bid_result(std::time::Instant::now()) {
            if let AgentEvent::AuctionBidResult { result, .. } = ev {
                let refused = crate::auction::bid_refusal_entry(result).and_then(|entry| {
                    let table = crate::delivery_box::RefusalTable::Errors;
                    self.ctx.sysmes_resolver.table_line(table, entry)
                });
                if let Some(line) = refused {
                    let _ = self.event_tx.send(AgentEvent::ChatLine { line });
                }
            }
            let _ = self.event_tx.send(ev);
        }
        // A Query without a reply closes the box, as the reference does.
        if let Some(name) = self.recipient_lookup.expire(std::time::Instant::now()) {
            tracing::warn!(%name, "no reply to the delivery recipient Query");
            // A box closed or left since the Query has nothing to abandon.
            if self.dbox.abandon_box() {
                let line = self
                    .ctx
                    .sysmes_resolver
                    .delivery_refusal(crate::delivery_box::DeliveryRefusal::Congested);
                let _ = self.event_tx.send(AgentEvent::ChatLine { line });
            }
        }

        // Advance the cast bar and clear the action lock when it expires.
        if let Some(c) = &self.cast_in_flight {
            let now = std::time::Instant::now();
            let started = c.bar.as_ref().and_then(|b| b.started_at.map(|t| (b, t)));
            if let Some((bar, started_at)) = started {
                let elapsed = started_at.elapsed().as_millis() as u32;
                let _ = self.event_tx.send(AgentEvent::SelfCastProgress {
                    elapsed_ms: elapsed.min(bar.total_ms),
                });
            }
            if now >= c.lock_until {
                if started.is_some() {
                    let _ = self
                        .event_tx
                        .send(AgentEvent::SelfCastEnded { interrupted: false });
                }
                self.cast_in_flight = None;
            }
        }

        {
            let (total_sent, total_recv) = self.map.traffic_totals();
            self.net_health.tick(
                std::time::Instant::now(),
                self.receive.elapsed(),
                total_sent,
                total_recv,
            );
            if self.last_net_emit.elapsed() >= std::time::Duration::from_millis(500) {
                self.last_net_emit = std::time::Instant::now();
                let sample = self.net_health.snapshot();
                let _ = self.event_tx.send(AgentEvent::NetStats {
                    stats: crate::state::NetStats {
                        send_bps: sample.send_bps,
                        recv_bps: sample.recv_bps,
                        send_health: Some(sample.send_health),
                        recv_health: Some(sample.recv_health),
                    },
                });
            }
        }

        if let Some((sent_at, line_id)) = self.pending_maprect {
            if sent_at.elapsed() > std::time::Duration::from_secs(3) {
                // Unverified lead. Does the reference omit chat on a map crossing timeout?
                tracing::warn!(
                    line_id,
                    elapsed_ms = sent_at.elapsed().as_millis() as u64,
                    "MAPRECT watchdog: no server response; a pending server \
                     event may block 0x05E",
                );
                self.pending_maprect = None;
            }
        }
    }

    /// Ages the pinned-event watchdog and decides, from the position before this
    /// tick moves the player, whether a pending EVENT_END is released.
    fn event_end_release(&mut self) -> EventEndRelease {
        match (
            self.ctx.pending_event_end.is_empty(),
            self.pending_event_end_since.is_some(),
        ) {
            (false, false) => {
                self.pending_event_end_since = Some(std::time::Instant::now());
                self.pending_event_end_anchor = Some(self.ctx.self_pos.pos);
                self.walk_warning_sent = false;
            }
            (true, true) => {
                self.pending_event_end_since = None;
                self.pending_event_end_anchor = None;
            }
            _ => {}
        }
        let watchdog_fires = self.event_end.dev_release()
            && self
                .pending_event_end_since
                .is_some_and(|t| t.elapsed() > PENDING_EVENT_END_GRACE);
        let walk_dist = self.pending_event_end_anchor.map(|anchor| {
            let dx = self.ctx.self_pos.pos.x - anchor.x;
            let dy = self.ctx.self_pos.pos.y - anchor.y;
            let dz = self.ctx.self_pos.pos.z - anchor.z;
            (dx * dx + dy * dy + dz * dz).sqrt()
        });
        let walked_away = should_release_on_walkaway(
            self.event_end.dev_release(),
            self.dialog_session.controls_player_position(),
            walk_dist,
        );
        // The baseline prints no client line for an open event.
        let moved_during_event = self.event_end != EventEndPolicy::PlayerDriven
            && !walked_away
            && !self.dialog_session.controls_player_position()
            && walk_dist.is_some_and(|d| d > EVENT_WALKAWAY_YALMS);
        EventEndRelease {
            watchdog_fires,
            walked_away,
            moved_during_event,
            walk_dist,
        }
    }

    /// Adds the zone-in announcement, the deferred zone-in requests, the zone
    /// transition, zone-in events, automatic EVENT_ENDs and the first SendResRdy.
    async fn tick_zone_in(&mut self, payload: &mut Vec<u8>, resrdy_in_payload: &mut bool) {
        if self.ctx.self_pos_seeded {
            if let Some(announcement) = self.pending_in_zone.take() {
                tracing::info!("self position seed landed after the bootstrap; claiming InZone");
                self.ctx.deferred_zone_lines = announcement.publish(
                    &self.event_tx,
                    &self.ctx.mog,
                    self.ctx.current_zone_id,
                    accepted_link_diagnostics(
                        self.map,
                        self.server_last_seq,
                        self.sub_seq,
                        self.receive.elapsed().as_millis() as u64,
                    ),
                );
            }
        }

        // The same requests and order as the bootstrap sends them; one
        // datagram carries all three under one fresh ack.
        if self.zone_in_requests_deferred && self.receive.has_fresh() {
            self.zone_in_requests_deferred = false;
            payload.extend(build_subpacket_gameok(self.sub_seq));
            self.sub_seq = self.sub_seq.wrapping_add(1);
            if !self.zone_hop
                && self.ctx.pending_event_end.is_empty()
                && !self.ctx.mog.zone_in_event_queued()
            {
                payload.extend(build_subpacket_group_list_req(self.sub_seq));
                self.sub_seq = self.sub_seq.wrapping_add(1);
            } else if !self.zone_hop {
                self.group_list_deferred = true;
            }
            payload.extend(build_subpacket_clistatus(self.sub_seq));
            self.sub_seq = self.sub_seq.wrapping_add(1);
            push_zone_entry_settings(payload, &self.ctx, &mut self.sub_seq);
            payload.extend(build_subpacket_battlefield_req(self.sub_seq));
            self.sub_seq = self.sub_seq.wrapping_add(1);
            if std::mem::take(&mut self.server_message_request_pending) {
                payload.extend(build_subpacket_server_message_request(self.sub_seq, 0, 0));
                self.sub_seq = self.sub_seq.wrapping_add(1);
            }
            tracing::info!(
                self.sub_seq,
                ack = self.server_last_seq,
                "sent the deferred zone-in requests"
            );
        }

        if self.enterzone_seen && !self.zone_transition_sent {
            payload.extend(build_subpacket_zone_transition(self.sub_seq));
            self.sub_seq = self.sub_seq.wrapping_add(1);
            self.zone_transition_sent = true;
            tracing::info!(
                self.sub_seq,
                "sent 0x011 ZONE_TRANSITION after 0x008 ENTERZONE (GAMEOK mode)"
            );
        }

        if self.zone_transition_sent {
            self.queue_zone_in_event_load();
            for trigger in std::mem::take(&mut self.ctx.mog.zone_in_triggers) {
                let Some(trigger) = self.queue_event_actor_load(trigger) else {
                    continue;
                };
                self.dialog_session
                    .set_player_position(event_transport::event_position(self.ctx.self_pos));
                begin_server_event(
                    &mut self.dialog_session,
                    trigger,
                    &mut self.ctx,
                    &mut self.auto_event_end,
                );
            }
        }
        for (unique_no, act_index, event_num, end_para) in self.auto_event_end.drain(..) {
            payload.extend(build_subpacket_event_end(
                self.sub_seq,
                unique_no,
                act_index,
                self.ctx.current_zone_id,
                event_num,
                end_para,
                ffxi_proto::map::c2s::event_end_mode::END,
            ));
            self.sub_seq = self.sub_seq.wrapping_add(1);
        }

        // Inside the Mog House LSB spawns the Moogle NPC only in response
        // to c2s 0x01A SendResRdy (SpawnConditionalNPCs, vendor/server/src/
        // map/packets/c2s/0x01a_action.cpp std::clamp) — the 0x015 pos path
        // that spawns city NPCs early-returns when inMogHouse. Outside the
        // MH the same action pre-warms NPC/MOB/TRUST spawn lists.
        if self.zone_transition_sent
            && self.ctx.self_pos_seeded
            && !self.resrdy_sent
            && !self.zone_in_event_held()
        {
            if let Ok(action) = build_subpacket_action(
                self.sub_seq,
                self.self_char_id,
                self.ctx.self_act_index.unwrap_or(0),
                &crate::state::ActionKind::SendResRdy,
                in_event(&self.dialog_session, &self.ctx.pending_event_end),
            ) {
                self.resrdy_sent = true;
                *resrdy_in_payload = true;
                payload.extend(action);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                tracing::info!("queued 0x01A SendResRdy (post zone-in spawn request)");
            }
        }
    }

    /// Whether the zone-in event has not begun its participant walk. The reference sends no
    /// SendResRdy and no position until that walk, so no NPC spawns before it: at Port Windurst
    /// event 305 its SendResRdy leaves with the first participant request, 11.1 s after the 0x00A
    /// (docs/port-windurst-opening-305-npc-spawn-implement-084c-w741-20261226.json).
    fn zone_in_event_held(&self) -> bool {
        let zone_in_load = self
            .event_actor_load
            .as_ref()
            .is_some_and(|load| load.zone_in.is_some());
        self.zone_in_hold.withholds_spawn_requests(zone_in_load)
    }

    /// Whether a participant load is in its request walk this tick. Its
    /// requests take the place of the periodic datagram.
    fn event_load_requesting(&self) -> bool {
        if self.zone_in_event_held() {
            return false;
        }
        self.event_actor_load.as_ref().is_some_and(|load| {
            load.requests_replace_periodic_datagram(
                self.ctx.current_zone_id,
                self.ctx.self_act_index,
                |index| entity_present(&self.ctx.kind_cache, index),
            )
        })
    }

    /// Whether the zone-in load still waits for the viewer's arrival or for the King NPCs.
    fn zone_in_walk_held(&mut self) -> bool {
        let player_driven = self.event_end.player_driven();
        if self
            .zone_in_hold
            .holds(true, player_driven, is_unplaced(self.ctx.self_pos.pos))
        {
            return true;
        }
        let expected = self.ctx.mog.zone_in_event.map_or(0, |ev| ev.send_count);
        let seen = self.ctx.mog.zone_in_king_npcs.len();
        player_driven && self.zone_in_hold.awaits_king_npcs(expected, seen)
    }

    /// Whether an event holds the player, so that no c2s 0x015 leaves. The position sender tests
    /// the byte that locks the player's movement (FFXiMain.dll 30261102_0 VA 0x100983F0, byte
    /// 0x104840C8), which the start of a server event sets.
    fn position_held(&self) -> bool {
        self.ctx.mog.zone_in_event_queued()
            || match &self.event_actor_load {
                Some(load) => load.zone_in.is_some(),
                None => {
                    self.dialog_session.holds_player()
                        || (self.dialog_session.active_end().is_none()
                            && !self.ctx.pending_event_end.is_empty())
                }
            }
    }

    /// Adds the player actor request that follows an event end to a
    /// periodic datagram. A participant request walk replaces those
    /// datagrams, so the request waits for the walk to end.
    fn tick_trailing_own_request(&mut self, payload: &mut Vec<u8>) {
        let now = std::time::Instant::now();
        let zone = self.ctx.current_zone_id;
        self.trailing_own_request
            .observe(!self.ctx.pending_event_end.is_empty(), zone, now);
        let Some(own) = self.ctx.self_act_index else {
            return;
        };
        if !self.event_load_requesting()
            && self.send_cadence.due(now)
            && self.trailing_own_request.take_due(zone, now)
        {
            tracing::debug!(index = own, "trailing player actor request");
            payload.extend(build_subpacket_actor_request(self.sub_seq, own));
            self.sub_seq = self.sub_seq.wrapping_add(1);
        }
    }

    /// Adds the c2s 0x016 for each actor a partial update named, and the c2s 0x017 for the
    /// actor the client holds only in part. A participant request walk replaces periodic
    /// datagrams, so the requests wait for it to end.
    fn tick_partial_actor_requests(&mut self, payload: &mut Vec<u8>) {
        if self.event_load_requesting() || !self.send_cadence.due(std::time::Instant::now()) {
            return;
        }
        for index in std::mem::take(&mut self.ctx.pending_actor_requests) {
            payload.extend(build_subpacket_actor_request(self.sub_seq, index));
            self.sub_seq = self.sub_seq.wrapping_add(1);
        }
        if let Some(request) = self.ctx.actor_sync.take() {
            tracing::debug!(?request, "incomplete actor request");
            payload.extend(actor_sync::build_subpacket_actor_resend(
                self.sub_seq,
                request,
            ));
            self.sub_seq = self.sub_seq.wrapping_add(1);
        }
    }

    /// Adds the status pane's 0x061 to the periodic datagram.
    fn tick_status_query(&mut self, payload: &mut Vec<u8>) {
        let now = std::time::Instant::now();
        if !self.send_cadence.due(now) || !self.status_query.take_due(now, &mut self.rest_send_gate)
        {
            return;
        }
        payload.extend(build_subpacket_clistatus(self.sub_seq));
        self.sub_seq = self.sub_seq.wrapping_add(1);
    }

    /// Adds a refused style lock release to the periodic datagram while a job menu is open.
    fn tick_job_lock_off(&mut self, payload: &mut Vec<u8>) {
        let now = std::time::Instant::now();
        if !self.local_menu.sends_lock_off()
            || !self.send_cadence.due(now)
            || !self.job_lock_off.take_due(now, &mut self.rest_send_gate)
        {
            return;
        }
        payload.extend(self.style_lock_off());
        self.sub_seq = self.sub_seq.wrapping_add(1);
    }

    /// Refuses the Moogle menu and the storage windows for a time after a job choice.
    fn hold_moogle_menu(&mut self) {
        self.moogle_hold.start(std::time::Instant::now());
        let _ = self
            .event_tx
            .send(AgentEvent::MoogleMenuHeld { held: true });
    }

    fn tick_moogle_hold(&mut self) {
        if self.moogle_hold.take_end(std::time::Instant::now()) {
            let _ = self
                .event_tx
                .send(AgentEvent::MoogleMenuHeld { held: false });
        }
    }

    /// The request that takes the style lock off, built with the current sequence number. The
    /// viewer's record of the lock follows it.
    fn style_lock_off(&self) -> Vec<u8> {
        let _ = self.event_tx.send(AgentEvent::StyleLockSet { on: false });
        let mode = ffxi_proto::map::style_lock::OFF;
        build_subpacket_style_lock(self.sub_seq, mode, false, &[])
    }

    /// Takes the style lock off, then sends the job change. Neither waits for the effect
    /// (docs/charts/packet-request-bytes.md, Job change request).
    async fn change_job(&mut self, main_job: Option<u8>, sub_job: Option<u8>) {
        let now = std::time::Instant::now();
        if self.job_lock_off.job_chosen(now, &mut self.rest_send_gate) {
            let payload = self.style_lock_off();
            self.send_or_report(&payload, "style lock off").await;
        }
        send_myroom_job(
            self.map,
            main_job,
            sub_job,
            &mut self.sub_seq,
            self.server_last_seq,
            &self.event_tx,
        )
        .await;
    }

    /// Adds a confirmed Mog House exit's 0x05E to the periodic datagram once the
    /// screen is black. A participant load replaces that datagram.
    fn tick_mog_exit(&mut self, payload: &mut Vec<u8>) {
        let now = std::time::Instant::now();
        let Some(exit) = self.mog_exit.as_mut() else {
            return;
        };
        if exit.abandoned(now) {
            tracing::warn!("mog-house exit 0x05E never left; giving the exit up");
            self.mog_exit = None;
            let _ = self.event_tx.send(AgentEvent::ZoneLineRefused);
            return;
        }
        if self.event_actor_load.is_some() {
            return;
        }
        let Some(kind) = exit.take_request(now, &self.send_cadence) else {
            return;
        };
        payload.extend(self.mog_exit_packet(kind));
        self.note_mog_exit_sent();
    }

    /// Adds the held requests to the periodic datagram. A
    /// participant load replaces that datagram, so they wait for the load to end.
    fn tick_held_packets(&mut self, payload: &mut Vec<u8>) {
        if self.event_actor_load.is_some() {
            return;
        }
        write_held_packets(
            &mut self.held_packets,
            &self.send_cadence,
            std::time::Instant::now(),
            &mut self.sub_seq,
            self.self_char_id,
            self.ctx.self_act_index.unwrap_or(0),
            payload,
        );
    }

    /// Adds the delivery box's queued requests to the periodic datagram. A
    /// participant load replaces that datagram, so they wait for the load to end.
    fn tick_delivery(&mut self, payload: &mut Vec<u8>) {
        if self.event_actor_load.is_some() {
            return;
        }
        write_delivery_datagram(
            &mut self.dbox,
            &self.send_cadence,
            std::time::Instant::now(),
            &mut self.sub_seq,
            payload,
        );
    }

    /// Adds the running event's held requests to the periodic datagram. A participant
    /// load replaces that datagram, so they wait for the load to end.
    fn tick_event_requests(&mut self, payload: &mut Vec<u8>) -> bool {
        let held = &self.dialog_session.held_requests;
        if held.is_empty()
            || self.event_actor_load.is_some()
            || !self.send_cadence.due(std::time::Instant::now())
        {
            return false;
        }
        held.write(&mut self.sub_seq, payload);
        true
    }

    /// Adds released EVENT_ENDs, warns once about walking while an event is
    /// pinned, and adds the deferred group list request.
    fn tick_event_end(&mut self, payload: &mut Vec<u8>, release: EventEndRelease) {
        let EventEndRelease {
            watchdog_fires,
            walked_away,
            moved_during_event,
            walk_dist,
        } = release;
        if let Some(flush) = flush_pending_event_end(
            EventEndFlushInputs {
                user_driven: self.event_end.player_driven(),
                watchdog_fires,
                walked_away,
                tag_in_flight: self.dialog_session.has_pending_tag(),
            },
            &mut self.ctx.pending_event_end,
            self.dialog_session.active_end(),
            self.ctx.current_zone_id,
            self.sub_seq,
        ) {
            payload.extend(flush.payload);
            self.sub_seq = flush.next_sub_seq;
            for _ in 0..flush.released {
                self.ctx.cutscene.end(
                    crate::event_dialog::EventSessionExit::WatchdogReleased,
                    &self.event_tx,
                );
                let _ = self.event_tx.send(AgentEvent::EventEnded);
            }
            if flush.clear_dialog {
                self.dialog_session.clear();
            }
            if walked_away {
                tracing::info!(
                    moved_yalms = walk_dist.unwrap_or(0.0),
                    "released pinned event: player walked away from dialog"
                );
                let _ = self.event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine::client_diagnostic(
                        "Released the pinned event (you walked away from it).",
                    ),
                });
            } else if watchdog_fires {
                tracing::warn!(
                    grace_secs = PENDING_EVENT_END_GRACE.as_secs(),
                    "auto-flushed pending EVENT_END (watchdog grace expired)"
                );
                let _ = self.event_tx.send(AgentEvent::Error {
                    message: format!(
                        "auto-released pinned event after {}s grace \
                         (operator didn't /endcutscene or /release)",
                        PENDING_EVENT_END_GRACE.as_secs()
                    ),
                });
            }
            self.pending_event_end_since = None;
            self.pending_event_end_anchor = None;
        }

        if moved_during_event && !self.walk_warning_sent && !self.ctx.pending_event_end.is_empty() {
            self.walk_warning_sent = true;
            tracing::warn!(
                moved_yalms = walk_dist.unwrap_or(0.0),
                "player moving while a server event is pinned"
            );
            let _ = self.event_tx.send(AgentEvent::ChatLine {
                line: ChatLine::client_diagnostic(
                    "You moved while a server event is pending; hold position for the ctx.cutscene.",
                ),
            });
        }

        // Deferred 0x076 GROUP_LIST_REQ (skipped at zone-in while InEvent —
        // LSB drops it there, vendor/server/src/map/packets/c2s/
        // 0x076_group_list_req.cpp PacketValidator). Fire now that the event has cleared;
        // any 0x05B this tick's flush sent precedes us in the same datagram.
        if self.group_list_deferred
            && self.ctx.pending_event_end.is_empty()
            && !self.ctx.mog.zone_in_event_queued()
        {
            self.group_list_deferred = false;
            payload.extend(build_subpacket_group_list_req(self.sub_seq));
            self.sub_seq = self.sub_seq.wrapping_add(1);
            tracing::info!(
                "sent deferred 0x076 GROUP_LIST_REQ (zone-in party request, event cleared)"
            );
        }
    }

    /// Adds the c2s 0x015 for where the player stands, unless the zone is not in yet or an
    /// event holds the position.
    fn write_position(&mut self, payload: &mut Vec<u8>) {
        if !self.enterzone_seen || !self.ctx.self_pos_seeded || self.position_held() {
            return;
        }
        let Some(pos) = build_subpacket_pos(
            self.sub_seq,
            self.ctx.self_pos.pos.x,
            self.ctx.self_pos.pos.y,
            self.ctx.self_pos.pos.z,
            position_heading(
                self.published_facing,
                self.ctx.current_zone_id,
                self.ctx.self_pos.heading,
            ),
            self.cursor_target_index,
            move_flame(
                self.last_move_emission.map(|_| self.last_keepalive_pos),
                self.ctx.self_pos.pos,
            ),
        ) else {
            return;
        };
        payload.extend(pos);
        self.sub_seq = self.sub_seq.wrapping_add(1);
        self.last_keepalive_pos = self.ctx.self_pos.pos;
        self.last_move_emission = Some(std::time::Instant::now());
    }

    /// Whether a request of `packet_id` may leave now (see [`rest_send_gate`]). A refusal that
    /// the player sees goes to the viewer.
    fn admit_request(&mut self, packet_id: u16) -> bool {
        let admitted = self
            .rest_send_gate
            .admit(packet_id, std::time::Instant::now());
        if !admitted {
            tracing::debug!("request {packet_id:#05x} dropped inside the send interval");
            if rest_send_gate::refusal_is_shown(packet_id) {
                self.show_refusal(packet_id);
            }
        }
        admitted
    }

    fn show_refusal(&self, packet_id: u16) {
        let _ = self.event_tx.send(AgentEvent::RequestRefused { packet_id });
    }

    /// Steps the rubber band, ends healing on movement, and adds the position
    /// update and key-item mark-seen requests. Returns the mark-seen updates,
    /// which commit only once the datagram has been sent.
    fn tick_position(&mut self, payload: &mut Vec<u8>) -> Vec<key_items::SeenUpdate> {
        if let Some(target) = self.rubber_band_target {
            let dt = self.last_rubber_band_step.elapsed().as_secs_f32();
            self.last_rubber_band_step = std::time::Instant::now();
            let max_step = 5.0 * dt;
            let (next, reached) = lerp_toward(self.ctx.self_pos.pos, target, max_step);
            self.ctx.self_pos.pos = next;
            if reached {
                self.rubber_band_target = None;
            }
        } else {
            self.last_rubber_band_step = std::time::Instant::now();
        }

        if self.is_healing
            && self.last_keepalive_pos != self.ctx.self_pos.pos
            && self
                .rest_send_gate
                .admit(codec::CAMP, std::time::Instant::now())
        {
            payload.extend(build_subpacket_camp(self.sub_seq, HealMode::Off));
            self.sub_seq = self.sub_seq.wrapping_add(1);
            self.is_healing = false;
            tracing::info!(
                from = format!(
                    "({:.1},{:.1},{:.1})",
                    self.last_keepalive_pos.x, self.last_keepalive_pos.y, self.last_keepalive_pos.z
                ),
                to = format!(
                    "({:.1},{:.1},{:.1})",
                    self.ctx.self_pos.pos.x, self.ctx.self_pos.pos.y, self.ctx.self_pos.pos.z
                ),
                "camp auto-cancel (movement detected during heal)"
            );
        }

        // Hold the position back until the zone is actually in (0x008
        // ENTERZONE seen). Firing it on the first keepalive after the
        // LOGIN seed lands would write the client's own position back to
        // the server mid-login, and the server persists that to the DB —
        // clobbering whatever the operator set before the load.
        // The reference sends the position on its periodic datagram only: a turn or a teleport
        // does not send early (docs/npc-drawn-point-implement-b978-w35-20261222.json). A knockback
        // was not observed there.
        // A participant request walk sends one request per period, and those
        // requests take the place of the periodic datagram.
        let keepalive_due =
            !self.event_load_requesting() && self.send_cadence.due(std::time::Instant::now());
        if self.last_move_emission.is_none() || keepalive_due {
            self.write_position(payload);
        }

        // LSB drops the request during an event, as at zone-in.
        if keepalive_due
            && self.enterzone_seen
            && self.ctx.party_names.any_nameless()
            && !self.group_list_deferred
            && self.ctx.pending_event_end.is_empty()
            && !self.ctx.mog.zone_in_event_queued()
        {
            payload.extend(build_subpacket_group_list_req(self.sub_seq));
            self.sub_seq = self.sub_seq.wrapping_add(1);
            tracing::info!("sent 0x076 GROUP_LIST_REQ (party record without a name)");
        }

        let key_item_updates =
            if self.enterzone_seen && self.ctx.self_pos_seeded && self.pending_maprect.is_none() {
                self.pending_key_items_seen.prepare(
                    &self.ctx.mog.key_item_tables,
                    in_event(&self.dialog_session, &self.ctx.pending_event_end),
                    self.ctx.self_act_index,
                )
            } else {
                Vec::new()
            };
        for update in &key_item_updates {
            payload.extend(build_subpacket_scenario_item(
                self.sub_seq,
                self.pending_key_items_seen.character_id,
                update.act_index,
                update.table_index,
                &update.look_flags,
            ));
            self.sub_seq = self.sub_seq.wrapping_add(1);
        }
        key_item_updates
    }

    /// A periodic datagram with nothing new, or whose new packets did not
    /// leave, still carries every unacknowledged one, under a number of its
    /// own. While an event holds the position, the datagram leaves even with
    /// nothing to repeat: the server answers only a datagram, and marks a
    /// player that sends none for 5 s as link-dead
    /// (vendor/server/src/map/map_session_container.cpp cleanupSessions).
    async fn repeat_retained_packets(&mut self) {
        if self.event_load_requesting()
            || !self.send_cadence.due(std::time::Instant::now())
            || (self.map.retained_packets() == 0 && !self.position_held())
        {
            return;
        }
        self.sub_seq = self.sub_seq.wrapping_add(1);
        match self
            .map
            .send_encrypted(&[], datagram_header_id(self.sub_seq), self.server_last_seq)
            .await
        {
            Ok(()) => self
                .send_cadence
                .sent(std::time::Instant::now(), self.map.unacked_datagrams()),
            Err(e) => tracing::debug!(error = %e, "c2s repeat send failed"),
        }
    }

    /// Sends the tick datagram, then commits what it carried.
    async fn send_tick_payload(
        &mut self,
        payload: Vec<u8>,
        resrdy_in_payload: bool,
        requests_in_payload: bool,
        key_item_updates: Vec<key_items::SeenUpdate>,
    ) {
        if payload.is_empty() {
            self.repeat_retained_packets().await;
        } else {
            match self
                .map
                .send_encrypted(
                    &payload,
                    datagram_header_id(self.sub_seq),
                    self.server_last_seq,
                )
                .await
            {
                Ok(()) => {
                    self.send_cadence
                        .sent(std::time::Instant::now(), self.map.unacked_datagrams());
                    if requests_in_payload {
                        self.dialog_session.held_requests.clear();
                    }
                    for update in key_item_updates {
                        tracing::debug!(
                            table_index = update.table_index,
                            "key-item mark-seen sent"
                        );
                        let event = self
                            .pending_key_items_seen
                            .commit(update, &mut self.ctx.mog.key_item_tables);
                        let _ = self.event_tx.send(event);
                    }
                    if resrdy_in_payload {
                        log_action_sent(
                            self.self_char_id,
                            self.ctx.self_act_index.unwrap_or(0),
                            &crate::state::ActionKind::SendResRdy,
                        );
                    }
                    if self.keepalive_send_failing {
                        self.keepalive_send_failing = false;
                        tracing::info!("keepalive send recovered");
                    }
                }
                // A send failure can be transient. Leave disconnect timing
                // to the silence timeout measured from the last fresh datagram.
                // Unverified lead. Does reference network health decay
                // throughout the same interval after a send failure?
                Err(e) => {
                    if !self.keepalive_send_failing {
                        self.keepalive_send_failing = true;
                        tracing::warn!(error = %e, "keepalive send failing (link down?); holding until silence timeout");
                    }
                    self.repeat_retained_packets().await;
                }
            }
        }
    }

    async fn on_datagram(
        &mut self,
        res: std::result::Result<Result<Vec<u8>>, tokio::time::error::Elapsed>,
    ) -> Result<Flow> {
        if let Ok(Ok(buf)) = res {
            let header = framing::Header::read(&buf[..framing::FFXI_HEADER_SIZE]);

            // A stale sequence is echoed too: a server that numbers from a
            // lower sequence only advances while the client acknowledges it.
            self.server_last_seq = header.id_and_size;
            let mut previous_datagram = self.receive.last_accepted();

            match self
                .receive
                .accept(self.server_last_seq, std::time::Instant::now())
            {
                crate::net_health::Arrival::Fresh => {}
                crate::net_health::Arrival::Stale { run_start } => {
                    if run_start {
                        tracing::warn!(
                            last_accepted = self.receive.last_accepted(),
                            incoming = self.server_last_seq,
                            "server datagrams older than the last accepted one"
                        );
                    }
                    return Ok(Flow::Continue);
                }
                crate::net_health::Arrival::Restarted => {
                    tracing::warn!(
                        incoming = self.server_last_seq,
                        "server sequence restarted; accepting it"
                    );
                    self.map
                        .restart_server_sequence(header.id_and_size, header.sync_in);
                    previous_datagram = None;
                }
            }
            let buf = self.inbound_injection.splice_into(buf);
            let mut subs: Vec<_> = framing::walk_sub_packets(&buf[framing::FFXI_HEADER_SIZE..])
                .flatten()
                .collect();
            drop_already_taken_sub_packets(&mut subs, previous_datagram);
            drop_lines_before_their_speaker(&mut subs, &self.ctx.kind_cache);
            for sub in super::battle_log_mode::log_order(subs) {
                let Some(body) = self
                    .ctx
                    .cutscene
                    .actors()
                    .entity_update(&sub, &self.ctx.target_cache)
                else {
                    continue;
                };
                let sub = framing::SubPacket { data: &body, ..sub };
                if sub.opcode == ffxi_proto::map::s2c::LOGOUT {
                    self.on_logout_packet(sub).await;
                } else if !self.sub_packet_services(sub).await {
                    self.apply_sub_packet(sub);
                }
            }
            self.ctx.sysmes_resolver.release_held(&self.event_tx);
            report_item_lookups(
                &self.event_tx,
                [
                    Some(&self.autotranslate_names.item_lookups),
                    Some(&self.ctx.sysmes_resolver.item_lookups),
                    self.ctx.mes_basic_resolver.item_lookups(),
                    Some(&self.dialog_session.item_wording().item_lookups),
                ],
            );
            self.flush_linkshell_message_requests().await;
        } else if let Ok(Err(e)) = res {
            // The whole datagram is dropped; no partial bundle reaches semantic state.
            if e.downcast_ref::<std::io::Error>().is_none() {
                self.receive.undecodable();
            }
            tracing::warn!(error = %e, "discarding malformed map datagram");
        }
        Ok(Flow::Next)
    }

    /// Sends c2s 0x0E1 for each shell in `pending_linkshell_requests`.
    async fn flush_linkshell_message_requests(&mut self) {
        let pending = std::mem::take(&mut self.ctx.pending_linkshell_requests);
        for (index, second) in pending {
            let payload = build_subpacket_linkshell_slot_request(self.sub_seq, index, second);
            self.sub_seq = self.sub_seq.wrapping_add(1);
            if let Err(error) = self
                .map
                .send_encrypted(
                    &payload,
                    datagram_header_id(self.sub_seq),
                    self.server_last_seq,
                )
                .await
            {
                tracing::warn!(%error, "linkshell message request send failed");
            }
        }
    }

    /// Handles a server LOGOUT: a zone change schedules the reconnect, any
    /// other reason ends the session.
    async fn on_logout_packet(&mut self, sub: framing::SubPacket<'_>) {
        if let Ok(logout) = decode::ServerLogout::decode(sub.data) {
            if logout.is_zone_change() {
                let new_addr = parse_logout_addr(&logout, self.map.server_addr());
                tracing::info!(server_reported = %new_addr, "0x00B LOGOUT zone change decoded");
                let logout_at = std::time::Instant::now();
                let exit = self.mog_exit.take();
                self.exit_login_at = exit
                    .filter(|exit| exit.unsent.is_none())
                    .map(|_| logout_at + EXIT_LOGIN_AFTER_LOGOUT);
                let since_exit = exit.map(|exit| exit.confirmed_at.elapsed());
                tokio::time::sleep(zone_report_hold(since_exit)).await;
                self.ctx.cutscene.end(
                    crate::event_dialog::EventSessionExit::ZoneChanged,
                    &self.event_tx,
                );
                report_zone_out(&self.event_tx);
                self.reconnect_addr = Some(new_addr);

                // The crossing is answered; the watchdog must not
                // fire while the reconnect is pending.
                self.reconnect_via_zoneline =
                    self.pending_maprect.take().map(|(_, line_id)| line_id);
            } else {
                let flavor = if self.last_reqlogout_shutdown {
                    "server shutdown"
                } else {
                    "server logout"
                };
                let _ = self.event_tx.send(AgentEvent::Disconnected {
                    reason: format!("{flavor} state={}", logout.logout_state),
                });
                self.terminal_disconnect = true;
            }
        } else {
            let _ = self.event_tx.send(AgentEvent::Error {
                message: "could not decode 0x00B LOGOUT".into(),
            });
            self.terminal_disconnect = true;
        }
    }

    /// Runs the sub-packet through the services that answer it before the
    /// state reducer: event transport, delivery box, server message, auction,
    /// zone messages, event triggers and event strings. Returns true when one
    /// of them consumed it.
    async fn sub_packet_services(&mut self, sub: framing::SubPacket<'_>) -> bool {
        if !self.zone_transition_sent && sub.opcode == ffxi_proto::map::s2c::ENTERZONE {
            self.enterzone_seen = true;
        }

        if sub.opcode == ffxi_proto::map::s2c::OPENMOGMENU {
            // Server events own the dialog surface; LSB also
            // blocks 0x05E/0x100 while InEvent.
            if self.dialog_session.active_end().is_none() {
                let dialog = self
                    .ctx
                    .mog
                    .open_mog_menu(&mut self.local_menu, self.ctx.current_zone_id);
                let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
            }
            return true;
        }

        if sub.opcode == ffxi_proto::map::s2c::EVENTUCOFF {
            if let (Some(load), Some(control)) =
                (self.event_actor_load.as_mut(), eventucoff_control(sub.data))
            {
                if control.case == ffxi_event::SERVER_CANCEL_CASE {
                    load.receive_server_cancel(control.key);
                }
            }
        }
        if sub.opcode == ffxi_proto::map::s2c::EVENTUCOFF
            && eventucoff_control(sub.data).is_some_and(|control| {
                u32::from(control.case) == ffxi_proto::map::event_position_wire::EVENT_RECV_PENDING
            })
            && self.dialog_session.active_end().is_some()
        {
            let _ = self.event_tx.send(AgentEvent::EventStatusReleased);
        }
        if event_transport::receive(
            &mut self.dialog_session,
            &mut self.ctx.cutscene,
            &sub,
            self.self_char_id,
            self.ctx.self_pos,
        ) {
            let _ = self.event_tx.send(AgentEvent::ControlReleased);
        }

        if event_transport::server_ack_matches(&mut self.dialog_session, &sub) {
            let Some(_) = self.dialog_session.active_end() else {
                return true;
            };
            let Some(step) = event_transport::prepare(
                &mut self.dialog_session,
                event_transport::Drive::ServerAck,
                self.ctx.current_zone_id,
                &self.ctx.pending_event_end,
                &mut self.sub_seq,
                &mut self.ctx.self_pos,
                &self.event_tx,
            ) else {
                return true;
            };
            let (advance, cues, dialogs) = match step
                .send(
                    self.map,
                    self.server_last_seq,
                    &mut self.dialog_session,
                    &mut self.ctx.pending_event_end,
                )
                .await
            {
                Ok(outcome) => outcome,
                Err(error) => {
                    tracing::warn!(%error, "event acknowledgement send failed");
                    return true;
                }
            };
            for cue in cues {
                self.ctx.cutscene.push(cue, &self.event_tx);
            }
            publish_event_dialogs(
                dialogs,
                &self.event_tx,
                &self.ctx.cutscene,
                &self.ctx.target_cache,
                &self.ctx.name_cache,
                self.dialog_session.item_wording(),
            );
            if self.dialog_session.take_frame_closed() {
                let _ = self.event_tx.send(AgentEvent::DialogDismissed);
            }
            match advance {
                crate::event_dialog::Advance::Frame(mut dialog) => {
                    attribute_event_speaker(
                        &mut dialog,
                        &self.ctx.cutscene,
                        &self.ctx.target_cache,
                        &self.ctx.name_cache,
                    );
                    emit_event_speech_to_chat(
                        &self.event_tx,
                        &dialog,
                        self.dialog_session.item_wording(),
                    );
                    let _ = self
                        .event_tx
                        .send(AgentEvent::EventDialog { dialog: *dialog });
                }
                crate::event_dialog::Advance::Ended { error, .. } => {
                    event_transport::finish_server_ack(
                        error,
                        &mut self.ctx.cutscene,
                        &self.event_tx,
                    );
                }
                crate::event_dialog::Advance::Waiting => {}
            }
        }

        if sub.opcode == ffxi_proto::map::s2c::PBX_RESULT {
            inbound_services::pbx_result(
                &sub,
                &mut self.ctx,
                inbound_services::DeliveryBoxRefs {
                    dbox: &mut self.dbox,
                    recipient_lookup: &mut self.recipient_lookup,
                    locked_recipient: &mut self.locked_recipient,
                    local_menu: &mut self.local_menu,
                },
            );
            return true;
        }

        if sub.opcode == ffxi_proto::map::s2c::FRAGMENTS {
            if matches!(sub.data.get(2), Some(2)) {
                inbound_services::fish_ranking_fragment(
                    &sub,
                    self.map,
                    &mut self.sub_seq,
                    self.server_last_seq,
                    &mut self.dialog_session,
                )
                .await;
            } else {
                inbound_services::server_message_fragment(
                    &sub,
                    self.map,
                    &mut self.sub_seq,
                    self.server_last_seq,
                    &mut self.server_message,
                    &self.autotranslate_names,
                    &self.event_tx,
                )
                .await;
            }
            return true;
        }

        if sub.opcode == ffxi_proto::map::s2c::AUC {
            inbound_services::auction_packet(
                &sub,
                self.map,
                &mut self.sub_seq,
                self.server_last_seq,
                &mut self.auction,
                &mut self.ctx.sysmes_resolver,
                &self.event_tx,
            )
            .await;
            return true;
        }

        // The TALKNUM family resolves against the zone
        // dialog DAT that dialog_session owns, so it can't
        // live in handle_sub_packet.
        if ZONE_MESSAGE_OPCODES.contains(&sub.opcode) {
            if zone_line_speaker_absent(sub.opcode, sub.data, &self.ctx.kind_cache) {
                return true;
            }
            emit_zone_message_chat(
                sub.opcode,
                sub.data,
                &mut self.dialog_session,
                self.ctx.current_zone_id,
                &self.ctx.name_cache,
                &self.event_tx,
            );
            return true;
        }

        // Event triggers (0x32/0x33/0x34) route through the
        // event VM, never the legacy raw dialog.
        if matches!(
            sub.opcode,
            ffxi_proto::map::s2c::EVENT
                | ffxi_proto::map::s2c::EVENTSTR
                | ffxi_proto::map::s2c::EVENTNUM
        ) {
            if let Some(trigger) =
                named_event_trigger(&sub, &self.ctx.name_cache, &mut self.ctx.npc_name_resolver)
            {
                self.dialog_session
                    .set_start_strings(event_start_strings(&sub));
                let Some(trigger) = self.queue_event_actor_load(trigger) else {
                    return true;
                };
                self.dialog_session
                    .set_player_position(event_transport::event_position(self.ctx.self_pos));
                begin_server_event(
                    &mut self.dialog_session,
                    trigger,
                    &mut self.ctx,
                    &mut self.auto_event_end,
                );
                return true;
            }
        }

        // s2c PENDINGNUM writes the event VM's Work_Zone loop
        // conditions from index 2; it must land before the next
        // step even while a tag is held (research/XiPackets/
        // world/server/0x005C GP_SERV_PENDINGNUM).
        if sub.opcode == ffxi_proto::map::s2c::PENDINGNUM {
            match decode::PendingNum::decode(sub.data) {
                Ok(p) => self.dialog_session.apply_pending_num(&p.num),
                Err(e) => warn_decode_err(sub.opcode, e),
            }
            return true;
        }

        // s2c RECIPE answers the c2s RECIPE an event's 0x8C sent; the
        // recipe lands in Work_Zone and releases the 0x8C poll.
        if sub.opcode == ffxi_proto::map::s2c::RECIPE {
            match decode::Recipe::decode(sub.data) {
                Ok(r) => self
                    .dialog_session
                    .apply_recipe_reply(&ffxi_event::RecipeReply {
                        head: r.head,
                        body: r.body,
                        mode: r.mode,
                        next: r.next,
                    }),
                Err(e) => warn_decode_err(sub.opcode, e),
            }
            return true;
        }

        // s2c FRIENDPASS answers the c2s FRIENDPASS an event's 0x87/0x88
        // sent; the reply lands in Work_Zone and releases the poll.
        if sub.opcode == ffxi_proto::map::s2c::FRIENDPASS {
            match decode::FriendPass::decode(sub.data) {
                Ok(r) => self
                    .dialog_session
                    .apply_world_pass_reply(&ffxi_event::WorldPassReply {
                        left_num: r.left_num,
                        left_hours: r.left_hours,
                        pass_pop: r.pass_pop,
                        code: r.code,
                        reply_type: r.reply_type,
                        unknown21: r.unknown21,
                    }),
                Err(e) => warn_decode_err(sub.opcode, e),
            }
            return true;
        }

        // s2c PENDINGSTR copies four 16-byte strings into
        // PTR_EventStrings, the table the event VM's 0xB4
        // case 1 reads; it must land before the next step even
        // while a tag is held, like PENDINGNUM above
        // (research/XiPackets/world/server/0x005D).
        if sub.opcode == ffxi_proto::map::s2c::PENDINGSTR {
            match decode::PendingStr::decode(sub.data) {
                Ok(p) => self.dialog_session.apply_pending_str(&p.strings),
                Err(e) => warn_decode_err(sub.opcode, e),
            }
            return true;
        }
        self.ctx.chocobo_race.take(&sub)
    }

    /// Applies the sub-packet to session state and the loop's own mirrors.
    fn apply_sub_packet(&mut self, sub: framing::SubPacket<'_>) {
        // Keep the LOC_INVENTORY mirror for the delivery-box
        // item picker current (category 0; index 0 is Gil).
        if sub.opcode == ffxi_proto::map::s2c::ITEM_LIST {
            if let Ok(l) = decode::ItemList::decode(sub.data) {
                self.local_menu.furnishings_mut().apply_list(&l);
                let resolver = &mut self.ctx.sysmes_resolver;
                self.local_menu
                    .furnishings_mut()
                    .classify(|item| resolver.item_type(item));
                self.local_menu
                    .furnishings_mut()
                    .classify_gear(|item| resolver.gear_fit(item));
                if l.category == 0 {
                    if l.item_no == 0 || l.quantity == 0 {
                        self.inv_mirror.remove(&l.index);
                    } else {
                        self.inv_mirror
                            .insert(l.index, (l.item_no, l.quantity, l.lock_flg != 0));
                    }
                }
            }
        } else if sub.opcode == ffxi_proto::map::s2c::ITEM_ATTR {
            if let Ok(a) = decode::ItemAttr::decode(sub.data) {
                self.local_menu.furnishings_mut().apply_attr(&a);
                let resolver = &mut self.ctx.sysmes_resolver;
                self.local_menu
                    .furnishings_mut()
                    .read_table(|| resolver.furnishing_table());
                self.local_menu
                    .furnishings_mut()
                    .classify(|item| resolver.item_type(item));
                self.local_menu
                    .furnishings_mut()
                    .classify_gear(|item| resolver.gear_fit(item));
                if a.category == 0 {
                    if a.item_no == 0 || a.quantity == 0 {
                        self.inv_mirror.remove(&a.index);
                    } else {
                        self.inv_mirror
                            .insert(a.index, (a.item_no, a.quantity, a.lock_flg != 0));
                    }
                }
            }
        } else if sub.opcode == ffxi_proto::map::s2c::ITEM_NUM {
            if let Ok(n) = decode::ItemNum::decode(sub.data) {
                self.local_menu.furnishings_mut().apply_num(&n);
                if n.category == 0 {
                    if n.quantity == 0 {
                        self.inv_mirror.remove(&n.index);
                    } else if let Some(e) = self.inv_mirror.get_mut(&n.index) {
                        e.1 = n.quantity;
                        e.2 = n.lock_flg != 0;
                    }
                }
            }
        }

        if matches!(
            sub.opcode,
            ffxi_proto::map::s2c::ITEM_LIST
                | ffxi_proto::map::s2c::ITEM_ATTR
                | ffxi_proto::map::s2c::ITEM_NUM
        ) {
            if let Some(dialog) = self.local_menu.refresh_mannequin() {
                let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
            }
        }

        if sub.opcode == ffxi_proto::map::s2c::LOGIN {
            if let Ok(login) = decode::ServerLogin::decode(sub.data) {
                self.cursor_target_index = 0;
                self.dialog_session
                    .set_zone_sub_no(login.zone_no, login.zone_sub_no);
                self.dialog_session.clear_zone_nums();
            }
        }
        if is_zone_change_denial(&sub) {
            self.pending_maprect = None;
            self.mog_exit = None;
            let _ = self.event_tx.send(AgentEvent::ZoneLineRefused);
        }
        let prev_self_pos = self.ctx.self_pos.pos;
        handle_sub_packet(
            &sub,
            &mut self.ctx,
            &self.autotranslate_names,
            self.chat_receipts,
        );
        if sub.opcode == ffxi_proto::map::s2c::LOGIN && self.ctx.self_pos_seeded {
            self.zone_entry
                .place(self.ctx.self_pos.pos, std::time::Instant::now());
        }

        // The server sends 0x0E1 only in answer to c2s 0x078,
        // so each nonzero party id answers a Member List request.
        if sub.opcode == ffxi_proto::map::s2c::GROUP_CHECKID {
            if let Ok(id) = decode::GroupCheckId::decode(sub.data) {
                if id.group_id != 0 {
                    spawn_party_list(&self.event_tx, self.search_endpoint.clone(), id.group_id);
                }
            }
        }

        if sub.opcode == ffxi_proto::map::s2c::BATTLE_MESSAGE {
            release_refused_cast(self.self_char_id, sub.data, &mut self.cast_in_flight);
            if let Some(bytes) = sub.data.get(8..12) {
                self.dialog_session
                    .note_basic_message_param(i32::from_le_bytes(bytes.try_into().unwrap()));
            }
        }

        if sub.opcode == ffxi_proto::map::s2c::BATTLE2 {
            if let Some(h) = decode_battle2_header(sub.data) {
                apply_self_battle2_to_cast(
                    self.self_char_id,
                    &h,
                    &mut self.cast_in_flight,
                    &self.event_tx,
                );
            }
        }

        if sub.opcode == ffxi_proto::map::s2c::CHAR_PC {
            if let Ok(head) = decode::PosHead::decode(sub.data) {
                if head.unique_no == self.self_char_id {
                    let server_pos = self.ctx.self_pos.pos;
                    let refuse_snap = self.ctx.self_pos_seeded
                        && std::time::Instant::now() < self.zone_in_settle_until;
                    match reconcile_self_pos(prev_self_pos, server_pos, refuse_snap) {
                        SelfPosReconcile::KeepLocal => {
                            self.ctx.self_pos.pos = prev_self_pos;
                            self.rubber_band_target = None;
                        }
                        SelfPosReconcile::Rubberband { target } => {
                            self.ctx.self_pos.pos = prev_self_pos;
                            self.rubber_band_target = Some(target);
                            self.last_rubber_band_step = std::time::Instant::now();
                            tracing::debug!(
                                from = format!(
                                    "({:.1},{:.1},{:.1})",
                                    prev_self_pos.x, prev_self_pos.y, prev_self_pos.z,
                                ),
                                to = format!("({:.1},{:.1},{:.1})", target.x, target.y, target.z,),
                                "rubber-band self pos toward server",
                            );
                        }
                        SelfPosReconcile::Snap => {
                            self.rubber_band_target = None;
                            tracing::info!(
                                to = format!(
                                    "({:.1},{:.1},{:.1})",
                                    server_pos.x, server_pos.y, server_pos.z,
                                ),
                                "snap self pos to server (>10 yalm delta)",
                            );
                        }
                    }
                }
            }
        }

        track_config_word(sub.opcode, sub.data, &mut self.config_flags);
        track_self_race(sub.opcode, sub.data, &mut self.self_race);
        if let Some(race) = self.self_race {
            self.dialog_session.set_player_race(race);
        }

        if sub.opcode == ffxi_proto::map::s2c::CHAR_PC {
            if let Ok(head) = decode::PosHead::decode(sub.data) {
                let send_flag = sub.data.get(6).copied().unwrap_or(0);
                if head.unique_no == self.self_char_id && (send_flag & UPDATE_HP) != 0 {
                    let server_healing = head.server_status == decode::animation::HEALING;
                    if self.is_healing != server_healing {
                        tracing::info!(
                            was = self.is_healing,
                            now = server_healing,
                            animation = head.server_status,
                            "heal state synced from CHAR_PC"
                        );
                        // Stand-up drops the LEAVEGAME effect
                        // server-side with no 0x053 cancel packet, so a
                        // heal→walk transition is the client-visible
                        // "logout/shutdown cancelled" signal.
                        // vendor/server/src/map/packets/s2c/0x053_systemmes.cpp
                        if !server_healing {
                            let _ = self.event_tx.send(AgentEvent::LogoutCountdownCancelled);
                        }
                        self.is_healing = server_healing;
                    }
                }
            }
        }
    }

    /// Queues the participant load for the 0x00A zone-in event. The 0x00A handler opened
    /// the event mode and HUD hide; the script starts after the last participant arrives
    /// and the viewer reports its arrival.
    fn queue_zone_in_event_load(&mut self) {
        let Some(ev) = self.ctx.mog.zone_in_event else {
            return;
        };
        if self.event_actor_load.as_ref().is_some_and(|load| {
            load.zone_in
                .is_some_and(|zone| zone != self.ctx.current_zone_id)
        }) {
            self.event_actor_load = None;
        }
        if self
            .event_actor_load
            .as_ref()
            .is_some_and(|load| load.zone_in.is_some())
        {
            return;
        }
        self.zone_in_hold.arrival_event = true;
        self.zone_in_hold.walk_held = self.event_end.player_driven();
        let trigger =
            zone_in_event_trigger(ev, self.self_char_id, self.ctx.self_act_index.unwrap_or(0));
        if self.queue_event_actor_load(trigger).is_none() {
            if let Some(load) = self.event_actor_load.as_mut() {
                load.zone_in = Some(self.ctx.current_zone_id);
            }
        }
    }

    /// Queues the actor load for an event trigger. Returns the trigger
    /// unchanged while another event or load runs, or before the own actor
    /// index is known. With every participant present the load still holds
    /// the start pass, and the event tick begins it.
    fn queue_event_actor_load(&mut self, trigger: EventTrigger) -> Option<EventTrigger> {
        if self.event_actor_load.is_some()
            || in_event(&self.dialog_session, &self.ctx.pending_event_end)
        {
            return Some(trigger);
        }
        let participants = self
            .dialog_session
            .event_participants(trigger.table_id, trigger.event_id);
        let Some(own) = self.ctx.self_act_index else {
            return Some(trigger);
        };
        let now = std::time::Instant::now();
        let mut load = EventActorLoad::new(trigger, participants, now);
        // The reference sends the first request on its next periodic send.
        load.set_first_request_at(self.send_cadence.next_due(now));
        if load.all_present(own, |index| entity_present(&self.ctx.kind_cache, index)) {
            let unbuilt = load.unbuilt_participants(own, |index| {
                entity_cutscene_only(&self.ctx.kind_cache, index)
            });
            load.schedule_start_pass(now, unbuilt);
        }
        // The reference enters event mode on the trigger: it hid the compass and
        // clock within a second of `!cs 758`, while this load ran for six.
        self.ctx
            .cutscene
            .set_server_mode(load.trigger.mode, &self.event_tx);
        self.ctx.cutscene.start(
            crate::event_dialog::agent_event_id(load.trigger.unique_no, load.trigger.event_id),
            &self.event_tx,
        );
        self.event_actor_load = Some(load);
        None
    }

    /// The door menu's confirm. The 0x05E of an exit that fades out waits for
    /// the black screen; any other leaves at once.
    async fn confirm_mog_house_exit(&mut self, kind: crate::state::MogHouseExit) {
        if !kind.fades_out() {
            self.send_mog_house_exit(kind).await;
            return;
        }
        tracing::info!(?kind, "mog-house exit confirmed");
        self.mog_exit = Some(MogExit {
            confirmed_at: std::time::Instant::now(),
            unsent: Some(kind),
        });
    }

    fn mog_exit_packet(&mut self, kind: crate::state::MogHouseExit) -> Vec<u8> {
        let (exit_bit, exit_mode) = kind.wire_pair();
        tracing::info!(
            ?kind,
            exit_bit,
            exit_mode,
            "sending 0x05E MAPRECT (zmrq mog-house exit)",
        );
        let payload = build_subpacket_maprect_mh_exit(self.sub_seq, exit_bit, exit_mode);
        self.sub_seq = self.sub_seq.wrapping_add(1);
        payload
    }

    fn note_mog_exit_sent(&mut self) {
        self.pending_maprect = Some((std::time::Instant::now(), ZMRQ_LE));
        let _ = self.event_tx.send(AgentEvent::MogHouseExitRequested);
    }

    /// Sends the 0x05E MAPRECT that leaves the Mog House by `kind` now.
    async fn send_mog_house_exit(&mut self, kind: crate::state::MogHouseExit) {
        let payload = self.mog_exit_packet(kind);
        if let Err(e) = self
            .map
            .send_encrypted(
                &payload,
                datagram_header_id(self.sub_seq),
                self.server_last_seq,
            )
            .await
        {
            tracing::warn!(error = %e, "mog-house exit MAPRECT send failed");
            let _ = self.event_tx.send(AgentEvent::Error {
                message: format!("MogHouseExit send: {e}"),
            });
        } else {
            self.mog_exit = kind.fades_out().then(|| MogExit {
                confirmed_at: std::time::Instant::now(),
                unsent: None,
            });
            self.note_mog_exit_sent();
        }
    }

    /// Whether a fading Mog House exit still waits for its answer.
    fn mog_exit_pending(&self) -> bool {
        self.mog_exit
            .is_some_and(|exit| exit.confirmed_at.elapsed() < MOG_EXIT_PENDING_LIMIT)
    }

    /// Whether the connection has ended: a reconnect or terminal logout is
    /// pending, or the map server has gone silent.
    fn link_ended(&mut self) -> bool {
        if self.reconnect_addr.is_some() || self.terminal_disconnect {
            return true;
        }

        let answered = self.map.login_answered();
        let exceeded = crate::net_health::silence_exceeded(
            answered,
            self.receive.elapsed(),
            self.map.login_wait(),
        );
        if let Some(limit) = exceeded {
            let seconds = limit.as_secs();
            let reason = if answered {
                let uncounted = self.receive.uncounted_report();
                format!("no server packets for {seconds}s{uncounted}")
            } else {
                format!("no login reply from the map server for {seconds}s")
            };
            tracing::warn!(%reason, "ending the map session");
            let _ = self.event_tx.send(AgentEvent::Disconnected { reason });
            return true;
        }
        false
    }

    fn finish(mut self) -> Result<MapOutcome> {
        // The map session outlives no cutscene: the next one starts with a fresh
        // `CutsceneScope`, so anything still held has to be released here or it
        // would never be (an event body that locked the camera and never issued
        // 0x46 case 0 is the common case, not the exception).
        self.ctx.cutscene.end(
            crate::event_dialog::EventSessionExit::Disconnected,
            &self.event_tx,
        );

        if let Some(addr) = self.reconnect_addr {
            Ok(MapOutcome::Reconnect {
                new_addr: addr,
                via_zoneline: self.reconnect_via_zoneline,
                exit_login_at: self.exit_login_at,
            })
        } else {
            Ok(MapOutcome::Disconnected)
        }
    }
}

/// Reports that the character left its zone. The stage goes first: the viewer's loading screen
/// starts on it and takes over the black that the zone change clears.
fn report_zone_out(event_tx: &EventSender) {
    emit_stage(event_tx, Stage::Zoning);
    let _ = event_tx.send(AgentEvent::ZoneChanged {
        from: None,
        to: kuluu_snapshot::ZONE_UNKNOWN,
        myroom: None,
        mog_zone_flag: false,
    });
}

/// How long after a zone-in a move can still come from the zone the player left.
const ZONE_ENTRY_STALE_MOVES: std::time::Duration = std::time::Duration::from_secs(1);
/// A move further than this from the zone-in placement, horizontally, came from the zone left.
/// The viewer takes a server position over its own at the same distance.
const ZONE_ENTRY_REACH_YALMS: f32 = 5.0;

/// The zone-in placement, until the viewer moves from it. A viewer on a moving lift deck sends its
/// position on every tick, also while a zone change is under way. Those moves wait in the command
/// queue and would put the old zone's coordinates over the new placement.
#[derive(Debug, Default)]
struct ZoneEntry(Option<(Vec3, std::time::Instant)>);

impl ZoneEntry {
    fn place(&mut self, at: Vec3, now: std::time::Instant) {
        self.0 = Some((at, now + ZONE_ENTRY_STALE_MOVES));
    }

    /// Whether a move to (`x`, `y`) belongs to this zone. The first one that does ends the wait.
    fn admits(&mut self, x: f32, y: f32, now: std::time::Instant) -> bool {
        if self.0.as_ref().is_some_and(|(at, until)| {
            now < *until && (x - at.x).hypot(y - at.y) > ZONE_ENTRY_REACH_YALMS
        }) {
            return false;
        }
        self.0 = None;
        true
    }
}

#[cfg(test)]
mod zone_report_tests {
    use std::time::Duration;

    use super::{
        login_pause, report_zone_out, zone_report_hold, AgentEvent, EventSender, Stage,
        EXIT_LOGIN_AFTER_LOGOUT, RECONNECT_LOGIN_PAUSE, ZONE_OUT_HOLD,
    };

    #[test]
    fn leaving_a_zone_reports_the_zoning_stage_before_the_zone_change() {
        let sender = EventSender::new(4);
        let mut events = sender.subscribe();
        report_zone_out(&sender);
        assert!(matches!(
            events.try_recv(),
            Ok(AgentEvent::StageChanged {
                stage: Stage::Zoning
            })
        ));
        assert!(matches!(
            events.try_recv(),
            Ok(AgentEvent::ZoneChanged { .. })
        ));
    }

    #[test]
    fn a_fading_exit_reports_its_zone_change_no_earlier_than_black() {
        let black = Duration::from_secs_f32(kuluu_snapshot::MOG_HOUSE_EXIT_BLACK_SECS);
        let early = Duration::from_millis(800);
        assert_eq!(early + zone_report_hold(Some(early)), black);
        let late = Duration::from_millis(3500);
        assert_eq!(zone_report_hold(Some(late)), ZONE_OUT_HOLD);
        assert_eq!(zone_report_hold(None), ZONE_OUT_HOLD);
    }

    #[test]
    fn a_mog_house_exit_logs_in_at_the_reference_time_after_its_logout() {
        let logout_at = std::time::Instant::now();
        let at = logout_at + EXIT_LOGIN_AFTER_LOGOUT;
        let after_hold = logout_at + ZONE_OUT_HOLD;
        assert_eq!(
            ZONE_OUT_HOLD + login_pause(Some(at), after_hold),
            EXIT_LOGIN_AFTER_LOGOUT
        );
    }

    #[test]
    fn a_late_exit_login_does_not_wait_and_other_zone_changes_keep_their_pause() {
        let now = std::time::Instant::now();
        let past = now + EXIT_LOGIN_AFTER_LOGOUT;
        assert_eq!(login_pause(Some(now), past), std::time::Duration::ZERO);
        assert_eq!(login_pause(None, now), RECONNECT_LOGIN_PAUSE);
    }
}

#[cfg(test)]
mod zone_entry_tests {
    use super::*;

    #[test]
    fn moves_queued_on_the_old_zone_deck_do_not_follow_the_player() {
        let now = std::time::Instant::now();
        let placed = Vec3 {
            x: 120.0,
            y: -30.0,
            z: 4.0,
        };
        let mut entry = ZoneEntry::default();
        entry.place(placed, now);
        assert!(!entry.admits(-56.0, 12.0, now), "the Metalworks deck");
        assert!(!entry.admits(-56.0, 12.0, now + ZONE_ENTRY_STALE_MOVES / 2));
        assert!(entry.admits(120.2, -30.0, now));
        assert!(
            entry.admits(-56.0, 12.0, now),
            "the first move here ends it"
        );
        entry.place(placed, now);
        assert!(entry.admits(-56.0, 12.0, now + ZONE_ENTRY_STALE_MOVES));
        assert!(ZoneEntry::default().admits(-56.0, 12.0, now));
    }
}

#[cfg(test)]
mod mog_exit_tests {
    use std::time::{Duration, Instant};

    use super::{send_cadence::SendCadence, MogExit, MOG_EXIT_PENDING_LIMIT};
    use crate::state::MogHouseExit;

    const KIND: MogHouseExit = MogHouseExit::Home { exit_bit: 1 };

    fn exit(confirmed_at: Instant) -> MogExit {
        MogExit {
            confirmed_at,
            unsent: Some(KIND),
        }
    }

    fn black() -> Duration {
        Duration::from_secs_f32(kuluu_snapshot::MOG_HOUSE_EXIT_BLACK_SECS)
    }

    #[test]
    fn the_exit_request_waits_for_the_black_screen_and_the_periodic_send() {
        let confirm = Instant::now();
        let mut pending = exit(confirm);
        let mut cadence = SendCadence::default();
        let just_before = confirm + black() - Duration::from_millis(100);
        assert_eq!(pending.take_request(just_before, &cadence), None);

        cadence.sent(just_before, 1);
        assert_eq!(pending.take_request(confirm + black(), &cadence), None);
        let due = just_before + cadence.interval();
        assert_eq!(pending.take_request(due, &cadence), Some(KIND));
        assert_eq!(pending.take_request(due, &cadence), None, "it leaves once");
    }

    #[test]
    fn an_unsent_exit_is_given_up_when_the_viewer_releases_the_screen() {
        let confirm = Instant::now();
        let mut pending = exit(confirm);
        assert!(!pending.abandoned(confirm + black()));
        assert!(pending.abandoned(confirm + MOG_EXIT_PENDING_LIMIT));

        let sent = pending.take_request(confirm + black(), &SendCadence::default());
        assert_eq!(sent, Some(KIND));
        assert!(!pending.abandoned(confirm + MOG_EXIT_PENDING_LIMIT));
    }
}

#[cfg(test)]
mod delivery_pacing_tests {
    use std::time::{Duration, Instant};

    use super::{send_cadence::SendCadence, write_delivery_datagram};
    use crate::delivery_box::DeliveryBoxSession;
    use crate::state::{DeliveryBoxNo, DeliveryBoxOp};

    #[test]
    fn each_periodic_send_carries_one_queued_datagram() {
        let box_no = DeliveryBoxNo::Incoming;
        let start = Instant::now();
        let mut cadence = SendCadence::default();
        cadence.sent(start, 1);
        let mut dbox = DeliveryBoxSession::default();
        dbox.queue(vec![
            vec![
                DeliveryBoxOp::Work { box_no },
                DeliveryBoxOp::Check { box_no },
            ],
            vec![DeliveryBoxOp::Recv { slot: 0 }],
        ]);

        let mut sub_seq = 7;
        let mut payload = Vec::new();
        let early = start + Duration::from_millis(100);
        write_delivery_datagram(&mut dbox, &cadence, early, &mut sub_seq, &mut payload);
        assert!(payload.is_empty(), "no datagram of its own");

        let due = start + cadence.interval();
        write_delivery_datagram(&mut dbox, &cadence, due, &mut sub_seq, &mut payload);
        let mut expected = super::build_subpacket_pbx(7, &DeliveryBoxOp::Work { box_no });
        expected.extend(super::build_subpacket_pbx(
            8,
            &DeliveryBoxOp::Check { box_no },
        ));
        assert_eq!(payload, expected, "Work and Check share one datagram");
        cadence.sent(due, 1);

        payload.clear();
        write_delivery_datagram(&mut dbox, &cadence, due, &mut sub_seq, &mut payload);
        assert!(payload.is_empty(), "the Recv waits for the next send");

        let next = due + cadence.interval();
        write_delivery_datagram(&mut dbox, &cadence, next, &mut sub_seq, &mut payload);
        assert_eq!(
            payload,
            super::build_subpacket_pbx(9, &DeliveryBoxOp::Recv { slot: 0 })
        );
    }
}

#[cfg(test)]
mod held_packet_tests {
    use std::time::{Duration, Instant};

    use super::{send_cadence::SendCadence, write_held_packets, HeldPacket};
    use crate::state::FishingMode;

    #[test]
    fn an_unsent_mannequin_change_is_replaced_by_one_with_the_same_key() {
        use crate::furnishing::{DressKind, MannequinDress};
        let dress = |kind, slot, equip_slot, storage_slot| MannequinDress {
            kind,
            container: 1,
            slot,
            equip_slot,
            storage_slot,
        };
        let start = Instant::now();
        let mut cadence = SendCadence::default();
        cadence.sent(start, 1);
        let mut held = Vec::new();
        let first = dress(DressKind::Equip, 3, 0, 7);
        let other = dress(DressKind::Equip, 3, 1, 8);
        let newer = dress(DressKind::Equip, 3, 2, 7);
        for request in [first, other, newer] {
            super::hold_dress(&mut held, request);
        }
        super::hold_dress(&mut held, dress(DressKind::Unequip, 4, 1, 0));
        assert_eq!(held.len(), 3, "another mannequin keeps its own request");
        held.pop();

        let mut sub_seq = 7;
        let mut payload = Vec::new();
        let due = start + cadence.interval();
        write_held_packets(&mut held, &cadence, due, &mut sub_seq, 1, 2, &mut payload);
        let mut expected = super::build_subpacket_mannequin_dress(7, newer);
        expected.extend(super::build_subpacket_mannequin_dress(8, other));
        assert_eq!(payload, expected, "one request per key, the newer one");
    }

    #[test]
    fn a_fishing_request_leaves_with_the_next_periodic_datagram() {
        let start = Instant::now();
        let mut cadence = SendCadence::default();
        cadence.sent(start, 1);
        let mut held = vec![
            HeldPacket::Fishing {
                mode: FishingMode::EndMiniGame,
                para: 201,
                para2: 0,
            },
            HeldPacket::Chat {
                kind: 0,
                text: "after".into(),
            },
        ];
        let mut sub_seq = 7;
        let mut payload = Vec::new();
        let early = start + Duration::from_millis(100);
        write_held_packets(&mut held, &cadence, early, &mut sub_seq, 1, 2, &mut payload);
        assert!(payload.is_empty(), "no datagram of its own");
        assert_eq!(held.len(), 2);

        let due = start + cadence.interval();
        write_held_packets(&mut held, &cadence, due, &mut sub_seq, 1, 2, &mut payload);
        let mut expected =
            super::build_subpacket_fishing(7, 1, 2, FishingMode::EndMiniGame, 201, 0);
        expected.extend(super::build_subpacket_chat(8, 0, "after"));
        assert_eq!(payload, expected, "request order is kept");
        assert_eq!(sub_seq, 9);
        assert!(held.is_empty());
    }
}
