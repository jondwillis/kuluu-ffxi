use crate::chocobet_refresh::BoardRefresh;
use crate::event_bus::EventSender;
use ffxi_event::vm::scene::{EventPosition, SceneAction, EVENT_COORD_UNITS, EVENT_HEADING_UNITS};

use super::codec::{build_subpacket_event_position, build_subpacket_pos};
use crate::event_dialog::{Advance, DialogSession, ResolvedCue};
use crate::event_ground::EventGround;
use crate::map_client::MapClient;
use crate::state::{AgentEvent, CutsceneCue, Position, Vec3};
use std::time::{Duration, Instant};

pub(crate) enum Drive {
    BackCancel,
    Cancel,
    Choice(u32),
    /// The reply to an open text-input window; empty text cancels it.
    Text(String),
    Tick(f32),
    ServerAck,
}

pub(crate) struct DrivePermit(());

/// Seconds between scripted player positions that leave the session.
const WALK_SAMPLE_PERIOD: f32 = 0.1;

/// The server requests of a running event that wait for the periodic datagram. The
/// reference puts each one on its send queue, so it leaves on the next periodic send
/// and never with the step that made it (0x100a05e0, 0x100fc510;
/// docs/event-send-cadence-paired-w-impl-j-20261213.json).
#[derive(Default)]
pub(crate) struct HeldRequests(Vec<Vec<u8>>);

impl HeldRequests {
    fn hold(&mut self, requests: Vec<Vec<u8>>) {
        self.0.extend(requests);
    }

