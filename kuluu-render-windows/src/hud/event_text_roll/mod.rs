//! The text roll an event shows over the scene, 0x71 cases 0x50 to 0x55
//! (docs/charts/npc-event-text-roll.md).

mod model;
mod plugin;
mod view;

#[cfg(test)]
mod tests;

pub use model::EventTextRollEnded;
pub use plugin::EventTextRollPlugin;
