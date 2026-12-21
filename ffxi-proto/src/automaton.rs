//! Puppetmaster automaton set: the PUP form of the extended job record and its edit request.
//!
//! Layout provenance: bytes captured from the shared LSB trial server and from the pinned
//! reference's last-packet readback, recorded on Bead kuluu-next-zdd.57. The record shares
//! opcode 0x044 with the Blue Magic record, selected by the job byte.

use crate::decode::DecodeError;
use crate::self_blue_magic::{EXTENDED_JOB_OPCODE, SLOT_EDIT_BODY_BYTES, SLOT_EDIT_OPCODE};

pub const PUP_JOB: u8 = 18;
pub const ATTACHMENT_SLOTS: usize = 12;
/// Head, frame, then the attachment slots; the request addresses all of them by index.
pub const SET_SLOTS: usize = 2 + ATTACHMENT_SLOTS;
pub const RECORD_BYTES: usize = 156;
/// Attachment families, item ids `0x2100 + 0x20 * family + bit`.
pub const ATTACHMENT_FAMILIES: usize = 8;
pub const HEAD_BASE: u16 = 0x2000;
pub const FRAME_BASE: u16 = 0x2020;
pub const ATTACHMENT_BASE: u16 = 0x2100;
pub const ATTACHMENT_FAMILY_SPAN: u16 = 0x20;
pub const ATTRIBUTES: usize = 7;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutomatonRecord {
    pub sub: bool,
    /// Opaque bytes after the job and sub flag, echoed in requests.
    pub opaque_prefix: [u8; 2],
    /// Set bytes: head, frame, then twelve attachments. Item id minus the slot's base; 0 is empty.
    pub set: [u8; SET_SLOTS],
    pub unlocked_heads: u32,
    pub unlocked_frames: u32,
    pub unlocked_attachments: [u32; ATTACHMENT_FAMILIES],
    pub name: String,
    pub hp: [u16; 2],
    pub mp: [u16; 2],
    /// Melee, Ranged and Magic skill as current and maximum.
    pub skills: [[u16; 2]; 3],
    /// STR, DEX, VIT, AGI, INT, MND, CHR.
    pub attributes: [u16; ATTRIBUTES],
}

fn u16_at(body: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([body[offset], body[offset + 1]])
}

fn u32_at(body: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        body[offset],
        body[offset + 1],
        body[offset + 2],
        body[offset + 3],
    ])
}

impl AutomatonRecord {
    /// Returns `None` for any record whose job is not Puppetmaster.
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        if body.is_empty() || body[0] != PUP_JOB {
            return Ok(None);
        }
        if body.len() < RECORD_BYTES {
            return Err(DecodeError::Truncated(RECORD_BYTES, body.len()));
        }
        let name_bytes = &body[0x54..0x64];
        let name_end = name_bytes.iter().position(|b| *b == 0).unwrap_or(16);
        let name = name_bytes[..name_end]
            .iter()
            .map(|b| char::from(*b))
            .collect();
        Ok(Some(Self {
            sub: body[1] != 0,
            opaque_prefix: [body[2], body[3]],
            set: body[4..4 + SET_SLOTS].try_into().expect("bounded slice"),
            unlocked_heads: u32_at(body, 0x14),
            unlocked_frames: u32_at(body, 0x18),
            unlocked_attachments: std::array::from_fn(|k| u32_at(body, 0x34 + 4 * k)),
            name,
            hp: [u16_at(body, 0x64), u16_at(body, 0x66)],
            mp: [u16_at(body, 0x68), u16_at(body, 0x6a)],
            skills: std::array::from_fn(|k| {
                [u16_at(body, 0x6c + 4 * k), u16_at(body, 0x6e + 4 * k)]
            }),
            attributes: std::array::from_fn(|k| u16_at(body, 0x7c + 4 * k)),
        }))
    }
}

/// A validated body for the existing map framer; it contains no transport header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetEditRequest {
    body: [u8; SLOT_EDIT_BODY_BYTES],
}

impl SetEditRequest {
    pub const OPCODE: u16 = SLOT_EDIT_OPCODE;

    /// Builds one edit that puts `value` in `slot`, or clears the slot when `value` is zero.
    /// A clear carries `previous`, the value it removes, as the reference does.
    pub fn new(
        sub: bool,
        opaque_prefix: [u8; 2],
        slot: usize,
        previous: u8,
        value: u8,
    ) -> Option<Self> {
        if slot >= SET_SLOTS || previous == value {
            return None;
        }
        let mut body = [0u8; SLOT_EDIT_BODY_BYTES];
        body[0] = value;
        body[4] = PUP_JOB;
        body[5] = u8::from(sub);
        body[6..8].copy_from_slice(&opaque_prefix);
        body[8 + slot] = if value == 0 { previous } else { value };
        Some(Self { body })
    }

