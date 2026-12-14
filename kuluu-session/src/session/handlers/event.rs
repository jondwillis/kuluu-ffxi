//! Server-to-client `event` packet handlers.

use super::super::*;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[s2c::EVENTUCOFF, s2c::EVENT, s2c::EVENTSTR, s2c::EVENTNUM];

/// Handles one sub-packet. Returns false when the opcode is not one of [`OPCODES`].
pub(super) fn handle(
    sub: &framing::SubPacket<'_>,
    ctx: &mut MapConnectionContext,
    _autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    _chat_receipts: &mut ChatReceiptScope,
) -> bool {
    let MapConnectionContext {
        event_tx,
        pending_event_end,
        cutscene,
        name_cache,
        npc_name_resolver,
        mog,
        ..
    } = ctx;
    match sub.opcode {
        s2c::EVENTUCOFF => {
            handle_eventucoff(sub.data, pending_event_end, cutscene, event_tx);
        }
        s2c::EVENT | s2c::EVENTSTR | s2c::EVENTNUM => {
            if let Some(trigger) = named_event_trigger(sub, name_cache, npc_name_resolver) {
                mog.zone_in_triggers.push(trigger);
            }
        }
        _ => return false,
    }
    true
}
