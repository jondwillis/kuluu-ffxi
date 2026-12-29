//! The members of [`EntitySceneSet`] that follow the synced entities: the camera
//! transition, the nameplate data and the zone line markers.

use bevy::prelude::*;
use kuluu_render_actors::scene::{process_entity_look_changes, sync_aggro_system, EntityMesh};
use kuluu_render_core::schedule_sets::{configure_entity_scene_order, EntitySceneSet};

use crate::camera::camera_transition_system;
use crate::nameplate::update_nameplates_system;
use crate::zone_lines::sync_zone_lines_system;

/// Registers the camera transition, then the nameplate data and zone line markers
/// after the aggro marks.
pub struct EntityFollowerPlugin;

impl Plugin for EntityFollowerPlugin {
    fn build(&self, app: &mut App) {
        configure_entity_scene_order(app);
        let camera = camera_transition_system
            .in_set(EntitySceneSet::Camera)
            .after(process_entity_look_changes)
            .run_if(resource_exists::<EntityMesh>);
        #[cfg(not(target_arch = "wasm32"))]
        let camera = camera.after(kuluu_render_actors::look_resolver::dispatch_mount_models);
        app.add_systems(Update, camera).add_systems(
            Update,
            (
                update_nameplates_system.after(sync_aggro_system),
                sync_zone_lines_system,
            )
                .chain()
                .in_set(EntitySceneSet::Followers)
                .run_if(resource_exists::<EntityMesh>),
        );
    }
}
