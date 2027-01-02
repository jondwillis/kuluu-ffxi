//! Agent commands for settings, social lists, status, equipment, inventory and the delivery box.

use super::*;
use crate::session::linkshell_level::{
    build_subpacket_linkshell_message_level, next_linkshell_level_ask,
};
use crate::session::party_loot::{
    build_subpacket_alliance_quartermaster, build_subpacket_group_lottery,
    build_subpacket_group_quartermaster,
};

/// The System level in the config word: a 2-bit value at bits 11 and 12.
const CHAT_SYSTEM_LEVEL_SHIFT: u32 = 11;
const CHAT_SYSTEM_LEVEL_MASK: u32 = 3 << CHAT_SYSTEM_LEVEL_SHIFT;

impl Keepalive<'_> {
    /// Configuration flags, chat filters and search comments.
    pub(super) async fn settings_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::SetConfigFlag { flag, change } => {
                let raise = change.raises(flag, self.config_flags);
                let payload = build_subpacket_config_flags(self.sub_seq, flag.bits(), raise);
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
                    tracing::warn!(error = %e, ?flag, raise, "config flag send failed");
                }
            }
            AgentCommand::SetChatFilters { low, high, system } => {
                let config = (self.config_flags & !CHAT_SYSTEM_LEVEL_MASK)
                    | (u32::from(system.min(3)) << CHAT_SYSTEM_LEVEL_SHIFT);
                let payload = build_subpacket_chat_filters(self.sub_seq, config, low, high);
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
                    tracing::warn!(error = %e, low, high, "chat filter send failed");
                } else {
                    // The reference filters from the words it just set; the
                    // server's echo is not awaited.
                    self.config_flags = config;
                    let _ = self
                        .event_tx
                        .send(AgentEvent::ConfigWordReceived { word: config });
                    let _ = self
                        .event_tx
                        .send(AgentEvent::ChatFilterWordsReceived { words: [low, high] });
                }
            }
            AgentCommand::SetSearchCommentLine { line, text } => {
                if let Some(slot) = self.search_comment.get_mut(usize::from(line)) {
                    *slot = text
                        .chars()
                        .filter(char::is_ascii)
                        .take(codec::SEARCH_COMMENT_LINE_LEN)
                        .collect();
                    let _ = self.event_tx.send(AgentEvent::SearchCommentUpdated {
                        lines: self.search_comment.clone(),
                    });
                }
            }
            AgentCommand::RequestServerMessage => {
                // A reply still in flight must not meet the new request.
                self.server_message = crate::server_message::ServerMessageFetch::default();
                let payload = build_subpacket_server_message_request(self.sub_seq, 0, 0);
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
                    tracing::warn!(error = %e, "server message request send failed");
                }
            }
            AgentCommand::RegisterSearchComment { genre, subtype } => {
                let origin = ffxi_proto::map::search_comment::Origin::Slash { genre, subtype };
                let comment = (self.search_comment.clone(), origin.comment_type());
                let empty = comment.0.iter().all(String::is_empty);
                if empty || self.search_comment_sent.as_ref() != Some(&comment) {
                    let payload = build_subpacket_search_comment(
                        self.sub_seq,
                        &self.search_comment,
                        self.login,
                        search_record_now(),
                        origin,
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
                        tracing::warn!(error = %e, "search comment send failed");
                    } else {
                        self.search_comment_sent = Some(comment);
                        let _ = self.event_tx.send(AgentEvent::SearchCommentUpdated {
                            lines: self.search_comment.clone(),
                        });
                    }
                }
            }
            AgentCommand::SubmitSearchComment { origin, lines } => {
                let lines = lines.map(|line| {
                    line.chars()
                        .filter(char::is_ascii)
                        .take(codec::SEARCH_COMMENT_LINE_LEN)
                        .collect::<String>()
                });
                let payload = build_subpacket_search_comment(
                    self.sub_seq,
                    &lines,
                    self.login,
                    search_record_now(),
                    origin,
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
                    tracing::warn!(error = %e, ?origin, "search comment send failed");
                } else {
                    self.search_comment = lines.clone();
                    self.search_comment_sent = Some((lines.clone(), origin.comment_type()));
                    let _ = self
                        .event_tx
                        .send(AgentEvent::SearchCommentUpdated { lines });
                }
            }
            AgentCommand::SetJobMasteryDisplay { shown } => {
                self.ctx.job_mastery.set(self.self_char_id, shown);
                let payload = build_subpacket_job_mastery_display(self.sub_seq, shown);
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
                    tracing::warn!(error = %e, shown, "job mastery display send failed");
                }
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// The packet of a party or alliance command, or `None` for a name the
    /// client does not know. The wire layouts and the silent unknown-name case
    /// follow the reference capture (kuluu-next-5te).
    fn party_payload(&self, command: &AgentCommand) -> Option<Vec<u8>> {
        match command {
            AgentCommand::PartyInvite { name } => {
                match party_invite_present(name, &self.ctx.name_cache, &self.ctx.kind_cache) {
                    Some((id, index)) => {
                        Some(build_subpacket_group_invite(self.sub_seq, id, index))
                    }
                    None => {
                        self.search_party_invitee(name);
                        None
                    }
                }
            }
            AgentCommand::AllianceInvite { name } => {
                match party_invite_target(name, &self.ctx.name_cache, Some(self.self_char_id)) {
                    Some(id) => Some(build_subpacket_group_invite_kind(
                        self.sub_seq,
                        id,
                        PARTY_KIND_ALLIANCE,
                    )),
                    None => {
                        tracing::info!(%name, "alliance invite: name not known; nothing sent");
                        None
                    }
                }
            }
            AgentCommand::PartyRequest { name } | AgentCommand::PartyRequestRemove { name } => {
                let build = match command {
                    AgentCommand::PartyRequestRemove { .. } => build_subpacket_party_request_remove,
                    _ => build_subpacket_party_request,
                };
                let target =
                    party_invite_target(name, &self.ctx.name_cache, Some(self.self_char_id));
                match target {
                    Some(id) => {
                        let index = self
                            .ctx
                            .target_cache
                            .iter()
                            .find_map(|(index, known)| (*known == id).then_some(*index))
                            .unwrap_or(0);
                        Some(build(self.sub_seq, id, index))
                    }
                    None => {
                        tracing::info!(%name, "party request: name not known; nothing sent");
                        None
                    }
                }
            }
            AgentCommand::PartyRespond { accept } => {
                Some(build_subpacket_group_response(self.sub_seq, *accept))
            }
            AgentCommand::PartyLeave => Some(build_subpacket_group_leave(self.sub_seq)),
            AgentCommand::PartyKick { name } => {
                Some(build_subpacket_group_kick(self.sub_seq, name))
            }
            AgentCommand::PartyLeader { name } => {
                Some(build_subpacket_group_leader(self.sub_seq, name))
            }
            AgentCommand::PartyQuartermaster { name } => {
                Some(build_subpacket_group_quartermaster(self.sub_seq, name))
            }
            AgentCommand::AllianceQuartermaster { name } => {
                Some(build_subpacket_alliance_quartermaster(self.sub_seq, name))
            }
            AgentCommand::AllianceLeader { name } => {
                Some(build_subpacket_alliance_leader(self.sub_seq, name))
            }
            AgentCommand::AllianceKick { name } => {
                Some(build_subpacket_alliance_kick(self.sub_seq, name))
            }
            AgentCommand::AllianceLeave => Some(build_subpacket_alliance_leave(self.sub_seq)),
            AgentCommand::AllianceBreakup => Some(build_subpacket_alliance_breakup(self.sub_seq)),
            AgentCommand::PartyLevelSync { name, on } => {
                Some(build_subpacket_group_level_sync(self.sub_seq, name, *on))
            }
            AgentCommand::PartyMemberList => Some(build_subpacket_group_checkid(self.sub_seq)),
            AgentCommand::PartyPollPropose { text, audience } => {
                Some(build_subpacket_poll_propose(self.sub_seq, *audience, text))
            }
            AgentCommand::PartyPollVote { choice, proposer } => {
                let name = self.poll_proposer(proposer.as_deref());
                Some(build_subpacket_poll_vote(self.sub_seq, *choice, &name))
            }
            _ => Some(build_subpacket_group_breakup(self.sub_seq)),
        }
    }

    /// The player a `/vote` names: the typed one, or the last proposer.
    fn poll_proposer(&self, typed: Option<&str>) -> String {
        match typed {
            Some(name) => party_search_name(name),
            None => self.ctx.party_poll.proposer().to_owned(),
        }
    }

    /// Whether a poll command may leave; every other party command may. A `/vote`
    /// before the blacklist arrives, or for a player on it, starts the interval and is
    /// refused, as in the reference.
    fn admit_poll_command(&mut self, command: &AgentCommand) -> bool {
        use ffxi_proto::map::c2s;
        match command {
            AgentCommand::PartyPollPropose { .. } => self.admit_request(c2s::POLL_PROPOSE),
            AgentCommand::PartyPollVote { proposer, .. } => {
                if !self.admit_request(c2s::POLL_VOTE) {
                    return false;
                }
                let admitted = self
                    .ctx
                    .blacklisted
                    .admits_vote(&self.poll_proposer(proposer.as_deref()));
                if !admitted {
                    self.show_refusal(c2s::POLL_VOTE);
                }
                admitted
            }
            _ => true,
        }
    }

    /// Asks the search server for an invitee who is not in the zone, as the
    /// reference does for `/pcmd add`. No exact match invites nobody and
    /// prints nothing.
    fn search_party_invitee(&self, name: &str) {
        let wanted = party_search_name(name);
        let request = ffxi_proto::search::PlayerSearchRequest::Name(wanted.clone());
        if !request.fits_frame() {
            tracing::warn!(name = %wanted, "party invite: name too long to search");
            return;
        }
        let endpoint = self.search_endpoint.clone();
        let found = self.invitee_found_tx.clone();
        tokio::spawn(async move {
            match crate::search_client::player_search(&endpoint, request).await {
                Ok(page) => {
                    if let Some(id) = party_invite_search_match(&wanted, &page.players) {
                        let _ = found.send(id);
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %format!("{e:#}"), "party invite search failed");
                }
            }
        });
    }

    /// Invites the character the search server named. It is outside the zone,
    /// so the request carries no entity index.
    pub(super) async fn on_invitee_found(&mut self, id: u32) -> Result<Flow> {
        let payload = build_subpacket_group_invite(self.sub_seq, id, 0);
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
            tracing::warn!(error = %e, "party invite send failed");
            let _ = self.event_tx.send(AgentEvent::Error {
                message: format!("party invite send: {e}"),
            });
        }
        Ok(Flow::Next)
    }

    /// Party, linkshell and player search requests.
    pub(super) async fn social_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            command @ (AgentCommand::PartyInvite { .. }
            | AgentCommand::AllianceInvite { .. }
            | AgentCommand::PartyRequest { .. }
            | AgentCommand::PartyRespond { .. }
            | AgentCommand::PartyLeave
            | AgentCommand::PartyBreakup
            | AgentCommand::PartyKick { .. }
            | AgentCommand::PartyLeader { .. }
            | AgentCommand::PartyQuartermaster { .. }
            | AgentCommand::AllianceQuartermaster { .. }
            | AgentCommand::PartyRequestRemove { .. }
            | AgentCommand::PartyLevelSync { .. }
            | AgentCommand::AllianceLeader { .. }
            | AgentCommand::AllianceKick { .. }
            | AgentCommand::AllianceLeave
            | AgentCommand::AllianceBreakup
            | AgentCommand::PartyMemberList
            | AgentCommand::PartyPollPropose { .. }
            | AgentCommand::PartyPollVote { .. }) => {
                if !self.admit_poll_command(&command) {
                    return Ok(Flow::Next);
                }
                let payload = self.party_payload(&command);
                if let Some(payload) = payload {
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
                        tracing::warn!(error = %e, "party command send failed");
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: format!("party command send: {e}"),
                        });
                    } else if let AgentCommand::PartyRequest { name } = &command {
                        let _ = self.event_tx.send(AgentEvent::ChatLine {
                            line: party_request_line(name),
                        });
                    } else if matches!(command, AgentCommand::PartyRespond { .. }) {
                        let _ = self.event_tx.send(AgentEvent::PartyInvitation {
                            from: None,
                            alliance: false,
                        });
                    } else if matches!(command, AgentCommand::PartyMemberList) {
                        let _ = self.event_tx.send(AgentEvent::PartyMemberListRequested);
                    }
                }
            }
            AgentCommand::PartyLottery => {
                for name in self.ctx.party_loot.quartermasters(self.self_char_id) {
                    let payload = build_subpacket_group_lottery(self.sub_seq, &name);
                    self.send_or_report(&payload, "party lottery").await;
                }
            }
            AgentCommand::LinkshellMessageLevel { index, level } => {
                self.send_linkshell_level(index, level).await;
            }
            command @ (AgentCommand::LinkshellName { .. }
            | AgentCommand::LinkshellEquip { .. }
            | AgentCommand::LinkshellUnequip { .. }
            | AgentCommand::Translate { .. }
            | AgentCommand::LinkshellCreatePearl { .. }
            | AgentCommand::LinkshellMessage { .. }
            | AgentCommand::LinkshellSetMessage { .. }
            | AgentCommand::LinkshellSetRank { .. }
            | AgentCommand::LinkshellKick { .. }) => {
                self.send_linkshell_requests(&command).await;
            }
            AgentCommand::LinkshellRoster { shell_id, request } => {
                // The search server answers on its own connection; the
                // map session only announces the pending query.
                let _ = self
                    .event_tx
                    .send(AgentEvent::LinkshellRosterRequested { shell_id, request });
                spawn_linkshell_roster(
                    &self.event_tx,
                    self.search_endpoint.clone(),
                    shell_id,
                    request,
                );
            }
            AgentCommand::AssistModeration { action, name } => {
                let header = build_subpacket_header(
                    ffxi_proto::assist_channel::C2S_MODERATE,
                    (ffxi_proto::assist_channel::SUBPACKET_LEN / 4) as u16,
                    self.sub_seq,
                );
                let payload = ffxi_proto::assist_channel::encode_subpacket(header, action, &name);
                tracing::info!(kind = action.kind(), name, "assist moderation send (0x0B7)");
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
                    tracing::warn!(error = %e, "assist moderation send failed");
                }
            }
            AgentCommand::BlacklistEdit {
                op,
                name,
                account_id,
            } => {
                let _ = self.event_tx.send(AgentEvent::BlacklistRequested { op });
                let payload = build_subpacket_blacklist_edit(self.sub_seq, account_id, &name, op);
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
                    tracing::warn!(error = %e, "blacklist edit send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("blacklist edit send: {e}"),
                    });
                }
            }
            AgentCommand::PartyRequestDelete { id } => {
                let _ = self.event_tx.send(AgentEvent::PartyRequestsRemoved { id });
                let _ = self.event_tx.send(AgentEvent::ChatLine {
                    line: crate::session::battle_text::party_request_removed_line(id.is_none()),
                });
            }
            AgentCommand::SetPartyLanguages { mask, words } => {
                let payload = crate::session::codec::build_subpacket_party_languages(
                    self.sub_seq,
                    self.config_flags,
                    words,
                    mask,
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
                    tracing::warn!(error = %e, mask, "party language send failed");
                }
            }
            AgentCommand::PartySeekerSearch { revision, zones } => {
                let scope = kuluu_snapshot::PlayerSearchScope::Region;
                let _ = self
                    .event_tx
                    .send(AgentEvent::PlayerSearchRequested { revision, scope });
                let request = ffxi_proto::search::PlayerSearchRequest::Seekers(zones);
                if request.fits_frame() {
                    self.spawn_search_request(revision, scope, request);
                } else {
                    tracing::warn!("seeker search: more zones than the observed frame holds");
                    let _ = self
                        .event_tx
                        .send(AgentEvent::PlayerSearchUnavailable { revision, scope });
                }
            }
            AgentCommand::PartyRequestSearch { revision, names } => {
                let scope = kuluu_snapshot::PlayerSearchScope::World;
                let _ = self
                    .event_tx
                    .send(AgentEvent::PlayerSearchRequested { revision, scope });
                self.spawn_search_request(
                    revision,
                    scope,
                    ffxi_proto::search::PlayerSearchRequest::RequestList(names),
                );
            }
            AgentCommand::PlayerComment { revision, id } => {
                self.spawn_player_comment(revision, id);
            }
            AgentCommand::PlayerSearchEmptyList { revision, scope } => {
                for event in empty_player_search(revision, scope) {
                    let _ = self.event_tx.send(event);
                }
            }
            AgentCommand::PlayerSearchIds { revision, ids } => {
                self.spawn_id_list(revision, ids);
            }
            AgentCommand::MuteListSearch { revision } => {
                let scope = kuluu_snapshot::PlayerSearchScope::World;
                let _ = self
                    .event_tx
                    .send(AgentEvent::PlayerSearchRequested { revision, scope });
                self.spawn_search_request(
                    revision,
                    scope,
                    ffxi_proto::search::PlayerSearchRequest::MuteList,
                );
            }
            AgentCommand::PlayerSearch {
                revision,
                scope,
                job,
                levels,
                zones,
                name,
                name_word,
            } => {
                let _ = self
                    .event_tx
                    .send(AgentEvent::PlayerSearchRequested { revision, scope });
                self.spawn_player_search(
                    revision,
                    scope,
                    ffxi_proto::search::PlayerSearchFilter {
                        job,
                        levels,
                        name: name_word,
                    },
                    zones,
                    name,
                );
            }
            AgentCommand::PlayerCriterionSearch {
                revision,
                criterion,
            } => {
                let scope = kuluu_snapshot::PlayerSearchScope::CurrentArea;
                let _ = self
                    .event_tx
                    .send(AgentEvent::PlayerSearchRequested { revision, scope });
                let zone = self.ctx.current_zone_id;
                match ffxi_proto::search::PlayerSearchRequest::criterion(zone, criterion) {
                    Some(request) => self.spawn_search_request(revision, scope, request),
                    None => {
                        tracing::warn!(
                            zone,
                            ?criterion,
                            "criterion search: no observed condition encoding"
                        );
                        let _ = self
                            .event_tx
                            .send(AgentEvent::PlayerSearchUnavailable { revision, scope });
                    }
                }
            }
            AgentCommand::PlayerRefinedSearch {
                revision,
                scope,
                conditions,
            } => self.spawn_refined_search(revision, scope, *conditions),
            AgentCommand::PlayerMonstrositySearch {
                revision,
                scope,
                zones,
            } => self.spawn_monstrosity_search(revision, scope, zones),
            AgentCommand::SetUnityChat { active } => {
                let payload = build_subpacket_unity_chat_setting(self.sub_seq, active);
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
                    tracing::warn!(error = %e, active, "unity chat setting send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("unity chat setting send: {e}"),
                    });
                }
            }
            AgentCommand::LinkRequestCancel { target_id } => {
                let payload = build_subpacket_link_request_cancel(self.sub_seq, target_id);
                self.send_or_report(&payload, "link request cancel send")
                    .await;
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// The requests that a window sends as it opens.
    async fn window_request(&mut self, cmd: AgentCommand) {
        use ffxi_proto::map::c2s;
        let now = std::time::Instant::now();
        match cmd {
            AgentCommand::RequestAbilityList => {
                let Some(own) = self.ctx.self_act_index else {
                    return;
                };
                if self.rest_send_gate.admit(c2s::ABILITY_LIST_REQUEST, now) {
                    let payload =
                        ability_list::build_subpacket_ability_list_request(self.sub_seq, own);
                    self.send_or_report(&payload, "ability list request").await;
                }
            }
            AgentCommand::RequestUnityRankings => {
                for kind in self.ctx.unity_requests.take_rankings(now) {
                    let payload = unity_requests::build_subpacket_unity_request(
                        c2s::UNITY_RANKING_REQUEST,
                        self.sub_seq,
                        kind,
                    );
                    self.send_or_report(&payload, "Unity ranking request").await;
                }
            }
            AgentCommand::RequestRoeTotals if self.ctx.unity_requests.take_records(now) => {
                let payload = unity_requests::build_subpacket_unity_request(
                    c2s::ROE_TOTALS_REQUEST,
                    self.sub_seq,
                    0,
                );
                self.send_or_report(&payload, "Records of Eminence request")
                    .await;
            }
            AgentCommand::ReportSupportOpened => {
                let count = help_desk::next_support_opening(self.ctx.support_openings);
                self.ctx.support_openings = count;
                let payload = help_desk::build_subpacket_support_opened(self.sub_seq, count);
                self.send_or_report(&payload, "Help Desk request").await;
            }
            _ => {}
        }
    }

    /// The requests of the Help Desk's support pages.
    async fn support_request(&mut self, cmd: AgentCommand) {
        match cmd {
            AgentCommand::ReportSupport {
                report_type,
                data_set,
                visited,
                page_keys,
                input,
            } => {
                let call = help_desk::next_support_call(self.ctx.support_calls);
                self.ctx.support_calls = call;
                let report = help_desk::SupportReport {
                    report_type,
                    data_set,
                    visited: &visited,
                    page_keys: &page_keys,
                    input: &input,
                };
                for payload in help_desk::build_subpackets_support_report(
                    self.sub_seq,
                    call,
                    &report,
                    self.ctx.self_pos.pos,
                    self.last_keepalive_pos,
                ) {
                    self.send_or_report(&payload, "Help Desk report").await;
                }
                if report_type != ffxi_proto::map::support_report::VISIT {
                    self.print_call_queued();
                }
            }
            AgentCommand::DeleteGmAnswer => {
                let payload = help_desk::build_subpacket_gm_answer_delete(self.sub_seq);
                self.send_or_report(&payload, "GM answer delete").await;
            }
            AgentCommand::RequestRescue => {
                let payload = help_desk::build_subpacket_rescue(self.sub_seq);
                self.send_or_report(&payload, "rescue request").await;
            }
            _ => {}
        }
    }

    /// "Your call has been placed in the queue.", system message 20.
    fn print_call_queued(&mut self) {
        let message = decode::SystemMessage {
            para: 0,
            para2: 0,
            message_id: help_desk::CALL_QUEUED_MESSAGE,
        };
        let lines = self
            .ctx
            .sysmes_resolver
            .system_message(&message, &self.character_name)
            .unwrap_or_else(|| vec![build_system_message_line(message)]);
        for line in lines {
            let _ = self.event_tx.send(AgentEvent::ChatLine { line });
        }
    }

    async fn send_linkshell_level(
        &mut self,
        index: u8,
        level: Option<crate::state::LinkshellPostLevel>,
    ) {
        if level.is_none() {
            self.ctx.linkshell_level_asks = next_linkshell_level_ask(self.ctx.linkshell_level_asks);
        }
        let payload = build_subpacket_linkshell_message_level(
            self.sub_seq,
            index,
            level,
            self.ctx.linkshell_level_asks,
        );
        self.send_or_report(&payload, "linkshell message level")
            .await;
    }

    /// Sends a linkshell command. A refused c2s 0x0C4 shows only for the naming window; the
    /// reference loses a wear or take-off request without a sign.
    async fn send_linkshell_requests(&mut self, command: &AgentCommand) {
        use ffxi_proto::map::c2s::LINKSHELL_ITEM;
        let payloads = linkshell_requests(command, self.sub_seq);
        let names = matches!(command, AgentCommand::LinkshellName { .. });
        let gated = names
            || matches!(
                command,
                AgentCommand::LinkshellEquip { .. } | AgentCommand::LinkshellUnequip { .. }
            );
        if gated && !payloads.is_empty() && !self.admit_request(LINKSHELL_ITEM) {
            if names {
                self.show_refusal(LINKSHELL_ITEM);
            }
            return;
        }
        for payload in payloads {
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
                tracing::warn!(%error, "linkshell request send failed");
            }
        }
    }

    /// Sends one subpacket built with the current sequence number. A failure
    /// is logged and shown to the player, with `what` as its name.
    pub(super) async fn send_or_report(&mut self, payload: &[u8], what: &str) {
        self.sub_seq = self.sub_seq.wrapping_add(1);
        if let Err(e) = self
            .map
            .send_encrypted(
                payload,
                datagram_header_id(self.sub_seq),
                self.server_last_seq,
            )
            .await
        {
            tracing::warn!(error = %e, "{what} failed");
            let _ = self.event_tx.send(AgentEvent::Error {
                message: format!("{what}: {e}"),
            });
        }
    }

    /// Status, objective, currency and resting requests.
    pub(super) async fn status_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::CancelBuff { icon } => {
                let payload = build_subpacket_buffcancel(self.sub_seq, icon);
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
                    tracing::warn!(error = %e, "buffcancel send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("buff cancel send: {e}"),
                    });
                }
            }
            AgentCommand::CheckTarget {
                target_id,
                target_index,
                kind,
            } => {
                if kind == crate::state::CheckKind::Check {
                    let _ = self.event_tx.send(AgentEvent::CheckCleared);
                }
                let payload = build_subpacket_equip_inspect(
                    self.sub_seq,
                    target_id,
                    target_index,
                    kind.as_u8(),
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
                    tracing::warn!(error = %e, "equip_inspect send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("check send: {e}"),
                    });
                }
            }
            AgentCommand::RemoveObjective { id } => {
                let payload = build_subpacket_remove_objective(self.sub_seq, id);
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
                    tracing::warn!(%error, id, "objective removal send failed");
                }
            }
            AgentCommand::SetObjective { id } | AgentCommand::ClaimObjective { id } => {
                let opcode = if matches!(cmd, AgentCommand::SetObjective { .. }) {
                    ffxi_proto::map::c2s::ROE_START
                } else {
                    ffxi_proto::map::c2s::ROE_CLAIM
                };
                let payload = build_subpacket_roe_request(opcode, self.sub_seq, id);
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
                    tracing::warn!(%error, id, "objective request send failed");
                }
            }
            AgentCommand::RequestConquest => {
                let payload = build_subpacket_conquest(self.sub_seq);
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
                    Ok(()) => {
                        self.ctx.conquest_awaiting = true;
                        tracing::info!(sub_seq = self.sub_seq, "sent 0x05A conquest request");
                    }
                    Err(error) => tracing::warn!(%error, "conquest request send failed"),
                }
            }
            AgentCommand::RequestCurrencies { page } => {
                let payload = build_subpacket_currencies(self.sub_seq, page);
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
                    tracing::warn!(error = %e, page, "currencies request send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("currencies request send: {e}"),
                    });
                }
            }
            AgentCommand::ItemSearch { name } => {
                let payload = build_subpacket_item_search(self.sub_seq, &name);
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
                    tracing::warn!(error = %e, "item search send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("item search send: {e}"),
                    });
                }
            }
            AgentCommand::Heal { mode } => {
                if !rest_send_gate::camp_admitted_at(self.ctx.self_server_status) {
                    tracing::debug!(
                        ?mode,
                        status = self.ctx.self_server_status,
                        "heal request refused at this status"
                    );
                    return Ok(Flow::Next);
                }
                if !self
                    .rest_send_gate
                    .admit(codec::CAMP, std::time::Instant::now())
                {
                    tracing::debug!(?mode, "heal request refused: sent under 1 s ago");
                    return Ok(Flow::Next);
                }
                let payload = build_subpacket_camp(self.sub_seq, mode);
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
                    tracing::warn!(error = %e, mode = ?mode, "camp send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("heal send: {e}"),
                    });
                } else {
                    self.is_healing = match mode {
                        HealMode::On => true,
                        HealMode::Off => false,
                        HealMode::Toggle => !self.is_healing,
                    };
                    tracing::info!(?mode, self.is_healing, "camp send (0x0E8)");
                }
            }
            AgentCommand::Sit { mode } => {
                if !rest_send_gate::sit_admitted_at(self.ctx.self_server_status) {
                    tracing::debug!(
                        ?mode,
                        status = self.ctx.self_server_status,
                        "sit request refused at this status"
                    );
                    return Ok(Flow::Next);
                }
                if !self
                    .rest_send_gate
                    .admit(codec::SIT, std::time::Instant::now())
                {
                    tracing::debug!(?mode, "sit request refused: sent under 1 s ago");
                    return Ok(Flow::Next);
                }
                let payload = build_subpacket_sit(self.sub_seq, mode);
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
                    tracing::warn!(error = %e, mode = ?mode, "sit send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("sit send: {e}"),
                    });
                }
            }
            AgentCommand::RequestCharacterStatus { equipment_opened } => {
                let now = std::time::Instant::now();
                if equipment_opened
                    && self
                        .rest_send_gate
                        .admit(ffxi_proto::map::c2s::CLISTATUS, now)
                {
                    let payload =
                        build_subpacket_clistatus_for(self.sub_seq, CLISTATUS_EQUIPMENT_OPENED);
                    self.send_or_report(&payload, "equipment status request")
                        .await;
                }
                self.status_query.arm(now);
            }
            AgentCommand::RequestAlterEgoPoints => {
                let payload = build_subpacket_alter_ego_points_request(self.sub_seq);
                self.send_or_report(&payload, "alter ego points request")
                    .await;
            }
            AgentCommand::RequestAbilityList
            | AgentCommand::RequestUnityRankings
            | AgentCommand::RequestRoeTotals
            | AgentCommand::ReportSupportOpened => self.window_request(cmd).await,
            AgentCommand::ReportSupport { .. }
            | AgentCommand::DeleteGmAnswer
            | AgentCommand::RequestRescue => self.support_request(cmd).await,
            AgentCommand::RequestCelestite => {
                let payload = build_subpacket_celestite_request(self.sub_seq);
                self.send_or_report(&payload, "Celestite request").await;
            }
            AgentCommand::RegisterCelestite { kind, slots } => {
                let payload = build_subpacket_celestite_register(self.sub_seq, kind, slots);
                self.send_or_report(&payload, "Celestite registration")
                    .await;
            }
            AgentCommand::SpendAlterEgoPoint { category } => {
                let payload = build_subpacket_alter_ego_spend(self.sub_seq, category);
                self.send_or_report(&payload, "alter ego point spend").await;
            }
            AgentCommand::SpendMerit { merit_id, raise } => {
                let payload = build_subpacket_merit_spend(self.sub_seq, merit_id, raise);
                self.send_or_report(&payload, "merit spend").await;
            }
            AgentCommand::RequestJobPoints => {
                let payload = build_subpacket_job_points_request(self.sub_seq);
                self.send_or_report(&payload, "job point request").await;
            }
            AgentCommand::SpendJobPoint { id } => {
                let payload = build_subpacket_job_point_spend(self.sub_seq, id);
                self.send_or_report(&payload, "job point spend").await;
            }
            AgentCommand::SetMeritMode { limit } => {
                let payload = build_subpacket_merit_mode(self.sub_seq, limit);
                self.send_or_report(&payload, "merit mode switch").await;
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Equipment, style lock and job set edits.
    pub(super) async fn equipment_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::StyleLockSet { items, from_menu } => {
                if !self.admit_request(ffxi_proto::map::c2s::LOCK_STYLE) {
                    return Ok(Flow::Next);
                }
                let payload = build_subpacket_style_lock(
                    self.sub_seq,
                    ffxi_proto::map::style_lock::SET,
                    from_menu,
                    &items,
                );
                self.sub_seq = self.sub_seq.wrapping_add(1);
                self.send_or_report(&payload, "style lock set").await;
            }
            AgentCommand::StyleLock { mode } => {
                if !self.admit_request(ffxi_proto::map::c2s::LOCK_STYLE) {
                    return Ok(Flow::Next);
                }
                let payload = build_subpacket_style_lock(self.sub_seq, mode.as_u8(), false, &[]);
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
                    tracing::warn!(error = %e, mode = ?mode, "style lock send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("style lock send: {e}"),
                    });
                } else {
                    tracing::info!(self.sub_seq, mode = ?mode, byte = mode.as_u8(), "sent 0x053 LOCK_STYLE");
                }
            }
            AgentCommand::Equip {
                container,
                container_index,
                equip_slot,
            } => {
                let payload =
                    build_subpacket_equip_set(self.sub_seq, container_index, equip_slot, container);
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
                    tracing::warn!(error = %e, "equip_set send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("equip_set send: {e}"),
                    });
                }
            }
            AgentCommand::EquipSet { entries } => {
                let payload = build_subpacket_equipset(self.sub_seq, &entries);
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
                    tracing::warn!(error = %e, "equipset send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("equipset send: {e}"),
                    });
                } else {
                    tracing::info!(
                        self.sub_seq,
                        count = entries.len(),
                        "sent 0x051 EQUIPSET_SET"
                    );
                }
            }
            AgentCommand::CheckEquipSetPiece {
                equip_slot,
                piece,
                pieces,
            } => {
                let payload =
                    build_subpacket_equipset_check(self.sub_seq, equip_slot, piece, &pieces);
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
                    tracing::warn!(error = %e, "equipset check send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("equipset check send: {e}"),
                    });
                }
            }
            AgentCommand::EditAutomatonSet {
                slot,
                value,
                previous,
                sub,
                opaque_prefix,
            } => {
                if let Some(edit) = ffxi_proto::automaton::SetEditRequest::new(
                    sub,
                    opaque_prefix,
                    usize::from(slot),
                    previous,
                    value,
                ) {
                    let payload = build_subpacket_automaton_edit(self.sub_seq, &edit);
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
                        tracing::warn!(error = %e, "automaton set edit failed");
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: format!("automaton set edit: {e}"),
                        });
                    }
                }
            }
            AgentCommand::RemoveAllAutomatonAttachments {
                attachments,
                sub,
                opaque_prefix,
            } => {
                if let Some(edit) = ffxi_proto::automaton::SetEditRequest::remove_all(
                    sub,
                    opaque_prefix,
                    attachments,
                ) {
                    let payload = build_subpacket_automaton_edit(self.sub_seq, &edit);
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
                        tracing::warn!(error = %e, "automaton remove all failed");
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: format!("automaton remove all: {e}"),
                        });
                    }
                }
            }
            AgentCommand::EditBlueMagicSet {
                source,
                table,
                opaque_prefix,
                selected,
                slot,
                command,
            } => {
                let request = self.ctx.blue_magic_receipts.edit_request(
                    source,
                    table,
                    opaque_prefix,
                    selected,
                    slot,
                    command,
                );
                match request {
                    Ok(_)
                        if !self.rest_send_gate.admit(
                            ffxi_proto::self_blue_magic::SLOT_EDIT_OPCODE,
                            std::time::Instant::now(),
                        ) =>
                    {
                        tracing::debug!("blue magic set edit dropped inside the send interval");
                    }
                    Ok(request) => {
                        let payload = build_subpacket_slot_edit(self.sub_seq, &request);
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
                            tracing::warn!(error = %e, "blue magic set edit failed");
                            let _ = self.event_tx.send(AgentEvent::Error {
                                message: format!("blue magic set edit: {e}"),
                            });
                        }
                    }
                    Err(e) => tracing::warn!(error = %e, "blue magic set edit refused"),
                }
            }
            AgentCommand::EditMonstrosity { edit } => match edit.encode() {
                Ok(request) => {
                    let payload = build_subpacket_monstrosity_edit(self.sub_seq, &request);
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
                        tracing::warn!(error = %e, "monstrosity edit failed");
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: format!("monstrosity edit: {e}"),
                        });
                    }
                }
                Err(e) => tracing::warn!(error = %e, "monstrosity edit refused"),
            },
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Inventory moves, use, sorting and treasure lots.
    pub(super) async fn inventory_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::StackInventory { container } => {
                if !item_stack_allowed(
                    &mut self.last_item_stack,
                    container,
                    std::time::Instant::now(),
                ) {
                    tracing::info!(
                        container,
                        "item_stack throttled (<1.1s) to avoid lightluggage kick"
                    );
                } else {
                    match build_subpacket_item_stack(
                        self.sub_seq,
                        container,
                        in_event(&self.dialog_session, &self.ctx.pending_event_end),
                    ) {
                        Err(reason) => {
                            let _ = self.event_tx.send(AgentEvent::Error {
                                message: format!("item_stack not sent: {reason}"),
                            });
                        }
                        Ok(payload) => {
                            tracing::info!(container, "sending 0x03A ITEM_STACK");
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
                                tracing::warn!(error = %e, "item_stack send failed");
                                let _ = self.event_tx.send(AgentEvent::Error {
                                    message: format!("item_stack send: {e}"),
                                });
                            }
                        }
                    }
                }
            }
            AgentCommand::TreasureLot {
                slot,
                inventory_slot,
            } => {
                let payload = build_subpacket_trophy_lot(self.sub_seq, slot, inventory_slot);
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
                    tracing::warn!(error = %e, "treasure lot send failed");
                }
            }
            AgentCommand::TreasurePass { slot } => {
                let payload = build_subpacket_trophy_pass(self.sub_seq, slot);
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
                    tracing::warn!(error = %e, "treasure pass send failed");
                }
            }
            AgentCommand::MoveItem {
                quantity,
                from_container,
                to_container,
                from_slot,
                to_slot,
            } => {
                let payload = build_subpacket_item_move(
                    self.sub_seq,
                    quantity,
                    from_container,
                    to_container,
                    from_slot,
                    to_slot,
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
                    tracing::warn!(error = %e, "item_move send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("item_move send: {e}"),
                    });
                }
            }
            AgentCommand::DropItem {
                container,
                index,
                quantity,
            } => {
                if !self.admit_request(ffxi_proto::map::c2s::ITEM_DUMP) {
                    return Ok(Flow::Next);
                }
                let payload = build_subpacket_item_dump(self.sub_seq, quantity, container, index);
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
                    tracing::warn!(error = %e, "item_dump send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("item_dump send: {e}"),
                    });
                }
            }
            AgentCommand::MazeTabulaCommit {
                item_no,
                slot,
                exdata,
            } => {
                let body = ffxi_proto::maze::commit_body(
                    self.ctx.self_act_index.unwrap_or(0),
                    item_no,
                    slot,
                    self.ctx.self_char_id,
                    &exdata,
                );
                let mut payload = build_subpacket_header(
                    ffxi_proto::map::c2s::DUNGEON_PARAM,
                    ((body.len() + 4) / 4) as u16,
                    self.sub_seq,
                )
                .to_vec();
                payload.extend_from_slice(&body);
                tracing::info!(item_no, slot, "maze tabula commit send (0x0D8)");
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
                    tracing::warn!(error = %e, "maze tabula commit send failed");
                }
            }
            AgentCommand::UseItem {
                container,
                slot,
                item_no: _,
                target_id,
                target_index,
            } => {
                let payload = build_subpacket_item_use(
                    self.sub_seq,
                    target_id,
                    target_index,
                    container,
                    slot,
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
                    tracing::warn!(error = %e, "use_item send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("use_item send: {e}"),
                    });
                }
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Delivery box operations and the recipient text reply.
    pub(super) async fn delivery_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::TextInput { text } => {
                // Only the delivery-box recipient prompt takes free
                // text; ignore stray input otherwise.
                if self.awaiting_recipient {
                    self.awaiting_recipient = false;
                    let typed = text.trim();
                    let name = crate::delivery_box::recipient_name(typed);
                    if let Some(name) = name.filter(|_| !self.recipient_lookup.pending()) {
                        // Verify the name server-side (0x04D Query)
                        // before locking it; PBX_RESULT settles it.
                        self.locked_recipient = None;
                        if let Some(name) = self
                            .recipient_lookup
                            .request(name, std::time::Instant::now())
                        {
                            send_recipient_query(
                                self.map,
                                &mut self.recipient_lookup,
                                name,
                                &mut self.sub_seq,
                                self.server_last_seq,
                                &self.event_tx,
                            )
                            .await;
                        }
                    } else if typed.is_empty() || !self.recipient_lookup.pending() {
                        // A cleared entry, or a name the reference never
                        // sends (only 3 to 15 letters go out): unlock any
                        // recipient and re-render the Send panel.
                        if let Some(dialog) = self.local_menu.set_recipient(None) {
                            let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
                        }
                    }
                }
            }
            AgentCommand::DeliveryBox { op } => {
                // Track menu_driven=false so agent-driven flows don't
                // re-render dialog menus on settle.
                let mut op = op;
                match &op {
                    crate::state::DeliveryBoxOp::PostOpen => {
                        self.dbox
                            .request_open(crate::state::DeliveryBoxNo::Incoming, false);
                        self.locked_recipient = None;
                        self.recipient_lookup.cancel();
                    }
                    crate::state::DeliveryBoxOp::DeliOpen => {
                        self.dbox
                            .request_open(crate::state::DeliveryBoxNo::Outgoing, false);
                        self.locked_recipient = None;
                        self.recipient_lookup.cancel();
                    }
                    crate::state::DeliveryBoxOp::PostClose { .. } => {
                        self.dbox.request_close();
                        self.locked_recipient = None;
                        self.recipient_lookup.cancel();
                    }
                    _ => {}
                }
                // An open leaves with a periodic send, so that the Work and
                // Check it leads to follow one interval later.
                if matches!(
                    op,
                    crate::state::DeliveryBoxOp::PostOpen | crate::state::DeliveryBoxOp::DeliOpen
                ) {
                    self.dbox.queue(vec![vec![op]]);
                    return Ok(Flow::Next);
                }
                // The recipient Query records the name so RecipientCheck
                // settles it, and projects "(checking…)" to the screen.
                if let crate::state::DeliveryBoxOp::Query { recipient } = &op {
                    // A second name is refused while one waits.
                    if self.recipient_lookup.pending() {
                        return Ok(Flow::Continue);
                    }
                    // Only a 3 to 15 letter name goes out, in title case.
                    let Some(name) = crate::delivery_box::recipient_name(recipient) else {
                        return Ok(Flow::Continue);
                    };
                    self.locked_recipient = None;
                    let _ = self.event_tx.send(AgentEvent::DeliveryBoxUpdated {
                        box_no: crate::state::DeliveryBoxNo::Outgoing,
                        update: crate::state::DeliveryBoxUpdate::RecipientPending {
                            name: name.clone(),
                        },
                    });
                    if let Some(name) = self
                        .recipient_lookup
                        .request(name, std::time::Instant::now())
                    {
                        send_recipient_query(
                            self.map,
                            &mut self.recipient_lookup,
                            name,
                            &mut self.sub_seq,
                            self.server_last_seq,
                            &self.event_tx,
                        )
                        .await;
                    }
                    return Ok(Flow::Continue);
                }
                // Inject the session-authoritative locked recipient so the
                // viewer never has to re-supply it on Set.
                if let crate::state::DeliveryBoxOp::Set { recipient, .. } = &mut op {
                    if let Some(locked) = &self.locked_recipient {
                        *recipient = locked.clone();
                    } else if self.recipient_lookup.pending() {
                        // An unverified name cannot address a parcel.
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: "[delivery] Recipient check still pending.".into(),
                        });
                        return Ok(Flow::Continue);
                    }
                }
                send_pbx(
                    self.map,
                    &op,
                    &mut self.sub_seq,
                    self.server_last_seq,
                    &self.event_tx,
                )
                .await;
            }
            AgentCommand::DeliveryTake { slot } => {
                // Accept→Get chain (Get depends on the Accept ack).
                match self.dbox.request_take(slot, std::time::Instant::now()) {
                    Some(op) => self.dbox.queue(vec![vec![op]]),
                    None => {
                        tracing::debug!(slot, "delivery take refused: another take is in flight")
                    }
                }
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Runs one player search off the session loop and publishes its rows or
    /// its failure under the caller's revision. A Current Area search reads the
    /// zone the session is in as the request leaves, unless `zones` names one; a
    /// zone the query field cannot hold, or a region query longer than the
    /// observed frame, fails without a request.
    fn spawn_player_search(
        &self,
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
        filter: ffxi_proto::search::PlayerSearchFilter,
        zones: Vec<u16>,
        name: Option<String>,
    ) {
        use ffxi_proto::search::PlayerSearchRequest;
        use kuluu_snapshot::PlayerSearchScope;
        let zone = self.ctx.current_zone_id;
        let request = match scope {
            PlayerSearchScope::CurrentArea => {
                PlayerSearchRequest::area_filtered(zones.first().copied().unwrap_or(zone), filter)
            }
            PlayerSearchScope::World => Some(match name {
                Some(name) => PlayerSearchRequest::Name(name),
                None => PlayerSearchRequest::World(filter),
            }),
            PlayerSearchScope::AllAreas => Some(PlayerSearchRequest::WorldMenu),
            PlayerSearchScope::Region => {
                Some(PlayerSearchRequest::Zones(zones)).filter(PlayerSearchRequest::fits_frame)
            }
        };
        let Some(request) = request else {
            tracing::warn!(
                zone,
                "player search: no observed condition encoding for this query"
            );
            let _ = self
                .event_tx
                .send(AgentEvent::PlayerSearchUnavailable { revision, scope });
            return;
        };
        self.spawn_search_request(revision, scope, request);
    }

    /// Sends the several conditions of a refine choice; a query longer than
    /// the observed frame fails without a request.
    fn spawn_refined_search(
        &self,
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
        conditions: ffxi_proto::search::SearchConditionSet,
    ) {
        use ffxi_proto::search::PlayerSearchRequest;
        let _ = self
            .event_tx
            .send(AgentEvent::PlayerSearchRequested { revision, scope });
        match PlayerSearchRequest::combined(conditions).filter(PlayerSearchRequest::fits_frame) {
            Some(request) => self.spawn_search_request(revision, scope, request),
            None => {
                tracing::warn!("refined search: the query does not fit the observed frame");
                let _ = self
                    .event_tx
                    .send(AgentEvent::PlayerSearchUnavailable { revision, scope });
            }
        }
    }

    fn spawn_monstrosity_search(
        &self,
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
        zones: Vec<u16>,
    ) {
        use ffxi_proto::search::{PlayerSearchRequest, SearchCriterion};
        let _ = self
            .event_tx
            .send(AgentEvent::PlayerSearchRequested { revision, scope });
        let request = match (scope, zones.first()) {
            // A zone row of the list asks as Current Area does, about its own zone.
            (kuluu_snapshot::PlayerSearchScope::CurrentArea, Some(zone)) => {
                PlayerSearchRequest::criterion(*zone, SearchCriterion::Monstrosity)
            }
            (kuluu_snapshot::PlayerSearchScope::Region, _) => {
                Some(PlayerSearchRequest::MonstrosityRegion(zones))
            }
            _ => Some(PlayerSearchRequest::MonstrosityAllAreas),
        };
        if let Some(request) = request.filter(PlayerSearchRequest::fits_frame) {
            self.spawn_search_request(revision, scope, request);
        } else {
            tracing::warn!("monstrosity search: more zones than the observed frame holds");
            let _ = self
                .event_tx
                .send(AgentEvent::PlayerSearchUnavailable { revision, scope });
        }
    }

    fn spawn_player_comment(&self, revision: u64, id: u32) {
        let endpoint = self.search_endpoint.clone();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let answer = crate::search_client::player_comment(&endpoint, id).await;
            let _ = event_tx.send(player_comment_answer(revision, id, answer));
        });
    }

    fn spawn_search_request(
        &self,
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
        request: ffxi_proto::search::PlayerSearchRequest,
    ) {
        let endpoint = self.search_endpoint.clone();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let answer = crate::search_client::player_search(&endpoint, request).await;
            let _ = event_tx.send(player_search_answer(revision, scope, answer));
        });
    }

    /// The server answers no frame for an empty id list, so that list is answered here.
    fn spawn_id_list(&self, revision: u64, ids: Vec<u32>) {
        let scope = kuluu_snapshot::PlayerSearchScope::World;
        if ids.is_empty() {
            for event in empty_player_search(revision, scope) {
                let _ = self.event_tx.send(event);
            }
            return;
        }
        let _ = self
            .event_tx
            .send(AgentEvent::PlayerSearchRequested { revision, scope });
        let endpoint = self.search_endpoint.clone();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let answer = crate::search_client::id_list(&endpoint, &ids).await;
            let _ = event_tx.send(player_search_answer(revision, scope, answer));
        });
    }
}

