//! Event opcode 0x2C on a door actor, and the doors on hand when the drawn map changes.

use super::*;
use crate::zone_doors::event_routine::trigger_event_door_routines;
use kuluu_snapshot::{CutsceneActor, CutsceneCue, ViewerEvent};

/// A door with leaves but no routines of its own, as `_gi1` of map 584.
const BARE_DOOR: [u8; 4] = *b"_gi1";
const SWING: f32 = 1.0;
const ACTOR: CutsceneActor = CutsceneActor::Entity {
    server_id: DOOR_ENTITY_ID,
};

#[derive(Resource, Default)]
struct Reports(Vec<CutsceneMotionDone>);

fn log_reports(mut done: MessageReader<CutsceneMotionDone>, mut log: ResMut<Reports>) {
    log.0.extend(done.read().copied());
}

/// An app that draws a map with `doors` and holds the door actor `name` in server status `status`.
fn event_app(doors: ZoneDoors, name: [u8; 4], status: u8) -> App {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<SceneState>()
        .init_resource::<TrackedEntities>()
        .init_resource::<kuluu_render_core::entity_table::EntityTable>()
        .init_resource::<kuluu_render_core::snapshot::EventLog>()
        .init_resource::<Reports>()
        .insert_resource(doors)
        .add_message::<SchedulerStageEvent>()
        .add_message::<CutsceneMotionDone>()
        .add_systems(
            Update,
            (
                trigger_event_door_routines,
                trigger_zone_doors,
                kuluu_render_effects::scheduler_runtime::tick_active_schedulers,
                apply_zone_door_stages,
                animate_zone_door_leaves,
                log_reports,
            )
                .chain(),
        );
    let npc = app.world_mut().spawn_empty().id();
    app.world_mut()
        .resource_mut::<TrackedEntities>()
        .by_id
        .insert(DOOR_ENTITY_ID, npc);
    let mut door = door_entity(DOOR_ENTITY_ID, status);
    door.look = Some(EntityLook::Door {
        size: 2,
        door_id: Some(name),
    });
    app.world_mut()
        .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
        .upsert(&door);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .entities = vec![door];
    step(&mut app, 0.0);
    app
}

/// A map whose only door directory is the one of the stables door.
fn one_directory() -> ZoneDoors {
    let mut doors = ZoneDoors::default();
    doors.dirs.insert(
        u32::from_le_bytes(SSANDY_STABLES_DOOR),
        swing_dir(SWING.to_radians()),
    );
    doors
}

fn name_routine(app: &mut App, key: [u8; 4]) {
    app.world_mut()
        .resource_mut::<kuluu_render_core::snapshot::EventLog>()
        .push(ViewerEvent::Cutscene {
            cue: CutsceneCue::ActorMotion {
                actor: ACTOR,
                partner: ACTOR,
                key,
            },
        });
    step(app, 0.0);
}

fn leaf_yaw(app: &App, door: [u8; 4], slot: u32) -> f32 {
    app.world()
        .resource::<ZoneDoors>()
        .pose((u32::from_le_bytes(door), slot))
        .rotation
        .y
}

fn run(app: &mut App, frames: u16) {
    for _ in 0..frames {
        step(app, 1.0);
    }
}

#[test]
fn an_event_routine_swings_the_actors_leaves_from_the_first_directory() {
    let mut app = event_app(one_directory(), BARE_DOOR, animation::CLOSE_DOOR);
    for (key, target) in [
        (SWING_ROUTINES.open, SWING.to_radians()),
        (SWING_ROUTINES.close, 0.0),
    ] {
        name_routine(&mut app, key);
        run(&mut app, 3 * SWING_FRAMES);
        for slot in 0..2 {
            assert!(
                (leaf_yaw(&app, BARE_DOOR, slot) - target).abs() < 1e-5,
                "leaf {slot} after {}",
                String::from_utf8_lossy(&key)
            );
        }
        assert_eq!(
            app.world_mut()
                .resource_mut::<Reports>()
                .0
                .drain(..)
                .count(),
            1,
            "one end report"
        );
    }
    assert_eq!(leaf_yaw(&app, SSANDY_STABLES_DOOR, 0), 0.0);
}

#[test]
fn an_event_routine_that_no_directory_holds_reports_at_once() {
    let mut app = event_app(one_directory(), BARE_DOOR, animation::CLOSE_DOOR);
    name_routine(&mut app, *b"none");
    assert_eq!(
        app.world().resource::<Reports>().0,
        [CutsceneMotionDone {
            actor: ACTOR,
            key: *b"none",
        }]
    );
}

