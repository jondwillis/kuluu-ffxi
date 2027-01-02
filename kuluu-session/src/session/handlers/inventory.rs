//! Server-to-client `inventory` packet handlers.

use super::super::*;
use crate::state::ExdataHelpLine;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[
    s2c::CURRENCIES_1,
    s2c::CURRENCIES_2,
    s2c::TROPHY_LIST,
    s2c::TROPHY_SOLUTION,
    s2c::SCENARIO_ITEM,
    s2c::ITEM_MAX,
    s2c::ITEM_SAME,
    s2c::ITEM_NUM,
    s2c::ITEM_LIST,
    s2c::ITEM_ATTR,
    s2c::ITEM_SUBCONTAINER,
    s2c::ITEM_SEARCH_RESULT,
    s2c::EQUIP_CLEAR,
    s2c::EQUIP_LIST,
    s2c::EQUIPSET_VALID,
];

/// s2c 0x026: the gear of a placed mannequin.
fn send_mannequin_look(sub: &framing::SubPacket<'_>, event_tx: &EventSender) {
    if let Ok(look) =
        decode::ItemSubContainer::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
    {
        let _ = event_tx.send(AgentEvent::InventoryUpdated {
            container: look.category,
            update: InventoryUpdate::MannequinLook {
                index: look.index,
                words: look.words,
            },
        });
    }
}

fn equipment_detail_changed(
    a: &decode::ItemAttr,
    root: Option<&ffxi_dat::DatRoot>,
    zone_name: impl FnOnce(u16) -> Option<String>,
) -> InventoryUpdate {
    InventoryUpdate::EquipmentDetailChanged {
        index: a.index,
        item_no: a.item_no,
        help_line: hourglass_help_line(
            a.item_no,
            &a.extdata,
            zone_name,
            crate::event_dialog::local_utc_offset_secs(),
        )
        .or_else(|| linkshell_help_line(a.item_no, &a.extdata))
        .or_else(|| {
            ticket_help_line(a.item_no, &a.extdata, root).map(|line| ExdataHelpLine {
                line,
                item_type: None,
                greyed: false,
            })
        })
        .or_else(|| fish_help_line(&a.extdata)),
        words: decode::AugmentExtdata::decode(&a.extdata).map(|x| x.words),
        escutcheon: decode::EscutcheonExtdata::decode(a.item_no, &a.extdata).map(|data| {
            kuluu_snapshot::EscutcheonProgress {
                hundredths: data.hundredths,
                penalty: data.penalty,
                objective: data.objective,
            }
        }),
        augment_header: decode::detail_extdata(a.item_no, &a.extdata),
        signature: decode::SignatureExtdata::decode(a.item_no, &a.extdata).map(|signature| {
            kuluu_snapshot::ItemSignatureNames {
                name: signature.name,
                furnishing_name: signature.furnishing_name,
            }
        }),
    }
}

/// The measurement line of a contest fish. Only an item of the fish DAT type
/// reads this exdata, so the line carries that type for the reader.
fn fish_help_line(extdata: &[u8]) -> Option<ExdataHelpLine> {
    let fish = decode::FishMeasure::decode(extdata)?;
    Some(ExdataHelpLine {
        line: fish.help_line(),
        item_type: Some(decode::FishMeasure::ITEM_TYPE),
        greyed: false,
    })
}

/// What a Perpetual Hourglass shows for a zero end time. Static lead, not
/// observed (docs/einherjar-entry-research-20261202.md).
const HOURGLASS_NO_TIME: &str = "----/--/-- --:--:--";

/// The item help's extra line for a Perpetual Hourglass: the short name of the
/// zone and the end time in the player's time, such as
/// "<DynamisSan : 2026, Nov. 29 17:23:20>". The name is empty without the
/// area-name table.
fn hourglass_help_line(
    item_no: u16,
    extdata: &[u8; 24],
    zone_name: impl FnOnce(u16) -> Option<String>,
    utc_offset_secs: i32,
) -> Option<ExdataHelpLine> {
    let hourglass = decode::HourglassExdata::decode(item_no, extdata)?;
    let end = (hourglass.end_time != 0)
        .then(|| {
            chrono::DateTime::from_timestamp(
                i64::from(hourglass.end_time) + i64::from(utc_offset_secs),
                0,
            )
        })
        .flatten()
        .map_or_else(
            || HOURGLASS_NO_TIME.to_string(),
            |t| crate::event_dialog::earth_time_string(&t.naive_utc()),
        );
    let name = zone_name(hourglass.zone_id).unwrap_or_default();
    Some(ExdataHelpLine {
        line: format!("<{name} : {end}>"),
        item_type: None,
        greyed: hourglass.is_void(),
    })
}

