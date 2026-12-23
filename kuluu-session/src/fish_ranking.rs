//! Reassembly of the Fish Ranking list from s2c 0x04D fragments.
//!
//! Contract: docs/event-vm-query-opcodes-observations-implement-9e1d-w9-20261215.json,
//! `families.ranking`, and docs/lock-bundle-vw15-paired-observations-20261204.json
//! `B1_chenon`. A 24-byte s2c 0x04D body carries the 20-byte fragment header,
//! the total entry count, the requester's 36-byte own entry and the row bytes.
//! The client asks for the next offset with c2s 0x04B until it holds
//! `size_total` row bytes.

use ffxi_event::{RankingEntry, RankingReply, RankingRequest};

/// Size of one ranking entry in the reply and row buffer.
pub const ENTRY_LEN: usize = 36;
/// Rows the reference row buffer holds (0xE10 bytes).
pub const MAX_ROWS: usize = 100;
/// Bytes the reference row buffer holds.
pub const MAX_ROW_BYTES: usize = MAX_ROWS * ENTRY_LEN;

const HEADER_LEN: usize = 20;
const TOTAL_ENTRIES_AT: usize = 20;
const OWN_AT: usize = 24;
const ROWS_AT: usize = 60;
const RANKING_KIND: u8 = 2;

/// The chunk size the reference asks for: 0xEC for selector 1, else 0xB4.
pub fn chunk_size(selector: u8) -> i32 {
    if selector == 1 {
        0xec
    } else {
        0xb4
    }
}

/// One c2s 0x04B request for the next ranking fragment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RankingNextRequest {
    pub command: u8,
    pub kind: u8,
    pub selector: u8,
    pub argument: u8,
    pub timestamp: i32,
    pub size_total: i32,
    pub offset: i32,
    pub data_size: i32,
}

/// What one 0x04D fragment asks of the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RankingFragmentOutcome {
    /// Not a Fish Ranking fragment, or not the one this fetch awaits.
    Ignored,
    /// Ask for the next offset.
    Request(RankingNextRequest),
    /// The whole list has landed.
    Complete(RankingReply),
}

/// One Fish Ranking fetch, holding the request parameters and rows so far.
#[derive(Debug)]
pub struct FishRankingFetch {
    active: bool,
    kind: u8,
    selector: u8,
    argument: u8,
    timestamp: i32,
    size_total: usize,
    received: usize,
    status: i8,
    total_entries: u32,
    own: [u8; ENTRY_LEN],
    rows: Vec<u8>,
}

impl Default for FishRankingFetch {
    fn default() -> Self {
        Self {
            active: false,
            kind: 0,
            selector: 0,
            argument: 0,
            timestamp: 0,
            size_total: 0,
            received: 0,
            status: 0,
            total_entries: 0,
            own: [0; ENTRY_LEN],
            rows: Vec::new(),
        }
    }
}

impl FishRankingFetch {
    /// Begin a fetch for a 0xB3 request case. Any earlier fetch is dropped.
    pub fn start(&mut self, request: &RankingRequest) {
        *self = Self {
            active: true,
            kind: request.kind,
            selector: request.selector,
            argument: request.argument,
            ..Self::default()
        };
    }

