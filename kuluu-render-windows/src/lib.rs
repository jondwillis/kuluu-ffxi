//! The HUD windows: the `hud` module, the minimap, the combat popup, and Mog House views.
//!
//! `kuluu-render` re-exports every module here under its old path.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

pub mod catalogue_text;
pub mod command_text;
pub mod debug_chat;
pub mod hud;
pub mod journal_metadata;
#[cfg(not(target_arch = "wasm32"))]
pub mod minimap;