/// The item help's extra line for a linkshell item, such as "<Surveyls>". The
/// reference showed it for a Linkshell and a Linkpearl
/// (docs/static-alias-sample-survey-8d0c-w58-20261208.json, result item5inf);
/// the Pearlsack line is not observed.
fn linkshell_help_line(item_no: u16, extdata: &[u8; 24]) -> Option<ExdataHelpLine> {
    if !ffxi_proto::self_chat::NAMED_LINKSHELL_ITEMS.contains(&item_no) {
        return None;
    }
    let name = ffxi_proto::self_chat::linkshell_item_name(extdata)?;
    (!name.is_empty()).then(|| ExdataHelpLine {
        line: format!("<{name}>"),
        item_type: None,
        greyed: false,
    })
}

/// The item help's extra line for a Chocobet ticket, whose grade names a race from the
/// client's race-name table.
fn ticket_help_line(
    item_no: u16,
    extdata: &[u8],
    root: Option<&ffxi_dat::DatRoot>,
) -> Option<String> {
    let ticket = decode::ChocoboTicket::decode(item_no, extdata)?;
    let names = root.and_then(ffxi_dat::race_names::open_race_names);
    let name = names
        .as_deref()
        .and_then(|names| names.get(usize::from(ticket.grade)));
    Some(ticket.help_line(name.map_or("", String::as_str)))
}

