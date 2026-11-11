use super::{
    grounding::EntityGroundingPlugin, navmesh::NavmeshPlugin,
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
            .add(NavmeshPlugin)
            .add(NavmeshOverlayPlugin)
    }
}
