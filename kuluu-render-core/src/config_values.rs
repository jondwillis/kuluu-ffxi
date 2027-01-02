//! Config setting keys and their current values, below the Config pages.
//!
//! The page tables in `hud::config_page` own each key's field and initial value.
//! A consumer outside the HUD reads a value with [`ConfigFieldValues::get_or`]
//! and passes its own initial constant; a composition test checks that each
//! constant equals the page table's initial value.

use std::collections::BTreeMap;

use bevy::prelude::*;

/// A setting that a Config field edits, by its name in a settings file.
/// The host binds each key to its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConfigKey(&'static str);

impl ConfigKey {
    pub const AUTO_TARGET: Self = Self("auto_target");
    pub const EFFECTS_VOLUME: Self = Self("effects_volume");
    pub const MUSIC_VOLUME: Self = Self("music_volume");
    pub const GAMMA_RED: Self = Self("gamma_red");
    pub const GAMMA_GREEN: Self = Self("gamma_green");
    pub const GAMMA_BLUE: Self = Self("gamma_blue");
    pub const INVENTORY_SORT: Self = Self("inventory_sort");
    pub const INVENTORY_SORT_TYPE: Self = Self("inventory_sort_type");
    /// How other players' armour draws: 0 is Normal, 1 is Static.
    pub const PC_ARMOR_DISPLAY: Self = Self("pc_armor_display");
    pub const KEYBOARD_SIZE: Self = Self("keyboard_size");
    pub const AUTO_DISCONNECT: Self = Self("auto_disconnect");
    pub const CHAT_FILTER_TELL: Self = Self("chat_filter_tell");

    /// The Party menu's Alarm Type: 0 is OFF, 1 to 7 pick a sound.
    pub const PARTY_INVITATION_SOUND: Self = Self("party_invitation_sound");

    /// A key for page data. Each name must belong to one field.
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    /// The key's name in a settings file.
    pub const fn name(self) -> &'static str {
        self.0
    }
}

/// The Tell row's chime choice, stored with its state: OFF or Hold plus this
/// bit. Older stores hold only OFF and Hold.
pub const STATE_CHIME: u16 = 4;

/// The Tell row before any edit: OFF with the chime
/// (docs/chat-filter-defaults-escape-log-and-party-panel-paired-observations-implement-0e8f-w91-20261225.json).
/// The reference keeps the chime in its own option, which starts at 1
/// (docs/config-option-ids-static-research-20261204.md, option `0x47`).
pub const TELL_FILTER_INITIAL: u16 = STATE_CHIME;

/// The current value of every key, as the owners report it. The host writes
/// it before the presenter runs; a key it does not report shows its initial
/// value.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct ConfigFieldValues(BTreeMap<ConfigKey, u16>);

impl ConfigFieldValues {
    /// The stored value of `key`, or `initial` when no owner wrote it.
    /// `initial` must equal the key's page-table initial value.
    pub fn get_or(&self, key: ConfigKey, initial: u16) -> u16 {
        self.0.get(&key).copied().unwrap_or(initial)
    }

    /// Whether `key` was ever written, as opposed to showing its initial value.
    pub fn is_set(&self, key: ConfigKey) -> bool {
        self.0.contains_key(&key)
    }

    pub fn set(&mut self, key: ConfigKey, value: u16) {
        self.0.insert(key, value);
    }
}
