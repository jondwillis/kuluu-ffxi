//! The UI kit: the element atlas, fonts, style tokens, input mode, menu navigation, list views,
//! catalogue art, and byte-space UI.
//!
//! `kuluu-render` re-exports every module here under its old path.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

pub mod byte_space_ui;
pub mod catalogue_art;
pub mod catalogue_panel_gate;
pub mod commands_context;
pub mod config_ids;
pub mod entity_typography;
pub mod hud_hide;
pub mod input_hints;
pub mod input_mode;
pub mod japanese_font;
pub mod keybinds;
pub mod list_cursor;
pub mod menu_nav;
pub mod nameplate_color;
pub mod nameplate_marker;
pub mod original_numeric_art;
pub mod owned_marker_art;
pub mod party_row_cursor;
pub mod pointer_marks;
pub mod row_budget;
pub mod search_nav;
pub mod ui_element_atlas;
pub mod ui_font;
pub mod ui_layout;
pub mod ui_style;
