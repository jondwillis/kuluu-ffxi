//! The Help Desk's support requests: the opening report (c2s 0x0D4), the report
//! and GM call (c2s 0x0D3), the GM's answer (s2c 0x0B6, c2s 0x0D5) and the
//! rescue (c2s 0x0F0) (docs/charts/packet-requests-not-sent.md#help-desk).

use super::codec::build_subpacket_header;
use crate::state::Vec3;

/// System message of a placed GM call.
pub(crate) const CALL_QUEUED_MESSAGE: u16 = 20;

/// The longest subpacket of a report.
const REPORT_PACKET_MAX: usize = 0x104;
/// Header, type, call count, packet number and block count.
const REPORT_HEAD: usize = 8;
const REPORT_LAST: u8 = 0x80;
const BLOCK_HEAD: usize = 4;
const BLOCK_POSITION: u8 = 0;
const BLOCK_VISITED: u8 = 1;
const BLOCK_PROPERTY: u8 = 3;
/// Visited nodes that one block holds after the data set number.
const VISITED_MAX: usize = (REPORT_PACKET_MAX - REPORT_HEAD) / 4 - 2;

/// What one report says, apart from the character's place.
pub(crate) struct SupportReport<'a> {
    pub report_type: u8,
    pub data_set: u32,
    pub visited: &'a [u32],
    /// The `EXEC` and `GMREPORT` keys of the page.
    pub page_keys: &'a [String],
    /// The typed text; empty when the report has none.
    pub input: &'a str,
}

/// The values the properties carry for every report. The language numbers,
/// area code, version words and game time are not built: their values were not
/// compared with a sent packet.
const CLIENT_PROPERTIES: [(&str, &str); 2] = [("GAME.INFIELD", "on"), ("GENERIC.PLATFORM", "win")];

fn block(kind: u8, data: &[u8]) -> Vec<u8> {
    let length = BLOCK_HEAD + data.len().next_multiple_of(4);
    let mut out = vec![0u8; length];
    out[0] = kind;
    out[1] = u8::try_from(length).unwrap_or(u8::MAX);
    out[BLOCK_HEAD..BLOCK_HEAD + data.len()].copy_from_slice(data);
    out
}

/// Zone and world as 0, then the two positions in the wire's axis order.
fn position_block(client: Vec3, server: Vec3) -> Vec<u8> {
    let mut data = vec![0u8; 4];
    for value in [client.x, client.z, client.y, server.x, server.z, server.y] {
        data.extend_from_slice(&value.to_le_bytes());
    }
    block(BLOCK_POSITION, &data)
}

fn visited_block(data_set: u32, visited: &[u32]) -> Vec<u8> {
    let mut data = data_set.to_le_bytes().to_vec();
    for node in &visited[visited.len().saturating_sub(VISITED_MAX)..] {
        data.extend_from_slice(&node.to_le_bytes());
    }
    block(BLOCK_VISITED, &data)
}

/// The property blocks in the order of group, then key.
fn property_blocks(report: &SupportReport) -> Vec<Vec<u8>> {
    let mut properties: Vec<(&str, &str)> = CLIENT_PROPERTIES.to_vec();
    properties.extend(report.page_keys.iter().map(|key| (key.as_str(), "on")));
    if !report.input.is_empty() {
        properties.push(("GMCALL.INPUT", report.input));
    }
    properties.sort_by_key(|&(name, _)| name.split_once('.'));
    let room = REPORT_PACKET_MAX - REPORT_HEAD - BLOCK_HEAD;
    properties
        .into_iter()
        .map(|(name, value)| {
            let text = format!("{name}:{value}");
            block(BLOCK_PROPERTY, &text.as_bytes()[..text.len().min(room)])
        })
        .collect()
}

