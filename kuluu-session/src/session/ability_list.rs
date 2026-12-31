//! c2s 0x01C: the request for the player's abilities
//! (docs/charts/packet-requests-not-sent.md#ability-list-again).

use super::codec::build_subpacket_header;

/// c2s 0x01C, 12 bytes: the own actor index and a constant 1.
pub(crate) fn build_subpacket_ability_list_request(sync: u16, own_index: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::ABILITY_LIST_REQUEST,
        3,
        sync,
    ));
    buf[4..6].copy_from_slice(&own_index.to_le_bytes());
    buf[8] = 1;
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_carries_the_own_index_and_one() {
        assert_eq!(
            build_subpacket_ability_list_request(0x0210, 0x0401),
            [0x1C, 0x06, 0x10, 2, 1, 4, 0, 0, 1, 0, 0, 0]
        );
    }
}
