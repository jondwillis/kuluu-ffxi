//! Received Blue Magic selections and immutable sparse slot-edit requests.

use crate::decode::DecodeError;

pub const EXTENDED_JOB_OPCODE: u16 = 0x044;
pub const SLOT_EDIT_OPCODE: u16 = 0x102;
pub const SLOT_EDIT_BODY_BYTES: usize = 160;
/// Original job code of Blue Mage, the only job whose record this module edits.
pub const BLUE_MAGE_JOB: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtendedJob {
    pub job: u8,
    pub table: usize,
    /// Received prefix bytes following the job and table selectors.
    pub opaque_prefix: [u8; 2],
    pub selected: [u8; 20],
}

impl ExtendedJob {
    /// Builds one sparse edit without changing the retained selection.
    /// Zero removes the previous index; nonzero assigns a relative Blue Magic index.
    /// Callers must separately qualify connection ownership, collection variant and gameplay eligibility.
    pub fn slot_edit(&self, slot: usize, command: u8) -> Result<SlotEditRequest, SlotEditError> {
        if self.job != BLUE_MAGE_JOB {
            return Err(SlotEditError::NotBlueMagic);
        }
        if self.table > 1 {
            return Err(SlotEditError::InvalidTable);
        }
        let previous = *self.selected.get(slot).ok_or(SlotEditError::InvalidSlot)?;
        if command == previous {
            return Err(SlotEditError::Unchanged);
        }
        let mut body = [0; SLOT_EDIT_BODY_BYTES];
        body[0] = command;
        // The original builder leaves bytes 2/3 unwritten; zero is native serialization policy.
        body[4..8].copy_from_slice(&[
            self.job,
            self.table as u8,
            self.opaque_prefix[0],
            self.opaque_prefix[1],
        ]);
        body[8 + slot] = if command == 0 { previous } else { command };
        Ok(SlotEditRequest { body })
    }

    /// Builds the Remove All request: command zero with every retained index in the array.
    /// The reference sent this as one request, with slot one's index and zeros elsewhere
    /// when only slot one was set. It is sent with an empty array too
    /// (docs/charts/audio-system-sound-triggers.md, "Blue magic set spells").
    pub fn remove_all(&self) -> Result<SlotEditRequest, SlotEditError> {
        if self.job != BLUE_MAGE_JOB {
            return Err(SlotEditError::NotBlueMagic);
        }
        if self.table > 1 {
            return Err(SlotEditError::InvalidTable);
        }
        let mut body = [0; SLOT_EDIT_BODY_BYTES];
        body[4..8].copy_from_slice(&[
            self.job,
            self.table as u8,
            self.opaque_prefix[0],
            self.opaque_prefix[1],
        ]);
        body[8..28].copy_from_slice(&self.selected);
        Ok(SlotEditRequest { body })
    }

    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        require(body, 156)?;
        if body[1] > 1 {
            return Ok(None);
        }
        Ok(Some(Self {
            job: body[0],
            table: usize::from(body[1]),
            opaque_prefix: [body[2], body[3]],
            selected: body[4..24]
                .try_into()
                .expect("complete record contains selected fields"),
        }))
    }
}

/// A validated body for the existing map framer; it contains no transport header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotEditRequest {
    body: [u8; SLOT_EDIT_BODY_BYTES],
}

