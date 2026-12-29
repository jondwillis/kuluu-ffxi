//! Target selection: the baseline owner of Tab/Shift-Tab cycling, nearest keys,
//! Enter-with-no-target selection, and sub-target confirm-step start.

pub mod actor_order;
pub(crate) mod by_id;
pub mod command_range;
pub mod ground_target;
pub mod input;
pub mod model;
pub mod nearest;
pub mod party_cursor;
pub mod plugin;
pub mod sub_target;

#[cfg(test)]
pub(crate) use plugin::add_target_assign;
pub use plugin::{SubTargetStartSet, TargetSelectionPlugin, TargetSelectionSet};
