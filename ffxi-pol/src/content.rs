//! The member's content ID list (cmd 1 sub 3) and its 0x68-byte records.
//!
//! The game reloads the list after the lobby status (slot 175/176, request
//! type 8) and reads the resulting table through slot 177. The record layout
//! is the gamecore reading of game `30261102_0` in
//! `specs/gamecore-slots.presence.txt` (slot 177) and
//! `docs/pol-stub-handle-research-20261202.md`. The profile-service framing
//! and the counted reply are the polcore.dll build `73b1864b` reading behind
//! `crate::profile` and `crate::transport::ReplyShape::Counted`.

use crate::error::{Error, Result};

/// One content record, as slot 177 hands it out.
pub const RECORD_LEN: usize = 0x68;
/// The content table has 64 records, addressed by record number 0..63.
pub const TABLE_RECORDS: usize = 64;
/// The content type for an FFXI character.
pub const CONTENT_TYPE_FFXI: u16 = 1;

const VALID_OFFSET: usize = 0x00;
const TYPE_OFFSET: usize = 0x02;
const CHARACTER_OFFSET: usize = 0x04;
const CONTENT_ID_OFFSET: usize = 0x08;
const D0C_OFFSET: usize = 0x0C;
const FLAGS_OFFSET: usize = 0x10;
const REGISTERED_BIT: u64 = 1 << 15;
const HANDLE_SHIFT: u32 = 16;
const HANDLE_MASK: u64 = 0x3F;

/// One 0x68-byte content record. Fields the game does not read for a
/// character lookup stay in the raw bytes; only the fields a lookup or a
/// handle link uses are named here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContentRecord {
    /// Record byte 0, bit 0: the record holds a content ID.
    pub valid: bool,
    /// Record word 2: 1 is an FFXI character.
    pub content_type: u16,
    /// Record dword 4: the packed character id `(charId & 0xffff) | world <<
    /// 16 | ((charId >> 16) & 0xff) << 24`.
    pub character_id: u32,
    /// Record qword 8 low dword: the content ID.
    pub content_id: u32,
    /// Record dword 0xc: must be zero for a character match.
    pub d0c: u32,
    /// Record qword 0x10 bit 15: the record is registered to a handle.
    pub registered: bool,
    /// Record qword 0x10 bits 16..21: the handle index when registered.
    pub handle: u8,
}

impl ContentRecord {
    /// Decode one record. The caller supplies exactly `RECORD_LEN` bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != RECORD_LEN {
            return Err(Error::protocol("a content record is 0x68 bytes"));
        }
        let flags = u64::from_le_bytes(bytes[FLAGS_OFFSET..FLAGS_OFFSET + 8].try_into().unwrap());
        Ok(Self {
            valid: bytes[VALID_OFFSET] & 1 != 0,
            content_type: u16::from_le_bytes(
                bytes[TYPE_OFFSET..TYPE_OFFSET + 2].try_into().unwrap(),
            ),
            character_id: u32::from_le_bytes(
                bytes[CHARACTER_OFFSET..CHARACTER_OFFSET + 4]
                    .try_into()
                    .unwrap(),
            ),
            content_id: u32::from_le_bytes(
                bytes[CONTENT_ID_OFFSET..CONTENT_ID_OFFSET + 4]
                    .try_into()
                    .unwrap(),
            ),
            d0c: u32::from_le_bytes(bytes[D0C_OFFSET..D0C_OFFSET + 4].try_into().unwrap()),
            registered: flags & REGISTERED_BIT != 0,
            handle: ((flags >> HANDLE_SHIFT) & HANDLE_MASK) as u8,
        })
    }

    /// Whether the game's character lookup accepts this record: valid, an
    /// FFXI character, a non-zero content ID, and record dword 0xc zero.
    pub fn is_ffxi_character(&self) -> bool {
        self.valid
            && self.content_type == CONTENT_TYPE_FFXI
            && self.content_id != 0
            && self.d0c == 0
    }

    /// The handle this record is registered to, when the game can link it.
    pub fn linked_handle(&self) -> Option<u8> {
        (self.is_ffxi_character() && self.registered).then_some(self.handle)
    }
}

