use super::{
    event_ground::EventGroundPlugin, grounding::EntityGroundingPlugin, navmesh::NavmeshPlugin,
    navmesh_overlay::NavmeshOverlayPlugin, walker::WalkerPlugin,
};
use bevy::{app::PluginGroupBuilder, prelude::*};

/// Zone collision BVH, world movement, grounding, navmesh acquisition, and optional debug drawing.
/// Disable NavmeshOverlayPlugin without disabling grounding or movement.
pub struct WorldPlugins;
impl PluginGroup for WorldPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(super::collision_bvh::ZoneCollisionBvhPlugin)
            .add(WalkerPlugin)
            .add(super::walker::terrain_policy::ReferenceTerrainCollisionPlugin)
            .add(EntityGroundingPlugin)
            .add(EventGroundPlugin)
            .add(NavmeshPlugin)
            .add(NavmeshOverlayPlugin)
            .add(super::input::LocalMovementPlugin)
            .add(super::input::LocalPredictionPlugin)
    }
}

#[cfg(test)]
mod tests {
    use super::super::walker::terrain_policy::{
        ReferenceTerrainCollisionPlugin, SmoothedTerrainCollisionPlugin, TerrainPolicy,
    };
    use super::*;

    fn walker_app(policy: Option<impl Plugin>) -> App {
        let mut app = App::new();
        app.add_plugins(WalkerPlugin);
        if let Some(policy) = policy {
            app.add_plugins(policy);
        }
        app
    }

    #[test]
    fn default_selects_the_reference_terrain_owner() {
        let group = WorldPlugins.build();
        assert!(group.enabled::<WalkerPlugin>());
        assert!(group.enabled::<ReferenceTerrainCollisionPlugin>());
        assert!(!group.enabled::<SmoothedTerrainCollisionPlugin>());
        let mut app = walker_app(Some(ReferenceTerrainCollisionPlugin));
        app.finish();
        assert_eq!(
            *app.world().resource::<TerrainPolicy>(),
            TerrainPolicy::Reference
        );
    }

    #[test]
    fn replacement_leaves_the_smoothed_owner_and_shared_walker() {
        let group = WorldPlugins
            .build()
            .disable::<ReferenceTerrainCollisionPlugin>()
            .add(SmoothedTerrainCollisionPlugin);
        assert!(group.enabled::<WalkerPlugin>());
        assert!(!group.enabled::<ReferenceTerrainCollisionPlugin>());
        assert!(group.enabled::<SmoothedTerrainCollisionPlugin>());
        let mut app = walker_app(Some(SmoothedTerrainCollisionPlugin));
        app.finish();
        assert_eq!(
            *app.world().resource::<TerrainPolicy>(),
            TerrainPolicy::Smoothed
        );
        assert!(app
            .world()
            .contains_resource::<super::super::walker::obstacles::ObstacleSet>());
    }

    #[test]
    #[should_panic(
        expected = "add ReferenceTerrainCollisionPlugin or SmoothedTerrainCollisionPlugin"
    )]
    fn omitting_every_terrain_owner_is_rejected_at_startup() {
        walker_app(None::<ReferenceTerrainCollisionPlugin>).finish();
    }
}
