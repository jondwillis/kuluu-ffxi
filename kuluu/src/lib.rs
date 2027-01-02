#![allow(clippy::type_complexity, clippy::too_many_arguments)]

pub mod atomic_file;
pub mod ffxi_client;
pub mod launcher;
pub mod launcher_store;
pub mod platform;
pub mod secret_store;
pub mod steam_shortcut;

#[cfg(feature = "native-window")]
pub mod ability_order_store;
#[cfg(feature = "native-window")]
pub mod auction_sort_store;
#[cfg(feature = "native-window")]
pub mod audio_store;
#[cfg(feature = "native-window")]
pub mod config_store;
#[cfg(feature = "native-window")]
pub mod deferred_write;
#[cfg(feature = "native-window")]
pub mod emote_order_store;
#[cfg(feature = "native-window")]
pub mod equip_set_store;
#[cfg(feature = "native-window")]
pub mod graphics_store;
#[cfg(feature = "native-window")]
pub mod item_order_store;
#[cfg(feature = "native-window")]
pub mod keybinds_store;
#[cfg(feature = "native-window")]
pub mod macro_store;
#[cfg(feature = "native-window")]
pub mod marker_store;
#[cfg(feature = "native-window")]
pub mod option_store;
#[cfg(feature = "native-window")]
pub mod overlay_store;
#[cfg(feature = "native-window")]
pub mod padbinds_store;
#[cfg(feature = "native-window")]
pub mod recent_tell_store;
#[cfg(feature = "native-window")]
pub mod settings_backup;
#[cfg(feature = "native-window")]
pub mod spell_order_store;
#[cfg(feature = "native-window")]
pub mod style_lock_store;
#[cfg(feature = "native-window")]
pub mod synthesis_history_store;
#[cfg(feature = "native-window")]
pub mod view_zoom_store;

/// The windowed viewer lives in the library (not the binary) so examples and
/// integration tests can drive it headless, e.g. the walker's zz-field-walk.
#[cfg(feature = "native-window")]
pub mod view_native;

#[cfg(all(test, feature = "native-window"))]
mod test_support;
