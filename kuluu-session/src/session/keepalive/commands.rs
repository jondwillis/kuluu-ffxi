//! Agent commands for movement, the session, chat, actions, field activities and zones.

use super::*;

impl Keepalive<'_> {
    /// Position, targeting and client-side commands.
    pub(super) async fn movement_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::GroundCorrection {
                zone_id,
                self_id,
                x,
                y,
                z,
                settled,
                ..
            } => {
                if zone_id == self.ctx.current_zone_id
                    && self_id == self.self_char_id
                    && crate::state::apply_ground_height_correction(&mut self.ctx.self_pos, x, y, z)
                {
                    if let Some([to_x, to_y]) = settled {
                        (self.ctx.self_pos.pos.x, self.ctx.self_pos.pos.y) = (to_x, to_y);
                    }
                    let _ = self.event_tx.send(AgentEvent::PositionChanged {
                        pos: self.ctx.self_pos,
                    });
                }
            }
            // The event still owns the walk, so this moves its position and the
            // drawn player. The player's own position waits where the event began.
            AgentCommand::EventWalkResolved { x, y, z, blocked } => {
                if self.dialog_session.active_end().is_none() {
                    return Ok(Flow::Next);
                }
                let resolved = Position {
                    pos: Vec3 { x, y, z },
                    ..self.ctx.self_pos
                };
                let corrected = self
                    .dialog_session
                    .correct_player_walk(event_transport::event_position(resolved), blocked);
                if let Some(corrected) = corrected {
                    let (_, heading) = event_transport::entity_coordinates(corrected);
                    let drawn = Position {
                        heading,
                        ..resolved
                    };
                    self.dialog_session.set_drawn_self(drawn);
                    let _ = self
                        .event_tx
                        .send(AgentEvent::SelfDrawnPositionChanged { pos: Some(drawn) });
                }
            }
            AgentCommand::PublishFacing { zone_id, heading } => {
                self.published_facing = heading.map(|heading| (zone_id, heading));
            }
            AgentCommand::InjectInbound { hex } => match self.inbound_injection.queue_hex(&hex) {
                Ok(opcodes) => tracing::info!(
                    target: "inbound_injection",
                    ?opcodes,
                    "queued inbound subpackets"
                ),
                Err(message) => {
                    let _ = self.event_tx.send(AgentEvent::Error { message });
                }
            },
            AgentCommand::SetCursorTarget {
                zone_id,
                target_index,
            } => {
                self.cursor_target_index = face_target_after_selection(
                    self.cursor_target_index,
                    zone_id,
                    self.ctx.current_zone_id,
                    target_index,
                );
            }
            // The viewer stands at the drawn pose, and the player's own position waits
            // where the event began.
            AgentCommand::Move { x, y, heading, .. }
                if self.dialog_session.drawn_self().is_some() =>
            {
                if let Some(drawn) = self.dialog_session.turn_drawn_self(x, y, heading) {
                    let _ = self
                        .event_tx
                        .send(AgentEvent::SelfDrawnPositionChanged { pos: Some(drawn) });
                }
            }
            AgentCommand::Move { x, y, .. }
                if !self.zone_entry.admits(x, y, std::time::Instant::now()) => {}
            AgentCommand::Move { x, y, z, heading } => {
                // Kuluu interrupts spells on displacement and ignores turns in place.
                // Instant job ability, weapon skill and ranged locks survive movement.
                // Unverified lead: check which movements interrupt a cast in the pinned client.
                let moved = (x - self.ctx.self_pos.pos.x).abs() > f32::EPSILON
                    || (y - self.ctx.self_pos.pos.y).abs() > f32::EPSILON
                    || (z - self.ctx.self_pos.pos.z).abs() > f32::EPSILON;
                self.ctx.self_pos = Position {
                    pos: Vec3 { x, y, z },
                    heading,
                    ..self.ctx.self_pos
                };
                let _ = self.event_tx.send(AgentEvent::PositionChanged {
                    pos: self.ctx.self_pos,
                });
                if moved {
                    end_cast_on_move(&mut self.cast_in_flight, &self.event_tx);
                }
            }
            AgentCommand::StopMove => {}
            AgentCommand::SetFps { max } => {
                let _ = self.event_tx.send(AgentEvent::SetFps { max });
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Logout, disconnect and snapshot requests.
    pub(super) async fn session_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::Disconnect => {
                let _ = self.event_tx.send(AgentEvent::Disconnected {
                    reason: "agent requested disconnect".into(),
                });
                return Ok(Flow::Break);
            }
            AgentCommand::ReqLogout { kind } => {
                if rest_send_gate::logout_waits(kind)
                    && !self.admit_request(ffxi_proto::map::c2s::REQ_LOGOUT)
                {
                    return Ok(Flow::Next);
                }
                self.last_reqlogout_shutdown = matches!(
                    kind,
                    crate::state::ReqLogoutKind::ShutdownToggle
                        | crate::state::ReqLogoutKind::ShutdownOn
                        | crate::state::ReqLogoutKind::ShutdownOff
                );
                let (mode, kind_wire) = kind.wire_pair();
                let payload = build_subpacket_reqlogout(self.sub_seq, mode, kind_wire);
                tracing::info!(
                    ?kind,
                    mode,
                    kind_wire,
                    self.sub_seq,
                    "reqlogout send (0x0E7)"
                );
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "reqlogout send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("reqlogout send: {e}"),
                    });
                }
            }
            AgentCommand::Snapshot => {
                let stage = if self.pending_in_zone.is_some() {
                    Stage::Zoning
                } else {
                    Stage::InZone
                };
                let _ = self.event_tx.send(AgentEvent::Connected {
                    account_id: 0,
                    char_id: self.self_char_id,
                    character: self.character_name.clone(),
                    zone_id: self.ctx.current_zone_id,
                });
                let _ = self.event_tx.send(AgentEvent::StageChanged { stage });
                let _ = self.event_tx.send(AgentEvent::PositionChanged {
                    pos: self.ctx.self_pos,
                });
                let _ = self.event_tx.send(AgentEvent::Diagnostics {
                    diagnostics: Diagnostics {
                        stage: Some(stage),
                        blowfish_status: Some(BlowfishStatus::Accepted),
                        sync_in: Some(self.server_last_seq),
                        sync_out: Some(datagram_header_id(self.sub_seq)),
                        last_server_packet_age_ms: Some(self.receive.elapsed().as_millis() as u64),
                        cert_sha256: None,
                        map_server_addr: Some(self.map.server_addr().to_string()),
                    },
                });
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Chat, tells and custom menu replies.
    pub(super) async fn chat_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        let cmd = match cmd {
            AgentCommand::CustomMenuRespond { title, option } => custom_menu_answer(title, option),
            cmd => cmd,
        };
        match cmd {
            AgentCommand::Chat { kind, text } => {
                if is_logout_start(&text)
                    && in_event(&self.dialog_session, &self.ctx.pending_event_end)
                {
                    let _ = self.event_tx.send(AgentEvent::ChatLine {
                        line: ChatLine {
                            spans: Vec::new(),
                            channel: ChatChannel::System,
                            sender: "<client>".into(),
                            text: LOGOUT_REFUSED_IN_EVENT.into(),
                            server_ts: 0,
                            relation: None,
                            result: None,
                            battle: None,
                        },
                    });
                    return Ok(Flow::Continue);
                }
                report_chat_truncation(&text, &self.event_tx);
                self.held_packets.push(HeldPacket::Chat { kind, text });
            }
            AgentCommand::Tell { to, text } => {
                report_chat_truncation(&text, &self.event_tx);
                let payload = build_subpacket_tell(self.sub_seq, &to, &text);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "tell send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("tell send: {e}"),
                    });
                }
            }
            AgentCommand::GmTellAnswer {
                sender,
                title,
                outcome,
            } => {
                let text = gm_tell_reply(&self.character_name, &title, &outcome);
                tracing::info!(self.sub_seq, to = %sender, reply = %text, "GM tell reply send (0x0B6)");
                let payload = build_subpacket_tell(self.sub_seq, &sender, &text);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "GM tell reply send failed");
                }
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Sends the sub-area reports the event still holds. The server takes the
    /// EVENT state only while the event is open, so this goes before EVENT_END.
    pub(super) async fn send_event_sub_area_reports(&mut self) {
        for sub_area in self.dialog_session.take_sub_area_reports() {
            self.send_sub_area_report(ffxi_proto::map::submap::state::EVENT, sub_area)
                .await;
        }
    }

    pub(super) async fn send_sub_area_report(&mut self, state: u16, sub_area: u16) {
        let payload = build_subpacket_submapchange(self.sub_seq, state, sub_area);
        self.sub_seq = self.sub_seq.wrapping_add(1);
        if let Err(e) = self
            .map
            .send_encrypted(
                &payload,
                datagram_header_id(self.sub_seq),
                self.server_last_seq,
            )
            .await
        {
            tracing::warn!(error = %e, "submapchange send failed");
        }
    }

    /// The typed command asks the same ruling first; this one covers a /jump
    /// that arrives over the command channel.
    fn jump_admitted(&self) -> bool {
        use crate::jump_ruling::{jump_ruling, JumpRuling, JumpState};
        let ruling = jump_ruling(JumpState {
            status: self.ctx.self_server_status,
            in_event: in_event(&self.dialog_session, &self.ctx.pending_event_end),
            charmed: self.ctx.self_charmed,
            costume: self.ctx.self_costume,
            ..Default::default()
        });
        if let JumpRuling::Refuse(reason) = ruling {
            let _ = self.event_tx.send(AgentEvent::Error {
                message: format!("jump not sent: {reason:?}"),
            });
        }
        ruling == JumpRuling::Start
    }

    /// Sends one /jump or /sitchair sub-packet and advances the sequence.
    async fn send_chair_or_jump(&mut self, cmd: &AgentCommand) {
        let (payload, what) = match *cmd {
            AgentCommand::Jump => {
                if !self.jump_admitted() {
                    return;
                }
                // The reference starts the own hop at the command, not at the answer
                // (docs/jump-hop-start-static-read-implement-084c-w825-20261227.json).
                let _ = self.event_tx.send(AgentEvent::EntityJumped {
                    actor_id: self.self_char_id,
                });
                let now = std::time::Instant::now();
                if !self.rest_send_gate.admit(ffxi_proto::map::c2s::JUMP, now) {
                    return;
                }
                let act_index = self.ctx.self_act_index.unwrap_or(0);
                let payload = build_subpacket_jump(self.sub_seq, self.self_char_id, act_index);
                (payload, "jump")
            }
            AgentCommand::SitChair { mode, chair } => (
                build_subpacket_sitchair(self.sub_seq, mode, chair),
                "sitchair",
            ),
            _ => return,
        };
        self.sub_seq = self.sub_seq.wrapping_add(1);
        if let Err(e) = self
            .map
            .send_encrypted(
                &payload,
                datagram_header_id(self.sub_seq),
                self.server_last_seq,
            )
            .await
        {
            tracing::warn!(error = %e, "{what} send failed");
            let _ = self.event_tx.send(AgentEvent::Error {
                message: format!("{what} send: {e}"),
            });
        }
    }

    fn note_action_sent(
        &mut self,
        target_id: u32,
        target_index: u16,
        kind: &crate::state::ActionKind,
    ) {
        log_action_sent(target_id, target_index, kind);
        self.cursor_target_index = face_target_after_action(
            self.cursor_target_index,
            kind,
            target_index,
            self.ctx.self_act_index,
        );
        if matches!(kind, crate::state::ActionKind::Talk) {
            let _ = self.event_tx.send(AgentEvent::TalkSent { target_id });
        }
    }

    /// Battle actions, emotes and dice.
    pub(super) async fn action_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::Action {
                target_id,
                target_index,
                kind,
            } => {
                if matches!(kind, crate::state::ActionKind::Talk) {
                    self.ctx.shop_session.last_talk_target = target_id;
                }
                // Server contract: LSB spawns no Mog House exit NPC.
                // Keep actions on Kuluu’s synthetic door off the wire.
                if target_id == crate::local_menu::MH_DOOR_ENTITY_ID {
                    if matches!(kind, crate::state::ActionKind::Talk)
                        && self.dialog_session.active_end().is_none()
                        && !self.mog_exit_pending()
                    {
                        if let Some(myroom) = self.ctx.mog.myroom {
                            let dialog = self.local_menu.open_mh_exit(
                                &myroom,
                                self.ctx.mog.mh_2f_unlocked,
                                crate::local_menu::MogHouseOccupancy::from_guest(
                                    self.ctx.mog.mh_guest,
                                ),
                            );
                            let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
                        }
                    }
                    return Ok(Flow::Continue);
                }
                if matches!(kind, crate::state::ActionKind::Talk) {
                    self.dialog_session.request_interaction();
                }
                // Unverified lead: check whether the pinned client uses the spell DAT for cast timing.
                let dat_cast_ms = match &kind {
                    crate::state::ActionKind::CastMagic { spell_id, .. } => self
                        .spell_table
                        .as_ref()
                        .and_then(|t| t.lookup(*spell_id as u16))
                        .map(|s| s.cast_time_ms)
                        .filter(|ms| *ms > 0),
                    _ => None,
                };
                // Only actions that take a lock can conflict with the previous action.
                if kind.action_lock_ms(dat_cast_ms).is_some() {
                    if let Some(c) = &self.cast_in_flight {
                        if std::time::Instant::now() < c.lock_until {
                            // Reference observations during casting:
                            // Cure IV followed by Cure III gave no line at 1.8 s and a refusal at 2.4 s.
                            // See docs/interaction-residuals-survey-67d9-p17-20261205.json G2.
                            // Divine Seal gave an immediate refusal.
                            // See docs/interaction-pairs-paired-observations-survey-67d9-p12-20261205.json T4.
                            // The exact cutoff for silent refusals remains unverified.
                            let casting = c.bar.is_some();
                            let text = match &kind {
                                crate::state::ActionKind::CastMagic { .. }
                                    if casting && silent_window(c) =>
                                {
                                    return Ok(Flow::Continue);
                                }
                                crate::state::ActionKind::CastMagic { .. } => {
                                    "Unable to cast spells at this time."
                                }
                                crate::state::ActionKind::JobAbility { .. } if casting => {
                                    "Unable to use job ability."
                                }
                                _ => "You must wait longer to perform that action.",
                            };
                            let _ = self.event_tx.send(AgentEvent::ChatLine {
                                line: ChatLine {
                                    spans: Vec::new(),
                                    channel: ChatChannel::System,
                                    sender: "<client>".into(),
                                    text: text.into(),
                                    server_ts: 0,
                                    relation: None,
                                    result: None,
                                    battle: None,
                                },
                            });
                            return Ok(Flow::Continue);
                        }
                    }
                }
                // Outgoing throttling does not publish Next. Received counters and local reset defaults retain separate provenance.
                if let crate::state::ActionKind::CastMagic { spell_id, .. } = &kind {
                    self.ctx
                        .spell_recasts
                        .settle_outgoing(self.cast_in_flight.is_some());
                    if self
                        .ctx
                        .spell_recasts
                        .blocks_send(*spell_id as u16, std::time::Instant::now())
                        .is_some()
                    {
                        let _ = self.event_tx.send(AgentEvent::ChatLine {
                            line: ChatLine {
                                spans: Vec::new(),
                                channel: ChatChannel::System,
                                sender: "<client>".into(),
                                text: "Unable to cast spells at this time.".into(),
                                server_ts: 0,
                                relation: None,
                                result: None,
                                battle: None,
                            },
                        });
                        return Ok(Flow::Continue);
                    }
                }
                let payload = match build_subpacket_action(
                    self.sub_seq,
                    target_id,
                    target_index,
                    &kind,
                    in_event(&self.dialog_session, &self.ctx.pending_event_end),
                ) {
                    Ok(payload) => payload,
                    Err(reason) => {
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: format!("action not sent: {reason}"),
                        });
                        return Ok(Flow::Continue);
                    }
                };
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "action send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("action send: {e}"),
                    });
                } else {
                    self.note_action_sent(target_id, target_index, &kind);
                    if matches!(
                        kind,
                        crate::state::ActionKind::RaiseMenu { .. }
                            | crate::state::ActionKind::TractorMenu { .. }
                    ) {
                        // Server contract: LSB consumes the offer in c2s 0x01A without a 0x0F9 reset.
                        // Unverified lead: check whether the pinned client closes the submenu immediately.
                        let _ = self
                            .event_tx
                            .send(AgentEvent::DeathMenuUpdated { offer: None });
                    }
                    let now = std::time::Instant::now();
                    // Preserve the legacy outbound throttle without publishing it as a received counter.
                    if let crate::state::ActionKind::CastMagic { spell_id, .. } = &kind {
                        if let Some(milliseconds) =
                            ffxi_vocab::cast_time::spell_recast_time_ms(*spell_id as u16)
                        {
                            self.ctx
                                .spell_recasts
                                .outgoing(*spell_id as u16, milliseconds, now);
                        }
                    }
                    // The re-issue gate is optimistic (it guards our own
                    // send), but the bar it carries only starts when the
                    // server echoes MagicStart — see start_self_cast_bar.
                    if let Some(lock_ms) = kind.action_lock_ms(dat_cast_ms) {
                        self.cast_in_flight = Some(CastInFlight {
                            lock_until: now + std::time::Duration::from_millis(u64::from(lock_ms)),
                            bar: kind.cast_bar(dat_cast_ms).map(|(name, total_ms)| CastBar {
                                name,
                                total_ms,
                                record_ms: kind.record_cast_ms(dat_cast_ms).unwrap_or(total_ms),
                                started_at: None,
                            }),
                            server_finished: false,
                        });
                    }
                }
            }
            AgentCommand::Emote {
                emote_id,
                mode,
                param,
                target_id,
                target_index,
            } => {
                // Server contract: LSB silently drops motions that fail validation
                // (0x05d_motion.cpp validate and bell note range).
                // Reject them locally so the caller gets a reason.
                let in_event = in_event(&self.dialog_session, &self.ctx.pending_event_end);
                if let Some(reason) = emote_send_block_reason(emote_id, mode, param, in_event) {
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("emote not sent: {reason}"),
                    });
                    return Ok(Flow::Continue);
                }
                if !self.admit_request(ffxi_proto::map::c2s::MOTION) {
                    return Ok(Flow::Continue);
                }
                let payload = build_emote(
                    self.sub_seq,
                    target_id
                        .filter(|id| *id != self.self_char_id)
                        .zip(target_index),
                    emote_id,
                    mode,
                    param,
                );
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "emote send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("emote send: {e}"),
                    });
                }
            }
            AgentCommand::RequestMapMarkers => {
                let payload = build_subpacket_map_markers_req(self.sub_seq);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "map marker request failed");
                }
            }
            AgentCommand::RequestEmoteList => {
                if !self.admit_request(ffxi_proto::map::c2s::EMOTE_LIST) {
                    return Ok(Flow::Next);
                }
                let payload = build_subpacket_emote_list_req(self.sub_seq);
                self.send_or_report(&payload, "emote_list send").await;
            }
            AgentCommand::Volunteer { text } => {
                report_chat_truncation(&text, &self.event_tx);
                let payload = build_subpacket_volunteer(self.sub_seq, &text);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "volunteer send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("volunteer send: {e}"),
                    });
                }
            }
            AgentCommand::Jump | AgentCommand::SitChair { .. } => {
                self.send_chair_or_jump(&cmd).await;
            }
            AgentCommand::RollDice { number } => {
                let payload = build_subpacket_dice(self.sub_seq, number);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "dice request send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("dice send: {e}"),
                    });
                }
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Widescan, fishing and home point requests, and reactor goal commands,
    /// which the reactor consumes before they reach the session.
    pub(super) async fn field_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::WidescanRequest => {
                let packet_id = widescan_open_packet(self.ctx.widescan_listing);
                if !self.admit_request(packet_id) {
                    return Ok(Flow::Next);
                }
                let payload = if packet_id == ffxi_proto::map::c2s::TRACKING_END {
                    build_subpacket_tracking_end(self.sub_seq)
                } else {
                    build_subpacket_tracking_list(self.sub_seq)
                };
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "widescan list request send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("widescan request send: {e}"),
                    });
                }
            }
            AgentCommand::WidescanTrack { act_index } => {
                if !self.admit_request(ffxi_proto::map::c2s::TRACKING_START) {
                    return Ok(Flow::Next);
                }
                let _ = self.event_tx.send(AgentEvent::WidescanTrackRequested);
                let payload = build_subpacket_tracking_start(self.sub_seq, act_index);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "widescan track send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("widescan track send: {e}"),
                    });
                }
            }
            AgentCommand::RequestMapGroup => {
                let payload = build_subpacket_map_group(self.sub_seq, self.ctx.current_zone_id);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    // The Map keeps its loaded members, so this needs no chat line.
                    tracing::warn!(error = %e, "map member position request send failed");
                }
            }
            AgentCommand::WidescanEnd => {
                if !self.admit_request(ffxi_proto::map::c2s::TRACKING_END) {
                    return Ok(Flow::Next);
                }
                let payload = build_subpacket_tracking_end(self.sub_seq);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "widescan end send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("widescan end send: {e}"),
                    });
                }
                // Server contract: c2s 0x0F6 gets no 0x0F5 Lose reply.
                // Clear tracking locally so the compass and map markers do not freeze at the last position.
                // Unverified lead: check when the pinned client clears those markers.
                let _ = self.event_tx.send(AgentEvent::WidescanTrackStopped);
            }
            AgentCommand::FishingRequest { mode, para, para2 } => {
                self.held_packets
                    .push(HeldPacket::Fishing { mode, para, para2 });
            }
            // The reactor's fishing machine consumes Fish/FishingInput and emits
            // Action{Fish} + FishingRequest; they never reach the session directly.
            AgentCommand::Fish | AgentCommand::FishingInput { .. } => {}
            AgentCommand::ReturnToHomePoint => {
                let kind = crate::state::ActionKind::HomepointMenu { status_id: 0 };
                let act_index = self.ctx.self_act_index.unwrap_or(0);
                let payload = match build_subpacket_action(
                    self.sub_seq,
                    self.self_char_id,
                    act_index,
                    &kind,
                    in_event(&self.dialog_session, &self.ctx.pending_event_end),
                ) {
                    Ok(payload) => payload,
                    Err(reason) => {
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: format!("homepoint_return not sent: {reason}"),
                        });
                        return Ok(Flow::Continue);
                    }
                };
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "homepoint_return send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("homepoint_return send: {e}"),
                    });
                } else {
                    log_action_sent(self.self_char_id, act_index, &kind);
                }
            }
            AgentCommand::Follow { .. }
            | AgentCommand::Engage { .. }
            | AgentCommand::BattleStatusApplied { .. }
            | AgentCommand::SetTargetLock { .. }
            | AgentCommand::PathTo { .. }
            | AgentCommand::Cancel
            | AgentCommand::Entities { .. }
            | AgentCommand::BankWhenFull { .. } => {
                let _ = self.event_tx.send(AgentEvent::Error {
                    message: "reactor goal command reached session loop \
                          (reactor middleware not wired)"
                        .into(),
                });
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Zone changes, the Mog House, job changes, viewer reports and GUI-only
    /// debug commands.
    pub(super) async fn zone_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            // Lot and pass are fire-and-forget: the server answers with
            // 0x0D3, and silently ignores a repeat on a slot this
            // character already acted on
            // (vendor/server/src/map/packets/c2s/0x041_trophy_entry.cpp).
            // Fire-and-forget: the server has nothing to answer with,
            // it just saves PChar->loc.boundary
            // (vendor/server/src/map/packets/c2s/0x0f2_submapchange.cpp).
            AgentCommand::ReportSubArea { sub_area } => {
                self.send_sub_area_report(ffxi_proto::map::submap::state::GENERAL, sub_area)
                    .await;
            }
            // The renderer's finish report for a 0x2C SCHEDULOR routine:
            // releases the event VM's pending hold on it so the 0x53
            // past it advances on the next tick. No server traffic.
            // research/XiEvents/OpCodes/0x002C.md
            AgentCommand::CutsceneMotionDone { actor, key } => {
                self.dialog_session.motion_done(actor, key);
            }
            AgentCommand::AdditionalEffectReached { actor_id } => {
                self.ctx.chain_lines.stage_reached(actor_id, &self.event_tx);
            }
            AgentCommand::ZoneArrivalReady => {
                self.zone_in_hold.arrival_ready = true;
            }
            AgentCommand::ZoneInPlacementRelease => {
                self.zone_in_hold.placement_released = true;
            }
            AgentCommand::DebugDrive { .. }
            | AgentCommand::DebugHeights
            | AgentCommand::Screenshot { .. }
            | AgentCommand::ParticleCensus { .. }
            | AgentCommand::SelectTarget { .. }
            | AgentCommand::MotionTrace { .. }
            | AgentCommand::EventTrace { .. } => {
                // GUI-only debug driving: consumed by the native input
                // path via DebugControlHandle (the agent-socket decoder),
                // never the network session. No-op here (headless/mcp).
            }
            AgentCommand::RequestZoneChange { line_id } => {
                // An event can walk the player across a zone line.
                // The server ignores the request until the event ends.
                if in_event(&self.dialog_session, &self.ctx.pending_event_end) {
                    tracing::debug!(line_id, "zone change request dropped during an event");
                    return Ok(Flow::Continue);
                }
                let Some(act_index) = self.ctx.self_act_index else {
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: "RequestZoneChange before self ActIndex \
                              known (no CHAR_PC for self yet)"
                            .into(),
                    });
                    return Ok(Flow::Continue);
                };
                tracing::info!(
                    line_id,
                    pos = format!(
                        "({:.2},{:.2},{:.2})",
                        self.ctx.self_pos.pos.x, self.ctx.self_pos.pos.y, self.ctx.self_pos.pos.z,
                    ),
                    "sending 0x05E MAPRECT",
                );
                let payload = build_subpacket_maprect(
                    self.sub_seq,
                    line_id,
                    self.ctx.self_pos.pos.x,
                    self.ctx.self_pos.pos.y,
                    self.ctx.self_pos.pos.z,
                    act_index,
                );
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "MAPRECT send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("MAPRECT send: {e}"),
                    });
                } else {
                    self.pending_maprect = Some((std::time::Instant::now(), line_id));
                }
            }
            AgentCommand::MogHouseExit { kind } => {
                self.send_mog_house_exit(kind).await;
            }
            AgentCommand::ChangeJob { main_job, sub_job } => {
                // Server contract: LSB silently drops invalid job changes.
                // Wait for the 0x01B/0x061/0x0DF burst before updating job state.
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
            AgentCommand::MarkKeyItemsSeen { table_index, ids } => {
                tracing::debug!(table_index, "key-item mark-seen queued");
                self.pending_key_items_seen.enqueue(table_index, ids);
            }
            AgentCommand::OpenMogMenuRow { row } => {
                if self.dialog_session.active_end().is_none() && !self.local_menu.active() {
                    self.ctx
                        .mog
                        .open_mog_menu(&mut self.local_menu, self.ctx.current_zone_id);
                    match self.local_menu.take_root_row(row) {
                        Some(advance) => self.apply_local_menu(advance).await,
                        None => self.local_menu.clear(),
                    }
                }
            }
            AgentCommand::OpenMogMenu => {
                if self.dialog_session.active_end().is_none() {
                    // Soft warning only: MISC_MOGMENU zones (nomad moogles)
                    // are legal and the client cannot see that zone flag.
                    if self.ctx.mog.myroom.is_none() && !self.ctx.mog.mog_zone_flag {
                        let _ = self.event_tx.send(AgentEvent::ChatLine {
                            line: ChatLine::client_diagnostic(
                                "Mog Menu opened outside a Mog House — the \
                                   server silently drops job changes unless \
                                   this zone allows the Mog Menu.",
                            ),
                        });
                    }
                    let dialog = self
                        .ctx
                        .mog
                        .open_mog_menu(&mut self.local_menu, self.ctx.current_zone_id);
                    let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
                }
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }
}

/// Whether a second spell request is still dropped without a line: the armed cast has not reached
/// the spell record's cast time since the server started it.
fn silent_window(c: &super::super::CastInFlight) -> bool {
    c.bar.as_ref().is_some_and(|bar| match bar.started_at {
        Some(started) => {
            started.elapsed() < std::time::Duration::from_millis(u64::from(bar.record_ms))
        }
        None => true,
    })
}

/// What opening Wide Scan sends: a new list request, or the end of a list that the server has
/// started and not ended.
fn widescan_open_packet(listing: bool) -> u16 {
    if listing {
        ffxi_proto::map::c2s::TRACKING_END
    } else {
        ffxi_proto::map::c2s::TRACKING_LIST
    }
}

#[cfg(test)]
mod widescan_tests {
    use super::*;
    use ffxi_proto::map::c2s;

    #[test]
    fn opening_wide_scan_ends_an_unfinished_list_first() {
        assert_eq!(widescan_open_packet(false), c2s::TRACKING_LIST);
        assert_eq!(widescan_open_packet(true), c2s::TRACKING_END);
    }
}
