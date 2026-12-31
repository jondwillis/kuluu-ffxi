//! Owners of the actor scene: target upkeep, the entity lifecycle that follows the
//! snapshot, looks, and the per-frame lighting and bounds of skinned actors. The
//! stages are [`EntitySceneSet`]. The members that follow the entities into the
//! camera, nameplates and zone lines are registered by the world layer.

use bevy::prelude::*;
use kuluu_render_core::schedule_sets::{configure_entity_scene_order, EntitySceneSet};
use kuluu_render_core::target_request::ServerRetargetSet;

#[cfg(not(target_arch = "wasm32"))]
use crate::ffxi_actor_render::{self, tick_live_ffxi_actors};
#[cfg(not(target_arch = "wasm32"))]
use crate::look_resolver::dispatch_mount_models;
use crate::riding_camera::sync_riding_camera_span;
use crate::scene::{
    apply_invis_flag_system, apply_server_retarget_system, auto_clear_target_system,
    ensure_self_lookcomp_system, ensure_self_render_pos_system, process_entity_look_changes,
    sync_aggro_system, sync_entities_system, sync_entity_looks_system, EntityMesh,
};

/// Applies the server's retarget in [`ServerRetargetSet`], and clears a stale target before
/// entities sync.
pub struct TargetUpkeepPlugin;

impl Plugin for TargetUpkeepPlugin {
    fn build(&self, app: &mut App) {
        configure_entity_scene_order(app);
        app.add_systems(
            Update,
            (
                apply_server_retarget_system.in_set(ServerRetargetSet),
                auto_clear_target_system
                    .in_set(EntitySceneSet::Targets)
                    .before(sync_entities_system),
            ),
        );
    }
}

/// Spawns, updates and despawns the world entities from the snapshot, and keeps
/// their invisibility, riding span, aggro marks and the self render position.
pub struct EntityLifecyclePlugin;

impl Plugin for EntityLifecyclePlugin {
    fn build(&self, app: &mut App) {
        configure_entity_scene_order(app);
        app.add_systems(
            Update,
            (
                sync_entities_system,
                sync_riding_camera_span,
                apply_invis_flag_system,
            )
                .chain()
                .in_set(EntitySceneSet::Entities)
                .run_if(resource_exists::<EntityMesh>),
        )
        .add_systems(
            Update,
            ensure_self_render_pos_system
                .in_set(EntitySceneSet::Looks)
                .after(ensure_self_lookcomp_system)
                .before(process_entity_look_changes)
                .run_if(resource_exists::<EntityMesh>),
        )
        .add_systems(
            Update,
            sync_aggro_system
                .in_set(EntitySceneSet::Followers)
                .run_if(resource_exists::<EntityMesh>),
        );
    }
}

/// Publishes each entity's look, requests its mount model and, natively, feeds
/// the event mouth pose.
pub struct ActorLookPlugin;

impl Plugin for ActorLookPlugin {
    fn build(&self, app: &mut App) {
        configure_entity_scene_order(app);
        app.add_systems(
            Update,
            (
                sync_entity_looks_system,
                ensure_self_lookcomp_system,
                process_entity_look_changes,
            )
                .chain()
                .in_set(EntitySceneSet::Looks)
                .run_if(resource_exists::<EntityMesh>),
        );
        // Mount dispatch feeds the dat_mmb mesh loader, which wasm does not carry.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            dispatch_mount_models
                .in_set(EntitySceneSet::Mounts)
                .after(process_entity_look_changes)
                .run_if(resource_exists::<EntityMesh>),
        )
        .add_systems(
            Update,
            ffxi_actor_render::feed_event_mouth.before(tick_live_ffxi_actors),
        );
    }
}

/// Lights the skinned actors from the sky, the area and the lamps, and sets
/// which actors cast a shadow.
#[cfg(not(target_arch = "wasm32"))]
pub struct ActorLightingPlugin;

#[cfg(not(target_arch = "wasm32"))]
impl Plugin for ActorLightingPlugin {
    fn build(&self, app: &mut App) {
        use kuluu_render_gfx::{sun_moon, zone_point_lights};
        app.add_systems(
            Update,
            (
                ffxi_actor_render::update_ffxi_render_actor_lighting
                    .after(sun_moon::sun_moon_system),
                ffxi_actor_render::apply_character_shadow_cast,
                ffxi_actor_render::update_ffxi_actor_point_lights
                    .after(ffxi_actor_render::update_ffxi_render_actor_lighting)
                    .after(zone_point_lights::build_active_scene_lights)
                    .after(zone_point_lights::LampModulation),
            ),
        );
    }
}

/// Keeps the joint nameplate offsets and the culling bounds on the posed actors.
#[cfg(not(target_arch = "wasm32"))]
pub struct ActorBoundsPlugin;

#[cfg(not(target_arch = "wasm32"))]
impl Plugin for ActorBoundsPlugin {
    fn build(&self, app: &mut App) {
        use kuluu_render_core::schedule_sets::ActorPresentationSet;
        app.add_systems(
            Update,
            (
                ffxi_actor_render::track_joint_nameplate_offsets,
                ffxi_actor_render::body_anchor::track_marker_points,
                ffxi_actor_render::body_anchor::end_anchor_lifts,
            )
                .in_set(ActorPresentationSet::Attachments),
        )
        .add_systems(
            PostUpdate,
            ffxi_actor_render::update_actor_mesh_aabbs
                .in_set(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
        );
    }
}
