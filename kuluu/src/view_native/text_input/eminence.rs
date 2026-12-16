//! The Records of Eminence branch of the Quests window.
//!
//! The Quests root (`quests_menu`) opens two pages of this branch: the RoE
//! Current list, headed `Current n/30`, and the Objective List, whose levels
//! follow the install's category tree. Both are drawn by the shared Quests
//! list window; the objective detail and its Yes | No prompt are drawn by
//! the shared Quests detail pane. The reference route is in
//! docs/roe-observations.json and the data and packet sources in
//! docs/roe-data-sources-20261215.md.
//!
//! The Objective List opens only once the session holds s2c 0x110, 0x111
//! and the last page of 0x112. Not modelled: Left/Right paging of the RoE
//! header, timed and Vana'Bout objectives in the Objective List, and the
//! player-flag (type 4), skill and Unity conditions of the category tree,
//! which hide their children here, the progress-reset warning (77.DAT entry
//! 116) before removing an objective with progress, and the refusal texts
//! for a full log or a completed objective, which open no prompt here.

mod input;
pub mod model;
mod plugin;
mod publish;

#[cfg(test)]
mod tests;

pub use model::{EminenceEntry, EminenceRequest};
pub use plugin::{EminencePlugin, EminenceSet};
