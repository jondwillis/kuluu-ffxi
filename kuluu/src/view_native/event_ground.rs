//! Publishes the loaded zone collision to the session, whose event VM grounds the
//! actors of a running event on it. The VM stays the one owner of those heights.

use super::AppPhase;
use bevy::prelude::*;
use kuluu_session::event_ground::EventGroundSlot;

/// The running session's floor query slot. The session bridge inserts it with each
/// session.
#[derive(Resource, Clone)]
pub(crate) struct EventGroundHandle(pub EventGroundSlot);

/// Owns what [`EventGroundHandle`] holds: the collision of the current zone model, or
/// nothing while that model is absent. Without this plugin, event walks keep their
/// authored heights.
pub struct EventGroundPlugin;

impl Plugin for EventGroundPlugin {
    fn build(&self, _app: &mut App) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::dat_mzb::{MzbCollisionBlock, MzbCollisionGeometry};
    use kuluu_render::SceneState;

    const JUGNER_FOREST: u16 = 104;
    const ARRAPAGO_REEF: u16 = 54;
    /// Bevy height of the test floor: 3 yalms under event height 0.
    const FLOOR_Y: f32 = -3.0;

    fn zone_file(zone: u16) -> Option<u32> {
        ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(zone), None)
    }

    /// The model of `zone`: one flat floor over x 10..20 and event z -20..-10.
    fn zone_model(zone: u16) -> MzbCollisionGeometry {
        let mut block = MzbCollisionBlock::default();
        block.positions.extend([
            Vec3::new(10.0, FLOOR_Y, 10.0),
            Vec3::new(20.0, FLOOR_Y, 10.0),
            Vec3::new(20.0, FLOOR_Y, 20.0),
            Vec3::new(10.0, FLOOR_Y, 20.0),
        ]);
        block.indices.extend([0, 1, 2, 0, 2, 3]);
        block.tri_normals.extend([Vec3::Y; 2]);
        block.source_file_id = zone_file(zone);
        MzbCollisionGeometry::from_block(block)
    }

    fn app(slot: &EventGroundSlot) -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .insert_state(AppPhase::InGame)
            .init_resource::<SceneState>()
            .init_resource::<MzbCollisionGeometry>()
            .insert_resource(EventGroundHandle(slot.clone()))
            .add_plugins(EventGroundPlugin);
        app
    }

    fn enter(app: &mut App, zone: u16) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(zone);
        app.update();
    }

    fn load(app: &mut App, zone: u16) {
        app.insert_resource(zone_model(zone));
        app.update();
    }

    fn floor(slot: &EventGroundSlot, zone: u16, x: f32, z: f32, ref_y: f32) -> Option<f32> {
        slot.for_zone(zone)
            .and_then(|ground| ground.ground(x, z, ref_y))
            .map(|height| (height * 1000.0).round() / 1000.0)
    }

    #[test]
    fn the_loaded_zone_answers_in_event_coordinates() {
        let slot = EventGroundSlot::default();
        let mut app = app(&slot);
        enter(&mut app, JUGNER_FOREST);
        assert!(slot.for_zone(JUGNER_FOREST).is_none(), "no model yet");
        load(&mut app, JUGNER_FOREST);
        assert_eq!(floor(&slot, JUGNER_FOREST, 16.0, -14.0, 0.0), Some(3.0));
        assert_eq!(floor(&slot, JUGNER_FOREST, 16.0, 14.0, 0.0), None);
        assert_eq!(
            floor(&slot, JUGNER_FOREST, 16.0, -14.0, 5.5),
            None,
            "a floor 2.5 yalms over the actor is out of reach"
        );
    }

    #[test]
    fn a_zone_change_drops_the_old_floor_until_the_new_model_loads() {
        let slot = EventGroundSlot::default();
        let mut app = app(&slot);
        enter(&mut app, JUGNER_FOREST);
        load(&mut app, JUGNER_FOREST);
        assert!(slot.for_zone(JUGNER_FOREST).is_some());

        // The old model can outlive the zone number by a frame.
        enter(&mut app, ARRAPAGO_REEF);
        assert!(slot.for_zone(JUGNER_FOREST).is_none());
        assert!(slot.for_zone(ARRAPAGO_REEF).is_none());

        load(&mut app, ARRAPAGO_REEF);
        assert!(slot.for_zone(ARRAPAGO_REEF).is_some());
    }

    #[test]
    fn leaving_the_game_empties_the_slot() {
        let slot = EventGroundSlot::default();
        let mut app = app(&slot);
        enter(&mut app, JUGNER_FOREST);
        load(&mut app, JUGNER_FOREST);
        assert!(slot.for_zone(JUGNER_FOREST).is_some());
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(slot.for_zone(JUGNER_FOREST).is_none());
        assert!(app.world().get_resource::<EventGroundHandle>().is_none());
    }

    #[test]
    fn the_baseline_world_plugins_publish_the_ground() {
        assert!(super::super::world_plugins::WorldPlugins
            .build()
            .enabled::<EventGroundPlugin>());
    }
}