    /// Appends the held sub-packets in request order, numbered for this send. They stay
    /// held until [`Self::clear`], so a failed send loses none.
    pub(super) fn write(&self, sequence: &mut u16, payload: &mut Vec<u8>) {
        for request in &self.0 {
            let start = payload.len();
            payload.extend_from_slice(request);
            payload[start + SEQUENCE_BYTES.start..start + SEQUENCE_BYTES.end]
                .copy_from_slice(&sequence.to_le_bytes());
            *sequence = sequence.wrapping_add(1);
        }
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Where a sub-packet header carries its sequence number.
const SEQUENCE_BYTES: std::ops::Range<usize> = 2..4;

/// Holds scripted player positions to one sample per [`WALK_SAMPLE_PERIOD`].
/// The event clock ticks faster than the position cadence the server and the
/// walk interpolation receive.
#[derive(Default)]
pub(crate) struct WalkPacer {
    held: Option<EventPosition>,
    since_sample: f32,
}

impl WalkPacer {
    /// Drops the held position, which a collision correction has made stale.
    pub(crate) fn discard_held(&mut self) {
        self.held = None;
    }

    /// Applies one step's actions. A timer step that carries only positions
    /// keeps the newest and releases it when the period has elapsed. Any other
    /// step sends the held position first, then its own actions in order.
    fn pace(&mut self, actions: &mut Vec<SceneAction>, tick: Option<f32>) {
        let only_positions = actions
            .iter()
            .all(|action| matches!(action, SceneAction::PlayerPosition(_)));
        let Some(dt) = tick.filter(|_| only_positions) else {
            if let Some(position) = self.held.take() {
                actions.insert(0, SceneAction::PlayerPosition(position));
            }
            self.since_sample = 0.0;
            return;
        };
        self.since_sample += dt;
        if let Some(SceneAction::PlayerPosition(position)) = actions.pop() {
            self.held = Some(position);
        }
        actions.clear();
        if self.held.is_some() && self.since_sample + f32::EPSILON >= WALK_SAMPLE_PERIOD {
            actions.extend(self.held.take().map(SceneAction::PlayerPosition));
            self.since_sample = 0.0;
        }
    }
}

#[must_use = "an event step must transmit its complete packet before exposing its outcome"]
pub(super) struct PreparedStep {
    advance: Advance,
    cues: Vec<ResolvedCue>,
    dialogs: Vec<crate::state::DialogState>,
    payload: Vec<u8>,
    datagram_id: u16,
    scope: Option<u64>,
    completion: Option<(u32, u16, u16)>,
    replay_actions: Vec<SceneAction>,
    cancel_policy_update: Option<(EventSender, AgentEvent)>,
}

impl PreparedStep {
    pub(super) async fn send(
        self,
        map: &mut MapClient,
        server_last_seq: u16,
        dialog: &mut DialogSession,
        pending: &mut Vec<(u32, u16, u16)>,
    ) -> anyhow::Result<(Advance, Vec<ResolvedCue>, Vec<crate::state::DialogState>)> {
        if self
            .scope
            .is_some_and(|scope| dialog.active_submission_scope() != Some(scope))
        {
            anyhow::bail!("prepared event scope is no longer active");
        }
        if !self.payload.is_empty() {
            if let Err(error) = map
                .send_encrypted(&self.payload, self.datagram_id, server_last_seq)
                .await
            {
                if let Some(scope) = self.scope {
                    if let Some((_, AgentEvent::EventCancelPolicyChanged { cancel_armed, .. })) =
                        &self.cancel_policy_update
                    {
                        dialog.restore_cancel_policy_update(scope, *cancel_armed);
                    }
                    dialog.restore_prepared_output(
                        scope,
                        self.cues,
                        self.dialogs,
                        self.replay_actions,
                        self.completion.is_some(),
                    );
                }
                return Err(error);
            }
        }
        if let Some(identity) = self.completion {
            if let Some(scope) = self.scope {
                if dialog.commit_completion(scope) {
                    if let Some(index) = pending.iter().position(|&entry| entry == identity) {
                        pending.remove(index);
                    }
                }
            }
        }
        if let Some((events, update)) = self.cancel_policy_update {
            let _ = events.send(update);
        }
        Ok((self.advance, self.cues, self.dialogs))
    }
}

pub(super) fn server_ack_matches(
    dialog: &mut DialogSession,
    sub: &ffxi_proto::framing::SubPacket<'_>,
) -> bool {
    use ffxi_event::PendingTag;
    use ffxi_proto::{decode, map};
    match sub.opcode {
        map::s2c::REGISTRATION => decode::Registration::decode(sub.data).is_ok_and(|result| {
            if !matches!(dialog.pending_tag(), Some(PendingTag::Registration { .. }))
                || !dialog
                    .active_end()
                    .is_some_and(|(_, index, _)| u32::from(index) == result.act_index)
            {
                return false;
            }
            dialog.set_registration_result(result.result)
        }),
        map::s2c::REQSUBMAPNUM => decode::ReqSubMapNum::decode(sub.data).is_ok_and(|result| {
            if dialog.pending_tag() != Some(PendingTag::SubMapNum) {
                return false;
            }
            dialog.set_submap_num(result.map_num);
            true
        }),
        map::s2c::EVENTUCOFF => {
            if super::eventucoff_mode_of(sub.data)
                != Some(map::event_position_wire::EVENT_RECV_PENDING)
            {
                return false;
            }
            match dialog.pending_tag() {
                Some(PendingTag::Registration { .. }) => dialog.ack_registration_update(),
                Some(PendingTag::SendTag { .. } | PendingTag::SendXzy { .. }) => true,
                _ => false,
            }
        }
        _ => false,
    }
}

pub(super) fn finish_server_ack(
    error: Option<String>,
    scope: &mut crate::event_dialog::CutsceneScope,
    events: &EventSender,
) {
    let exit = if let Some(message) = error {
        let _ = events.send(AgentEvent::Error { message });
        crate::event_dialog::EventSessionExit::Cancelled
    } else {
        crate::event_dialog::EventSessionExit::ScriptEnded
    };
    scope.end(exit, events);
    let _ = events.send(AgentEvent::EventEnded);
}

/// Takes the actions of an event's start pass. Its server requests wait for the
/// periodic send.
pub(super) fn queue_initial(
    dialog: &mut DialogSession,
    identity: (u32, u16, u16),
    zone: u16,
    position: &Position,
    events: &EventSender,
) {
    let actions = dialog.drain_scene_actions(&DrivePermit(()));
    let requests = encode_scene_actions(actions, identity, zone, &mut 0, position, events, dialog);
    dialog.held_requests.hold(requests);
}

/// The drawn pose that the player keeps at the event end, on the floor under it. The reference
/// snaps the model to the ground in the last event frame and takes its position from the model,
/// so the first c2s POS carries the floor height
/// (docs/event-player-end-position-implement-b978-w36-20261223.json). With no floor in reach
/// the authored height stays.
fn settled_position(drawn: Position, ground: Option<&dyn EventGround>) -> Position {
    let Vec3 { x, y, z } = drawn.pos;
    // Event z is the session's y, and event height its z.
    let floor = ground.and_then(|ground| ground.ground(x, y, z));
    Position {
        pos: Vec3 {
            x,
            y,
            z: floor.unwrap_or(z),
        },
        ..drawn
    }
}

pub(super) fn prepare(
    dialog: &mut DialogSession,
    drive: Drive,
    zone: u16,
    pending: &[(u32, u16, u16)],
    sequence: &mut u16,
    position: &mut Position,
    events: &EventSender,
) -> Option<PreparedStep> {
    let (actor, index, event) = dialog.active_end()?;
    let scope = dialog.active_submission_scope()?;
    if dialog.completion_is_prepared() {
        return None;
    }
    let tick = match drive {
        Drive::Tick(seconds) => Some(seconds),
        _ => None,
    };
    let advance = dialog.step(drive, &DrivePermit(()));
    if matches!(advance, Advance::Ended { .. }) && !dialog.prepare_completion(scope) {
        return None;
    }
    dialog.trace_step(&advance);
    let cues = dialog.take_cues();
    let mut actions = dialog.drain_scene_actions(&DrivePermit(()));
    let tick = tick.filter(|_| !matches!(advance, Advance::Ended { .. }));
    dialog.walk_pacer.pace(&mut actions, tick);
    let settles =
        matches!(advance, Advance::Ended { error: None, .. }) && !dialog.returns_player_at_end();
    if let Advance::Ended {
        final_position: Some(final_position),
        ..
    } = &advance
    {
        if player_move(actions.last()) != Some(*final_position) {
            actions.push(SceneAction::PlayerPosition(*final_position));
        }
    }
    // A replay after a failed send has only the step's own actions to restore
    // the drawn pose from.
    if settles && !actions.iter().any(|a| player_move(Some(a)).is_some()) {
        actions.extend(
            dialog
                .drawn_self()
                .map(|drawn| SceneAction::PlayerPosition(event_position(drawn))),
        );
    }
    // The requests stay held across a failed send, so a replay must not make them again.
    let replay_actions = actions
        .iter()
        .filter(|action| {
            matches!(
                action,
                SceneAction::PlayerSnap(_)
                    | SceneAction::PlayerPosition(_)
                    | SceneAction::RankingView(_)
            )
        })
        .cloned()
        .collect();
    let requests = encode_scene_actions(
        actions,
        (actor, index, event),
        zone,
        &mut 0,
        position,
        events,
        dialog,
    );
    dialog.held_requests.hold(requests);
    let mut payload = Vec::new();
    // The end of the event cannot wait, and the server reads the payload in order.
    if matches!(advance, Advance::Ended { .. }) {
        dialog.held_requests.write(sequence, &mut payload);
    }
    if matches!(advance, Advance::Ended { .. }) {
        if let Some(drawn) = dialog.take_drawn_self().filter(|_| settles) {
            *position = settled_position(
                Position {
                    pos: drawn.pos,
                    heading: drawn.heading,
                    ..*position
                },
                dialog.event_ground_of(zone).as_deref(),
            );
            let _ = events.send(AgentEvent::PositionChanged { pos: *position });
            // vendor/server/src/map/packets/c2s/0x015_pos.cpp GP_CLI_COMMAND_POS::process
            // accepts this move in-event; it must precede EVENTEND.
            if let Some(packet) = build_subpacket_pos(
                *sequence,
                position.pos.x,
                position.pos.y,
                position.pos.z,
                position.heading,
                0,
                0,
            ) {
                payload.extend(packet);
                *sequence = sequence.wrapping_add(1);
            }
        }
    }
    if tick.is_some() {
        if let Some(packet) = chocobet_refresh_packet(dialog, *sequence, events) {
            payload.extend(packet);
            *sequence = sequence.wrapping_add(1);
        }
    }
    if matches!(advance, Advance::Ended { .. }) {
        // The server takes the EVENT state only while the event is open, so a
        // report queued by the step that ends it goes ahead of EVENT_END.
        for sub_area in dialog.take_sub_area_reports() {
            payload.extend(super::build_subpacket_submapchange(
                *sequence,
                ffxi_proto::map::submap::state::EVENT,
                sub_area,
            ));
            *sequence = sequence.wrapping_add(1);
        }
    }
    if let Advance::Ended { end_para, .. } = &advance {
        if pending.contains(&(actor, index, event)) {
            // vendor/server/src/map/map_networking.cpp MapNetworking::parse dispatches in payload order.
            payload.extend(super::build_subpacket_event_end(
                *sequence,
                actor,
                index,
                zone,
                event,
                *end_para,
                ffxi_proto::map::c2s::event_end_mode::END,
            ));
            *sequence = sequence.wrapping_add(1);
        }
    }
    let dialogs = dialog.take_published_dialogs();
    Some(PreparedStep {
        completion: matches!(advance, Advance::Ended { .. }).then_some((actor, index, event)),
        scope: Some(scope),
        cancel_policy_update: dialog.take_cancel_policy_update().map(|cancel_armed| {
            (
                events.clone(),
                AgentEvent::EventCancelPolicyChanged {
                    event_id: crate::event_dialog::agent_event_id(actor, event),
                    npc_id: actor,
                    act_index: index,
                    event_para: event,
                    cancel_armed,
                },
            )
        }),
        replay_actions,
        advance,
        cues,
        dialogs,
        payload,
        datagram_id: super::datagram_header_id(*sequence),
    })
}

/// Fold one in-event sub-packet into the dialog: WPOS2 confirms or rejects
/// a scripted position, EVENTUCOFF acknowledges or cancels, and the
/// CHAR_PC/CHAR_NPC placement is the source for MOVE hold lengths when a
/// scene walks its actors.
/// Returns true when the packet releases the control lock.
pub(super) fn receive(
    dialog: &mut DialogSession,
    cutscene: &mut crate::event_dialog::CutsceneScope,
    sub: &ffxi_proto::framing::SubPacket<'_>,
    player: u32,
    position: Position,
) -> bool {
    use crate::event_dialog::group_roster;
    use ffxi_proto::{decode, map};
    dialog.note_player_id(player);
    let mut control_released = false;
    match sub.opcode {
        map::s2c::LOGIN => {
            dialog.reset_cancel_enable();
            dialog.drop_event_motions();
            if let Ok(login) = decode::ServerLogin::decode(sub.data) {
                if let Some(game_time) = login.game_time {
                    dialog.sync_game_clock(ffxi_event::vm::ClientGameClock::synced(
                        game_time,
                        std::time::Instant::now(),
                    ));
                }
                if login.unique_no == player {
                    dialog.note_actor_table_position(player, login.act_index);
                }
                if let Some(songs) = login.music_num {
                    dialog.zone_songs_mut().enter_zone(&songs);
                }
            }
        }
        map::s2c::MUSIC => dialog.zone_songs_mut().take_packet(sub.data),
        map::s2c::WPOS2 => {
            if let Ok(movement) = decode::ForcedMove::decode(sub.data) {
                // A position from the server replaces the drawn one.
                if movement.unique_no == player && movement.mode.carries_position() {
                    dialog.take_drawn_self();
                }
                if movement.unique_no == player
                    && matches!(
                        movement.mode,
                        decode::PosMode::Event | decode::PosMode::Clear
                    )
                {
                    if movement.mode == decode::PosMode::Event {
                        let accepted = Position {
                            pos: Vec3 {
                                x: movement.x,
                                y: movement.y,
                                z: movement.z,
                            },
                            heading: movement.heading,
                            ..position
                        };
                        dialog.acknowledge_position(event_position(accepted));
                    } else {
                        dialog.reject_position();
                    }
                }
            }
        }
        map::s2c::CHAR_PC | map::s2c::CHAR_NPC => {
            if decode::PosHead::is_entity_despawn(sub.opcode, sub.data) && sub.data.len() >= 6 {
                let unique_no = u32::from_le_bytes(sub.data[..4].try_into().unwrap());
                let act_index = u16::from_le_bytes(sub.data[4..6].try_into().unwrap());
                dialog.note_actor_absence(unique_no, act_index);
                return false;
            }
            if let Ok(head) = decode::PosHead::decode(sub.data) {
                dialog.note_actor_table_position(head.unique_no, head.act_index);
                if head.send_flag & 1 != 0 {
                    let pose = event_position(Position {
                        pos: Vec3 {
                            x: head.x,
                            y: head.y,
                            z: head.z,
                        },
                        heading: head.dir,
                        ..Default::default()
                    });
                    dialog.note_entity_position(head.unique_no, pose);
                    if sub.opcode == map::s2c::CHAR_NPC {
                        cutscene.actors().server_position(head.unique_no, pose);
                        dialog.note_server_height_hold(head.unique_no, head.keeps_server_height());
                    }
                }
                // The 0x5B/0x66 gate's input: the entity Type byte this 0x0E's
                // SubKind dispatch writes (decode::LookData::retail_type).
                // research/XiEvents/OpCodes/0x005B.md
                if let Some(t) = decode::LookData::retail_type(sub.opcode, sub.data) {
                    dialog.note_entity_type(head.unique_no, head.act_index, t);
                }
            }
        }
        map::s2c::GROUP_TBL => {
            if let Ok(table) = decode::GroupTbl::decode(sub.data) {
                let entries: Vec<_> = table
                    .members
                    .iter()
                    .map(|entry| group_roster::GroupTableEntry {
                        identity: entry.unique_no,
                        table_position: entry.act_index,
                        party_no: entry.party_no,
                        zone: entry.zone_no,
                    })
                    .collect();
                dialog.note_group_table(sub.data[0], &entries);
            }
        }
        map::s2c::GROUP_LIST => {
            if let Ok((attrs, extra)) = decode::PartyAttrs::decode_group_list(sub.data) {
                dialog.note_group_list(group_roster::GroupListRecord {
                    kind: attrs.kind,
                    identity: attrs.unique_no,
                    table_position: attrs.act_index,
                    member_number: extra.member_number,
                    party_no: extra.party_no,
                });
                // The server leaves ZoneNo 0 for a member in the receiver's zone, so the
                // flag alone decides here.
                dialog.note_member_list_detail(
                    attrs.unique_no,
                    extra.name.as_deref(),
                    attrs.moghouse_flg != 0,
                );
            }
        }
        map::s2c::GROUP_ATTR => {
            if let Ok(attrs) = decode::PartyAttrs::decode_group_attr(sub.data) {
                dialog.note_member_attr_detail(
                    attrs.unique_no,
                    attrs.moghouse_flg != 0 && attrs.zone_no != 0,
                );
            }
        }
        ffxi_proto::linkshell_concierge::S2C_LIST => {
            if let Some(packet) = ffxi_proto::linkshell_concierge::ConciergePacket::decode(sub.data)
            {
                dialog.note_concierge_packet(&packet);
            }
        }
        map::s2c::EVENTUCOFF => match super::eventucoff_control(sub.data) {
            Some(control)
                if u32::from(control.case) == map::event_position_wire::EVENT_RECV_PENDING =>
            {
                dialog.acknowledge_event()
            }
            Some(control) if control.case == ffxi_event::SERVER_CANCEL_CASE => {
                if dialog.receive_server_cancel(control.key) {
                    cutscene.server_release();
                }
            }
            Some(control) if u32::from(control.case) == map::eventucoff_mode::CANCEL_INPUT => {
                dialog.acknowledge_text_server_wait();
            }
            Some(control) if u32::from(control.case) == map::eventucoff_mode::RELEASE => {
                control_released = dialog.release_cancel();
            }
            _ => {}
        },
        _ => {}
    }
    control_released
}

const WIRE_HEADING_UNITS: f32 = (u8::MAX as u16 + 1) as f32;

// The wire and the event VM use DIFFERENT vertical axes, so this pair is a
// y<->z swap, not an identity:
//   * the wire (and the session Position it carries) is FFXI's native
//     (x, y = ground, z = height) — y is the horizontal plane coordinate,
//     z the vertical. Proven at login: a char at wire (x, 109.08, 8.0) in
//     Upper Jeuno has y=109.08 on the ground plane and z=8.0 of height.
//   * the retail event VM (XiEvent) is (x, y = height, z = ground): CodeMOVE
//     (research/XiEvents/OpCodes/0x001F.md) walks EventPos[0]/EventPos[2]
//     (x, z) and snaps EventPos[1] (y) to the floor, and SET_EVENT_POS
//     (0x0037.md) VCalibrate-snaps EventPos[1] to the ground height.
// So wire z (height) is event y, and wire y (ground) is event z.
// Partial contract: docs/reference-citation-events-dialog-contracts.json.
pub(super) fn event_position(position: Position) -> EventPosition {
    EventPosition {
        x: (position.pos.x * EVENT_COORD_UNITS) as i32,
        y: (position.pos.z * EVENT_COORD_UNITS) as i32,
        z: (position.pos.y * EVENT_COORD_UNITS) as i32,
        heading: (f32::from(position.heading) * EVENT_HEADING_UNITS / WIRE_HEADING_UNITS) as i32,
    }
}

pub(crate) fn entity_coordinates(position: EventPosition) -> (Vec3, u8) {
    (
        Vec3 {
            x: position.x as f32 / EVENT_COORD_UNITS,
            y: position.z as f32 / EVENT_COORD_UNITS,
            z: position.y as f32 / EVENT_COORD_UNITS,
        },
        (position.heading as f32 / EVENT_HEADING_UNITS * WIRE_HEADING_UNITS) as i32 as u8,
    )
}

pub(super) fn session_position(position: EventPosition, previous: Position) -> Position {
    let (pos, heading) = entity_coordinates(position);
    Position {
        pos,
        heading,
        ..previous
    }
}

/// The pose a scripted move of the player gives.
fn player_move(action: Option<&SceneAction>) -> Option<EventPosition> {
    match action {
        Some(SceneAction::PlayerSnap(next) | SceneAction::PlayerPosition(next)) => Some(*next),
        _ => None,
    }
}

fn encode_scene_actions(
    actions: Vec<SceneAction>,
    identity: (u32, u16, u16),
    zone: u16,
    sequence: &mut u16,
    position: &Position,
    events: &EventSender,
    dialog: &mut DialogSession,
) -> Vec<Vec<u8>> {
    let mut requests = Vec::new();
    for action in actions {
        tracing::trace!(target: "event_trace", ?action, "event scene action");
        let encoded = match action {
            SceneAction::RequestActor(actor) => {
                let id = actor.server_id().unwrap_or(identity.0);
                dialog
                    .published_actor_table_position(id)
                    .map(|index| super::codec::build_subpacket_actor_request(*sequence, index))
            }
            SceneAction::PendingTag(tag) => {
                Some(encode_pending_tag(*sequence, identity, zone, &tag))
            }
            SceneAction::RecipeRequest(request) => {
                Some(super::build_subpacket_recipe(*sequence, &request))
            }
            SceneAction::TextReply(text) => Some(super::codec::build_subpacket_passwards(
                *sequence, identity.0, identity.1, &text,
            )),
            SceneAction::WorldPassRequest(request) => {
                Some(super::build_subpacket_world_pass(*sequence, &request))
            }
            SceneAction::RankingRequest(request) => {
                dialog.start_fish_ranking(&request);
                Some(super::codec::build_subpacket_fish_ranking_request(
                    *sequence,
                    super::codec::FishRankingPacket {
                        command: request.kind,
                        selector: request.selector,
                        argument: request.argument,
                        timestamp: 0,
                        size_total: 0,
                        offset: 0,
                        data_size: crate::fish_ranking::chunk_size(request.selector),
                    },
                ))
            }
            SceneAction::ChocobetWindow(window) => {
                let packet = window.map(|window| {
                    super::codec::build_subpacket_chocobo_race_req(
                        *sequence,
                        window.selector,
                        window.kind.request_kind(),
                    )
                });
                let now = Instant::now();
                dialog.chocobet_refresh = window
                    .filter(|window| window.kind == ffxi_event::ChocobetKind::Toteboard)
                    .map(|window| BoardRefresh::open(window.selector, betting_time(&window), now));
                let view = window.map(|window| {
                    chocobet_view(window, refresh_ends_unix_ms(dialog.chocobet_refresh, now))
                });
                let _ = events.send(AgentEvent::ChocobetWindow { window: view });
                packet
            }
            SceneAction::RankingView(view) => {
                let view = view.as_ref().map(|view| fish_ranking_view(view.clone()));
                let _ = events.send(AgentEvent::FishRankingView { view });
                None
            }
            // Every scripted move of the player changes only what is drawn. The
            // reference keeps the player's own position, and the c2s POS, where
            // the event began (docs/event-player-end-position-implement-b978-w36-20261223.json).
            SceneAction::PlayerSnap(next) | SceneAction::PlayerPosition(next) => {
                let drawn = session_position(next, *position);
                let before = dialog.drawn_self().unwrap_or(*position).pos;
                // A snap that only turns the player leaves a running walk alone.
                if matches!(action, SceneAction::PlayerSnap(_))
                    && (before.x, before.y) != (drawn.pos.x, drawn.pos.y)
                {
                    let _ = events.send(AgentEvent::CutsceneCue {
                        cue: CutsceneCue::SelfPlaced {
                            x: next.x,
                            z: next.z,
                        },
                    });
                }
                dialog.set_drawn_self(drawn);
                let _ = events.send(AgentEvent::SelfDrawnPositionChanged { pos: Some(drawn) });
                None
            }
            SceneAction::PositionUpdate {
                position: next,
                end_para,
            } => {
                let requested = Position {
                    heading: ffxi_event::heading_wire_byte(next.heading),
                    ..session_position(next, *position)
                };
                Some(build_subpacket_event_position(
                    *sequence, identity, zone, end_para, requested,
                ))
            }
        };
        if let Some(sub_packet) = encoded {
            requests.push(sub_packet);
            *sequence = sequence.wrapping_add(1);
        }
    }
    requests
}

/// The request an open odds board sends again when its refresh falls due.
fn chocobet_refresh_packet(
    dialog: &mut DialogSession,
    sequence: u16,
    events: &EventSender,
) -> Option<Vec<u8>> {
    let now = Instant::now();
    let selector = dialog.chocobet_refresh.as_mut()?.take_due(now)?;
    let _ = events.send(AgentEvent::ChocobetRefresh {
        refresh_ends_unix_ms: refresh_ends_unix_ms(dialog.chocobet_refresh, now),
    });
    Some(super::codec::build_subpacket_chocobo_race_req(
        sequence,
        selector,
        ffxi_event::ChocobetKind::Toteboard.request_kind(),
    ))
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

fn betting_time(window: &ffxi_event::ChocobetWindow) -> Duration {
    Duration::from_secs(u64::try_from(window.betting_seconds).unwrap_or(0))
}

fn refresh_ends_unix_ms(refresh: Option<BoardRefresh>, now: Instant) -> u64 {
    refresh
        .and_then(|refresh| refresh.remaining(now))
        .map_or(0, |left| unix_ms() + left.as_millis() as u64)
}

fn chocobet_view(
    window: ffxi_event::ChocobetWindow,
    refresh_ends_unix_ms: u64,
) -> kuluu_snapshot::ChocobetView {
    kuluu_snapshot::ChocobetView {
        kind: match window.kind {
            ffxi_event::ChocobetKind::Toteboard => kuluu_snapshot::ChocobetKind::Toteboard,
            ffxi_event::ChocobetKind::Racecard => kuluu_snapshot::ChocobetKind::Racecard,
        },
        betting_ends_unix_ms: unix_ms() + betting_time(&window).as_millis() as u64,
        refresh_ends_unix_ms,
        ..Default::default()
    }
}

fn fish_ranking_view(view: ffxi_event::RankingView) -> kuluu_snapshot::FishRankingView {
    let rows = view
        .rows
        .iter()
        .map(|entry| kuluu_snapshot::FishRankingRow {
            rank: u32::from(entry.contest_rank),
            fish_rank: entry.fish_rank,
            name: fish_ranking_name(entry),
            score: entry.score,
            main_job: entry.main_job,
            sub_job: entry.sub_job,
            main_level: entry.main_level,
            sub_level: entry.sub_level,
            race: entry.race,
            race_high: entry.padding,
            allegiance: entry.allegiance,
            submit_time: entry.submit_time,
        })
        .collect();
    kuluu_snapshot::FishRankingView {
        title: view.title,
        rows,
    }
}

fn fish_ranking_name(entry: &ffxi_event::RankingEntry) -> String {
    let end = entry
        .name
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(entry.name.len());
    // The reference draws no glyph for a control byte in a name.
    String::from_utf8_lossy(&entry.name[..end])
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string()
}

/// Encode native pending-request payloads for the prepared-action transport owner.
/// Wire history: vendor/server/src/map/packets/c2s/0x05b_eventend.cpp and 0x05c_eventendxzy.cpp.
fn encode_pending_tag(
    sequence: u16,
    identity: (u32, u16, u16),
    zone: u16,
    tag: &ffxi_event::PendingTag,
) -> Vec<u8> {
    use ffxi_event::PendingTag;
    let (unique_no, act_index, event_id) = identity;
    match tag {
        PendingTag::SendTag { end_para } | PendingTag::Registration { end_para } => {
            super::build_subpacket_event_end(
                sequence,
                unique_no,
                act_index,
                zone,
                event_id,
                *end_para,
                ffxi_proto::map::c2s::event_end_mode::UPDATE_PENDING,
            )
        }
        PendingTag::SendXzy {
            x,
            y,
            z,
            dir,
            end_para,
        } => super::build_subpacket_event_end_xzy(
            sequence,
            (unique_no, act_index, event_id),
            zone,
            *end_para,
            [*x, *y, *z],
            *dir,
        ),
        // 0xA6 case 0: the header-only 0x0EB sub-map request; the 0x10E s2c is
        // its answer (vendor/server/src/map/packets/c2s/0x0eb_reqsubmapnum.cpp).
        PendingTag::SubMapNum => super::build_subpacket_reqsubmapnum(sequence),
    }
}

#[cfg(test)]
mod tests {
    use super::contracts::NPC;
    use super::*;

    #[test]
    fn the_settled_height_is_the_floor_under_the_drawn_pose() {
        struct Floor;
        impl EventGround for Floor {
            fn ground(&self, x: f32, z: f32, _ref_y: f32) -> Option<f32> {
                (x == -215.0 && z == 95.0).then_some(0.18)
            }
        }
        let at = |x| Position {
            pos: Vec3 {
                x,
                y: 95.0,
                z: -0.43,
            },
            heading: 7,
            ..Position::default()
        };
        assert_eq!(settled_position(at(-215.0), Some(&Floor)).pos.z, 0.18);
        assert_eq!(settled_position(at(-215.0), Some(&Floor)).heading, 7);
        assert_eq!(settled_position(at(1.0), Some(&Floor)), at(1.0), "no floor");
        assert_eq!(settled_position(at(-215.0), None), at(-215.0), "no host");
    }

    fn walk_sample(x: i32) -> SceneAction {
        SceneAction::PlayerPosition(EventPosition {
            x,
            y: 0,
            z: 0,
            heading: 0,
        })
    }

    #[test]
    fn walk_samples_leave_once_per_period_and_keep_the_newest() {
        let mut pacer = WalkPacer::default();
        let mut sent = Vec::new();
        for x in 1..=9 {
            let mut actions = vec![walk_sample(x)];
            pacer.pace(&mut actions, Some(1.0 / 30.0));
            sent.extend(actions);
        }
        assert_eq!(sent, [walk_sample(3), walk_sample(6), walk_sample(9)]);
    }

    #[test]
    fn a_held_walk_sample_leaves_before_the_actions_of_an_input_step() {
        let mut pacer = WalkPacer::default();
        let mut actions = vec![walk_sample(1)];
        pacer.pace(&mut actions, Some(1.0 / 30.0));
        assert!(actions.is_empty());
        let tag = SceneAction::PendingTag(ffxi_event::PendingTag::SubMapNum);
        let mut actions = vec![tag.clone()];
        pacer.pace(&mut actions, None);
        assert_eq!(actions, [walk_sample(1), tag]);
        let mut actions = Vec::new();
        pacer.pace(&mut actions, Some(1.0));
        assert!(actions.is_empty());
    }

    /// The fixture heading, in event units; the value coincides with
    /// ffxi-event's motion band edge, which is unrelated.
    const HEADING_EVENT_UNITS_PINNED: i32 = 3072;

    /// Two tags made between two periodic sends leave in one datagram, in request order.
    #[test]
    fn held_requests_leave_together_in_order_with_the_numbers_of_the_send() {
        use ffxi_event::PendingTag;
        let tag =
            |end_para| encode_pending_tag(0, (NPC, 54, 221), 78, &PendingTag::SendTag { end_para });
        let mut held = HeldRequests::default();
        held.hold(vec![tag(1)]);
        held.hold(vec![tag(2)]);
        let mut sequence = 40;
        let mut payload = Vec::new();
        held.write(&mut sequence, &mut payload);
        let packets: Vec<_> = ffxi_proto::framing::walk_sub_packets(&payload)
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            packets.iter().map(|p| p.sequence).collect::<Vec<_>>(),
            [40, 41]
        );
        assert_eq!(sequence, 42);
        assert_eq!(
            packets
                .iter()
                .map(|p| u32::from_le_bytes(p.data[4..8].try_into().unwrap()))
                .collect::<Vec<_>>(),
            [1, 2]
        );
        assert!(!held.is_empty(), "a failed send keeps them");
        held.clear();
        assert!(held.is_empty());
    }

    #[test]
    fn event_coordinates_and_heading_roundtrip_through_session_axes() {
        // Event VM space (x, y = height, z = ground): the char sits at
        // height -2.558, ground -31.432. The session (wire) space is
        // (x, y = ground, z = height), so the conversion swaps y and z.
        let authored = EventPosition {
            x: 33_762,
            y: -2_558,  // height
            z: -31_432, // ground
            heading: HEADING_EVENT_UNITS_PINNED,
        };
        let converted = session_position(authored, Position::default());
        assert!((converted.pos.x - 33.762).abs() < 0.001);
        assert!(
            (converted.pos.y + 31.432).abs() < 0.001,
            "wire y is the ground"
        );
        assert!(
            (converted.pos.z + 2.558).abs() < 0.001,
            "wire z is the height"
        );
        assert_eq!(converted.heading, 192);
        assert_eq!(event_position(converted), authored);
    }

    #[test]
    fn position_update_packet_matches_lsb_eventendxzy_layout() {
        let position = Position {
            pos: Vec3 {
                x: 33.762,
                y: -31.432,
                z: -2.558,
            },
            heading: 192,
            ..Position::default()
        };
        let packet = build_subpacket_event_position(19, (NPC, 54, 221), 248, 7, position);
        assert_eq!(packet.len(), 32);
        assert_eq!(u16::from_le_bytes(packet[2..4].try_into().unwrap()), 19);
        for (offset, expected) in [
            (4, position.pos.x),
            (8, position.pos.z),
            (12, position.pos.y),
        ] {
            assert_eq!(
                f32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap()),
                expected
            );
        }
        assert_eq!(u32::from_le_bytes(packet[16..20].try_into().unwrap()), NPC);
        assert_eq!(u32::from_le_bytes(packet[20..24].try_into().unwrap()), 7);
        assert_eq!(u16::from_le_bytes(packet[24..26].try_into().unwrap()), 248);
        assert_eq!(u16::from_le_bytes(packet[26..28].try_into().unwrap()), 221);
        assert_eq!(u16::from_le_bytes(packet[28..30].try_into().unwrap()), 54);
        assert_eq!(
            packet[30],
            ffxi_proto::map::event_position_wire::UPDATE_PENDING as u8
        );
        assert_eq!(packet[31], 192);
    }

    fn receive_identity(
        session: &mut crate::event_dialog::DialogSession,
        unique_no: u32,
        act_index: u16,
        despawn: bool,
    ) {
        let mut data = vec![0; 40];
        data[..4].copy_from_slice(&unique_no.to_le_bytes());
        data[4..6].copy_from_slice(&act_index.to_le_bytes());
        data[6] = if despawn { 0x20 } else { 0 };
        receive(
            session,
            &mut Default::default(),
            &ffxi_proto::framing::SubPacket {
                opcode: ffxi_proto::map::s2c::CHAR_NPC,
                sequence: 0,
                data: &data,
            },
            7,
            Position::default(),
        );
    }

    /// Rules 1 and 5 of docs/remote-actor-grounding-observations.md: every positioned
    /// 0x00E latches Flags0 bit 15, and an event keeps the height of a latched actor.
    #[test]
    fn a_positioned_npc_update_latches_the_server_height_hold() {
        const ACTOR: u32 = 0x0100_0001;
        const POSITION: u8 = 1;
        const KEEP_HEIGHT: u32 = 0x8000;
        let mut session = crate::event_dialog::DialogSession::new(None, "test".into());
        let mut update = |opcode: u16, send_flag: u8, flags0: u32| {
            let mut data = vec![0; 40];
            data[..4].copy_from_slice(&ACTOR.to_le_bytes());
            data[4] = 1;
            data[6] = send_flag;
            data[20..24].copy_from_slice(&flags0.to_le_bytes());
            receive(
                &mut session,
                &mut Default::default(),
                &ffxi_proto::framing::SubPacket {
                    opcode,
                    sequence: 0,
                    data: &data,
                },
                7,
                Position::default(),
            );
            session.server_height_held(ACTOR)
        };
        let npc = ffxi_proto::map::s2c::CHAR_NPC;
        assert!(update(npc, POSITION, KEEP_HEIGHT));
        assert!(update(npc, 0, 0), "an update without a position keeps it");
        assert!(!update(npc, POSITION, 0), "the next position clears it");
        assert!(!update(npc, 0, KEEP_HEIGHT));
        let pc = ffxi_proto::map::s2c::CHAR_PC;
        assert!(
            !update(pc, POSITION, KEEP_HEIGHT),
            "only a 0x00E latches it"
        );
    }

    #[test]
    fn replacement_revokes_the_old_identity_at_the_same_table_position() {
        let mut session = crate::event_dialog::DialogSession::new(None, "test".into());
        let old = 0x0100_0001;
        let new = 0x0200_0001;
        receive_identity(&mut session, old, 1, false);
        receive_identity(&mut session, new, 1, false);
        assert_eq!(session.published_actor_table_position(old), None);
        assert_eq!(session.published_actor_table_position(new), Some(1));
    }

    #[test]
    fn map_session_recreation_drops_the_previous_identity_table() {
        let actor = 0x0100_0001;
        let mut first = crate::event_dialog::DialogSession::new(None, "test".into());
        receive_identity(&mut first, actor, 1, false);
        let second = crate::event_dialog::DialogSession::new(None, "test".into());
        assert_eq!(second.published_actor_table_position(actor), None);
    }

    fn receive_group(session: &mut crate::event_dialog::DialogSession, opcode: u16, data: &[u8]) {
        receive(
            session,
            &mut Default::default(),
            &ffxi_proto::framing::SubPacket {
                opcode,
                sequence: 0,
                data,
            },
            7,
            Position::default(),
        );
    }

    /// The dialog session keeps the s2c 0x048 records for the pick, and drops
    /// them on the next list header and at an event reset.
    #[test]
    fn concierge_packets_feed_the_records_a_pick_reads() {
        use ffxi_proto::linkshell_concierge::S2C_LIST;
        let mut records = vec![0; 124];
        records[..4].copy_from_slice(&[0xFF, 1, 0xFF, 0xFF]);
        records[36..40].copy_from_slice(&101u32.to_le_bytes());
        records[112..116].copy_from_slice(&0x0005_40C5u32.to_le_bytes());
        let mut header = vec![0; 124];
        header[..4].fill(0xFE);

        let mut session = crate::event_dialog::DialogSession::new(None, "test".into());
        let picked = |session: &crate::event_dialog::DialogSession| {
            session
                .concierge_entry(1)
                .map(|entry| (entry.group_id, entry.attributes))
        };
        receive_group(&mut session, S2C_LIST, &records);
        assert_eq!(picked(&session), Some((101, 0x0005_40C5)));
        assert!(session.concierge_entry(0).is_none());
        receive_group(&mut session, S2C_LIST, &header);
        assert_eq!(picked(&session), None);
        receive_group(&mut session, S2C_LIST, &records);
        session.clear();
        assert_eq!(picked(&session), None);
    }

    #[test]
    fn group_packets_feed_member_numbers_and_party_bits_to_the_roster() {
        let mate = 0x0001_0002;
        let mut session = crate::event_dialog::DialogSession::new(None, "test".into());
        let mut table = vec![0; 4 + 24];
        table[0] = 5;
        for (entry, (identity, act_index, flags)) in
            [(7u32, 1u16, 1u8), (mate, 2, 1)].iter().enumerate()
        {
            let at = 4 + entry * 12;
            table[at..at + 4].copy_from_slice(&identity.to_le_bytes());
            table[at + 4..at + 6].copy_from_slice(&act_index.to_le_bytes());
            table[at + 6] = *flags;
            table[at + 8..at + 10].copy_from_slice(&238u16.to_le_bytes());
        }
        receive_group(&mut session, ffxi_proto::map::s2c::GROUP_TBL, &table);
        let mut list = vec![0; 40];
        for (identity, member_number) in [(mate, 11u8), (7, 10)] {
            list[..4].copy_from_slice(&identity.to_le_bytes());
            list[16] = 1;
            list[20..22].copy_from_slice(&0x41u16.to_le_bytes());
            list[22] = member_number;
            receive_group(&mut session, ffxi_proto::map::s2c::GROUP_LIST, &list);
        }
        let group = session.group_roster();
        assert_eq!(group.local_identity, 7);
        assert_eq!(group.local_party_no, 1);
        let members: Vec<_> = group
            .members
            .iter()
            .map(|m| {
                (
                    m.identity,
                    m.table_position,
                    m.member_number,
                    m.party_no,
                    m.zone,
                )
            })
            .collect();
        assert_eq!(members, [(7, 0x41, 10, 1, 238), (mate, 0x41, 11, 1, 238)]);
    }

    #[test]
    fn despawn_revokes_the_current_full_identity() {
        let mut session = crate::event_dialog::DialogSession::new(None, "test".into());
        let actor = 0x0100_0001;
        receive_identity(&mut session, actor, 1, false);
        receive_identity(&mut session, actor, 1, true);
        assert_eq!(session.published_actor_table_position(actor), None);
    }

    #[test]
    fn a_fish_ranking_name_drops_control_bytes() {
        let mut entry = ffxi_event::RankingEntry::default();
        entry.name[..8].copy_from_slice(b"\x06\x0f\x01\x01Monk");
        assert_eq!(fish_ranking_name(&entry), "Monk");
    }
}

/// Whole wait units that the readiness tick of the contract fixture charges:
/// one [`EVENT_TICK_PERIOD`](super::EVENT_TICK_PERIOD) of 34 ms is 2.04
/// sixtieths, which counts as 2. A 0x1C wait in a program whose scheduler
/// already started is charged twice.
#[cfg(test)]
const READINESS_WAIT_UNITS: u32 = 2;

#[cfg(test)]
pub(crate) mod contracts;
#[cfg(test)]
mod string_input;
