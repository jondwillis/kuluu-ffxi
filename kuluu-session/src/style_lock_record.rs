//! The style lock record each character's zone-in burst sends.
//!
//! The reference kept the record per character and sent it as c2s 0x053 inside
//! the burst at every zone entry, login included
//! (docs/slash-command-november-retrial-observations.json, `zone_in`). No
//! inbound packet tells the client the state, so the host must hold the saved
//! record before the first login.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use crate::state::StyleLockMode;

/// Whether the style lock is on, by character id. Clones share the record. The
/// host seeds it from its saved state and writes each later change; the session
/// only reads it. A character with no entry sends nothing at zone entry.
#[derive(Clone, Debug, Default)]
pub struct StyleLockRecord(Arc<RwLock<HashMap<u32, bool>>>);

impl StyleLockRecord {
    pub fn set(&self, char_id: u32, on: bool) {
        self.0
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(char_id, on);
    }

    pub fn get(&self, char_id: u32) -> Option<bool> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&char_id)
            .copied()
    }

    /// The request a zone entry of `char_id` sends, if its state is known.
    pub fn zone_entry_mode(&self, char_id: u32) -> Option<StyleLockMode> {
        self.get(char_id).map(|on| {
            if on {
                StyleLockMode::OnSilent
            } else {
                StyleLockMode::Off
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_entry_sends_the_recorded_state_of_that_character_only() {
        let record = StyleLockRecord::default();
        assert_eq!(record.zone_entry_mode(13), None);
        let shared = record.clone();
        shared.set(13, true);
        assert_eq!(record.zone_entry_mode(13), Some(StyleLockMode::OnSilent));
        assert_eq!(record.zone_entry_mode(14), None);
        shared.set(13, false);
        assert_eq!(record.zone_entry_mode(13), Some(StyleLockMode::Off));
    }
}