/// c2s 0x0D3: the report in as many subpackets as its blocks need. `call`
/// counts the reports. Each subpacket takes the next `sync`, as one send each.
pub(crate) fn build_subpackets_support_report(
    sync: u16,
    call: u8,
    report: &SupportReport,
    client: Vec3,
    server: Vec3,
) -> Vec<Vec<u8>> {
    let mut blocks = vec![
        position_block(client, server),
        visited_block(report.data_set, report.visited),
    ];
    blocks.extend(property_blocks(report));
    let mut packets: Vec<(u8, Vec<u8>)> = vec![(0, Vec::new())];
    for block in blocks {
        if packets
            .last()
            .is_some_and(|(_, data)| REPORT_HEAD + data.len() + block.len() > REPORT_PACKET_MAX)
        {
            packets.push((0, Vec::new()));
        }
        if let Some((count, data)) = packets.last_mut() {
            *count += 1;
            data.extend(block);
        }
    }
    let last = packets.len() - 1;
    packets
        .into_iter()
        .enumerate()
        .map(|(number, (count, data))| {
            let length = REPORT_HEAD + data.len();
            let mut buf = vec![0u8; REPORT_HEAD];
            buf[0..4].copy_from_slice(&build_subpacket_header(
                ffxi_proto::map::c2s::GM_CALL,
                (length / 4) as u16,
                sync.wrapping_add(number as u16),
            ));
            buf[4] = report.report_type & 0x0F;
            buf[5] = call;
            buf[6] = number as u8 | if number == last { REPORT_LAST } else { 0 };
            buf[7] = count;
            buf.extend(data);
            buf
        })
        .collect()
}

/// The count one more report carries: 1 to 255.
pub(crate) fn next_support_call(count: u8) -> u8 {
    count.wrapping_add(1).max(1)
}

/// c2s 0x0D5 (12 bytes) and c2s 0x0F0 (8 bytes): a zero word at 4.
fn zero_word_request(opcode: u16, words: u16, sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; usize::from(words) * 4];
    buf[0..4].copy_from_slice(&build_subpacket_header(opcode, words, sync));
    buf
}

pub(crate) fn build_subpacket_gm_answer_delete(sync: u16) -> Vec<u8> {
    zero_word_request(ffxi_proto::map::c2s::GM_ANSWER_DELETE, 3, sync)
}

pub(crate) fn build_subpacket_rescue(sync: u16) -> Vec<u8> {
    zero_word_request(ffxi_proto::map::c2s::RESCUE, 2, sync)
}

/// The parts of the GM answer that arrived so far.
#[derive(Debug, Default)]
pub(crate) struct GmAnswerParts {
    id: u32,
    next: u16,
    bytes: Vec<u8>,
}

