//! The chocobo race data that s2c 0x069 fills and event opcode 0xBF reads.
//!
//! Contract: docs/chocobo-racing-0x069-research-20261201.md (pin 4cb22de, game
//! 30261102_0). The packet copies bytes into four fixed tables. Every data
//! packet makes the set unready until the closing packet arrives, and a read of
//! an unready set yields 0.

use std::sync::{Arc, Mutex, MutexGuard};

/// Bytes in one chocobo or section record. The packet `Index` counts records.
pub const RACE_RECORD_LEN: usize = 12;
pub const RACE_CHOCOBOS: usize = 8;
pub const RACE_SECTIONS: usize = 32;
pub const RACE_PARAMS_LEN: usize = 8;
const RESULT_LEN: usize = 4;
const WORD_LEN: usize = 4;
const RECORD_WORDS: usize = RACE_RECORD_LEN / WORD_LEN;

#[derive(Debug)]
struct Store {
    ready: bool,
    /// An event read the ready set, so that event's end drops it.
    read: bool,
    params: [u8; RACE_PARAMS_LEN],
    chocobos: [u8; RACE_CHOCOBOS * RACE_RECORD_LEN],
    sections: [u8; RACE_SECTIONS * RACE_RECORD_LEN],
    result: [u8; RESULT_LEN],
}

impl Default for Store {
    fn default() -> Self {
        Self {
            ready: false,
            read: false,
            params: [0; RACE_PARAMS_LEN],
            chocobos: [0; RACE_CHOCOBOS * RACE_RECORD_LEN],
            sections: [0; RACE_SECTIONS * RACE_RECORD_LEN],
            result: [0; RESULT_LEN],
        }
    }
}

impl Store {
    fn write(&mut self) {
        self.ready = false;
        self.read = false;
    }

    fn value(&mut self, value: impl FnOnce(&Self) -> Option<u32>) -> u32 {
        if !self.ready {
            return 0;
        }
        self.read = true;
        value(self).unwrap_or(0)
    }
}

fn word(bytes: &[u8], index: usize) -> Option<u32> {
    let start = index.checked_mul(WORD_LEN)?;
    let bytes = bytes.get(start..start.checked_add(WORD_LEN)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn record_word(table: &[u8], record: usize, dword: usize) -> Option<u32> {
    if dword >= RECORD_WORDS {
        return None;
    }
    let start = record.checked_mul(RACE_RECORD_LEN)?;
    word(
        table.get(start..start.checked_add(RACE_RECORD_LEN)?)?,
        dword,
    )
}

/// Copy `bytes` to record `index` of `table`. A copy that does not fit is
/// dropped whole; the reference does not check the bounds.
fn copy_records(table: &mut [u8], index: u8, bytes: &[u8]) {
    let start = usize::from(index) * RACE_RECORD_LEN;
    if let Some(dest) = table.get_mut(start..start + bytes.len()) {
        dest.copy_from_slice(bytes);
    }
}

/// A shared handle to the race data. The packet owner writes it and every event
/// VM that holds a clone reads it.
#[derive(Clone, Debug, Default)]
pub struct ChocoboRaceData(Arc<Mutex<Store>>);

impl ChocoboRaceData {
    fn store(&self) -> MutexGuard<'_, Store> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn set_params(&self, params: [u8; RACE_PARAMS_LEN]) {
        let mut store = self.store();
        store.write();
        store.params = params;
    }

    pub fn copy_chocobos(&self, index: u8, bytes: &[u8]) {
        let mut store = self.store();
        store.write();
        copy_records(&mut store.chocobos, index, bytes);
    }

    pub fn copy_sections(&self, index: u8, bytes: &[u8]) {
        let mut store = self.store();
        store.write();
        copy_records(&mut store.sections, index, bytes);
    }

    /// The result table is one word, and the packet index does not move it.
    /// Bytes past the word are dropped.
    pub fn copy_result(&self, bytes: &[u8]) {
        let mut store = self.store();
        store.write();
        let len = bytes.len().min(RESULT_LEN);
        store.result[..len].copy_from_slice(&bytes[..len]);
    }

    /// The closing packet: the set is complete.
    pub fn complete(&self) {
        self.store().ready = true;
    }

    pub fn clear(&self) {
        *self.store() = Store::default();
    }

    /// An event ended. Drop the set if that event read it.
    pub fn finish_event(&self) {
        let mut store = self.store();
        if store.read {
            *store = Store::default();
        }
    }

    pub fn race_param(&self, index: usize) -> u32 {
        self.store().value(|store| word(&store.params, index))
    }

    pub fn chocobo_param(&self, chocobo: usize, dword: usize) -> u32 {
        self.store()
            .value(|store| record_word(&store.chocobos, chocobo, dword))
    }

    pub fn section_param(&self, section: usize, dword: usize) -> u32 {
        self.store()
            .value(|store| record_word(&store.sections, section, dword))
    }

    pub fn result(&self) -> u32 {
        self.store().value(|store| word(&store.result, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled() -> ChocoboRaceData {
        let data = ChocoboRaceData::default();
        data.set_params([8, 0, 0, 0, 1, 0, 0, 0x80]);
        let mut record = [0u8; RACE_RECORD_LEN];
        record[4] = 0x60;
        data.copy_chocobos(7, &record);
        record[0] = 0x21;
        data.copy_sections(31, &record);
        data.copy_result(&[0x21, 0x43, 0x65, 0x87]);
        data.complete();
        data
    }

    #[test]
    fn a_complete_set_reads_back_each_table() {
        let data = filled();
        assert_eq!(data.race_param(0), 8);
        assert_eq!(data.race_param(1), 0x8000_0001);
        assert_eq!(data.chocobo_param(7, 1), 0x60);
        assert_eq!(data.section_param(31, 0), 0x21);
        assert_eq!(data.result(), 0x8765_4321);
    }

    #[test]
    fn out_of_range_reads_and_writes_do_nothing() {
        let data = filled();
        data.copy_chocobos(8, &[0xFF; RACE_RECORD_LEN]);
        data.copy_sections(31, &[0xFF; RACE_RECORD_LEN * 2]);
        data.copy_result(&[1; 8]);
        data.complete();
        assert_eq!(data.race_param(2), 0);
        assert_eq!(data.chocobo_param(8, 0), 0);
        assert_eq!(data.chocobo_param(0, 3), 0);
        assert_eq!(data.section_param(32, 0), 0);
        assert_eq!(data.section_param(31, 0), 0x21);
        assert_eq!(data.result(), 0x0101_0101);
    }

    #[test]
    fn a_data_packet_unreadies_the_set() {
        let data = filled();
        data.copy_result(&[0; 4]);
        assert_eq!(data.race_param(0), 0);
        data.complete();
        assert_eq!(data.race_param(0), 8);
    }

    #[test]
    fn an_event_end_drops_only_a_set_it_read() {
        let data = filled();
        data.finish_event();
        assert_eq!(data.race_param(0), 8);
        data.finish_event();
        assert_eq!(data.race_param(0), 0);

        let data = filled();
        let _ = data.result();
        data.set_params([2, 0, 0, 0, 0, 0, 0, 0]);
        data.complete();
        data.finish_event();
        assert_eq!(data.race_param(0), 2);
    }
}