/// Decode a counted content-list reply body: `count` whole 0x68-byte records
/// in record-number order. A reply with more than the table's 64 records is
/// refused rather than truncated.
pub fn parse_list(bytes: &[u8]) -> Result<Vec<ContentRecord>> {
    if !bytes.len().is_multiple_of(RECORD_LEN) {
        return Err(Error::protocol(
            "the content ID list reply is not whole 0x68-byte records",
        ));
    }
    if bytes.len() / RECORD_LEN > TABLE_RECORDS {
        return Err(Error::protocol(
            "the content ID list has more than 64 records",
        ));
    }
    bytes
        .as_chunks::<RECORD_LEN>()
        .0
        .iter()
        .map(|chunk| ContentRecord::parse(chunk))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(content_id: u32, handle: Option<u8>) -> [u8; RECORD_LEN] {
        let mut out = [0u8; RECORD_LEN];
        out[0] = 1;
        out[2..4].copy_from_slice(&CONTENT_TYPE_FFXI.to_le_bytes());
        out[4..8].copy_from_slice(&0x0007_0007u32.to_le_bytes());
        out[8..12].copy_from_slice(&content_id.to_le_bytes());
        let flags = handle.map_or(0, |h| REGISTERED_BIT | (u64::from(h) << HANDLE_SHIFT));
        out[0x10..0x18].copy_from_slice(&flags.to_le_bytes());
        out
    }

    #[test]
    fn a_record_decodes_the_lookup_and_link_fields() {
        let parsed = ContentRecord::parse(&record(77, Some(2))).unwrap();
        assert!(parsed.valid);
        assert_eq!(parsed.content_type, CONTENT_TYPE_FFXI);
        assert_eq!(parsed.content_id, 77);
        assert!(parsed.is_ffxi_character());
        assert_eq!(parsed.linked_handle(), Some(2));
        assert_eq!(parsed.character_id, 0x0007_0007);
    }

    #[test]
    fn an_unregistered_or_non_character_record_has_no_link() {
        let unregistered = ContentRecord::parse(&record(77, None)).unwrap();
        assert!(unregistered.is_ffxi_character());
        assert_eq!(unregistered.linked_handle(), None);

        let mut raw = record(77, Some(0));
        raw[0] = 0;
        assert_eq_no_link(&raw);
        raw = record(0, Some(0));
        assert_eq_no_link(&raw);
        raw = record(77, Some(0));
        raw[2..4].copy_from_slice(&2u16.to_le_bytes());
        assert_eq_no_link(&raw);
        raw = record(77, Some(0));
        raw[0x0c] = 1;
        assert_eq_no_link(&raw);
    }

    fn assert_eq_no_link(raw: &[u8]) {
        let parsed = ContentRecord::parse(raw).unwrap();
        assert!(!parsed.is_ffxi_character());
        assert_eq!(parsed.linked_handle(), None);
    }

    #[test]
    fn a_64_record_list_parses_and_keeps_record_numbers() {
        let mut table = vec![0u8; TABLE_RECORDS * RECORD_LEN];
        table[5 * RECORD_LEN..6 * RECORD_LEN].copy_from_slice(&record(99, Some(3)));
        let records = parse_list(&table).unwrap();
        assert_eq!(records.len(), TABLE_RECORDS);
        assert!(records[0].content_id == 0 && !records[0].valid);
        assert_eq!(records[5].content_id, 99);
        assert_eq!(records[5].linked_handle(), Some(3));
    }

    #[test]
    fn a_truncated_or_oversized_list_is_refused() {
        assert!(parse_list(&[0u8; RECORD_LEN - 1]).is_err());
        assert!(parse_list(&vec![0u8; (TABLE_RECORDS + 1) * RECORD_LEN]).is_err());
    }
}