impl GmAnswerParts {
    /// Takes one s2c 0x0B6 body: message id, sequence from 1, packets left,
    /// text. Returns the message with its id once no packet is left.
    pub(crate) fn take(&mut self, body: &[u8]) -> Option<(u32, String)> {
        let id = u32::from_le_bytes(body.get(0..4)?.try_into().ok()?);
        let sequence = u16::from_le_bytes(body.get(4..6)?.try_into().ok()?);
        let left = u16::from_le_bytes(body.get(6..8)?.try_into().ok()?);
        if sequence == 1 {
            *self = Self {
                id,
                next: 1,
                bytes: Vec::new(),
            };
        }
        if id != self.id || sequence != self.next {
            return None;
        }
        self.next = sequence.wrapping_add(1);
        self.bytes.extend_from_slice(body.get(8..)?);
        if left != 0 {
            return None;
        }
        let whole = std::mem::take(self).bytes;
        let end = whole.iter().position(|&b| b == 0).unwrap_or(whole.len());
        Some((id, ffxi_proto::text::decode(&whole[..end])))
    }
}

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

    fn at(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3 { x, y, z }
    }

    #[test]
    fn a_visit_report_carries_the_position_the_nodes_and_the_client_properties() {
        let report = SupportReport {
            report_type: 1,
            data_set: 2003022101,
            visited: &[0, 2],
            page_keys: &[],
            input: "",
        };
        let packets = build_subpackets_support_report(
            0x0210,
            7,
            &report,
            at(1.0, 2.0, 3.0),
            at(4.0, 5.0, 6.0),
        );
        assert_eq!(packets.len(), 1);
        let packet = &packets[0];
        assert_eq!(
            packet[..8],
            [0xD3, (packet.len() / 4 * 2) as u8, 0x10, 2, 1, 7, 0x80, 4]
        );
        assert_eq!(packet[8..12], [0, 32, 0, 0]);
        assert_eq!(packet[12..16], [0; 4]);
        assert_eq!(packet[16..20], 1.0f32.to_le_bytes());
        assert_eq!(packet[20..24], 3.0f32.to_le_bytes());
        assert_eq!(packet[24..28], 2.0f32.to_le_bytes());
        assert_eq!(packet[28..32], 4.0f32.to_le_bytes());
        assert_eq!(packet[40..44], [1, 16, 0, 0]);
        assert_eq!(packet[44..48], 2003022101u32.to_le_bytes());
        assert_eq!(packet[48..56], [0, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(packet[56..60], [3, 20, 0, 0]);
        assert_eq!(&packet[60..76], b"GAME.INFIELD:on\0");
    }

    #[test]
    fn a_long_call_orders_its_properties_and_splits_into_packets() {
        let keys = ["GMREPORT.GMCALL".to_string(), "EXEC.RESCUE".to_string()];
        let input = "a".repeat(200);
        let report = SupportReport {
            report_type: 2,
            data_set: 1,
            visited: &[0, 2, 4],
            page_keys: &keys,
            input: &input,
        };
        let packets =
            build_subpackets_support_report(0, 1, &report, at(0.0, 0.0, 0.0), at(0.0, 0.0, 0.0));
        assert_eq!(packets.len(), 2);
        assert!(packets.iter().all(|p| p.len() <= 0x104 && p.len() % 4 == 0));
        assert_eq!([packets[0][6], packets[1][6]], [0, 0x81]);
        assert_eq!([packets[0][2], packets[1][2]], [0, 1]);
        let text: Vec<u8> = packets.concat();
        let find = |name: &str| {
            text.windows(name.len())
                .position(|w| w == name.as_bytes())
                .unwrap()
        };
        let order = [
            "EXEC.RESCUE:on",
            "GAME.INFIELD:on",
            "GENERIC.PLATFORM:win",
            "GMCALL.INPUT:aaaa",
            "GMREPORT.GMCALL:on",
        ]
        .map(find);
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
        assert_eq!(next_support_call(0), 1);
        assert_eq!(next_support_call(u8::MAX), 1);
    }

    #[test]
    fn the_delete_and_rescue_requests_carry_a_zero_word() {
        assert_eq!(
            build_subpacket_gm_answer_delete(0x0210),
            [0xD5, 0x06, 0x10, 2, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            build_subpacket_rescue(0x0210),
            [0xF0, 0x04, 0x10, 2, 0, 0, 0, 0]
        );
    }

    #[test]
    fn a_gm_answer_is_whole_when_no_packet_is_left() {
        let part = |sequence: u16, left: u16, text: &[u8]| {
            let mut body = 9u32.to_le_bytes().to_vec();
            body.extend_from_slice(&sequence.to_le_bytes());
            body.extend_from_slice(&left.to_le_bytes());
            body.extend_from_slice(text);
            body
        };
        let mut parts = GmAnswerParts::default();
        assert_eq!(parts.take(&part(1, 1, b"Plain ")), None);
        assert_eq!(
            parts.take(&part(2, 0, b"words.\0\0")),
            Some((9, "Plain words.".to_string()))
        );
        assert_eq!(parts.take(&part(2, 0, b"late")), None);
    }
}
