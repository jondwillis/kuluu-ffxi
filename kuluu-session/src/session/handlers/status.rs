//! Server-to-client `status` packet handlers.

use super::super::*;
use crate::state::MissionLogUpdate;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[
    s2c::MAP_GROUP,
    s2c::FISH,
    s2c::CLISTATUS,
    s2c::MISSION,
    s2c::ROE_ACTIVELOG,
    s2c::ROE_UNITY,
    s2c::ROE_LOG,
    s2c::CLISTATUS2,
    s2c::MISCDATA,
    s2c::JOB_POINT_LEVELS,
    s2c::MERIT_LIST,
    s2c::ALTER_EGO_POINTS,
    s2c::CELESTITE_TABLE,
    s2c::BATTLEFIELD,
    s2c::DUNGEON,
    s2c::CHOCOBO_TOTEBOARD,
    s2c::CHOCOBO_LIST,
    s2c::GM_ANSWER,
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
        self_char_id,
        mog,
        vana_clock,
        main_job,
        unity_requests,
        gm_answer,
        ..
    } = ctx;
    let self_char_id = *self_char_id;
    match sub.opcode {
        s2c::MAP_GROUP => {
            if let Ok(member) =
                decode::MapGroup::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::MapGroupMember {
                    id: member.unique_no,
                    zone: member.zone,
                    pos: Vec3 {
                        x: member.x,
                        y: member.y,
                        z: member.z,
                    },
                });
            }
        }
        s2c::GM_ANSWER => {
            if let Some((id, text)) = gm_answer.take(sub.data) {
                let _ = event_tx.send(AgentEvent::GmAnswerReceived { id, text });
            }
        }
        s2c::FISH => {
            if let Ok(f) =
                decode::FishPacket::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::FishHooked { params: f.into() });
            }
        }
        s2c::CLISTATUS => {
            if let Ok(cs) =
                decode::CliStatus::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                main_job.store(cs.mjob_no, std::sync::atomic::Ordering::Relaxed);
                if self_char_id != 0 {
                    let _ = event_tx.send(AgentEvent::SelfCliStatusJobsReceived {
                        char_id: self_char_id,
                        jobs: kuluu_snapshot::CliStatusJobContext {
                            main_job: cs.mjob_no,
                            main_level: cs.mjob_lv,
                            sub_job: cs.sjob_no,
                            sub_level: cs.sjob_lv,
                        },
                    });
                    let _ = event_tx.send(AgentEvent::SelfCliStatusMainJobReceived {
                        char_id: self_char_id,
                        main_job: cs.mjob_no,
                    });
                }
                mog.nation = Some(cs.nation);
                if let Ok(evaluation) = ffxi_proto::unity_info::UnityEvaluation::decode(sub.data) {
                    let _ = event_tx.send(AgentEvent::UnityEvaluationReceived { evaluation });
                }
                let _ = event_tx.send(AgentEvent::CharStatsUpdated {
                    stats: crate::state::CharStatsRaw {
                        hp_max: cs.hp_max,
                        mp_max: cs.mp_max,
                        bp_base: cs.bp_base,
                        bonus: cs.bp_adj,
                        attack: cs.attack,
                        defense: cs.defense,
                        resist: cs.def_elem,
                        ilvl: cs.ilvl,
                        exp: cs.exp_now,
                        exp_next: cs.exp_next,
                        su_level: cs.su_lv,
                        nation: cs.nation,
                        rank: cs.rank,
                        title_id: cs.title,
                        rank_points: cs.rank_points,
                        home_point_zone: cs.home_point_zone,
                        mastery_job: cs.mastery.job_no,
                        master_level: cs.mastery.level,
                        mastery_flags: cs.mastery.flags,
                        exemplar_points: cs.mastery.exemplar_points,
                        exemplar_next: cs.mastery.exemplar_next,
                    },
                });
            }
        }
        s2c::MISSION => {
            if let Ok(Some(page)) = decode::MissionLogPage::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::MissionLogReceived(mission_log_update(page)));
            }
            if let Ok(Some(page)) = decode::QuestLogPage::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::QuestLogReceived {
                    completed: page.completed,
                    area: page.area,
                    bits: page.bits,
                });
            }
        }
        s2c::ROE_ACTIVELOG => {
            if let Ok(log) = decode::RoeActiveLog::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::RoeActiveLogReceived {
                    log: roe_active_log(&log),
                });
            }
        }
        s2c::ROE_UNITY => {
            unity_requests.observe_records();
            if let Ok(c) = decode::RoeCurrencies::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::RoeCurrenciesReceived {
                    currencies: kuluu_snapshot::RoeCurrencies {
                        sparks: c.sparks,
                        deeds: c.deeds,
                        plaudits: c.plaudits,
                        unity_daily_index: c.unity_daily_index,
                        unity_weekly_index: c.unity_weekly_index,
                    },
                });
            }
        }
        s2c::ROE_LOG => {
            if let Ok(p) = decode::RoeCompletedPage::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::RoeCompletedPageReceived {
                    page: p.page,
                    bits: p.bits.to_vec(),
                });
            }
        }
        s2c::CLISTATUS2 => {
            if let Ok(cs) =
                decode::CliStatus2::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::SkillsUpdated {
                    skill_base: cs.skill_base.to_vec(),
                });
            }
        }
        s2c::DUNGEON => match ffxi_proto::maze::Unlocks::decode(sub.data) {
            Some(unlocks) => {
                let _ = event_tx.send(AgentEvent::MazeUnlocksReceived(
                    kuluu_snapshot::MazeUnlocks {
                        vouchers: unlocks.vouchers,
                        runes: unlocks.runes,
                    },
                ));
            }
            None => tracing::warn!(len = sub.data.len(), "s2c 0x0AD: short Maze unlock sets"),
        },
        s2c::JOB_POINT_LEVELS => {
            if let Ok(entries) = ffxi_proto::progression::JobPointEntry::decode_list(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::JobPointLevelsReceived { entries });
            }
        }
        s2c::MERIT_LIST => {
            if let Ok(entries) = ffxi_proto::progression::MeritEntry::decode_list(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::MeritLevelsReceived { entries });
            }
        }
        s2c::ALTER_EGO_POINTS => {
            if let Ok(points) = ffxi_proto::alter_ego::AlterEgoPoints::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::AlterEgoPointsReceived {
                    points: Box::new(points),
                });
            }
        }
        s2c::CELESTITE_TABLE => {
            if let Ok(table) = ffxi_proto::trust_ascension::CelestiteTable::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::CelestiteTableReceived {
                    table: Box::new(table),
                });
            }
        }
        s2c::MISCDATA => {
            unity_requests.observe_misc(sub.data);
            if let Ok(Some(record)) = ffxi_proto::unity_info::RankingRecord::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::UnityRankingReceived { record });
            }
            if let Ok(Some(words)) = ffxi_proto::map_marker_masks::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::MapMarkerMasksReceived { words });
            }
            if let Ok(Some(merit)) = ffxi_proto::progression::MeritBalances::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::MeritBalancesReceived { merit });
            }
            if let Ok(Some(points)) = ffxi_proto::progression::JobPointBalances::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::JobPointBalancesReceived {
                    points: Box::new(points),
                });
            }
            if let Ok(Some(misc)) = ffxi_proto::monstrosity::MonstrosityMisc::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::MonstrosityMiscReceived {
                    misc: Box::new(misc),
                });
            }
            if self_char_id != 0 {
                if let Some(operands) = decode::MiscDataJobOperands::decode(sub.data) {
                    let _ = event_tx.send(AgentEvent::SelfJobSupplementReceived {
                        char_id: self_char_id,
                        operands: operands.words,
                    });
                }
            }
            if let Some(slots) = decode_miscdata_status_icons(
                sub.data,
                vana_clock.now(std::time::Instant::now()),
                now_unix_secs(),
            ) {
                let icons = status_icons_event(&slots);
                let _ = event_tx.send(AgentEvent::StatusTimerSlotsReceived { slots });
                let _ = event_tx.send(icons);
            }
        }
        s2c::CHOCOBO_TOTEBOARD => {
            if let Ok(board) = decode::ChocoboToteboard::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::ChocobetToteboard {
                    race: kuluu_snapshot::ChocobetRace {
                        number: board.race_number,
                        grade: board.grade,
                    },
                    odds: board.odds.to_vec(),
                });
            }
        }
        s2c::CHOCOBO_LIST => {
            if let Ok(list) = decode::ChocoboList::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if let Some(list) = chocobet_list_update(list) {
                    let _ = event_tx.send(AgentEvent::ChocobetList { list });
                }
            }
        }
        s2c::BATTLEFIELD => {
            if let Ok(packet) = decode::ObjectiveUtility::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let countdown_ends_unix_ms = objective_countdown_end_ms(
                    &packet,
                    vana_clock.now(std::time::Instant::now()),
                    now_unix_ms(),
                );
                let _ = event_tx.send(AgentEvent::ObjectiveUtilityReceived {
                    packet: Box::new(packet),
                    countdown_ends_unix_ms,
                });
            }
        }
        // Treasure pool: 0x0D2 places an item (and/or gil) in a slot, 0x0D3
        // reports a lot, a win, or a loss against one.
        _ => return false,
    }
    true
}

