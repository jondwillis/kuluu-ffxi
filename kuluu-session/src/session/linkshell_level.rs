//! `/lsmes level`: who may write the message of the No.1 linkshell
//! (docs/charts/packet-requests-not-sent.md#linkshell-message-level).

use super::codec::build_subpacket_header;
use crate::state::LinkshellPostLevel;

/// `/lsmes level`, 144 bytes. A `level` of `None` asks for the stored level (c2s
/// 0x0E4); `Some` stores one (c2s 0x0E2). `ask` counts the asks.
pub(crate) fn build_subpacket_linkshell_message_level(
    sync: u16,
    index: u8,
    level: Option<LinkshellPostLevel>,
    ask: u16,
) -> Vec<u8> {
    let mut buf = vec![0u8; 144];
    let id = match level {
        Some(_) => ffxi_proto::map::c2s::LINKSHELL_SET_MESSAGE,
        None => ffxi_proto::map::c2s::LINKSHELL_MESSAGE_LEVEL_REQUEST,
    };
    buf[0..4].copy_from_slice(&build_subpacket_header(id, 36, sync));
    match level {
        Some(level) => {
            buf[4] = 0x20;
            buf[5] = (level as u8) << 2;
        }
        None => buf[4] = 0xB0,
    }
    buf[7] = index;
    buf[10..12].copy_from_slice(&ask.to_le_bytes());
    buf
}

/// The count one more ask for the message level carries: 15 bits, never 0.
pub(crate) fn next_linkshell_level_ask(ask: u16) -> u16 {
    match ask.wrapping_add(1) & 0x7FFF {
        0 => 1,
        next => next,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_level_requests_carry_the_level_and_the_ask_count() {
        let ask = build_subpacket_linkshell_message_level(0x0210, 9, None, 3);
        assert_eq!(ask.len(), 144);
        assert_eq!(
            &ask[..12],
            &[0xe4, 0x48, 0x10, 2, 0xB0, 0, 0, 9, 0, 0, 3, 0]
        );
        assert!(ask[12..].iter().all(|b| *b == 0));
        for (level, byte) in [
            (LinkshellPostLevel::Linkshell, 0),
            (LinkshellPostLevel::Pearlsack, 4),
            (LinkshellPostLevel::Linkpearl, 8),
        ] {
            let set = build_subpacket_linkshell_message_level(0x0210, 9, Some(level), 3);
            assert_eq!(set.len(), 144);
            assert_eq!(&set[..4], &[0xe2, 0x48, 0x10, 2]);
            assert_eq!(set[4..12], [0x20, byte, 0, 9, 0, 0, 3, 0]);
            assert!(set[12..].iter().all(|b| *b == 0));
        }
        assert_eq!(next_linkshell_level_ask(0), 1);
        assert_eq!(next_linkshell_level_ask(0x7FFF), 1);
    }
}
