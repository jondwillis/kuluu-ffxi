//! The particle simulator, the routine scheduler, audio, and weapon and weather particles.
//!
//! `kuluu-render` re-exports every module here under its old path.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

#[cfg(not(target_arch = "wasm32"))]
pub mod actor_attachment_release;
#[cfg(not(target_arch = "wasm32"))]
pub mod audio;
#[cfg(not(target_arch = "wasm32"))]
pub mod byte_space_particles;
#[cfg(not(target_arch = "wasm32"))]
pub mod celestial_particles;
#[cfg(not(target_arch = "wasm32"))]
pub mod cutscene_camera;
pub mod cutscene_control;
#[cfg(not(target_arch = "wasm32"))]
pub mod cutscene_self_placement;
#[cfg(not(target_arch = "wasm32"))]
pub mod ffxi_particle_material;
pub mod footmark;
#[cfg(not(target_arch = "wasm32"))]
pub mod particle_sim;
pub mod scheduler_runtime;
#[cfg(not(target_arch = "wasm32"))]
pub mod water_ripple;
#[cfg(not(target_arch = "wasm32"))]
pub mod weapon_effect;
#[cfg(not(target_arch = "wasm32"))]
pub mod weather_particles;
#[cfg(not(target_arch = "wasm32"))]
pub mod zone_clouds;
#[cfg(not(target_arch = "wasm32"))]
pub mod zone_particles;
