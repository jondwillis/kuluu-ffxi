//! Publishes the loaded zone collision to the session, whose event VM grounds the
//! actors of a running event on it. The VM stays the one owner of those heights.

use super::walker::obstacles::ObstacleSet;
use super::AppPhase;
use bevy::prelude::*;
use kuluu_render::dat_mzb::{MzbCollisionGeometry, RemoteGroundWindow};
use kuluu_render::snapshot::effective_zone_file_id;
use kuluu_render::SceneState;
use kuluu_session::event_ground::{EventGround, EventGroundSlot};
use std::sync::{Arc, PoisonError, RwLock};

/// The running session's floor query slot. The session bridge inserts it with each
/// session.
#[derive(Resource, Clone)]
pub(crate) struct EventGroundHandle(pub EventGroundSlot);

/// Owns what [`EventGroundHandle`] holds: the collision of the current zone model, or
/// nothing while that model is absent. Without this plugin, event walks keep their
/// authored heights.
pub struct EventGroundPlugin;

impl Plugin for EventGroundPlugin {
    fn build(&self, app: &mut App) {
        // The snapshot ingest runs in PreUpdate, so a new zone number drops the old floor
        // in the same frame. The collision loaders need no order: a model that lands later
        // in the frame is published in the next one.
        app.add_systems(
            Update,
            publish_event_ground.run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), withdraw_event_ground);
    }
}

/// The columns that dynamic solids cover, such as doors and lift platforms: the (min, max)
/// of each in Bevy x and z. The floor query does not read them.
type Footprints = Arc<RwLock<Vec<(Vec2, Vec2)>>>;

/// A snapshot of one zone's collision, in event coordinates.
struct ZoneCollisionGround {
    collision: MzbCollisionGeometry,
    window: RemoteGroundWindow,
    footprints: Footprints,
}

impl EventGround for ZoneCollisionGround {
    fn ground(&self, x: f32, z: f32, ref_y: f32) -> Option<f32> {
        // Event height grows downward, and event z runs against Bevy z.
        self.collision
            .ground_remote_down(Vec2::new(x, -z), -ref_y, self.window)
            .map(|height| -height)
    }

    /// A model with no triangles, or a column under a dynamic solid, cannot say that
    /// there is no floor.
    fn floorless(&self, x: f32, z: f32, ref_y: f32) -> bool {
        let xz = Vec2::new(x, -z);
        self.collision.tri_count() > 0
            && !self
                .footprints
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .any(|(min, max)| xz.cmpge(*min).all() && xz.cmple(*max).all())
            && self.ground(x, z, ref_y).is_none()
    }
}

/// Follows the collision resource and the zone. `published` is the zone and model file
/// that the slot holds.
fn publish_event_ground(
    handle: Option<Res<EventGroundHandle>>,
    collision: Res<MzbCollisionGeometry>,
    scene: Res<SceneState>,
    obstacles: Option<Res<ObstacleSet>>,
    footprints: Local<Footprints>,
    mut published: Local<Option<(u16, u32)>>,
) {
    let Some(handle) = handle else {
        *published = None;
        return;
    };
    if let Some(obstacles) = obstacles.filter(|set| set.is_changed()) {
        *footprints.write().unwrap_or_else(PoisonError::into_inner) = obstacles
            .doors
            .iter()
            .map(|door| (door.min.xz(), door.max.xz()))
            .collect();
    }
    let current = scene
        .snapshot
        .zone_id
        .zip(collision.source_file_id())
        .filter(|&(_, file)| effective_zone_file_id(&scene.snapshot) == Some(file));
    // A new session brings an empty slot.
    if *published == current && !collision.is_changed() && !handle.is_changed() {
        return;
    }
    match current {
        Some((zone, _)) => handle.0.publish(
            zone,
            Arc::new(ZoneCollisionGround {
                collision: collision.clone(),
                window: RemoteGroundWindow::for_zone(Some(zone)),
                footprints: footprints.clone(),
            }),
        ),
        None => handle.0.clear(),
    }
    *published = current;
}

/// Leaving the game phase drops the collision snapshot and the session's handle.
fn withdraw_event_ground(mut commands: Commands, handle: Option<Res<EventGroundHandle>>) {
    if let Some(handle) = handle {
        handle.0.clear();
        commands.remove_resource::<EventGroundHandle>();
    }
}

#[cfg(test)]
mod tests {
    use super::super::walker::obstacles::DoorObstacle;
    use super::*;
    use kuluu_render::dat_mzb::MzbCollisionBlock;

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
    fn a_column_is_floorless_only_where_the_collision_can_tell() {
        let slot = EventGroundSlot::default();
        let mut app = app(&slot);
        enter(&mut app, JUGNER_FOREST);
        load(&mut app, JUGNER_FOREST);
        let floorless = |z| {
            slot.for_zone(JUGNER_FOREST)
                .is_some_and(|ground| ground.floorless(16.0, z, 0.0))
        };
        assert!(!floorless(-14.0), "over the floor");
        assert!(floorless(14.0), "past the floor's edge");

        // A lift over that column, which the zone model does not hold.
        app.insert_resource(ObstacleSet {
            doors: vec![DoorObstacle {
                tris: Vec::new(),
                min: Vec3::new(15.0, -4.0, -15.0),
                max: Vec3::new(17.0, -3.0, -13.0),
                section: None,
            }],
            ..Default::default()
        });
        app.update();
        assert!(!floorless(14.0));

        let mut bare = MzbCollisionBlock::default();
        bare.source_file_id = zone_file(JUGNER_FOREST);
        app.insert_resource(MzbCollisionGeometry::from_block(bare));
        app.insert_resource(ObstacleSet::default());
        app.update();
        assert!(!floorless(14.0), "a model with no triangles");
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
