//! Per-character Abilities list order, kept in a Kuluu-owned file.
//!
//! The reference keeps one retained ordinal list per character across
//! relogs (docs/ability-list-order-aix-dat-20261219.md). Kuluu keeps the
//! same semantics in its own settings directory and never reads that file.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

use crate::deferred_write::DeferredWrite;

pub const ABILITY_ORDER_FILE_VERSION: u32 = 1;

/// Ability ids in list order, keyed by category page number.
pub type AbilityOrders = BTreeMap<u64, Vec<u16>>;

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AbilityOrderFile {
    pub version: u32,
    #[serde(default)]
    pub chars: HashMap<u32, AbilityOrders>,
}

#[derive(Debug, Clone)]
pub struct AbilityOrderStore {
    path: PathBuf,
}

impl AbilityOrderStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> Result<PathBuf> {
        kuluu_session::config_dir::config_file("ability-order.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn load_all(&self) -> Result<AbilityOrderFile> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(AbilityOrderFile {
                    version: ABILITY_ORDER_FILE_VERSION,
                    chars: HashMap::new(),
                });
            }
            Err(e) => return Err(e).with_context(|| format!("read {}", self.path.display())),
        };
        let file: AbilityOrderFile = serde_json::from_slice(&bytes)
            .with_context(|| format!("parse {}", self.path.display()))?;
        if file.version > ABILITY_ORDER_FILE_VERSION {
            return Err(anyhow!(
                "{} has order schema version {}, this build understands up to {ABILITY_ORDER_FILE_VERSION}",
                self.path.display(),
                file.version,
            ));
        }
        Ok(file)
    }

    /// One character's orders; empty when the file or character is absent.
    pub fn load_for(&self, char_id: u32) -> Result<AbilityOrders> {
        Ok(self.load_all()?.chars.remove(&char_id).unwrap_or_default())
    }

    /// Replaces one character's orders. Refuses to write over an unreadable
    /// file, so a damaged file never costs another character their order.
    pub fn save_for(&self, char_id: u32, orders: &AbilityOrders) -> Result<()> {
        let mut all = self.load_all()?;
        all.version = ABILITY_ORDER_FILE_VERSION;
        all.chars.insert(char_id, orders.clone());
        let bytes = serde_json::to_vec_pretty(&all).context("serialize ability order")?;
        crate::atomic_file::write_atomically(&self.path, &bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
        Ok(())
    }
}

/// The store plus what was last loaded or recorded, so only real changes
/// save. Without a store the order stays session-only.
#[derive(Resource, Debug, Clone, Default)]
pub struct AbilityOrderStoreRes {
    pub store: Option<AbilityOrderStore>,
    saved: AbilityOrders,
    /// A failed load never saves, so a damaged file stays for inspection.
    load_failed: bool,
    save_issue_notified: bool,
    /// The character and orders that the persistence member has still to write.
    pending: Option<(u32, AbilityOrders)>,
}

impl AbilityOrderStoreRes {
    pub fn new(store: Option<AbilityOrderStore>) -> Self {
        Self {
            store,
            ..Self::default()
        }
    }

    /// Loads a character's orders on login or switch.
    pub fn load(&mut self, char_id: u32) -> AbilityOrders {
        self.load_failed = false;
        let loaded = match &self.store {
            Some(store) => store
                .load_for(char_id)
                .map_err(|e| (store.path().to_owned(), e)),
            None => Ok(AbilityOrders::new()),
        };
        let orders = loaded.unwrap_or_else(|(path, e)| {
            tracing::warn!(path = %path.display(), error = %e, "list order: load failed");
            self.load_failed = true;
            AbilityOrders::new()
        });
        self.saved = orders.clone();
        orders
    }

    /// Records the orders for writing when they differ from the last load or record.
    pub fn save_if_changed(&mut self, char_id: u32, orders: &AbilityOrders) {
        if self.load_failed || *orders == self.saved {
            return;
        }
        self.saved = orders.clone();
        self.pending = Some((char_id, orders.clone()));
    }
}

impl DeferredWrite for AbilityOrderStoreRes {
    fn write_pending(&mut self) {
        let (Some((id, orders)), Some(store)) = (self.pending.take(), self.store.as_ref()) else {
            return;
        };
        if let Err(e) = store.save_for(id, &orders) {
            if !self.save_issue_notified {
                tracing::warn!(path = %store.path().display(), error = %e, "list order: save failed");
                self.save_issue_notified = true;
            }
        }
    }
}

/// No config dir: the order stays session-only rather than persisting
/// somewhere volatile.
pub fn load_or_default() -> AbilityOrderStoreRes {
    match AbilityOrderStore::default_path() {
        Ok(path) => AbilityOrderStoreRes::new(Some(AbilityOrderStore::new(path))),
        Err(e) => {
            tracing::warn!(error = %e, "ability order: no config dir; order will not persist");
            AbilityOrderStoreRes::new(None)
        }
    }
}

/// Holds the Abilities list order per character. Omit its persistence member to
/// keep changes session-only.
pub struct AbilityOrderStorePlugin;

impl bevy::prelude::Plugin for AbilityOrderStorePlugin {
    fn build(&self, app: &mut bevy::prelude::App) {
        app.insert_resource(load_or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_persist_per_character() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "kuluu-ability-order-{}-{stamp}.json",
            std::process::id()
        ));
        let store = AbilityOrderStore::new(path.clone());
        assert!(store.load_for(7).unwrap().is_empty());
        store
            .save_for(7, &AbilityOrders::from([(2, vec![5, 3])]))
            .unwrap();
        store
            .save_for(8, &AbilityOrders::from([(2, vec![1])]))
            .unwrap();
        assert_eq!(store.load_for(7).unwrap()[&2], [5, 3]);
        assert_eq!(store.load_for(8).unwrap()[&2], [1]);
        std::fs::remove_file(path).ok();
    }
}