#[test]
fn an_event_routine_waits_for_the_directories_of_a_new_map() {
    let doors = ZoneDoors {
        load: Some(
            AsyncComputeTaskPool::get_or_init(Default::default)
                .spawn(std::future::pending::<DoorZoneData>()),
        ),
        ..Default::default()
    };
    let mut app = event_app(doors, BARE_DOOR, animation::CLOSE_DOOR);
    name_routine(&mut app, SWING_ROUTINES.open);
    assert!(app.world().resource::<Reports>().0.is_empty());

    *app.world_mut().resource_mut::<ZoneDoors>() = one_directory();
    run(&mut app, 3 * SWING_FRAMES);
    assert!((leaf_yaw(&app, BARE_DOOR, 0) - SWING.to_radians()).abs() < 1e-5);
    assert_eq!(app.world().resource::<Reports>().0.len(), 1);
}

/// The return from a scene map draws the zone's doors again. A door that the server holds open
/// stands open there without a swing.
#[test]
fn an_open_door_arrives_open_when_the_map_comes_back() {
    let mut app = event_app(one_directory(), SSANDY_STABLES_DOOR, animation::OPEN_DOOR);
    let open = SWING.to_radians();
    assert_eq!(leaf_yaw(&app, SSANDY_STABLES_DOOR, 0), open);

    *app.world_mut().resource_mut::<ZoneDoors>() = ZoneDoors {
        arrivals_due: true,
        ..one_directory()
    };
    assert_eq!(leaf_yaw(&app, SSANDY_STABLES_DOOR, 0), 0.0);
    step(&mut app, 0.0);
    assert_eq!(leaf_yaw(&app, SSANDY_STABLES_DOOR, 0), open);
    assert!(!app.world().resource::<ZoneDoors>().arrivals_due);
}

/// A status that the event holds swings the door again after it arrived with the server's.
#[test]
fn an_event_status_swings_the_door_again_in_a_new_map() {
    let mut app = event_app(one_directory(), SSANDY_STABLES_DOOR, animation::CLOSE_DOOR);
    let npc = app.world().resource::<TrackedEntities>().by_id[&DOOR_ENTITY_ID];
    app.world_mut()
        .get_mut::<ZoneDoorNpc>(npc)
        .expect("the door is tagged")
        .event_animation = Some(animation::OPEN_DOOR);
    run(&mut app, 3 * SWING_FRAMES);

    *app.world_mut().resource_mut::<ZoneDoors>() = ZoneDoors {
        arrivals_due: true,
        ..one_directory()
    };
    step(&mut app, 0.0);
    assert_eq!(leaf_yaw(&app, SSANDY_STABLES_DOOR, 0), 0.0, "arrives shut");
    run(&mut app, 3 * SWING_FRAMES);
    assert!((leaf_yaw(&app, SSANDY_STABLES_DOOR, 0) - SWING.to_radians()).abs() < 1e-5);
}

/// Map 593 is the room of Western Adoulin event 185, whose script names `open` and `clos` on
/// the door `_gh1`.
#[test]
fn real_dat_the_adoulin_scene_room_door_opens_and_closes_from_the_script() {
    const SCENE_MAP: u16 = 593;
    const DOOR: [u8; 4] = *b"_gh1";
    const OPEN_RADIANS: f32 = -1.396;
    const SWING_FRAMES_OF_THE_ROOM: u16 = 250;
    let file_id = ffxi_dat::zone_dat::scene_map_dat_file_id(SCENE_MAP);
    let Some(bytes) = kuluu_render_core::test_support::zone_dat(file_id) else {
        return;
    };
    assert!(
        keyed_group_ids(&bytes).is_some_and(|ids| ids.contains(&u32::from_le_bytes(DOOR))),
        "the room places the leaves of the door"
    );
    let mut app = event_app(ZoneDoors::from_dat(&bytes), DOOR, animation::CLOSE_DOOR);
    for (key, target) in [
        (SWING_ROUTINES.open, OPEN_RADIANS),
        (SWING_ROUTINES.close, 0.0),
    ] {
        name_routine(&mut app, key);
        run(&mut app, SWING_FRAMES_OF_THE_ROOM);
        for slot in 0..2 {
            let yaw = leaf_yaw(&app, DOOR, slot);
            assert!((yaw - target).abs() < 1e-3, "leaf {slot} at {yaw}");
        }
    }
}