    /// Builds the single Remove All request: value zero with every occupied attachment's
    /// current value in slot order. The head and frame bytes stay zero.
    pub fn remove_all(
        sub: bool,
        opaque_prefix: [u8; 2],
        attachments: [u8; ATTACHMENT_SLOTS],
    ) -> Option<Self> {
        if attachments.iter().all(|&value| value == 0) {
            return None;
        }
        let mut body = [0u8; SLOT_EDIT_BODY_BYTES];
        body[4] = PUP_JOB;
        body[5] = u8::from(sub);
        body[6..8].copy_from_slice(&opaque_prefix);
        body[10..10 + ATTACHMENT_SLOTS].copy_from_slice(&attachments);
        Some(Self { body })
    }

    pub fn body(&self) -> &[u8; SLOT_EDIT_BODY_BYTES] {
        &self.body
    }
}

pub const OPCODE: u16 = EXTENDED_JOB_OPCODE;

#[cfg(test)]
mod tests {
    use super::*;

    /// A PUP automaton record as the server sends it, kept as hex test input.
    const CAPTURE: &str = "12000000012000000000000000000000000000007e0000000f000000000000000000000000000000000000000000000000000000feff0700feff0700feff0100fe3f0000fe7f0000fe7f00007eff00007e0f00004d6b2e495600000000000000000000009d089d085801580100008401000084010000840100000000620000005d0000005f0000005c000000590000005c0000006000000000000000";

    fn capture() -> Vec<u8> {
        (0..CAPTURE.len() / 2)
            .map(|i| u8::from_str_radix(&CAPTURE[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn decodes_the_captured_record() {
        let record = AutomatonRecord::decode(&capture()).unwrap().unwrap();
        assert_eq!(record.name, "Mk.IV");
        assert_eq!(record.set[..2], [0x01, 0x20]);
        assert_eq!(record.hp, [2205, 2205]);
        assert_eq!(record.mp, [344, 344]);
        assert_eq!(record.skills, [[0, 388]; 3]);
        assert_eq!(record.attributes, [98, 93, 95, 92, 89, 92, 96]);
        assert_eq!(record.unlocked_heads, 0x7e);
        assert_eq!(record.unlocked_frames, 0x0f);
        assert_eq!(record.unlocked_attachments[0], 0x0007_fffe);
    }

    #[test]
    fn other_jobs_and_short_records_do_not_decode_as_an_automaton() {
        let mut body = capture();
        body[0] = 16;
        assert_eq!(AutomatonRecord::decode(&body).unwrap(), None);
        assert!(AutomatonRecord::decode(&capture()[..100]).is_err());
    }

    #[test]
    fn edit_requests_match_the_reference_bytes() {
        let record = AutomatonRecord::decode(&capture()).unwrap().unwrap();
        let edit = |slot, previous, value| {
            SetEditRequest::new(record.sub, record.opaque_prefix, slot, previous, value)
        };
        let head = edit(0, record.set[0], 0x02).unwrap();
        assert_eq!(head.body()[..12], [2, 0, 0, 0, 18, 0, 0, 0, 2, 0, 0, 0]);
        let attach = edit(2, 0, 0x01).unwrap();
        assert_eq!(attach.body()[..12], [1, 0, 0, 0, 18, 0, 0, 0, 0, 0, 1, 0]);
        let remove = edit(2, 0x01, 0).unwrap();
        assert_eq!(remove.body()[..12], [0, 0, 0, 0, 18, 0, 0, 0, 0, 0, 1, 0]);
        assert!(edit(2, 1, 1).is_none());
        assert!(edit(SET_SLOTS, 0, 1).is_none());
    }

    #[test]
    fn remove_all_request_matches_the_reference_bytes() {
        // Captured from the reference on Bead kuluu-next-zdd.103 with attachments
        // 0x21, 0x24 and 0x27 in slots 2, 3 and 4.
        let mut attachments = [0u8; ATTACHMENT_SLOTS];
        attachments[0] = 0x21;
        attachments[1] = 0x24;
        attachments[2] = 0x27;
        let remove = SetEditRequest::remove_all(false, [0, 0], attachments).unwrap();
        assert_eq!(
            remove.body()[..16],
            [0, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0x21, 0x24, 0x27, 0, 0, 0]
        );
        assert!(SetEditRequest::remove_all(false, [0, 0], [0; ATTACHMENT_SLOTS]).is_none());
    }
}