fn chocobet_list_update(list: decode::ChocoboList) -> Option<kuluu_snapshot::ChocobetListUpdate> {
    use kuluu_snapshot::ChocobetListUpdate as Update;
    Some(match list {
        decode::ChocoboList::Race { .. } => Update::Race,
        decode::ChocoboList::Stats { start, entrants } => Update::Stats {
            start,
            entrants: entrants
                .iter()
                .map(|stats| kuluu_snapshot::ChocobetEntrant {
                    name: String::new(),
                    ranks: stats.ranks,
                    gender: stats.gender,
                    color: stats.color,
                    weather: stats.weather,
                    abilities: stats.abilities,
                    order: stats.order,
                })
                .collect(),
        },
        decode::ChocoboList::Names { start, names } => Update::Names { start, names },
        decode::ChocoboList::End => return None,
    })
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The local Unix millisecond at which a 0x075 countdown reaches zero. The
/// packet's `Timestamp + Duration` is a server second on the same epoch as
/// `vana_now`, so the remaining time is measured against the server clock
/// once and then runs on the local clock.
fn objective_countdown_end_ms(
    packet: &decode::ObjectiveUtility,
    vana_now: u32,
    now_unix_ms: u64,
) -> u64 {
    let end = i64::from(packet.timestamp) + i64::from(packet.duration);
    let remaining_ms = (end - i64::from(vana_now)).max(0) as u64 * 1000;
    now_unix_ms + remaining_ms
}

fn mission_log_update(page: decode::MissionLogPage) -> MissionLogUpdate {
    use decode::MissionBlock;
    match page {
        decode::MissionLogPage::Current(port) => {
            MissionLogUpdate::Current(kuluu_snapshot::MissionCurrent {
                nation: port.nation,
                nation_mission: port.nation_mission,
                zilart: port.zilart,
                promathia: port.promathia,
                promathia_chapters: port.promathia_chapters,
                addons: port.addons,
                declined: port.declined,
                adoulin: port.adoulin,
                rhapsodies: port.rhapsodies,
            })
        }
        decode::MissionLogPage::Completed { block, bits } => match block {
            MissionBlock::Nations => MissionLogUpdate::Nations(bits),
            MissionBlock::AhtUrhganWings => MissionLogUpdate::AhtUrhganWings(bits),
            MissionBlock::CampaignLow => MissionLogUpdate::Campaign { high: false, bits },
            MissionBlock::CampaignHigh => MissionLogUpdate::Campaign { high: true, bits },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_countdown_end_is_the_server_remaining_time_from_now() {
        let mut packet = decode::ObjectiveUtility::decode(&[0; 168]).unwrap();
        packet.timestamp = 1_000;
        packet.duration = 600;
        assert_eq!(objective_countdown_end_ms(&packet, 1_100, 5_000), 505_000);
        assert_eq!(objective_countdown_end_ms(&packet, 1_700, 5_000), 5_000);
    }
}
