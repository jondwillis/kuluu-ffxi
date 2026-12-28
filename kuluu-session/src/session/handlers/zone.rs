//! Server-to-client `zone` packet handlers.

use super::super::*;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[
    s2c::ENTERZONE,
    s2c::MUSIC,
    s2c::MUSIC_VOLUME,
    s2c::CONQUEST,
    s2c::INFLUENCE,
    s2c::WEATHER,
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
        zone_songs,
        conquest_awaiting,
        ..
    } = ctx;
    match sub.opcode {
        s2c::ENTERZONE => {
            if let Ok(visited) = decode::VisitedZones::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::ZonesVisitedReceived {
                    bits: visited.bytes().to_vec(),
                });
            }
        }
        s2c::MUSIC => {
            zone_songs.take_packet(sub.data);
            if let Some((slot, track_id)) = crate::zone_songs::music_packet(sub.data) {
                tracing::info!(slot, track_id, "0x05F MUSIC packet");
                let _ = event_tx.send(AgentEvent::MusicChanged { slot, track_id });
            }
        }
        s2c::MUSIC_VOLUME => {
            if let Ok(music) = decode::MusicVolume::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let volume = music.volume.min(u16::from(ffxi_event::MUSIC_VOLUME_MAX)) as u8;
                tracing::info!(
                    fade_frames = music.fade_frames,
                    volume,
                    "0x060 MUSIC_VOLUME packet"
                );
                let _ = event_tx.send(AgentEvent::MusicVolumeChanged {
                    slot: kuluu_snapshot::MUSIC_LIVE_STREAM_SLOT,
                    volume,
                    fade_frames: music.fade_frames,
                });
            }
        }
        s2c::CONQUEST => {
            if let Ok(response) = decode::ConquestResponse::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if !std::mem::take(conquest_awaiting) {
                    tracing::info!("s2c 0x05E with no request awaiting it; dropped");
                    return true;
                }
                use decode::ConquestControl as Source;
                use kuluu_snapshot::ConquestControl as Target;
                let controls = response.controls.map(|value| match value {
                    Source::Neutral => Target::Neutral,
                    Source::SanDOria => Target::SanDOria,
                    Source::Bastok => Target::Bastok,
                    Source::Windurst => Target::Windurst,
                    Source::Beastmen => Target::Beastmen,
                    Source::Unknown(raw) => Target::Unknown(raw),
                });
                let _ = event_tx.send(AgentEvent::ConquestUpdated {
                    data: kuluu_snapshot::ConquestData {
                        ranks: response.ranks,
                        controls,
                        influence: response.influence,
                        current_shares: response.current_shares,
                        points: response.points,
                        tally_days: response.tally_days,
                        besieged: decode::BesiegedRegionInfo::decode(sub.data).map(besieged_info),
                    },
                });
            }
        }
        s2c::INFLUENCE => {
            if let Ok(Some(packet)) = decode::CampaignInfluencePacket::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::CampaignInfluenceReceived {
                    zone_offset: packet.zone_offset,
                    completes_table: packet.completes_table(),
                    allied_notes: packet.allied_notes,
                    controlled: packet.controlled,
                    nations: packet.nations.map(|n| kuluu_snapshot::CampaignNation {
                        reconnaissance: n.reconnaissance,
                        morale: n.morale,
                        prosperity: n.prosperity,
                    }),
                    zones: packet.zones.into_iter().map(campaign_zone).collect(),
                });
            }
            if let Ok(Some(packet)) = decode::ColonizationPacket::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::ColonizationReceived {
                    data: kuluu_snapshot::ColonizationInfo {
                        coalition_ranks: packet.coalition_ranks,
                        areas: packet.areas.map(|a| kuluu_snapshot::ColonizationArea {
                            rate: a.rate,
                            bivouacs: a.bivouacs,
                            bivouacs_max: a.bivouacs_max,
                        }),
                        bayld: packet.bayld,
                    },
                });
            }
        }
        s2c::WEATHER => {
            if let Ok(w) = decode::WeatherPacket::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                // The server picks the fade length per change, so paired weather trials
                // need it from the log to compare onset timing.
                tracing::info!(
                    weather_number = w.weather_number,
                    offset_time = w.offset_time,
                    "0x057 weather change"
                );
                let _ = event_tx.send(AgentEvent::WeatherUpdated {
                    weather_number: w.weather_number,
                    transition_minutes: w.offset_time,
                });
            }
        }
        _ => return false,
    }
    true
}

fn besieged_info(info: decode::BesiegedRegionInfo) -> kuluu_snapshot::BesiegedInfo {
    kuluu_snapshot::BesiegedInfo {
        al_zahbi_orders: info.al_zahbi_orders,
        astral_candescence: info.astral_candescence,
        strongholds: info
            .strongholds
            .map(|s| kuluu_snapshot::BesiegedStronghold {
                overview_level: s.overview_level,
                overview_orders: s.overview_orders,
                orders: s.orders,
                forces: s.forces,
                level: s.level,
                counts: s.counts,
            }),
        imperial_standing: info.imperial_standing,
    }
}

fn campaign_zone(z: decode::CampaignZoneRecord) -> kuluu_snapshot::CampaignZone {
    kuluu_snapshot::CampaignZone {
        battle: z.battle,
        owner: z.owner,
        fortifications: z.fortifications,
        fortifications_max: z.fortifications_max,
        resources: z.resources,
        resources_max: z.resources_max,
        heroism: z.heroism,
        influence: z.influence,
    }
}