    /// Drop the fetch and its buffered rows on cancel, zone change or disconnect.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn active(&self) -> bool {
        self.active
    }

    /// Applies the body of one s2c 0x04D packet.
    pub fn on_fragment(&mut self, data: &[u8]) -> RankingFragmentOutcome {
        if !self.active || data.len() < HEADER_LEN {
            return RankingFragmentOutcome::Ignored;
        }
        let (command, result, kind) = (data[0], data[1] as i8, data[2]);
        if kind != RANKING_KIND || command == 0 || command > 13 {
            return RankingFragmentOutcome::Ignored;
        }
        let word = |at: usize| i32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        let (timestamp, total, offset, size) = (word(4), word(8), word(12), word(16));
        if !matches!(command, 1 | 2) {
            return self.complete_self_only(result, data);
        }
        let (Ok(total), Ok(offset), Ok(size)) = (
            usize::try_from(total),
            usize::try_from(offset),
            usize::try_from(size),
        ) else {
            return RankingFragmentOutcome::Ignored;
        };
        if total > MAX_ROW_BYTES {
            return RankingFragmentOutcome::Ignored;
        }
        if self.received == 0 {
            self.timestamp = timestamp;
            self.size_total = total;
        } else if timestamp != self.timestamp || total != self.size_total {
            return RankingFragmentOutcome::Ignored;
        }
        if offset != self.received {
            return RankingFragmentOutcome::Ignored;
        }
        if result < 0 {
            return self.complete_error(result, data);
        }
        self.status = result;
        // Only the first fragment carries the total and the own entry; later
        // fragments hold zeros there.
        if command == 1 {
            if data.len() >= TOTAL_ENTRIES_AT + 4 {
                self.total_entries = u32::from_le_bytes(
                    data[TOTAL_ENTRIES_AT..TOTAL_ENTRIES_AT + 4]
                        .try_into()
                        .unwrap(),
                );
            }
            if data.len() >= OWN_AT + ENTRY_LEN {
                self.own.copy_from_slice(&data[OWN_AT..OWN_AT + ENTRY_LEN]);
            }
        }
        if size == 0 && total > 0 {
            return RankingFragmentOutcome::Ignored;
        }
        let Some(end) = offset.checked_add(size) else {
            return RankingFragmentOutcome::Ignored;
        };
        if end > MAX_ROW_BYTES {
            return RankingFragmentOutcome::Ignored;
        }
        let row_bytes = data.get(ROWS_AT..).unwrap_or(&[]);
        let take = size.min(row_bytes.len());
        if self.rows.len() < offset {
            self.rows.resize(offset, 0);
        }
        for (index, &byte) in row_bytes[..take].iter().enumerate() {
            let at = offset + index;
            if at < self.rows.len() {
                self.rows[at] = byte;
            } else {
                self.rows.push(byte);
            }
        }
        self.received = end;
        if self.received >= self.size_total {
            return RankingFragmentOutcome::Complete(self.finish());
        }
        RankingFragmentOutcome::Request(RankingNextRequest {
            command: 2,
            kind: self.kind,
            selector: self.selector,
            argument: self.argument,
            timestamp: self.timestamp,
            size_total: self.size_total as i32,
            offset: self.received as i32,
            data_size: chunk_size(self.selector),
        })
    }

    fn complete_self_only(&mut self, status: i8, data: &[u8]) -> RankingFragmentOutcome {
        self.status = status;
        if data.len() >= TOTAL_ENTRIES_AT + 4 {
            self.total_entries = u32::from_le_bytes(
                data[TOTAL_ENTRIES_AT..TOTAL_ENTRIES_AT + 4]
                    .try_into()
                    .unwrap(),
            );
        }
        if data.len() >= OWN_AT + ENTRY_LEN {
            self.own.copy_from_slice(&data[OWN_AT..OWN_AT + ENTRY_LEN]);
        }
        self.rows.clear();
        self.size_total = 0;
        self.received = 0;
        RankingFragmentOutcome::Complete(self.finish())
    }

    fn complete_error(&mut self, status: i8, data: &[u8]) -> RankingFragmentOutcome {
        self.status = status;
        if data.len() >= TOTAL_ENTRIES_AT + 4 {
            self.total_entries = u32::from_le_bytes(
                data[TOTAL_ENTRIES_AT..TOTAL_ENTRIES_AT + 4]
                    .try_into()
                    .unwrap(),
            );
        }
        self.rows.clear();
        RankingFragmentOutcome::Complete(self.finish())
    }

    fn finish(&mut self) -> RankingReply {
        self.active = false;
        let rows = self
            .rows
            .as_chunks::<ENTRY_LEN>()
            .0
            .iter()
            .take(MAX_ROWS)
            .map(|chunk| entry_from_bytes(chunk))
            .collect();
        RankingReply {
            status: self.status,
            total_entries: self.total_entries,
            own: entry_from_bytes(&self.own),
            rows,
        }
    }
}

