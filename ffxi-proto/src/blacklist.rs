//! The Blacklist packets: the c2s edit request, the s2c edit result and the s2c list.
//!
//! The layouts are the observed bytes of the reference on pin 4cb22de, game
//! 30261102_0 (docs/blacklist-mutelist-reference-observations-implement-ad37-w55-20261216.json).
//! Offsets count from the byte after the 4-byte packet header.

/// c2s 0x03D, the Blacklist edit request.
pub const C2S_EDIT: u16 = 0x03D;
/// s2c 0x041, the Blacklist list the server sends on every zone-in.
pub const S2C_LIST: u16 = 0x041;
/// s2c 0x042, the answer to one edit request.
pub const S2C_RESULT: u16 = 0x042;

/// Name field width in every Blacklist packet.
pub const NAME_LEN: usize = 16;
/// Entry slots in one s2c list packet. A longer list arrives in several.
pub const LIST_SLOTS: usize = 12;
/// Entries the client's list holds; it drops any beyond them (a static read of the
/// pinned client that no observation file records yet).
pub const LIST_CAPACITY: usize = 300;
const LIST_ENTRY_LEN: usize = 4 + NAME_LEN;
const LIST_STAT_OFFSET: usize = LIST_SLOTS * LIST_ENTRY_LEN;

/// What an edit request does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BlacklistOp {
    Add,
    Delete,
}

/// The body of a c2s 0x03D request: the target account id (0 on add, the
/// listed id on delete), the name and the operation byte. 24 bytes.
pub fn encode_edit_body(account_id: u32, name: &str, op: BlacklistOp) -> [u8; 24] {
    let mut body = [0u8; 24];
    body[0..4].copy_from_slice(&account_id.to_le_bytes());
    let bytes = name.as_bytes();
    let len = bytes.len().min(NAME_LEN);
    body[4..4 + len].copy_from_slice(&bytes[..len]);
    body[4 + NAME_LEN] = match op {
        BlacklistOp::Add => 0,
        BlacklistOp::Delete => 1,
    };
    body
}

/// What the server answered to an edit request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BlacklistOutcome {
    Added,
    Deleted,
    Failed,
}

/// s2c 0x042.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BlacklistResult {
    /// The target's account id, 0 on failure.
    pub account_id: u32,
    pub name: String,
    pub outcome: BlacklistOutcome,
}

impl BlacklistResult {
    pub fn decode(body: &[u8]) -> Option<Self> {
        if body.len() < 4 + NAME_LEN + 1 {
            return None;
        }
        let outcome = match body[4 + NAME_LEN] {
            0 => BlacklistOutcome::Added,
            1 => BlacklistOutcome::Deleted,
            2 => BlacklistOutcome::Failed,
            _ => return None,
        };
        Some(Self {
            account_id: u32::from_le_bytes(body[0..4].try_into().ok()?),
            name: read_name(&body[4..4 + NAME_LEN]),
            outcome,
        })
    }
}

/// One listed player.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BlacklistEntry {
    pub id: u32,
    pub name: String,
}

/// s2c 0x041.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BlacklistList {
    pub entries: Vec<BlacklistEntry>,
    /// Stat bit 0: the client drops its list before applying this one.
    pub reset: bool,
    /// Stat bit 1: no further list packet follows.
    pub last: bool,
}

impl BlacklistList {
    pub fn decode(body: &[u8]) -> Option<Self> {
        if body.len() < LIST_STAT_OFFSET + 2 {
            return None;
        }
        let count = usize::from(body[LIST_STAT_OFFSET + 1]).min(LIST_SLOTS);
        let stat = body[LIST_STAT_OFFSET];
        let entries = (0..count)
            .map(|slot| {
                let at = slot * LIST_ENTRY_LEN;
                BlacklistEntry {
                    id: u32::from_le_bytes(body[at..at + 4].try_into().unwrap()),
                    name: read_name(&body[at + 4..at + LIST_ENTRY_LEN]),
                }
            })
            .collect();
        Some(Self {
            entries,
            reset: stat & 1 != 0,
            last: stat & 2 != 0,
        })
    }
}

fn read_name(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn the_edit_body_matches_the_observed_packets() {
        let add = hex("3d0ec2000000000053686164656e6174697665000000000000000000");
        assert_eq!(
            encode_edit_body(0, "Shadenative", BlacklistOp::Add)[..],
            add[4..]
        );
        let delete = hex("3d0e0401ed03000053686164656e6174697665000000000001000000");
        assert_eq!(
            encode_edit_body(1005, "Shadenative", BlacklistOp::Delete)[..],
            delete[4..]
        );
    }

    #[test]
    fn the_results_decode_as_observed() {
        let ok = BlacklistResult::decode(
            &hex("420e2901ed03000053686164656e6174697665000000000000000000")[4..],
        )
        .unwrap();
        assert_eq!(ok.account_id, 1005);
        assert_eq!(ok.name, "Shadenative");
        assert_eq!(ok.outcome, BlacklistOutcome::Added);
        let gone = BlacklistResult::decode(
            &hex("420e3c01ed03000053686164656e6174697665000000000001000000")[4..],
        )
        .unwrap();
        assert_eq!(gone.outcome, BlacklistOutcome::Deleted);
        let failed = BlacklistResult::decode(
            &hex("420e6801000000000000000000000000000000000000000002000000")[4..],
        )
        .unwrap();
        assert_eq!(failed.outcome, BlacklistOutcome::Failed);
        assert_eq!(failed.name, "");
    }

    #[test]
    fn the_list_reads_entries_and_flags() {
        let mut body = vec![0u8; 244];
        body[0..4].copy_from_slice(&8u32.to_le_bytes());
        body[4..15].copy_from_slice(b"Shadenative");
        body[240] = 3;
        body[241] = 1;
        let list = BlacklistList::decode(&body).unwrap();
        assert_eq!(
            list.entries,
            vec![BlacklistEntry {
                id: 8,
                name: "Shadenative".into()
            }]
        );
        assert!(list.reset && list.last);
        body[241] = 0;
        assert!(BlacklistList::decode(&body).unwrap().entries.is_empty());
        assert!(BlacklistList::decode(&body[..200]).is_none());
    }
}
