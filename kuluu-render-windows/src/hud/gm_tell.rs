//! The GM tell window: the multiple-choice prompt of an s2c 0x017 kind 0x0C
//! packet, from any sender, in a panel at the lower left above the chat log
//! (docs/speaker-gmtell-trigger-research-20261201.md; reference pin 4cb22de,
//! 2026-12-01).
//!
//! [`GmTellPlugin`] is the one owner of the prompts. It queues them and draws
//! the front one while the input mode is `InputMode::GmTell`. The input owner
//! answers the queue, and every answer leaves as a [`GmTellReply`] message.

mod model;
mod plugin;
mod view;

pub use model::{GmTellQueue, GmTellReply, GM_TELL_SLOTS};
pub use plugin::{GmTellPlugin, GmTellSystems};
pub use view::{GmTellChoiceActivated, GmTellRow, GmTellTitle, GmTellWindow};
