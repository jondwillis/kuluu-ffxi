use ffxi_dat::scheduler::WeatherBlend;

use super::*;

const WEATHER_DOOR: [u8; 4] = *b"_1n6";

/// A `Weather` door whose open routines select the suffixed table when `open_suffixed`, and
/// whose close routines select the other one.
fn weather_dir(open_suffixed: bool) -> DoorDir {
    let names = PROP_ROUTINES;
    let routine = |name: [u8; 4], suffixed: bool| Scheduler {
        name,
        stages: vec![named_stage(
            0,
            StageKind::WeatherTable {
                suffixed,
                blend: WeatherBlend::new(0.0),
            },
            [0; 4],
            WEATHER_DOOR,
        )],
    };
    DoorDir::from_routines(
        DoorKind::Prop,
        WEATHER_DOOR,
        vec![
            routine(names.open, open_suffixed),
            routine(names.arrive_open, open_suffixed),
            routine(names.close, !open_suffixed),
            routine(names.arrive_close, !open_suffixed),
        ],
    )
}

// Zone 59 ships the suffixed table on the closed door; zone 58 ships it on the open one.
#[test]
fn a_weather_door_selects_the_table_of_its_status() {
    for open_suffixed in [false, true] {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .init_resource::<ZoneDoors>()
            .init_resource::<WeatherTableSelection>()
            .add_message::<SchedulerStageEvent>()
            .add_message::<kuluu_render_effects::scheduler_runtime::CutsceneMotionDone>()
            .add_systems(
                Update,
                (
                    trigger_zone_doors,
                    kuluu_render_effects::scheduler_runtime::tick_active_schedulers,
                    apply_weather_table_stages,
                )
                    .chain(),
            );
        app.world_mut()
            .resource_mut::<ZoneDoors>()
            .dirs
            .insert(u32::from_le_bytes(WEATHER_DOOR), weather_dir(open_suffixed));
        let npc = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(DOOR_ENTITY_ID, npc);
        for (animation, suffixed) in [
            (animation::CLOSE_DOOR, !open_suffixed),
            (animation::OPEN_DOOR, open_suffixed),
            (animation::CLOSE_DOOR, !open_suffixed),
        ] {
            let mut door = door_entity(DOOR_ENTITY_ID, animation);
            door.look = Some(EntityLook::Door {
                size: 2,
                door_id: Some(WEATHER_DOOR),
            });
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities = vec![door];
            step(&mut app, 0.0);
            step(&mut app, 1.0);
            assert_eq!(
                app.world().resource::<WeatherTableSelection>().suffixed,
                suffixed,
                "open_suffixed {open_suffixed}, animation {animation}"
            );
        }
    }
}
