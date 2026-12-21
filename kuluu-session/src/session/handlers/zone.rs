//! Server-to-client `zone` packet handlers.

use super::super::*;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[
    s2c::ENTERZONE,
    s2c::MUSIC,
    s2c::MUSIC_VOLUME,
    s2c::CONQUEST,
    s2c::WEATHER,
];

/// Handles one sub-packet. Returns false when the opcode is not one of [`OPCODES`].
pub(super) fn handle(
    sub: &framing::SubPacket<'_>,
    ctx: &mut MapConnectionContext,
    _autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    _chat_receipts: &mut ChatReceiptScope,
) -> bool {
    let MapConnectionContext { event_tx, .. } = ctx;
    match sub.opcode {
        s2c::ENTERZONE => {
            if let Ok(visited) = decode::VisitedZones::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::ZonesVisitedReceived {
                    bits: visited.bytes().to_vec(),
                });
            }
        }
        s2c::MUSIC => {
            if sub.data.len() >= 4 {
                let slot = u16::from_le_bytes([sub.data[0], sub.data[1]]) as u8;
                let track_id = u16::from_le_bytes([sub.data[2], sub.data[3]]);
                tracing::info!(slot, track_id, "0x05F MUSIC packet");
                let _ = event_tx.send(AgentEvent::MusicChanged { slot, track_id });
            }
        }
        s2c::MUSIC_VOLUME => {
            if sub.data.len() >= 4 {
                let slot = u16::from_le_bytes([sub.data[0], sub.data[1]]) as u8;
                let volume = u16::from_le_bytes([sub.data[2], sub.data[3]]) as u8;
                tracing::info!(slot, volume, "0x060 MUSIC_VOLUME packet");
                let _ = event_tx.send(AgentEvent::MusicVolumeChanged {
                    slot,
                    volume,
                    fade_frames: 0,
                });
            }
        }
        s2c::CONQUEST => {
            if let Ok(response) = decode::ConquestResponse::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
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
                        points: response.points,
                        tally_days: response.tally_days,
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
