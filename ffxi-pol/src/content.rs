//! The member's content ID list (cmd 1 sub 3) and its 0x68-byte wire records.
//!
//! The game reloads the list after the lobby status (slot 175/176, request
//! type 8). The wire record is laid out unlike the table record that slot 177
//! hands the game. Both layouts, and the counted reply without a trailer, are
//! the polcore.dll build `73b1864b` reading in
//! `docs/playonline-content-list-build-check-implement-ae58-w8-20270102.md`.

use crate::error::{Error, Result};

/// One content record on the wire.
pub const RECORD_LEN: usize = 0x68;
/// The content table has 64 records, addressed by index 0..63.
pub const TABLE_RECORDS: usize = 64;
/// The content type for an FFXI character.
pub const CONTENT_TYPE_FFXI: u16 = 1;
/// A member has 64 handles.
const HANDLES: u8 = 64;
/// A handle holds 8 characters.
const HANDLE_CHARACTERS: u8 = 8;

const INDEX_OFFSET: usize = 0x00;
const REGISTERED_OFFSET: usize = 0x04;
const HANDLE_OFFSET: usize = 0x05;
const HANDLE_POSITION_OFFSET: usize = 0x06;
const TYPE_OFFSET: usize = 0x08;
const CHARACTER_OFFSET: usize = 0x0C;
const CONTENT_ID_OFFSET: usize = 0x10;
const D0C_OFFSET: usize = 0x14;

/// One content record. Only the fields that a character lookup or a handle
/// link uses are decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContentRecord {
    /// The record's place in the content table. The order of the records in
    /// the reply has no meaning.
    pub index: u8,
    /// 1 is an FFXI character.
    pub content_type: u16,
    /// The packed character id `(charId & 0xffff) | world << 16 |
    /// ((charId >> 16) & 0xff) << 24`.
    pub character_id: u32,
    pub content_id: u32,
    /// Table record dword 0xc: must be zero for a character match.
    pub d0c: u32,
    /// The record is registered to a handle.
    pub registered: bool,
    /// The handle index when registered.
    pub handle: u8,
    /// The position among the characters of the handle, 0..7.
    pub handle_position: u8,
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

impl ContentRecord {
    /// Decode one record. The caller supplies exactly `RECORD_LEN` bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != RECORD_LEN {
            return Err(Error::protocol("a content record is 0x68 bytes"));
        }
        Ok(Self {
            index: bytes[INDEX_OFFSET],
            content_type: u16::from_le_bytes([bytes[TYPE_OFFSET], bytes[TYPE_OFFSET + 1]]),
            character_id: u32_at(bytes, CHARACTER_OFFSET),
            content_id: u32_at(bytes, CONTENT_ID_OFFSET),
            d0c: u32_at(bytes, D0C_OFFSET),
            registered: bytes[REGISTERED_OFFSET] & 1 != 0,
            handle: bytes[HANDLE_OFFSET],
            handle_position: bytes[HANDLE_POSITION_OFFSET],
        })
    }

    /// Whether the game's character lookup accepts this record: an FFXI
    /// character with a non-zero content ID and a zero `d0c`.
    pub fn is_ffxi_character(&self) -> bool {
        self.content_type == CONTENT_TYPE_FFXI && self.content_id != 0 && self.d0c == 0
    }

    /// The handle this record is registered to, when the game can link it.
    pub fn linked_handle(&self) -> Option<u8> {
        (self.is_ffxi_character()
            && self.registered
            && self.handle < HANDLES
            && self.handle_position < HANDLE_CHARACTERS)
            .then_some(self.handle)
    }
}

/// Decode a content-list reply: whole 0x68-byte records in any order. A record
/// whose index is outside the table is skipped, and a later record replaces an
/// earlier one with the same index.
pub fn parse_list(bytes: &[u8]) -> Result<Vec<ContentRecord>> {
    if !bytes.len().is_multiple_of(RECORD_LEN) {
        return Err(Error::protocol(
            "the content ID list reply is not whole 0x68-byte records",
        ));
    }
    let mut records: Vec<ContentRecord> = Vec::new();
    for chunk in bytes.as_chunks::<RECORD_LEN>().0 {
        let record = ContentRecord::parse(chunk)?;
        if usize::from(record.index) >= TABLE_RECORDS {
            continue;
        }
        match records.iter_mut().find(|held| held.index == record.index) {
            Some(held) => *held = record,
            None => records.push(record),
        }
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Index 5, registered to handle 2 at position 3, content ID 77.
    fn record() -> [u8; RECORD_LEN] {
        let mut out = [0u8; RECORD_LEN];
        out[..0x14].copy_from_slice(&[5, 0, 0, 0, 1, 2, 3, 0, 1, 0, 0, 0, 7, 0, 7, 0, 77, 0, 0, 0]);
        out[0x18..0x20].copy_from_slice(b"Testchar");
        out
    }

    fn with(offset: usize, value: u8) -> ContentRecord {
        let mut raw = record();
        raw[offset] = value;
        ContentRecord::parse(&raw).unwrap()
    }

    #[test]
    fn a_wire_record_decodes_the_lookup_and_link_fields() {
        let parsed = ContentRecord::parse(&record()).unwrap();
        assert_eq!(
            parsed,
            ContentRecord {
                index: 5,
                content_type: CONTENT_TYPE_FFXI,
                character_id: 0x0007_0007,
                content_id: 77,
                d0c: 0,
                registered: true,
                handle: 2,
                handle_position: 3,
            }
        );
        assert_eq!(parsed.linked_handle(), Some(2));
    }

    #[test]
    fn an_unregistered_or_out_of_range_record_has_no_link() {
        for (offset, value) in [(0x04, 0), (0x05, 0x40), (0x06, 8)] {
            let parsed = with(offset, value);
            assert!(parsed.is_ffxi_character());
            assert_eq!(parsed.linked_handle(), None, "offset {offset:#x}");
        }
    }

    #[test]
    fn a_record_that_is_no_ffxi_character_has_no_link() {
        for (offset, value) in [(0x08, 2), (0x10, 0), (0x14, 1)] {
            let parsed = with(offset, value);
            assert!(!parsed.is_ffxi_character(), "offset {offset:#x}");
            assert_eq!(parsed.linked_handle(), None);
        }
    }

    #[test]
    fn the_slot_177_table_layout_is_not_read_as_a_wire_record() {
        let mut raw = [0u8; RECORD_LEN];
        raw[..9].copy_from_slice(&[1, 0, 1, 0, 7, 0, 7, 0, 77]);
        assert_ne!(ContentRecord::parse(&raw).unwrap().content_id, 77);
    }

    #[test]
    fn a_list_keeps_the_wire_index_and_the_last_record_of_each() {
        let mut first = record();
        first[0x10] = 76;
        let mut outside = record();
        outside[0] = TABLE_RECORDS as u8;
        let records = parse_list(&[first, outside, record()].concat()).unwrap();
        assert_eq!(records, [ContentRecord::parse(&record()).unwrap()]);
        assert!(parse_list(&[]).unwrap().is_empty());
    }

    #[test]
    fn a_truncated_list_is_refused() {
        assert!(parse_list(&[0u8; RECORD_LEN - 1]).is_err());
    }
}