fn entry_from_bytes(bytes: &[u8]) -> RankingEntry {
    let bytes: &[u8; ENTRY_LEN] = bytes.try_into().expect("entry chunks are 36 bytes");
    RankingEntry::from_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: usize = 36;

    fn entry(name: &str, rank: u8, score: u32) -> [u8; ENTRY] {
        let mut out = [0u8; ENTRY];
        out[..name.len()].copy_from_slice(name.as_bytes());
        out[16] = 3;
        out[24..28].copy_from_slice(&score.to_le_bytes());
        out[28..32].copy_from_slice(&1234u32.to_le_bytes());
        out[32] = rank;
        out[34] = 5;
        out[35] = 6;
        out
    }

    fn request() -> RankingRequest {
        RankingRequest {
            kind: 1,
            selector: 2,
            argument: 4,
        }
    }

    /// Header words in body order: command, result, timestamp, size total,
    /// offset, data size and the total entry count.
    type Header = (u8, i8, i32, i32, i32, i32, u32);

    fn fragment(header: Header, own: &[u8; ENTRY], rows: &[u8]) -> Vec<u8> {
        let (command, result, timestamp, total, offset, data_size, total_entries) = header;
        let mut data = vec![command, result as u8, RANKING_KIND, 2];
        data.extend_from_slice(&timestamp.to_le_bytes());
        data.extend_from_slice(&total.to_le_bytes());
        data.extend_from_slice(&offset.to_le_bytes());
        data.extend_from_slice(&data_size.to_le_bytes());
        data.extend_from_slice(&total_entries.to_le_bytes());
        data.extend_from_slice(own);
        data.extend_from_slice(rows);
        data
    }

    #[test]
    fn two_fragments_join_into_the_own_entry_and_rows() {
        let mut fetch = FishRankingFetch::default();
        fetch.start(&request());
        let own = entry("Me", 9, 80);
        let row1 = entry("Alpha", 1, 500);
        let row2 = entry("Beta", 2, 400);
        let mut rows = Vec::new();
        rows.extend_from_slice(&row1);
        rows.extend_from_slice(&row2);
        let first = fragment((1, 1, 77, 72, 0, 36, 2), &own, &rows[..36]);
        assert_eq!(
            fetch.on_fragment(&first),
            RankingFragmentOutcome::Request(RankingNextRequest {
                command: 2,
                kind: 1,
                selector: 2,
                argument: 4,
                timestamp: 77,
                size_total: 72,
                offset: 36,
                data_size: 0xb4,
            })
        );
        // A retried first fragment does not repeat its bytes.
        assert_eq!(fetch.on_fragment(&first), RankingFragmentOutcome::Ignored);
        let second = fragment((2, 1, 77, 72, 36, 36, 0), &[0; ENTRY], &rows[36..]);
        let RankingFragmentOutcome::Complete(reply) = fetch.on_fragment(&second) else {
            panic!("second fragment did not complete");
        };
        assert_eq!(reply.status, 1);
        assert_eq!(reply.total_entries, 2);
        assert_eq!(reply.own.main_job, 3);
        assert_eq!(reply.own.contest_rank, 9);
        assert_eq!(reply.own.score, 80);
        assert_eq!(reply.rows.len(), 2);
        assert_eq!(reply.rows[0].score, 500);
        assert_eq!(reply.rows[1].contest_rank, 2);
        assert!(!fetch.active());
    }

    /// A 36-byte entry with a different value in every field.
    fn distinct_entry(name: &str, fish_rank: u8, score: u32, contest_rank: u8) -> [u8; ENTRY] {
        let mut out = [0u8; ENTRY];
        out[..name.len()].copy_from_slice(name.as_bytes());
        out[16..24].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, fish_rank]);
        out[24..28].copy_from_slice(&score.to_le_bytes());
        out[28..32].copy_from_slice(&2001u32.to_le_bytes());
        out[32..36].copy_from_slice(&[contest_rank, 77, 88, 99]);
        out
    }

    /// The bytes the reference drew as "1 Amateur Alpha [1001]" and "2 Recruit
    /// Bravo [1002]" when they replaced a live 0x04D body
    /// (docs/fish-ranking-row-layout-observations-implement-1462-w87-20261223.json):
    /// the own entry at body offset 24 and the rows at 60.
    #[test]
    fn synthetic_rows_decode_at_the_reference_offsets() {
        let mut fetch = FishRankingFetch::default();
        fetch.start(&request());
        let own = distinct_entry("OwnEntry", 8, 111, 9);
        let rows = [
            distinct_entry("Alpha", 0, 1001, 1),
            distinct_entry("Bravo", 1, 1002, 2),
        ]
        .concat();
        let body = fragment((1, 1, 77, 72, 0, 72, 2), &own, &rows);
        assert_eq!(body[24..32], own[..8]);
        assert_eq!(body[60..68], rows[..8]);
        let RankingFragmentOutcome::Complete(reply) = fetch.on_fragment(&body) else {
            panic!("one-fragment list did not complete");
        };
        assert_eq!(reply.own.contest_rank, 9);
        assert_eq!(reply.own.score, 111);
        let drawn: Vec<_> = reply
            .rows
            .iter()
            .map(|row| {
                let end = row.name.iter().position(|&byte| byte == 0).unwrap_or(16);
                (
                    row.contest_rank,
                    row.fish_rank,
                    String::from_utf8_lossy(&row.name[..end]).into_owned(),
                    row.score,
                )
            })
            .collect();
        assert_eq!(
            drawn,
            [
                (1, 0, "Alpha".to_string(), 1001),
                (2, 1, "Bravo".to_string(), 1002)
            ]
        );
    }

    #[test]
    fn a_body_that_ends_before_the_rows_does_not_panic() {
        let mut fetch = FishRankingFetch::default();
        fetch.start(&request());
        let mut body = fragment((1, 1, 77, 0, 0, 0, 0), &entry("Me", 9, 80), &[]);
        body.truncate(24);
        assert!(matches!(
            fetch.on_fragment(&body),
            RankingFragmentOutcome::Complete(_)
        ));
    }

    #[test]
    fn a_short_lsb_body_clamps_rows_to_the_bytes_received() {
        // The server writes four bytes of padding before its entries, so the
        // reference row start holds only part of the sent data.
        let mut fetch = FishRankingFetch::default();
        fetch.start(&request());
        let own = entry("Me", 0, 0);
        let row = entry("Alpha", 1, 500);
        let mut body = fragment((1, 1, 0, 36, 0, 36, 1), &own, &row);
        body.truncate(64);
        let RankingFragmentOutcome::Complete(reply) = fetch.on_fragment(&body) else {
            panic!("one-fragment list did not complete");
        };
        assert_eq!(reply.rows.len(), 0, "row bytes start past the short body");
        assert_eq!(reply.total_entries, 1);
    }

    #[test]
    fn self_only_commands_complete_without_rows() {
        for command in [10u8, 11, 12, 13] {
            let mut fetch = FishRankingFetch::default();
            fetch.start(&request());
            let own = entry("Me", 7, 80);
            let data = fragment((command, 1, 0, 999, 0, 0, 42), &own, &[]);
            let RankingFragmentOutcome::Complete(reply) = fetch.on_fragment(&data) else {
                panic!("command {command} did not complete");
            };
            assert_eq!(reply.status, 1);
            assert_eq!(reply.total_entries, 42);
            assert_eq!(reply.own.contest_rank, 7);
            assert!(reply.rows.is_empty());
            assert!(!fetch.active());
        }
    }

    #[test]
    fn negative_status_completes_as_an_error() {
        let mut fetch = FishRankingFetch::default();
        fetch.start(&request());
        let own = entry("Me", 0, 0);
        let data = fragment((1, -1, 0, 36, 0, 36, 0), &own, &[]);
        let RankingFragmentOutcome::Complete(reply) = fetch.on_fragment(&data) else {
            panic!("error reply did not complete");
        };
        assert_eq!(reply.status, -1);
        assert!(reply.rows.is_empty());
    }

    #[test]
    fn stale_out_of_order_and_oversized_fragments_are_ignored() {
        let mut fetch = FishRankingFetch::default();
        fetch.start(&request());
        let own = entry("Me", 0, 0);
        let row = entry("Alpha", 1, 500);
        // Inactive fetch ignores everything.
        let first = fragment((1, 1, 77, 36, 0, 36, 1), &own, &row);
        let mut idle = FishRankingFetch::default();
        assert_eq!(idle.on_fragment(&first), RankingFragmentOutcome::Ignored);

        // Wrong kind, short body, bad offset and oversized total.
        let mut wrong_kind = first.clone();
        wrong_kind[2] = 1;
        assert_eq!(
            fetch.on_fragment(&wrong_kind),
            RankingFragmentOutcome::Ignored
        );
        assert_eq!(
            fetch.on_fragment(&first[..19]),
            RankingFragmentOutcome::Ignored
        );
        let mut wrong_offset = first.clone();
        wrong_offset[12..16].copy_from_slice(&36i32.to_le_bytes());
        assert_eq!(
            fetch.on_fragment(&wrong_offset),
            RankingFragmentOutcome::Ignored
        );
        let mut oversized = first.clone();
        oversized[8..12].copy_from_slice(&((MAX_ROW_BYTES as i32) + 1).to_le_bytes());
        assert_eq!(
            fetch.on_fragment(&oversized),
            RankingFragmentOutcome::Ignored
        );
        // Zero size with rows owed would spin.
        let mut zero = first.clone();
        zero[16..20].copy_from_slice(&0i32.to_le_bytes());
        assert_eq!(fetch.on_fragment(&zero), RankingFragmentOutcome::Ignored);
        assert!(fetch.active());
    }

    #[test]
    fn clear_drops_pending_rows_and_chunk_size_follows_selector() {
        let mut fetch = FishRankingFetch::default();
        fetch.start(&request());
        let own = entry("Me", 0, 0);
        let row = entry("Alpha", 1, 500);
        let first = fragment((1, 1, 77, 72, 0, 36, 2), &own, &row);
        assert!(matches!(
            fetch.on_fragment(&first),
            RankingFragmentOutcome::Request(_)
        ));
        fetch.clear();
        assert!(!fetch.active());
        assert_eq!(fetch.on_fragment(&first), RankingFragmentOutcome::Ignored);
        assert_eq!(chunk_size(1), 0xec);
        assert_eq!(chunk_size(2), 0xb4);
        assert_eq!(chunk_size(0), 0xb4);
    }
}