/// The event for one comment request. A failure answers with no text, which
/// ends the client's wait and prints nothing.
fn player_comment_answer(
    revision: u64,
    id: u32,
    answer: Result<ffxi_proto::search::PlayerComment>,
) -> AgentEvent {
    let comment = match answer {
        Ok(comment) => kuluu_snapshot::PlayerCommentView {
            revision,
            id: comment.id,
            lines: comment.lines,
        },
        Err(e) => {
            tracing::info!(error = %format!("{e:#}"), id, "no search comment");
            kuluu_snapshot::PlayerCommentView {
                revision,
                id,
                ..Default::default()
            }
        }
    };
    AgentEvent::PlayerCommentReceived { comment }
}

/// The event for one search server answer.
fn player_search_answer(
    revision: u64,
    scope: kuluu_snapshot::PlayerSearchScope,
    answer: Result<ffxi_proto::search::PlayerSearchPage>,
) -> AgentEvent {
    match answer {
        Ok(page) => {
            tracing::info!(revision, total = page.total, "player search answered");
            AgentEvent::PlayerSearchResults {
                revision,
                scope,
                total: page.total,
                players: page.players,
            }
        }
        Err(e) => {
            tracing::warn!(error = %format!("{e:#}"), revision, "player search unavailable");
            AgentEvent::PlayerSearchUnavailable { revision, scope }
        }
    }
}

fn search_record_now() -> crate::search_record::SearchRecord {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as u32);
    crate::search_record::for_process(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_comment_request_still_answers_with_no_text() {
        let answer = player_comment_answer(7, 18, Err(anyhow::anyhow!("timed out")));
        let AgentEvent::PlayerCommentReceived { comment } = answer else {
            panic!("expected a comment answer");
        };
        assert_eq!((comment.revision, comment.id), (7, 18));
        assert!(comment.lines.iter().all(String::is_empty));
    }
}
