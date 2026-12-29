//! Owners of remote entity movement: the confirmed positions that snapshot sync
//! records, the arrival policy that turns them into transforms, the floor
//! correction, the mount pin and the published [`EntityMotion`]. Ingestion itself
//! stays in [`sync_entities_system`], which also owns the entity lifecycle and
//! clears the per-entity state on despawn, zone change and disconnect.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
use crate::combat_stance::{ground_mount_actors_system, ground_remote_movers_system};
use crate::combat_stance::{
    predict_entities_system, track_entity_motion_system, EntityMotion, EntityPrediction,
    MotionProbe, RemoteTransformSet,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::ffxi_actor_render::tick_live_ffxi_actors;
use crate::scene::{pin_mount_actors_system, self_visual_yaw_system, sync_entities_system};

/// The stages of remote movement. `Arrival` runs before `Grounding`, and both
/// are in [`RemoteTransformSet`]. `MountPin` and `Publication` carry no order
/// between each other.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemoteMotionSet {
    Arrival,
    Grounding,
    Publication,
    MountPin,
}

fn configure_remote_motion_order(app: &mut App) {
    app.configure_sets(
        Update,
        (RemoteMotionSet::Arrival, RemoteMotionSet::Grounding)
            .chain()
            .in_set(RemoteTransformSet),
    );
}

/// Remote movement of the viewer. A host that adds the viewer core alone also
/// adds this group, or snapshot sync has no motion state to write.
pub struct RemoteMotionPlugins;

impl PluginGroup for RemoteMotionPlugins {
    fn build(self) -> PluginGroupBuilder {
        let group = PluginGroupBuilder::start::<Self>()
            .add(RemoteMotionStatePlugin)
            .add(RemotePredictionPlugin);
        #[cfg(not(target_arch = "wasm32"))]
        let group = group
            .add(RemoteGroundingPlugin)
            .add(MotionPublicationPlugin);
        group.add(RiderMountPlugin)
    }
}

/// The state that snapshot sync writes and the movement stages share.
pub struct RemoteMotionStatePlugin;

impl Plugin for RemoteMotionStatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EntityMotion>()
            .init_resource::<EntityPrediction>()
            .insert_resource(MotionProbe::init());
    }
}

/// The arrival policy and the one prediction writer: each remote entity moves
/// along its tween toward the confirmed position.
pub struct RemotePredictionPlugin;

impl Plugin for RemotePredictionPlugin {
    fn build(&self, app: &mut App) {
        configure_remote_motion_order(app);
        app.add_systems(
            Update,
            predict_entities_system
                .in_set(RemoteMotionSet::Arrival)
                .after(sync_entities_system)
                .before(track_entity_motion_system),
        );
    }
}

/// Replaces a remote ground mover's wire height with the collision height. LSB's
/// POS Y is a Detour waypoint height (pathfind.cpp `CPathFind::StepTo`), not the
/// render surface. Without this plugin the transform keeps the predicted height.
#[cfg(not(target_arch = "wasm32"))]
pub struct RemoteGroundingPlugin;

#[cfg(not(target_arch = "wasm32"))]
impl Plugin for RemoteGroundingPlugin {
    fn build(&self, app: &mut App) {
        configure_remote_motion_order(app);
        app.add_systems(
            Update,
            ground_remote_movers_system
                .in_set(RemoteMotionSet::Grounding)
                .after(sync_entities_system)
                .before(track_entity_motion_system),
        );
    }
}

/// Publishes [`EntityMotion`] from the frame's transforms, for the pose tick.
#[cfg(not(target_arch = "wasm32"))]
pub struct MotionPublicationPlugin;

#[cfg(not(target_arch = "wasm32"))]
impl Plugin for MotionPublicationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            track_entity_motion_system
                .in_set(RemoteMotionSet::Publication)
                .before(tick_live_ffxi_actors),
        );
    }
}

/// Gives each mount its rider's floor normal and transform, for self and remote
/// riders. The pin runs after every rider transform writer: [`RemoteTransformSet`]
/// for remote riders and the yaw smoother for self. The native floor snap runs
/// after the pin, so it sees rider and mount already agreeing.
pub struct RiderMountPlugin;

impl Plugin for RiderMountPlugin {
    fn build(&self, app: &mut App) {
        configure_remote_motion_order(app);
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            ground_mount_actors_system
                .in_set(RemoteTransformSet)
                .after(RemoteMotionSet::Arrival)
                .after(RemoteMotionSet::Grounding)
                .after(sync_entities_system)
                .before(track_entity_motion_system),
        );
        app.add_systems(
            Update,
            pin_mount_actors_system
                .in_set(RemoteMotionSet::MountPin)
                .after(RemoteTransformSet)
                .after(self_visual_yaw_system),
        );
    }
}
