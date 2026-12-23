//! Server-to-client `trade` packet handlers.

use super::super::*;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[
    s2c::ITEM_TRADE_REQ,
    s2c::ITEM_TRADE_RES,
    s2c::ITEM_TRADE_LIST,
    s2c::ITEM_TRADE_MYLIST,
    s2c::COMBINE_ANS,
    s2c::COMBINE_INF,
    s2c::BAZAAR_SHOPPING,
    s2c::EQUIP_INSPECT,
    s2c::INSPECT_MESSAGE,
    s2c::BAZAAR_LIST,
    s2c::BAZAAR_BUY,
    s2c::BAZAAR_CLOSE,
    s2c::BAZAAR_SELL,
    s2c::BAZAAR_SALE,
];

/// Handles one sub-packet. Returns false when the opcode is not one of [`OPCODES`].
pub(super) fn handle(
    sub: &framing::SubPacket<'_>,
    ctx: &mut MapConnectionContext,
    _autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    _chat_receipts: &mut ChatReceiptScope,
) -> bool {
    let MapConnectionContext {
        event_tx,
        sysmes_resolver: sysmes,
        ..
    } = ctx;
    match sub.opcode {
        s2c::ITEM_TRADE_REQ => {
            if let Ok(req) = decode::TradeRequest::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::TradeRequested {
                    id: req.unique_no,
                    act_index: req.act_index,
                });
            }
        }
        s2c::ITEM_TRADE_RES => {
            if let Ok(res) = decode::TradeResult::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                use decode::TradeResultKind as K;
                let kind = match res.kind {
                    K::Start => 0,
                    K::Cancel => 1,
                    K::Make => 2,
                    K::MakeCancel => 3,
                    K::End => 9,
                    K::Error(raw) => raw,
                };
                let _ = event_tx.send(AgentEvent::TradeResult {
                    id: res.unique_no,
                    act_index: res.act_index,
                    kind,
                });
            }
        }
        s2c::ITEM_TRADE_LIST | s2c::ITEM_TRADE_MYLIST => {
            let mine = sub.opcode == s2c::ITEM_TRADE_MYLIST;
            let slot = if mine {
                decode::TradeSlot::decode_mine(sub.data)
            } else {
                decode::TradeSlot::decode_theirs(sub.data)
            };
            if let Ok(slot) = slot.inspect_err(|e| warn_decode_err(sub.opcode, e)) {
                let _ = event_tx.send(AgentEvent::TradeSlot {
                    mine,
                    trade_index: slot.trade_index,
                    item_no: slot.item_no,
                    count: slot.count,
                    inv_index: slot.inv_index,
                });
            }
        }
        s2c::COMBINE_ANS => {
            if let Ok(answer) = decode::CombineAnswer::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(?answer, "s2c 0x06F synthesis result");
                // The reference prints a success after the skill-up line that
                // follows it in the datagram; a failure keeps its order.
                let lines = sysmes.synthesis_lines(&answer);
                sysmes.route_synthesis_lines(synthesis::is_success(answer.result), lines, event_tx);
                let _ = event_tx.send(AgentEvent::SynthesisResultReceived {
                    result: answer.result,
                    grade: answer.grade,
                    count: answer.count,
                    item_no: answer.item_no,
                    crystal: answer.crystal,
                    materials: answer.materials,
                });
            }
        }
        s2c::COMBINE_INF => {
            if let Ok(info) = decode::CombineInfo::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(?info, "s2c 0x070 synthesis result of another player");
                for line in sysmes.observer_lines(&info) {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
        }
        s2c::BAZAAR_SHOPPING => {
            if let Some(line) = decode_bazaar_shopping_line(sub.data) {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
        }
        s2c::EQUIP_INSPECT => match decode::EquipInspect::decode(sub.data) {
            Ok(decode::EquipInspect::Equipment(eq)) => {
                let _ = event_tx.send(AgentEvent::CheckEquipReceived {
                    target_id: eq.unique_no,
                    act_index: eq.act_index,
                    items: eq
                        .items
                        .iter()
                        .map(|i| (i.equip_kind, i.item_no, i.augment_header))
                        .collect(),
                });
            }
            Ok(decode::EquipInspect::General(g)) => {
                let _ = event_tx.send(AgentEvent::CheckGeneralReceived {
                    target_id: g.unique_no,
                    act_index: g.act_index,
                    main_job: g.main_job,
                    sub_job: g.sub_job,
                    main_job_lv: g.main_job_lv,
                    sub_job_lv: g.sub_job_lv,
                    master_lv: g.master_lv,
                    linkshell: g.linkshell_name(),
                    linkshell_icon: (g.linkshell_item_no != 0).then(|| {
                        kuluu_snapshot::CheckLinkshellIcon {
                            item_id: g.linkshell_item_no,
                            rgb: g.linkshell_icon_rgb(),
                        }
                    }),
                    ballista: Some(kuluu_snapshot::CheckBallista {
                        chevrons: g.ballista.chevron_count,
                        second_mark: g.ballista.second_mark(),
                        team: g.ballista.team,
                    }),
                });
                for line in sysmes.check_ballista_lines(&g.ballista) {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, body_len = sub.data.len(), "0x0C9 EQUIP_INSPECT decode failed");
            }
        },
        s2c::INSPECT_MESSAGE => match decode::InspectMessage::decode(sub.data) {
            Ok(m) => {
                tracing::debug!(name = %m.name, own = m.own, "s2c 0x0CA inspect message");
                // The server also sends the player's own message at zone
                // entry, and the reference prints no title line for it.
                if let Some(line) = (!m.own)
                    .then(|| sysmes.title_line(&m.name, m.title))
                    .flatten()
                {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
                let _ = event_tx.send(AgentEvent::CheckMessageReceived {
                    name: m.name,
                    message: m.message,
                    own: m.own,
                });
            }
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::BAZAAR_LIST => match decode::BazaarListItem::decode(sub.data) {
            Ok(row) => {
                let _ = event_tx.send(AgentEvent::BazaarItemReceived {
                    index: row.index,
                    item_no: row.item_no,
                    quantity: row.quantity,
                    price: row.price,
                    tax_rate: row.tax_rate,
                });
            }
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::BAZAAR_BUY => match decode::BazaarBuy::decode(sub.data) {
            Ok(buy) => {
                let _ = event_tx.send(AgentEvent::BazaarBuyResult {
                    ok: buy.state == decode::BazaarBuyState::Ok,
                    seller: buy.seller,
                });
            }
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::BAZAAR_CLOSE => match decode::BazaarClose::decode(sub.data) {
            Ok(_) => {
                let _ = event_tx.send(AgentEvent::BazaarClosed { server: true });
            }
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::BAZAAR_SELL => match decode::BazaarSell::decode(sub.data) {
            Ok(sell) => {
                let _ = event_tx.send(AgentEvent::BazaarSoldToOther {
                    buyer: sell.buyer,
                    index: sell.index,
                    quantity: sell.quantity,
                });
            }
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::BAZAAR_SALE => match decode::BazaarSale::decode(sub.data) {
            Ok(sale) => {
                // The seller's sale notice is system message 92, composed
                // from the install's table so the item name stays green.
                for line in sysmes
                    .bazaar_sale_line(sale.item_no, sale.quantity, &sale.buyer)
                    .unwrap_or_default()
                {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        _ => return false,
    }
    true
}
