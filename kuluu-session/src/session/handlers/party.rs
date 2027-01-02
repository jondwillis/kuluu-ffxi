//! Server-to-client `party` packet handlers.

use super::super::*;
use crate::event_dialog::group_roster::GROUP_ZERO_KINDS;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[
    s2c::TRACKING_STATE,
    s2c::TRACKING_LIST,
    s2c::TRACKING_POS,
    s2c::GROUP_SOLICIT_REQ,
    s2c::GROUP_TBL,
    s2c::GROUP_EFFECTS,
    s2c::GROUP_CHECKID,
    s2c::LINKSHELL_MESSAGE,
    s2c::BALLISTA,
    s2c::BALLISTA_GAUGES,
    s2c::GROUP_LIST,
    s2c::GROUP_LIST2,
    s2c::GROUP_ATTR,
    s2c::PARTY_REQUEST_RECEIVED,
    s2c::POLL_START,
    s2c::POLL_RESULTS,
];

/// The reference names an NPC or creature row from the zone's name list alone,
/// and a character row from the wire alone
/// (docs/hud-audit-static-answers-implement-2d89-w136-20261228.json).
fn named_widescan_entry(
    mut entry: crate::state::WidescanEntry,
    zone_name: Option<&str>,
) -> crate::state::WidescanEntry {
    if entry.kind != ffxi_proto::map::tracking::kind::CHAR {
        entry.name = zone_name.map(entity_display_name).unwrap_or_default();
    }
    entry
}

/// The row of an s2c 0x0E2. Its ZoneNo is the member's zone, so 0 is no zone here rather than the
/// recipient's zone that a GROUP_LIST 0 means.
fn group_list2_member(
    attrs: &decode::PartyAttrs,
    extra: &decode::PartyListExtra,
) -> crate::state::PartyMember {
    let mut member = party_member_from_attrs(attrs, Some(extra));
    if member.zone_no == 0 {
        member.zone_no = kuluu_snapshot::PARTY_ZONE_NOWHERE;
    }
    member
}

/// The change of the View Request list that a party request makes.
fn party_request_event(request: decode::PartyRequestReceived) -> Option<AgentEvent> {
    match request.status {
        decode::PartyRequestReceived::STATUS_REQUESTING => Some(AgentEvent::PartyRequestReceived {
            id: request.sender_id,
            index: request.sender_index,
            name: request.sender,
        }),
        decode::PartyRequestReceived::STATUS_STOPPED => Some(AgentEvent::PartyRequestStopped {
            name: request.sender,
        }),
        _ => None,
    }
}

/// Sends the treasure setting of the party when it changed.
fn report_loot_setting(
    party_loot: &mut crate::session::party_loot::PartyLoot,
    self_char_id: u32,
    event_tx: &EventSender,
) {
    if let Some(name) = party_loot.take_change(self_char_id) {
        let _ = event_tx.send(AgentEvent::PartyQuartermasterChanged { name });
    }
}