/// Handles one sub-packet. Returns false when the opcode is not one of [`OPCODES`].
pub(super) fn handle(
    sub: &framing::SubPacket<'_>,
    ctx: &mut MapConnectionContext,
    _autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    _chat_receipts: &mut ChatReceiptScope,
) -> bool {
    let MapConnectionContext {
        event_tx,
        character_name: self_char_name,
        name_cache,
        sysmes_resolver: sysmes,
        treasure_pool: pool,
        mog,
        npc_name_resolver,
        ..
    } = ctx;
    let self_char_name = self_char_name.as_str();
    match sub.opcode {
        s2c::CURRENCIES_1 | s2c::CURRENCIES_2 => {
            let page = if sub.opcode == s2c::CURRENCIES_2 {
                2
            } else {
                1
            };
            let _ = event_tx.send(AgentEvent::CurrenciesUpdated {
                page,
                body: sub.data.to_vec(),
            });
        }
        s2c::TROPHY_LIST => treasure::handle_trophy_list(
            sub.data,
            event_tx,
            sysmes,
            pool,
            name_cache,
            self_char_name,
        ),
        s2c::TROPHY_SOLUTION => {
            treasure::handle_trophy_solution(sub.data, event_tx, sysmes, pool, self_char_name)
        }
        s2c::SCENARIO_ITEM => {
            if let Ok(ki) = decode::ScenarioItem::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if let Some(table) = mog.key_item_tables.get_mut(ki.table_index as usize) {
                    *table = KeyItemTableFlags {
                        received: true,
                        get_flags: ki.get_flags,
                        look_flags: ki.look_flags,
                    };
                }
                let _ = event_tx.send(AgentEvent::KeyItemsUpdated {
                    table_index: ki.table_index,
                    ids: ki.owned_key_item_ids(),
                    seen_ids: ki.seen_key_item_ids(),
                });
            }
        }
        s2c::ITEM_MAX => {
            if let Ok(m) =
                decode::ItemMax::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let summary: Vec<String> = m
                    .capacities
                    .iter()
                    .enumerate()
                    .filter(|(_, &c)| c != 0)
                    .map(|(i, c)| format!("c{}={}", i, c))
                    .collect();
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::Debug,
                        sender: "client".into(),
                        text: format!("Bag capacities: {}", summary.join(", ")),
                        server_ts: 0,
                        relation: None,
                        result: None,
                        battle: None,
                    },
                });
                let _ = event_tx.send(AgentEvent::StorageAccessUpdated {
                    facts: kuluu_snapshot::StorageAccessFacts {
                        legacy_display_capacities: m.legacy_display_capacities.to_vec(),
                        satchel_selectable: m.satchel_selectable,
                        locker_access: m.locker_access,
                    },
                });
                let _ = event_tx.send(AgentEvent::InventoryUpdated {
                    container: 0,
                    update: InventoryUpdate::Capacities {
                        capacities: m.capacities.to_vec(),
                    },
                });
            }
        }
        s2c::ITEM_SAME => {
            if let Ok(s) =
                decode::ItemSame::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if matches!(s.state, decode::ItemSameState::AllLoaded) {
                    let _ = event_tx.send(AgentEvent::InventoryReady);
                }
            }
        }
        s2c::ITEM_NUM => {
            if let Ok(n) =
                decode::ItemNum::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::Debug,
                        sender: "client".into(),
                        text: format!(
                            "📦 Qty: cat={} slot={} qty→{}{}",
                            n.category,
                            n.index,
                            n.quantity,
                            if n.lock_flg != 0 { " [locked]" } else { "" },
                        ),
                        server_ts: 0,
                        relation: None,
                        result: None,
                        battle: None,
                    },
                });
                if n.quantity == 0 {
                    mog.hold(n.category, n.index, 0);
                }
                let _ = event_tx.send(AgentEvent::InventoryUpdated {
                    container: n.category,
                    update: InventoryUpdate::QuantityChanged {
                        index: n.index,
                        quantity: n.quantity,
                        locked: n.lock_flg != 0,
                        lock_flg: n.lock_flg,
                    },
                });
            }
        }
        s2c::ITEM_LIST => {
            if let Ok(l) =
                decode::ItemList::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::Debug,
                        sender: "client".into(),
                        text: format!(
                            "📦 Slot: cat={} slot={} item=#{} qty={}",
                            l.category, l.index, l.item_no, l.quantity,
                        ),
                        server_ts: 0,
                        relation: None,
                        result: None,
                        battle: None,
                    },
                });
                mog.hold(l.category, l.index, l.item_no);
                let _ = event_tx.send(AgentEvent::InventoryUpdated {
                    container: l.category,
                    update: InventoryUpdate::SlotChanged {
                        slot: ItemSlot {
                            index: l.index,
                            item_no: l.item_no,
                            quantity: l.quantity,
                            locked: l.lock_flg != 0,
                            unselectable: slot_unselectable(l.lock_flg),
                            lock_flg: l.lock_flg,

                            price: 0,
                            charges_remaining: None,
                            next_use_vana_ts: None,
                            use_delay_end_vana_ts: None,
                            ready: None,
                        },
                    },
                });
            }
        }
        s2c::ITEM_ATTR => {
            if let Ok(a) =
                decode::ItemAttr::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::debug!(
                    target: "inventory",
                    category = a.category,
                    index = a.index,
                    item = a.item_no,
                    quantity = a.quantity,
                    price = a.price,
                    "item attribute"
                );
                mog.hold(a.category, a.index, a.item_no);
                let ci = a.charge_info();
                let _ = event_tx.send(AgentEvent::InventoryUpdated {
                    container: a.category,
                    update: InventoryUpdate::SlotChanged {
                        slot: ItemSlot {
                            index: a.index,
                            item_no: a.item_no,
                            quantity: a.quantity,
                            locked: a.lock_flg != 0,
                            unselectable: slot_unselectable(a.lock_flg),
                            lock_flg: a.lock_flg,
                            price: a.price,
                            charges_remaining: ci.map(|c| c.charges),
                            next_use_vana_ts: ci.map(|c| c.next_use_vana_ts),
                            use_delay_end_vana_ts: ci.map(|c| c.use_delay_end_vana_ts),
                            ready: ci.map(|c| c.ready),
                        },
                    },
                });
                let _ = event_tx.send(AgentEvent::InventoryUpdated {
                    container: a.category,
                    update: equipment_detail_changed(
                        &a,
                        npc_name_resolver.root.as_deref(),
                        |zone| sysmes.area_short_name(zone).map(str::to_owned),
                    ),
                });
                if ffxi_proto::maze::tabula_editable(a.item_no).is_some() {
                    let _ = event_tx.send(AgentEvent::InventoryUpdated {
                        container: a.category,
                        update: InventoryUpdate::MazeTabulaChanged {
                            index: a.index,
                            item_no: a.item_no,
                            exdata: a.extdata,
                        },
                    });
                }
                if crate::furnishing::is_furnishing_item(a.item_no) {
                    let _ = event_tx.send(AgentEvent::InventoryUpdated {
                        container: a.category,
                        update: InventoryUpdate::FurnishingChanged {
                            index: a.index,
                            item_no: a.item_no,
                            placement: crate::furnishing::placement(&a),
                        },
                    });
                }
            }
        }
        s2c::ITEM_SUBCONTAINER => send_mannequin_look(sub, event_tx),
        s2c::ITEM_SEARCH_RESULT => {
            let item = sub
                .data
                .get(..4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .and_then(|id| u16::try_from(id).ok())
                .unwrap_or(0);
            for line in
                item_search_lines(sysmes, &mog.containers_holding(item), item, self_char_name)
            {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
        }
        s2c::EQUIPSET_VALID => match decode_equipset_valid(sub.data) {
            Some(pieces) => {
                let _ = event_tx.send(AgentEvent::EquipSetChecked { pieces });
            }
            None => tracing::warn!(len = sub.data.len(), "short 0x116 EQUIPSET_VALID"),
        },
        s2c::EQUIP_CLEAR => {
            let _ = event_tx.send(AgentEvent::EquipCleared);
        }
        s2c::EQUIP_LIST => {
            if let Ok(e) =
                decode::EquipList::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::EquipUpdated {
                    slot: e.equip_slot,
                    container: e.container,
                    container_index: e.container_index,
                });
            }
        }
        // Self's appearance channel: LSB skips the owning char in every
        // ENTITY_UPDATE/SPAWN broadcast (vendor/server/src/map/zone_entities.cpp
        // `CZoneEntities::UpdateEntityPacket`), so a player never receives a
        // 0x00D CHAR_PC about itself. 0x051 is what it gets instead — at zone-in
        // (packets/c2s/0x00a_login.cpp GP_CLI_COMMAND_LOGIN::process), on gameok (c2s/0x00c_gameok.cpp GP_CLI_COMMAND_GAMEOK::process)
        // and on every equip/lockstyle/head-toggle change
        // (entities/charentity.cpp CCharEntity::flushEquipChanges, c2s/0x053_lockstyle.cpp GP_CLI_COMMAND_LOCKSTYLE::process,
        // c2s/0x0dc_config.cpp GP_CLI_COMMAND_CONFIG::process).
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const PST: i32 = -8 * 3600;

    /// Case G1 of docs/message-codes-item-help-paired-observations-20261202.json.
    const G1: [u8; 24] = [
        0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, 0xD0, 0x0C, 0x6B, 0x00, 0xC9, 0x0C,
        0x6B, 0xB9, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];

    fn stub_zone(zone: u16) -> Option<String> {
        (zone == 185).then(|| "DynamisSan".to_string())
    }

    fn line(item_no: u16, extdata: &[u8; 24]) -> Option<ExdataHelpLine> {
        hourglass_help_line(item_no, extdata, stub_zone, PST)
    }

    #[test]
    fn hourglass_line_names_the_zone_and_the_local_end_time() {
        assert_eq!(
            line(decode::PERPETUAL_HOURGLASS_ITEM, &G1),
            Some(ExdataHelpLine {
                line: "<DynamisSan : 2026, Nov. 29 17:23:20>".to_string(),
                item_type: None,
                greyed: false,
            })
        );
    }

    /// Static leads from docs/einherjar-entry-research-20261202.md; neither the
    /// zero time nor the void grey is observed.
    #[test]
    fn hourglass_line_unobserved_zero_time_and_void() {
        let mut zero = G1;
        zero[8..12].fill(0);
        assert_eq!(
            line(decode::PERPETUAL_HOURGLASS_ITEM, &zero)
                .expect("a line")
                .line,
            "<DynamisSan : ----/--/-- --:--:-->"
        );
        let mut void = G1;
        void[2] = 0;
        let void = line(decode::PERPETUAL_HOURGLASS_ITEM, &void).expect("a line");
        assert_eq!(void.line, "<DynamisSan : 2026, Nov. 29 17:23:20>");
        assert!(void.greyed);
    }

    #[test]
    fn another_item_gets_no_hourglass_line() {
        assert_eq!(line(4096, &G1), None);
    }

    #[test]
    fn linkshell_items_name_their_shell() {
        let mut extdata = [0u8; 24];
        extdata[9..].copy_from_slice(
            &ffxi_proto::self_chat::encode_linkshell_item_name("Surveyls").expect("a name"),
        );
        for item_no in [0x201, 0x202, 0x203] {
            assert_eq!(
                linkshell_help_line(item_no, &extdata),
                Some(ExdataHelpLine {
                    line: "<Surveyls>".to_string(),
                    item_type: None,
                    greyed: false,
                })
            );
        }
        assert_eq!(linkshell_help_line(0x200, &extdata), None);
        assert_eq!(linkshell_help_line(4096, &extdata), None);
        assert_eq!(linkshell_help_line(0x201, &[0; 24]), None);
    }
}
