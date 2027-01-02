//! DAT to GPU assets, materials, render passes, and graphics settings.
//!
//! `kuluu-render` re-exports every module here under its old path.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

pub mod action_assets;
#[cfg(not(target_arch = "wasm32"))]
pub mod actor_reflection;
pub mod body_scene_copy;
#[cfg(not(target_arch = "wasm32"))]
pub mod byte_space_target;
#[cfg(not(target_arch = "wasm32"))]
pub mod dat_d3m;
#[cfg(not(target_arch = "wasm32"))]
pub mod dat_mmb;
#[cfg(not(target_arch = "wasm32"))]
pub mod dat_mzb;
#[cfg(not(target_arch = "wasm32"))]
pub mod distortion_pass;
pub mod distortion_ring;
pub mod fade_alpha;
#[cfg(not(target_arch = "wasm32"))]
pub mod ffxi_zone_material;
pub mod gpu_assets;
pub mod graphics;
#[cfg(not(target_arch = "wasm32"))]
pub mod light_clustering;
#[cfg(not(target_arch = "wasm32"))]
pub mod mesh_link;
pub mod moon_material;
#[cfg(not(target_arch = "wasm32"))]
pub mod outline_pass;
pub mod scene_gamma;
#[cfg(not(target_arch = "wasm32"))]
pub mod skeleton_instance;
#[cfg(not(target_arch = "wasm32"))]
pub mod skinned_ffxi_material;
pub mod skybox;
#[cfg(not(target_arch = "wasm32"))]
pub mod sub_area_activation;
pub mod sun_moon;
pub mod visible_share;
pub mod weather;
pub mod weather_fx;
pub mod weather_transition;
pub mod zone_dat;
pub mod zone_hide_filter;
pub mod zone_lifts;
#[cfg(not(target_arch = "wasm32"))]
pub mod zone_lod_readout;
#[cfg(not(target_arch = "wasm32"))]
pub mod zone_point_lights;
#[cfg(not(target_arch = "wasm32"))]
pub mod zone_spawn_tags;
pub mod zone_texture;
pub mod zone_vegetation_sway;