/// Handles one sub-packet. Returns false when the opcode is not one of [`OPCODES`].
pub(super) fn handle(
    sub: &framing::SubPacket<'_>,
    ctx: &mut MapConnectionContext,
    _autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    chat_receipts: &mut ChatReceiptScope,
) -> bool {
    let MapConnectionContext {
        event_tx,
        self_char_id,
        current_zone_id,
        self_pos,
        self_pos_seeded,
        npc_name_resolver,
        sysmes_resolver: sysmes,
        party_poll,
        party_names,
        party_loot,
        widescan_listing,
        ..
    } = ctx;
    let self_char_id = *self_char_id;
    match sub.opcode {
        s2c::TRACKING_STATE => {
            if let Ok(st) = decode::WidescanState::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if st.list_start {
                    *widescan_listing = true;
                    let _ = event_tx.send(AgentEvent::WidescanListStart);
                }
                if st.list_end {
                    *widescan_listing = false;
                    let _ = event_tx.send(AgentEvent::WidescanListEnd);
                }
            }
        }
        s2c::TRACKING_LIST => {
            if let Ok(e) = decode::WidescanEntry::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let entry = crate::state::WidescanEntry::from(e);
                let zone_name = npc_name_resolver.wide_scan_name(*current_zone_id, entry.act_index);
                let entry = named_widescan_entry(entry, zone_name.as_deref());
                let _ = event_tx.send(AgentEvent::WidescanEntryReceived { entry });
            }
        }
        s2c::TRACKING_POS => {
            if let Ok(p) = decode::WidescanPos::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::WidescanTrackUpdated {
                    tracked: (!p.lost).then(|| crate::state::WidescanPos::from(p)),
                });
            }
        }
        s2c::GROUP_SOLICIT_REQ => {
            if let Some(inviter) = decode_party_invitation(sub.data) {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: party_invitation_line(sub.data, &inviter),
                });
                let _ = event_tx.send(AgentEvent::PartyInvitation {
                    from: Some(inviter),
                    alliance: is_alliance_invitation(sub.data),
                });
            }
        }
        s2c::GROUP_TBL => {
            if let Ok(tbl) =
                decode::GroupTbl::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(
                    kind = ?tbl.kind,
                    member_count = tbl.members.len(),
                    zones = ?tbl.members.iter().map(|m| (m.unique_no, m.zone_no)).collect::<Vec<_>>(),
                    "0x0C8 GROUP_TBL (party definition)",
                );
                // Kuluu keeps the party list only; other Kinds select other lists.
                if matches!(tbl.kind, decode::GroupKind::Unknown(_)) {
                    return true;
                }
                party_names.table(tbl.members.iter().map(|m| m.unique_no));
                party_loot.table(
                    tbl.members.iter().map(|m| (m.unique_no, m.party_no)),
                    &tbl.quartermasters,
                    &tbl.alliance_quartermasters,
                );
                report_loot_setting(party_loot, self_char_id, event_tx);
                chat_receipts.party_mut().replace(
                    tbl.members.iter().map(|m| (m.unique_no, m.party_no)),
                    self_char_id,
                );
                let _ = event_tx.send(AgentEvent::PartyTableReset {
                    members: tbl.members,
                });
            }
        }
        s2c::GROUP_EFFECTS => {
            if let Ok(effects) = decode::GroupEffects::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::debug!(members = effects.members.len(), "0x076 GROUP_EFFECTS");
                let _ = event_tx.send(AgentEvent::PartyStatusEffectsUpdated {
                    members: effects
                        .members
                        .into_iter()
                        .map(|m| kuluu_snapshot::PartyStatusEffects {
                            id: m.unique_no,
                            icons: m.icons,
                        })
                        .collect(),
                });
            }
        }
        s2c::GROUP_CHECKID => {
            if let Ok(id) = decode::GroupCheckId::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(group_id = id.group_id, "0x0E1 GROUP_CHECKID (party id)");
                let _ = event_tx.send(AgentEvent::PartyGroupId {
                    group_id: id.group_id,
                });
            }
        }
        s2c::LINKSHELL_MESSAGE => {
            if let Ok(message) = decode::LinkshellMessage::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::LinkshellMessage { message });
            }
        }
        s2c::BALLISTA => match decode::BallistaPacket::decode(sub.data) {
            Ok(Some(decode::BallistaPacket::Scout(scout))) => {
                let player = (*self_pos_seeded).then_some((self_pos.pos.x, self_pos.pos.y));
                if let Some(line) = sysmes.ballista_line(&scout, player) {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
            Ok(Some(decode::BallistaPacket::Scoreboard(board))) => {
                // The reference writes FlammeFlg to the same actor field as the team word of
                // 0x067 and 0x068, so the player's marker follows it too
                // (docs/ballista-brenner-match-research-20261202.md section 2.4).
                super::entity::send_actor_team_word(
                    event_tx,
                    self_char_id,
                    board.flamme_flg as u32,
                );
                let _ = event_tx.send(AgentEvent::SelfConflictUpdated {
                    petra_count: Some(board.petra_count),
                    board: Some(kuluu_snapshot::ConflictBoard {
                        score: board.score,
                        scoreboard: board.scoreboard,
                        match_points: board.match_points,
                        match_set: board.match_set,
                        flammes: board.flammes,
                        flamme_flg: board.flamme_flg,
                    }),
                    gate_breach: None,
                });
            }
            Ok(Some(decode::BallistaPacket::Mode1 { .. })) => {}
            Ok(None) => {}
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::BALLISTA_GAUGES => match decode::BallistaGaugesPacket::decode(sub.data) {
            Ok(Some(packet)) => {
                let base = |record: decode::BallistaGaugeRecord| kuluu_snapshot::BallistaBase {
                    percent: record.percent,
                    share: record.share,
                    second: record.second,
                };
                let _ = event_tx.send(AgentEvent::BallistaGaugesReceived {
                    gauges: kuluu_snapshot::BallistaGauges {
                        blue: base(packet.blue),
                        red: base(packet.red),
                        stars: packet.stars,
                    },
                });
            }
            Ok(None) => {}
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::GROUP_LIST => {
            if let Ok((attrs, extra)) = decode::PartyAttrs::decode_group_list(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(
                    id = attrs.unique_no,
                    is_self = attrs.unique_no == self_char_id,
                    hp = attrs.hp,
                    zone_no = attrs.zone_no,
                    "0x0DD GROUP_LIST",
                );
                if !GROUP_ZERO_KINDS.contains(&attrs.kind) {
                    return true;
                }
                party_names.list(
                    attrs.unique_no,
                    attrs.unique_no == self_char_id,
                    extra.name.is_some(),
                );
                party_loot.list(
                    attrs.unique_no,
                    extra.party_no,
                    extra.name.as_deref(),
                    extra.is_quartermaster,
                    extra.is_alliance_quartermaster,
                );
                report_loot_setting(party_loot, self_char_id, event_tx);
                chat_receipts.party_mut().set_party(
                    attrs.unique_no,
                    extra.party_no,
                    attrs.unique_no == self_char_id,
                );
                let _ = event_tx.send(AgentEvent::PartyListReceived {
                    member: party_member_from_attrs(&attrs, Some(&extra)),
                });
            }
        }
        s2c::GROUP_LIST2 => {
            if let Ok((attrs, extra)) = decode::PartyAttrs::decode_group_list(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(
                    id = attrs.unique_no,
                    zone_no = attrs.zone_no,
                    "0x0E2 GROUP_LIST2"
                );
                if !GROUP_ZERO_KINDS.contains(&attrs.kind) {
                    return true;
                }
                party_names.add(attrs.unique_no, extra.name.is_some());
                party_loot.list(
                    attrs.unique_no,
                    extra.party_no,
                    extra.name.as_deref(),
                    extra.is_quartermaster,
                    extra.is_alliance_quartermaster,
                );
                report_loot_setting(party_loot, self_char_id, event_tx);
                let _ = event_tx.send(AgentEvent::PartyMemberAdded {
                    member: group_list2_member(&attrs, &extra),
                });
            }
        }
        s2c::GROUP_ATTR => {
            if let Ok(attrs) = decode::PartyAttrs::decode_group_attr(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(
                    id = attrs.unique_no,
                    is_self = attrs.unique_no == self_char_id,
                    hp = attrs.hp,
                    hpp = attrs.hpp,
                    zone_no = attrs.zone_no,
                    moghouse_flg = attrs.moghouse_flg,
                    "0x0DF GROUP_ATTR",
                );
                chat_receipts.party_mut().insert(attrs.unique_no);
                if attrs.unique_no == self_char_id {
                    let _ = event_tx.send(AgentEvent::MonstrosityPartyNameReceived {
                        name: attrs.monster_name,
                    });
                }
                let _ = event_tx.send(AgentEvent::PartyMemberUpdated {
                    member: party_member_from_attrs(&attrs, None),
                });
            }
        }
        s2c::PARTY_REQUEST_RECEIVED => {
            if let Ok(request) = decode::PartyRequestReceived::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if let Some(event) = party_request_event(request) {
                    let _ = event_tx.send(event);
                }
            }
        }
        s2c::POLL_START => {
            if let Ok(start) =
                decode::PollStart::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                for line in party_poll.start(&start) {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
        }
        s2c::POLL_RESULTS => {
            if let Ok(results) = decode::PollResults::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                for line in super::super::party_poll::results_lines(&results) {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_scan_row_takes_its_name_from_the_reference_source_of_its_type() {
        let entry = |kind| crate::state::WidescanEntry {
            act_index: 7,
            level: 1,
            kind,
            rel_x: 0,
            rel_z: 0,
            name: "Wire".to_string(),
        };
        let named = |kind, zone| named_widescan_entry(entry(kind), zone).name;
        use ffxi_proto::map::tracking::kind;
        assert_eq!(named(kind::MOB, Some("Forest_Hare")), "Forest Hare");
        assert_eq!(named(kind::NPC, None), "");
        assert_eq!(named(kind::CHAR, Some("Forest_Hare")), "Wire");
    }

    #[test]
    fn a_list2_zone_of_0_is_no_zone_and_another_zone_is_kept() {
        let mut body = [0u8; 52];
        body[36..40].copy_from_slice(b"Aaaa");
        let (attrs, extra) = decode::PartyAttrs::decode_group_list(&body).unwrap();
        assert_eq!(
            group_list2_member(&attrs, &extra).zone_no,
            kuluu_snapshot::PARTY_ZONE_NOWHERE
        );
        body[28..30].copy_from_slice(&230u16.to_le_bytes());
        let (attrs, extra) = decode::PartyAttrs::decode_group_list(&body).unwrap();
        assert_eq!(group_list2_member(&attrs, &extra).zone_no, 230);
    }

    #[test]
    fn a_party_request_status_other_than_the_two_known_ones_changes_nothing() {
        let request = |status: u8| decode::PartyRequestReceived {
            status,
            sender_id: 7,
            sender_index: 0x401,
            sender: "Two".into(),
        };
        assert!(matches!(
            party_request_event(request(0)),
            Some(AgentEvent::PartyRequestReceived { id: 7, index: 0x401, name }) if name == "Two"
        ));
        assert!(matches!(
            party_request_event(request(1)),
            Some(AgentEvent::PartyRequestStopped { name }) if name == "Two"
        ));
        assert!(party_request_event(request(2)).is_none());
    }
}
