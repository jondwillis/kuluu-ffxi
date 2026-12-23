//! Server-to-client `chat` packet handlers.

use super::super::*;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[
    s2c::EMOTE_LIST,
    ffxi_proto::map::style_lock::S2C_STATE,
    s2c::MESSAGE,
    s2c::CHAT,
    ffxi_proto::translate::S2C_REPLY,
    0x012,
    0x014,
    0x016,
    s2c::SYSTEMMES,
    s2c::LOCKSTYLE_ERROR,
    ffxi_proto::blacklist::S2C_LIST,
    ffxi_proto::blacklist::S2C_RESULT,
    ffxi_proto::linkshell_concierge::S2C_LIST,
];

/// Handles one sub-packet. Returns false when the opcode is not one of [`OPCODES`].
pub(super) fn handle(
    sub: &framing::SubPacket<'_>,
    ctx: &mut MapConnectionContext,
    autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    _chat_receipts: &mut ChatReceiptScope,
) -> bool {
    let MapConnectionContext {
        event_tx,
        character_name: self_char_name,
        name_cache,
        sysmes_resolver: sysmes,
        ..
    } = ctx;
    let self_char_name = self_char_name.as_str();
    match sub.opcode {
        ffxi_proto::blacklist::S2C_LIST => {
            if let Some(list) = ffxi_proto::blacklist::BlacklistList::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::BlacklistListed { list });
            }
        }
        ffxi_proto::blacklist::S2C_RESULT => {
            if let Some(result) = ffxi_proto::blacklist::BlacklistResult::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::BlacklistAnswered { result });
            }
        }
        ffxi_proto::linkshell_concierge::S2C_LIST => {
            if let Some(packet) = ffxi_proto::linkshell_concierge::ConciergePacket::decode(sub.data)
            {
                let _ = event_tx.send(AgentEvent::ConciergeListed { packet });
            }
        }
        s2c::EMOTE_LIST => {
            if let Ok(e) =
                decode::EmoteList::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::EmoteListUpdated {
                    job_bits: e.job_bits,
                    chair_bits: e.chair_bits,
                });
            }
        }
        ffxi_proto::map::style_lock::S2C_STATE => {
            if let Some(on) = ffxi_proto::map::style_lock::decode_state(sub.data) {
                let _ = event_tx.send(AgentEvent::StyleLockSet { on });
            }
        }
        s2c::MESSAGE => {
            if let Some(line) = decode_std_message_examine(sub.data, name_cache) {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            } else if let Some(text) = std_message_party_text(sub.data) {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::System,
                        sender: "<server>".into(),
                        text: text.into(),
                        server_ts: 0,
                        relation: None,
                        result: None,
                        battle: None,
                    },
                });
            } else if let Some(lines) = std_message_number(sub.data).and_then(|message_id| {
                // The reference printed messages 260 and 261 as the installed
                // system-table entries of the same number.
                let params = std_message_text_params(sub.data);
                let [para, para2, para3, para4] = params.numbers;
                let message = decode::SystemMessage {
                    para,
                    para2,
                    message_id,
                };
                sysmes.system_message_with_strings(
                    &message,
                    self_char_name,
                    &params.strings,
                    [para3, para4],
                )
            }) {
                tracing::debug!(
                    target: "kuluu_session::battle_message",
                    message = ?std_message_number(sub.data),
                    modes = ?lines.iter().map(|l| match l.channel {
                        ChatChannel::GameMessage { log_mode } => log_mode,
                        _ => None,
                    }).collect::<Vec<_>>(),
                    "s2c 0x009 system message"
                );
                for line in lines {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            } else {
                tracing::debug!(
                    message = ?std_message_number(sub.data),
                    "s2c 0x009 message without an installed entry"
                );
            }
        }
        ffxi_proto::translate::S2C_REPLY => {
            if let Some(reply) = ffxi_proto::translate::TranslateReply::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine::plain(
                        ChatChannel::GameMessage {
                            log_mode: Some(121),
                        },
                        "",
                        reply.line(),
                    ),
                });
            }
        }
        s2c::CHAT => {
            if let Some(prompt) = decode_gm_prompt(sub.data, autotranslate_names) {
                // The reference draws no chat line for a prompt.
                if let Some(prompt) = prompt {
                    let _ = event_tx.send(AgentEvent::GmTellPrompt { prompt });
                }
            } else if let Some(mut line) = decode_chat_std(sub.data, autotranslate_names) {
                if line.channel == ChatChannel::Yell {
                    // The reference names the sender's area after the name.
                    let zone = u16::from_le_bytes([sub.data[2], sub.data[3]]);
                    if let Some(area) = sysmes.area_short_name(zone) {
                        line.sender = format!("{}[{area}]", line.sender);
                    }
                }
                if sub
                    .data
                    .first()
                    .is_some_and(|kind| has_system_header(*kind))
                {
                    let _ = event_tx.send(AgentEvent::ChatLine {
                        line: ChatLine::plain(line.channel, "", SYSTEM_MESSAGE_HEADER),
                    });
                }
                if line.channel == ChatChannel::Party {
                    if let Some((variant, kind)) = kuluu_snapshot::party_call_token(&line.text) {
                        let _ = event_tx.send(AgentEvent::PartyCallCue {
                            variant,
                            kind,
                            sender: line.sender.clone(),
                        });
                    }
                }
                if line.channel == ChatChannel::Tell {
                    let _ = event_tx.send(AgentEvent::TellReceived {
                        from: line.sender.clone(),
                        text: ffxi_proto::autotranslate::readable(&line.text),
                    });
                }
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
        }
        0x012 | 0x014 | 0x016 => {
            if let Some(line) = crate::raw_text::raw_text_line(sub.opcode, sub.data) {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
        }
        s2c::LOCKSTYLE_ERROR => {
            if let Ok(refusal) = decode::LockstyleError::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                for line in refusal
                    .item_ids
                    .iter()
                    .flat_map(|&item| lockstyle_refusal(sysmes, item, self_char_name))
                {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
        }
        s2c::SYSTEMMES => {
            if let Ok(m) = decode::SystemMessage::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                // The installed table is the authority; the vocabulary
                // table only covers a missing install.
                let lines = sysmes
                    .system_message(&m, self_char_name)
                    .unwrap_or_else(|| vec![build_system_message_line(m)]);
                let text = lines
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" / ");

                if m.message_id <= 4 {
                    tracing::info!(
                        msg_id = m.message_id,
                        text = %text,
                        "0x053 SYSTEMMES: server denied zone change",
                    );
                } else if m.message_id == 7 || m.message_id == 35 {
                    tracing::info!(
                        msg_id = m.message_id,
                        seconds = m.para,
                        text = %text,
                        "0x053 SYSTEMMES: leavegame countdown tick",
                    );

                    let _ = event_tx.send(AgentEvent::LogoutCountdown {
                        seconds_remaining: m.para.min(u16::MAX as u32) as u16,
                        shutdown: m.message_id == 35,
                    });
                } else {
                    tracing::trace!(
                        msg_id = m.message_id,
                        para = m.para,
                        para2 = m.para2,
                        text = %text,
                        "0x053 SYSTEMMES",
                    );
                }
                for line in lines {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
        }
        _ => return false,
    }
    true
}

/// The system message the reference printed for each refused item of s2c
/// 0x11C (docs/packet-handlers-paired-observations-20261205-survey-131d-w25.json
/// S3_lockstyle). The wording is the install's; without it nothing prints.
const LOCKSTYLE_REFUSAL_MESSAGE: u16 = 294;

fn lockstyle_refusal(
    sysmes: &mut treasure::SysMesResolver,
    item: u16,
    player_name: &str,
) -> Vec<ChatLine> {
    let message = decode::SystemMessage {
        para: u32::from(item),
        para2: 0,
        message_id: LOCKSTYLE_REFUSAL_MESSAGE,
    };
    sysmes
        .system_message(&message, player_name)
        .unwrap_or_default()
}