impl SlotEditRequest {
    pub fn body(&self) -> &[u8; SLOT_EDIT_BODY_BYTES] {
        &self.body
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SlotEditError {
    #[error("the retained record is not Blue Magic")]
    NotBlueMagic,
    #[error("the retained table is neither Main nor Sub")]
    InvalidTable,
    #[error("the stored slot is outside the twenty-slot record")]
    InvalidSlot,
    #[error("the requested command equals the retained slot")]
    Unchanged,
}

fn require(body: &[u8], length: usize) -> Result<(), DecodeError> {
    if body.len() < length {
        Err(DecodeError::Truncated(length, body.len()))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_record_preserves_all_slots_and_rejects_every_partial_length() {
        let mut body = [0; 160];
        body[0] = 16;
        for length in 0..156 {
            assert!(ExtendedJob::decode(&body[..length]).is_err());
        }
        for table in 0..=255u8 {
            body[1] = table;
            assert_eq!(ExtendedJob::decode(&body).unwrap().is_some(), table < 2);
        }
        body[1] = 1;
        body[4..24].copy_from_slice(&std::array::from_fn::<_, 20, _>(|slot| slot as u8));
        assert_eq!(
            ExtendedJob::decode(&body).unwrap().unwrap().selected,
            std::array::from_fn(|slot| slot as u8)
        );
        assert_eq!(
            ExtendedJob::decode(&body[..156]).unwrap(),
            ExtendedJob::decode(&body).unwrap()
        );
        for value in 0..=255u8 {
            body[4..24].fill(value);
            let decoded = ExtendedJob::decode(&body).unwrap().unwrap();
            assert_eq!(decoded.selected, [value; 20]);
            assert_eq!(decoded.table, 1);
            assert_eq!(decoded.job, 16);
        }
    }

    fn record(table: u8) -> ExtendedJob {
        let mut body = [0; 156];
        body[..4].copy_from_slice(&[16, table, 0xa5, 0x5a]);
        body[4..24].copy_from_slice(&std::array::from_fn::<_, 20, _>(|i| i as u8 + 1));
        ExtendedJob::decode(&body).unwrap().unwrap()
    }

    #[test]
    fn sparse_assign_replace_remove_preserve_prefix_and_source() {
        for table in 0..=1 {
            let source = record(table);
            let original = source;
            for slot in 0..20 {
                for command in 0..=255 {
                    if command == source.selected[slot] {
                        assert_eq!(
                            source.slot_edit(slot, command),
                            Err(SlotEditError::Unchanged)
                        );
                        continue;
                    }
                    let request = source.slot_edit(slot, command).unwrap();
                    let body = request.body();
                    assert_eq!(body[0], command);
                    assert_eq!(&body[1..4], &[0; 3]);
                    assert_eq!(&body[4..8], &[16, table, 0xa5, 0x5a]);
                    for index in 0..20 {
                        let expected = if index != slot {
                            0
                        } else if command == 0 {
                            source.selected[slot]
                        } else {
                            command
                        };
                        assert_eq!(body[8 + index], expected);
                    }
                    assert!(body[28..].iter().all(|&b| b == 0));
                    assert_eq!(source, original);
                }
            }
        }
    }

    #[test]
    fn edit_rejects_invalid_records_slots_and_empty_removal() {
        let mut source = record(0);
        for slot in [20, 21, usize::MAX] {
            assert_eq!(source.slot_edit(slot, 35), Err(SlotEditError::InvalidSlot));
        }
        for job in 0..=255 {
            source.job = job;
            if job != 16 {
                assert_eq!(source.slot_edit(0, 35), Err(SlotEditError::NotBlueMagic));
            }
        }
        source.job = 16;
        for table in 2..=256 {
            source.table = table;
            assert_eq!(source.slot_edit(0, 35), Err(SlotEditError::InvalidTable));
        }
        source.table = 0;
        source.selected[0] = 0;
        assert_eq!(source.slot_edit(0, 0), Err(SlotEditError::Unchanged));
    }

    #[test]
    fn normalized_cocoon_assignment_body() {
        let mut source = record(0);
        source.opaque_prefix = [0, 0];
        source.selected = [0; 20];
        source.selected[0] = 5;
        let original = source;
        let request = source.slot_edit(1, 35).unwrap();
        let mut expected = [0; 160];
        expected[0] = 35;
        expected[4] = 16;
        expected[9] = 35;
        assert_eq!(request.body(), &expected);
        assert_eq!(source, original);
        assert_eq!(SLOT_EDIT_OPCODE, 258);
    }

    #[test]
    fn removal_carries_every_nonzero_previous_index() {
        for table in 0..=1 {
            let mut source = record(table);
            for slot in [0, 19] {
                for previous in 1..=255 {
                    source.selected[slot] = previous;
                    let original = source;
                    let request = source.slot_edit(slot, 0).unwrap();
                    assert_eq!(request.body()[0], 0);
                    assert_eq!(request.body()[8 + slot], previous);
                    assert_eq!(source, original);
                }
            }
        }
    }

    #[test]
    fn remove_all_carries_every_retained_index_and_an_empty_set() {
        let mut source = record(1);
        source.selected = [0; 20];
        let empty = *source.remove_all().unwrap().body();
        assert_eq!(&empty[..8], &[0, 0, 0, 0, 16, 1, 0xa5, 0x5a]);
        assert!(empty[8..].iter().all(|&byte| byte == 0));
        source.selected[0] = 5;
        source.selected[19] = 9;
        let body = *source.remove_all().unwrap().body();
        assert_eq!(&body[..8], &[0, 0, 0, 0, 16, 1, 0xa5, 0x5a]);
        assert_eq!(&body[8..28], &source.selected);
        assert!(body[28..].iter().all(|&b| b == 0));
        source.job = 1;
        assert_eq!(source.remove_all(), Err(SlotEditError::NotBlueMagic));
        source.job = 16;
        source.table = 2;
        assert_eq!(source.remove_all(), Err(SlotEditError::InvalidTable));
    }

    #[test]
    fn received_prefix_retains_every_opaque_byte() {
        let mut body = [0; 156];
        body[0] = 16;
        for a in 0..=255 {
            for b in 0..=255 {
                body[2..4].copy_from_slice(&[a, b]);
                let source = ExtendedJob::decode(&body).unwrap().unwrap();
                assert_eq!(source.opaque_prefix, [a, b]);
                assert_eq!(
                    &source.slot_edit(19, 255).unwrap().body()[4..8],
                    &[16, 0, a, b]
                );
            }
        }
    }
}
