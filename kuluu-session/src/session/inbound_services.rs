//! Inbound packet services of the keepalive loop that own their own state: the delivery box,
//! the server-message fragments and the auction house.

use super::*;

/// The delivery-box state a PBX result reads and writes.
pub(super) struct DeliveryBoxRefs<'a> {
    pub(super) dbox: &'a mut crate::delivery_box::DeliveryBoxSession,
    pub(super) recipient_lookup: &'a mut crate::delivery_box::RecipientLookup,
    pub(super) locked_recipient: &'a mut Option<String>,
    pub(super) local_menu: &'a mut crate::local_menu::LocalMenuSession,
}

/// Applies a 0x04B PBX result to the delivery-box state and sends the follow-up packets.
pub(super) async fn pbx_result(
    sub: &framing::SubPacket<'_>,
    map: &mut MapClient,
    sub_seq: &mut u16,
    server_last_seq: u16,
    ctx: &mut MapConnectionContext,
    refs: DeliveryBoxRefs<'_>,
) {
    let DeliveryBoxRefs {
        dbox,
        recipient_lookup,
        locked_recipient,
        local_menu,
    } = refs;
    let event_tx = &ctx.event_tx;
    match decode::PbxResult::decode(sub.data) {
        Ok(r) => {
            // A Query reply settles only the in-flight,
            // still-wanted name (kuluu-next-2b4).
            let mut answered = None;
            if r.command == ffxi_proto::map::pbx::command::QUERY {
                use crate::delivery_box::RecipientReply;
                match recipient_lookup.on_reply(&r, std::time::Instant::now()) {
                    RecipientReply::Current(name) => answered = Some(name),
                    RecipientReply::Superseded { next } => {
                        send_recipient_query(
                            map,
                            recipient_lookup,
                            next,
                            sub_seq,
                            server_last_seq,
                            event_tx,
                        )
                        .await;
                        return;
                    }
                    RecipientReply::Stray | RecipientReply::Interim => return,
                }
            }
            let out = dbox.on_result(&r);
            // Settle a pending recipient Query: an OK
            // check locks the name into the Send panel
            // (re-rendered with slots activated); a miss
            // drops it (dbox already emits the notice).
            for (_, update) in &out.updates {
                if let crate::state::DeliveryBoxUpdate::RecipientCheck { ok, .. } = update {
                    if let Some(name) = answered.take() {
                        // Authoritative locked recipient the
                        // session injects into Set (so neither
                        // viewer nor relay must re-send it).
                        *locked_recipient = ok.then(|| name.clone());
                        // Legacy DialogState re-render only for
                        // the old menu-driven path; the dedicated
                        // screen reads recipient from the snapshot.
                        if dbox.menu_driven() {
                            let dialog = if *ok {
                                local_menu.set_recipient(Some(name))
                            } else {
                                local_menu.set_recipient(None)
                            };
                            if let Some(dialog) = dialog {
                                let _ = event_tx.send(AgentEvent::EventDialog { dialog });
                            }
                        }
                    }
                }
            }
            for (box_no, update) in out.updates {
                let _ = event_tx.send(AgentEvent::DeliveryBoxUpdated { box_no, update });
            }
            for text in out.notices {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::System,
                        sender: "<client>".into(),
                        // The reference prints these lines bare.
                        text,
                        server_ts: 0,
                        relation: None,
                        result: None,
                        battle: None,
                    },
                });
            }
            for refusal in &out.refusals {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ctx.sysmes_resolver.delivery_refusal(*refusal),
                });
            }
            for parcel in &out.parcel_lines {
                let lines = ctx.sysmes_resolver.parcel_line(parcel).unwrap_or_else(|| {
                    vec![ChatLine::plain(
                        ChatChannel::System,
                        "<client>",
                        parcel.fallback_text(),
                    )]
                });
                for line in lines {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
            for op in &out.sends {
                send_pbx(map, op, sub_seq, server_last_seq, event_tx).await;
            }
            if out.settled && dbox.open().is_none() && !dbox.reopening() {
                if let Some(dialog) = local_menu.resume() {
                    let _ = event_tx.send(AgentEvent::EventDialog { dialog });
                }
            }
        }
        Err(e) => {
            tracing::warn!(error = ?e, "could not decode 0x04B PBX_RESULT");
        }
    }
}

