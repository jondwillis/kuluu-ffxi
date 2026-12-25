//! The job master display flag each character's zone-in burst sends.
//!
//! The reference stored the flag on the client, per character and on by
//! default, and sent it as c2s 0x11B at every zone entry, login included. The
//! server's stored value did not override it
//! (docs/observation-readings-reference-implement-084c-w468-20261225.json). So
//! the host must hold the saved flag before the first login.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

/// Whether the job master stars are shown, by character id. Clones share the
/// record. The host seeds it from its saved state and the session writes each
/// later command. A character with no entry has the display on.
#[derive(Clone, Debug, Default)]
pub struct JobMasteryRecord(Arc<RwLock<HashMap<u32, bool>>>);

impl JobMasteryRecord {
    pub fn set(&self, char_id: u32, shown: bool) {
        self.0
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(char_id, shown);
    }

    pub fn shown(&self, char_id: u32) -> bool {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&char_id)
            .copied()
            .unwrap_or(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_without_an_entry_is_shown_and_clones_share_a_change() {
        let record = JobMasteryRecord::default();
        assert!(record.shown(13));
        let shared = record.clone();
        shared.set(13, false);
        assert!(!record.shown(13));
        assert!(record.shown(14));
        shared.set(13, true);
        assert!(record.shown(13));
    }
}
