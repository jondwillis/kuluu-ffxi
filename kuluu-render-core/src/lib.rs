//! Contracts that every render layer shares: components, scene sources, the entity table, system
//! sets, shared settings and config values, Vana'diel time, and test support.
//!
//! `kuluu-render` re-exports every module here under its old path.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

#[cfg(not(target_arch = "wasm32"))]
pub mod audio_state;
pub mod battle_tables;
pub mod camera_preferences;
pub mod chat_filter;
pub mod chat_mask;
pub mod client_settings;
pub mod components;
pub mod config_values;
pub mod coords;
pub mod cutscene_mode;
pub mod damage_display;
pub mod dat_root;
pub mod debug_panels;
pub mod drawn_view;
pub mod effect_filter;
pub mod element_sort;
pub mod entity_table;
pub mod env_flags;
pub mod equip_slot;
pub mod frame_clock;
pub mod graphics_settings;
pub mod hud_settings;
pub mod input_feedback_settings;
pub mod launcher_filter;
pub mod lcg;
pub mod live_dead;
pub mod lock_on;
pub mod logout_flow;
#[cfg(not(target_arch = "wasm32"))]
pub mod map_state;
pub mod mog_view_state;
#[cfg(not(target_arch = "wasm32"))]
pub mod motion_clock;
pub mod movement_lock;
pub mod name_claim;
pub mod nameplate_locator;
pub mod nameplate_overlay;
pub mod perf_probe;
pub mod phase_steps;
pub mod pointer_state;
pub mod processed_frame_order;
pub mod rest_stance;
pub mod scene_copy;
pub mod schedule_sets;
pub mod snapshot;
pub mod source;
pub mod source_receipts;
pub mod spell_catalog;
pub mod target_request;
pub mod target_state;
pub mod term_filter;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
pub mod vana_time;
pub mod view_camera;
pub mod zone_arrival;
