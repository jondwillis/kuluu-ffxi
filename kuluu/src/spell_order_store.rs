//! Per-character Magic list order, kept in a Kuluu-owned file.
//!
//! The reference keeps the spell list order per character across a relog: a
//! newly learned spell stays last and an Auto sort stays applied
//! (docs/blue-magic-list-followup-paired-observations-implement-0e8f-w64-20261224.json).
//! Kuluu keeps the same rule in its own settings directory and never reads the
//! reference's file.

use std::path::PathBuf;

use bevy::prelude::{App, Plugin, Resource};

use crate::ability_order_store::{AbilityOrderStore, AbilityOrderStoreRes, AbilityOrders};
use crate::deferred_write::DeferredWrite;

const SPELL_ORDER_FILE: &str = "spell-order.json";

/// The Magic list is one retained order across all categories, stored under one page key.
const LIST_KEY: u64 = 0;

/// The spell order's file, with the load and save rules of the ability order.
/// Without a store the order stays session-only.
#[derive(Resource, Debug, Clone, Default)]
pub struct SpellOrderStoreRes(AbilityOrderStoreRes);

impl SpellOrderStoreRes {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self(AbilityOrderStoreRes::new(path.map(AbilityOrderStore::new)))
    }

    /// Loads a character's order on login or switch; empty when none is stored.
    pub fn load(&mut self, char_id: u32) -> Vec<u16> {
        self.0.load(char_id).remove(&LIST_KEY).unwrap_or_default()
    }

    /// Records the order for writing when it differs from the last load or record. After a
    /// failed load nothing is recorded, so a damaged file stays for inspection.
    pub fn save_if_changed(&mut self, char_id: u32, order: &[u16]) {
        if !order.is_empty() {
            self.0
                .save_if_changed(char_id, &AbilityOrders::from([(LIST_KEY, order.to_vec())]));
        }
    }
}

impl DeferredWrite for SpellOrderStoreRes {
    fn write_pending(&mut self) {
        self.0.write_pending();
    }
}

/// Holds the Magic list order per character. Omit its persistence member to keep
/// changes session-only.
pub struct SpellOrderStorePlugin;

impl Plugin for SpellOrderStorePlugin {
    fn build(&self, app: &mut App) {
        let path = match kuluu_session::config_dir::config_file(SPELL_ORDER_FILE) {
            Ok(path) => Some(path),
            Err(e) => {
                tracing::warn!(error = %e, "spell order: no config dir; order will not persist");
                None
            }
        };
        app.insert_resource(SpellOrderStoreRes::new(path));
    }
}
