//! c2s 0x0D4: the support request window opened
//! (docs/charts/packet-requests-not-sent.md#help-desk).

use super::codec::build_subpacket_header;

/// c2s 0x0D4, 8 bytes: the count of openings at 4. The server returns it in s2c 0x0B5.
pub(crate) fn build_subpacket_support_opened(sync: u16, count: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::SUPPORT_OPENED,
        2,
        sync,
    ));
    buf[4..6].copy_from_slice(&count.to_le_bytes());
    buf
}

/// The count one more opening carries: 16 bits, never 0.
pub(crate) fn next_support_opening(count: u16) -> u16 {
    count.wrapping_add(1).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_carries_the_count_of_openings() {
        assert_eq!(
            build_subpacket_support_opened(0x0210, 0x0102),
            [0xD4, 0x04, 0x10, 2, 2, 1, 0, 0]
        );
        assert_eq!(next_support_opening(0), 1);
        assert_eq!(next_support_opening(u16::MAX), 1);
    }
}
