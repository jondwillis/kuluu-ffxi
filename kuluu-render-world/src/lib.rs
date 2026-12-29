//! Zone features: doors, transport, weather, sky, camera, cutscenes, picking, and nameplates.
//!
//! `kuluu-render` re-exports every module here under its old path.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

pub mod afterimage;
#[cfg(not(target_arch = "wasm32"))]
pub mod area_effect_indicator;
pub mod atmosphere;
pub mod camera;
#[cfg(not(target_arch = "wasm32"))]
pub mod camera_shake;
#[cfg(not(target_arch = "wasm32"))]
pub mod character_shadow;
#[cfg(not(target_arch = "wasm32"))]
pub mod combat_popup;
pub mod cursor;
pub mod cutscene;
pub mod elevators;
pub mod entity_followers;
pub mod environment;
pub mod event_target;
pub mod first_person_aim;
pub mod fishing_spot;
pub mod game_pointer;
pub mod lens_flare;
#[cfg(not(target_arch = "wasm32"))]
pub mod local_mount_view_visibility;
#[cfg(not(target_arch = "wasm32"))]
pub mod minimap_bake;
#[cfg(not(target_arch = "wasm32"))]
pub mod mog_close_view;
#[cfg(not(target_arch = "wasm32"))]
pub mod mog_gardening_view;
#[cfg(not(target_arch = "wasm32"))]
pub mod mog_house;
#[cfg(not(target_arch = "wasm32"))]
pub mod mog_house_exit_hold;
#[cfg(not(target_arch = "wasm32"))]
pub mod mog_layout;
pub mod mog_layout_view;
#[cfg(not(target_arch = "wasm32"))]
pub mod mog_mannequin_view;
pub mod mog_view_pose;
pub mod mouse;
pub mod nameplate;
pub mod nameplate_billboard;
pub mod nameplate_final_pass;
pub mod nameplate_icons;
#[cfg(not(target_arch = "wasm32"))]
pub mod objective_fence;
pub mod picking;
#[cfg(not(target_arch = "wasm32"))]
pub mod rumble;
#[cfg(not(target_arch = "wasm32"))]
pub mod scene_map_camera;
pub mod screen_add_view;
pub mod shot_dissolve;
#[cfg(not(target_arch = "wasm32"))]
pub mod static_look_model;
pub mod sub_target;
#[cfg(not(target_arch = "wasm32"))]
pub mod system_sound;
pub mod target_apply;
pub mod target_cursor;
pub mod target_ring;
#[cfg(not(target_arch = "wasm32"))]
pub mod target_strobe;
#[cfg(not(target_arch = "wasm32"))]
pub mod transport;
#[cfg(not(target_arch = "wasm32"))]
pub mod zone_doors;
pub mod zone_line_hold;
pub mod zone_lines;
#[cfg(not(target_arch = "wasm32"))]
pub mod zone_sfx;
