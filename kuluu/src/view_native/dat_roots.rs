use super::{command_surface, DatRootRes};
use bevy::prelude::*;
use kuluu_render::minimap::retail::MapCalibration;

/// Replace install roots and reset their dependent caches in the same world update.
pub(super) fn insert_dat_roots(
    world: &mut World,
    dat_root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,
) {
    world.insert_resource(kuluu_render::minimap::retail::MinimapDatRoot(
        dat_root.clone(),
    ));
    world.insert_resource(kuluu_render::hud::status_ribbon::StatusIconDatRoot(
        dat_root.clone(),
    ));
    world.insert_resource(kuluu_render::hud::item_dat_root::ItemDatRoot(
        dat_root.clone(),
    ));
    world.insert_resource(kuluu_render::hud::player_search::SearchAreaTable(
        dat_root
            .as_deref()
            .and_then(|root| ffxi_dat::search_regions::SearchAreas::read(root.root())),
    ));
    world.insert_resource(kuluu_render::hud::player_search::PassageTable(
        dat_root
            .as_deref()
            .and_then(|root| ffxi_dat::main_dll::MainDll::load(root.root()).ok())
            .map(|dll| dll.passage_zones())
            .unwrap_or_default(),
    ));
    world.insert_resource(kuluu_render::ui_element_atlas::UiElementDatRoot(
        dat_root.clone(),
    ));
    world.insert_resource(kuluu_render::cutscene::CutsceneFadeDatRoot(
        dat_root.clone(),
    ));
    world.insert_resource(kuluu_render::scheduler_runtime::ActionDatRoot(
        dat_root.clone(),
    ));
    world.insert_resource(kuluu_render::ffxi_actor_render::ActorDatRoot(
        dat_root.clone(),
    ));
    // Suffixes belong to the previous install until the spell loader runs again.
    world.insert_resource(kuluu_render::ffxi_actor_render::SpellSuffixCache::default());
    if let Some(mut calibration) = world.get_resource_mut::<MapCalibration>() {
        *calibration = MapCalibration::default();
    }
    world.insert_resource(command_surface::CommandSurface::from_dat_root(
        dat_root.as_deref(),
    ));
    world.insert_resource(DatRootRes(dat_root));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_calibration_remains_owned_by_the_retail_backend_across_root_changes() {
        use kuluu_render::minimap::{retail::RetailBackendPlugin, MapDataPlugin};
        let mut app = App::new();
        app.add_plugins(MapDataPlugin);
        let world = app.world_mut();
        insert_dat_roots(world, None);
        assert!(!world.contains_resource::<MapCalibration>());
        world
            .commands()
            .queue(|world: &mut World| insert_dat_roots(world, None));
        world.flush();
        assert!(!world.contains_resource::<MapCalibration>());

        app.add_plugins(RetailBackendPlugin);
        let world = app.world_mut();
        let before = world.resource_ref::<MapCalibration>().last_changed();
        world.increment_change_tick();
        world
            .commands()
            .queue(|world: &mut World| insert_dat_roots(world, None));
        world.flush();
        assert_ne!(
            world.resource_ref::<MapCalibration>().last_changed(),
            before
        );
    }
}
