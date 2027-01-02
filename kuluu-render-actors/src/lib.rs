//! Actor rendering: looks, skeletons, motion, stance, and scene entity tracking.
//!
//! `kuluu-render` re-exports every module here under its old path.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

#[cfg(not(target_arch = "wasm32"))]
pub mod actor_arrival;
#[cfg(not(target_arch = "wasm32"))]
pub mod actor_cloth;
#[cfg(not(target_arch = "wasm32"))]
pub mod actor_diag;
#[cfg(not(target_arch = "wasm32"))]
pub mod actor_draw_budget;
#[cfg(not(target_arch = "wasm32"))]
pub mod actor_highlight;
/// The optional limit on how many entities own an actor.
#[cfg(not(target_arch = "wasm32"))]
pub mod actor_limit;
#[cfg(not(target_arch = "wasm32"))]
pub mod actor_motion;
#[cfg(not(target_arch = "wasm32"))]
pub mod actor_outline;
#[cfg(not(target_arch = "wasm32"))]
pub mod actor_pose;
pub mod actor_scene;
pub mod actor_visibility;
#[cfg(not(target_arch = "wasm32"))]
pub mod body_scene_shift;
#[cfg(not(target_arch = "wasm32"))]
pub mod chair_seat;
pub mod combat_stance;
#[cfg(not(target_arch = "wasm32"))]
pub mod corpse_fade;
pub mod cutscene_actor_state;
#[cfg(not(target_arch = "wasm32"))]
pub mod dat_vos2;
pub mod defeat_latch;
pub mod despawn_sequence;
pub mod drawn_targets;
pub mod event_full_alpha;
#[cfg(not(target_arch = "wasm32"))]
mod event_head_look;
#[cfg(not(target_arch = "wasm32"))]
pub mod event_model_release;
pub mod event_other_pcs;
pub mod event_walk;
#[cfg(not(target_arch = "wasm32"))]
pub mod ffxi_actor_render;
#[cfg(not(target_arch = "wasm32"))]
pub mod fishing_nudge;
#[cfg(not(target_arch = "wasm32"))]
pub mod fishing_rod;
#[cfg(not(target_arch = "wasm32"))]
pub mod held_look_change;
#[cfg(not(target_arch = "wasm32"))]
mod hidden_parts;
pub mod item_use_presentation;
#[cfg(not(target_arch = "wasm32"))]
pub mod jump;
#[cfg(not(target_arch = "wasm32"))]
pub mod knockback_shove;
#[cfg(not(target_arch = "wasm32"))]
mod leg_floor_fit;
#[cfg(not(target_arch = "wasm32"))]
pub mod lock_target_anchor;
/// Retail's gates on an actor's look-at pass and the `0x89` LockLookAt tasks that suppress it.
pub mod look_at_gates;
#[cfg(not(target_arch = "wasm32"))]
pub mod look_resolver;
pub mod melee_swing;
#[cfg(not(target_arch = "wasm32"))]
pub mod model_slot_visibility;
pub mod motion_facing;
pub mod mount_departure;
pub mod mount_scale;
pub mod near_camera_fade;
pub mod npc_arrival_timing;
#[cfg(not(target_arch = "wasm32"))]
pub mod npc_presentation_adapter;
pub mod npc_presentation_motion;
pub mod pose_update_gate;
mod ranged_motion;
pub mod remote_motion;
pub mod revive_hold;
pub mod riding_camera;
#[cfg(not(target_arch = "wasm32"))]
pub mod rotation_drives;
#[cfg(not(target_arch = "wasm32"))]
pub mod routine_colour;
#[cfg(not(target_arch = "wasm32"))]
pub mod routine_overlay;
pub mod routine_timeline;
pub mod scene;
pub mod self_battle_status;
pub mod self_facing;
#[cfg(not(target_arch = "wasm32"))]
pub mod skeleton_authority;
pub mod static_armor;
#[cfg(not(target_arch = "wasm32"))]
pub mod target_point_hold;
#[cfg(not(target_arch = "wasm32"))]
pub mod teleport_body;
#[cfg(not(target_arch = "wasm32"))]
mod unbuilt_travel;
pub mod weapon_routines;