/// Feeds a server-message fragment to the fetch and sends the next request when it asks for one.
pub(super) async fn server_message_fragment(
    sub: &framing::SubPacket<'_>,
    map: &mut MapClient,
    sub_seq: &mut u16,
    server_last_seq: u16,
    server_message: &mut crate::server_message::ServerMessageFetch,
    autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    event_tx: &EventSender,
) {
    use crate::server_message::FragmentOutcome;
    match server_message.on_fragment(sub.data) {
        FragmentOutcome::Ignored => {}
        FragmentOutcome::Request { timestamp, offset } => {
            let payload = build_subpacket_server_message_request(*sub_seq, timestamp, offset);
            *sub_seq = sub_seq.wrapping_add(1);
            if let Err(e) = map
                .send_encrypted(&payload, datagram_header_id(*sub_seq), server_last_seq)
                .await
            {
                tracing::warn!(error = %e, "server message request send failed");
            }
        }
        FragmentOutcome::Complete(message) => {
            let text = decode_chat_text(&message, autotranslate_names);
            for line in text.lines() {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine::plain(ChatChannel::ServerMessage, "", line),
                });
            }
        }
    }
}

/// Feeds a Fish Ranking fragment to the event's fetch and sends the next
/// request when it asks for one. A completed list lands in the VM descriptor.
pub(super) async fn fish_ranking_fragment(
    sub: &framing::SubPacket<'_>,
    map: &mut MapClient,
    sub_seq: &mut u16,
    server_last_seq: u16,
    dialog: &mut crate::event_dialog::DialogSession,
) {
    use crate::fish_ranking::RankingFragmentOutcome;
    match dialog.ranking_fragment(sub.data) {
        RankingFragmentOutcome::Ignored | RankingFragmentOutcome::Complete(_) => {}
        RankingFragmentOutcome::Request(next) => {
            let payload = build_subpacket_fish_ranking_request(
                *sub_seq,
                FishRankingPacket {
                    command: next.command,
                    selector: next.selector,
                    argument: next.argument,
                    timestamp: next.timestamp,
                    size_total: next.size_total,
                    offset: next.offset,
                    data_size: next.data_size,
                },
            );
            *sub_seq = sub_seq.wrapping_add(1);
            if let Err(e) = map
                .send_encrypted(&payload, datagram_header_id(*sub_seq), server_last_seq)
                .await
            {
                tracing::warn!(error = %e, "fish ranking request send failed");
            }
        }
    }
}

/// Applies an auction-house packet and sends the work-check it asks for.
pub(super) async fn auction_packet(
    sub: &framing::SubPacket<'_>,
    map: &mut MapClient,
    sub_seq: &mut u16,
    server_last_seq: u16,
    auction: &mut crate::auction::AuctionFlow,
    event_tx: &EventSender,
) {
    match decode::Auction::decode(sub.data) {
        Ok(a) => {
            let out = auction.on_packet(&a);
            let now = std::time::Instant::now();
            for ev in out.events {
                if let Some(ev) = auction.hold_bid_result(ev, now) {
                    let _ = event_tx.send(ev);
                }
            }
            if out.send_work_check {
                let payload = build_subpacket_auc_work_check(*sub_seq);
                *sub_seq = sub_seq.wrapping_add(1);
                if let Err(e) = map
                    .send_encrypted(&payload, datagram_header_id(*sub_seq), server_last_seq)
                    .await
                {
                    tracing::warn!(error = %e, "auc work_check send failed");
                }
            }
        }
        Err(e) => warn_decode_err(sub.opcode, e),
    }
}
