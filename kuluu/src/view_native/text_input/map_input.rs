//! The Map screen's input owner: event map requests, held zoom and pan, and the
//! key route of the open Map.

use super::*;
use kuluu_render::hud::event_picture::EventPictureSet;
use kuluu_render::hud::map_screen::{ChangeMapCatalog, MapMarkers, MapScreenState, MapView};

type MapKeyHandler = fn(
    &Key,
    KeyCode,
    &Bindings,
    &mut MenuStack,
    &mut SceneState,
    &Sender<AgentCommand>,
    &mut MapScreenState,
    Mut<MapMarkers>,
    &MapView,
    &ChangeMapCatalog,
    bool,
) -> Option<InputMode>;

/// The key route of the open Map screen, which the shared menu dispatcher takes.
/// Present while [`MapInputPlugin`] is installed.
#[derive(Resource, Clone, Copy)]
pub struct MapScreenKeys(pub(super) MapKeyHandler);

impl Default for MapScreenKeys {
    fn default() -> Self {
        Self(super::map_screen::handle_map_key)
    }
}

/// The key route alone, for dispatcher tests that run no Map input systems.
#[cfg(test)]
pub(super) fn install_key_route(app: &mut App) {
    app.init_resource::<MapScreenKeys>();
}

/// Stages of the Map input owner, both before the world input dispatch.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MapInputSet {
    /// The event log's map opens, markers and closes reach the Map state.
    EventSync,
    /// Held zoom and pan keys move the open map.
    Hold,
}

/// Owns the input of the Map screen. Without it events open no map and place no
/// marker, and an open Map takes only Cancel. Wide Scan tracking, chat and
/// dialogue have their own owners.
pub struct MapInputPlugin;

impl Plugin for MapInputPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MapScreenKeys>()
            .init_resource::<super::event_map::ClosingWindows>()
            .add_message::<kuluu_render::scheduler_runtime::CutsceneMotionDone>()
            .configure_sets(
                Update,
                (MapInputSet::EventSync, MapInputSet::Hold)
                    .chain()
                    .after(kuluu_render::chase_camera_system)
                    .after(super::publish_camera_heading_system)
                    .before(handle_input_system),
            )
            .configure_sets(Update, MapInputSet::EventSync.before(EventPictureSet))
            .add_systems(
                Update,
                (
                    super::event_map::event_map_sync_system.in_set(MapInputSet::EventSync),
                    (
                        super::map_screen::map_zoom_hold_system,
                        super::map_screen::map_pan_hold_system,
                    )
                        .chain()
                        .in_set(MapInputSet::Hold),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                OnExit(AppPhase::InGame),
                (
                    super::event_map::end_event_map_closes,
                    forget_map_command_row,
                )
                    .chain(),
            );
    }
}

fn forget_map_command_row(map_state: Option<ResMut<MapScreenState>>) {
    if let Some(mut map_state) = map_state {
        map_state.forget_command_row();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::AppPhase;
    use kuluu_render::hud::map_screen::MapSubMode;

    /// The dispatcher's app, in game, on the Map screen over the Command menu.
    fn map_app(with_plugin: bool) -> App {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.world_mut().remove_resource::<MapScreenKeys>();
        app.init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<kuluu_render::hud::event_picture::EventPicture>()
            .add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        if with_plugin {
            app.add_plugins(MapInputPlugin);
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        app
    }

    fn press(app: &mut App, key_code: KeyCode, logical_key: Key) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code,
                logical_key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        app.update();
    }

    fn top_menu(app: &App) -> Option<MenuKind> {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.current().map(|level| level.kind),
            _ => None,
        }
    }

    fn picture_record() -> ffxi_dat::main_dll::ZoneMapRecord {
        ffxi_dat::main_dll::ZoneMapRecord {
            area_index: 0,
            zone_id: (-241i16) as u16,
            sub_zone_id: 0,
            file_id: 54_436,
            key_item: None,
            size: 0,
            x_offset: 0,
            y_offset: 0,
        }
    }

    fn publish_map_close(app: &mut App) {
        app.world_mut()
            .resource_mut::<kuluu_render::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::MapClosed);
        app.update();
    }

    #[test]
    fn leaving_the_game_forgets_the_map_command_row() {
        let mut app = map_app(true);
        app.insert_resource(MapScreenState {
            cursor: 2,
            command_cursor: 2,
            ..Default::default()
        });
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        let state = app.world().resource::<MapScreenState>();
        assert_eq!((state.cursor, state.command_cursor), (0, 0));
    }

    #[test]
    fn the_plugin_takes_the_map_keys_and_the_event_requests() {
        let mut app = map_app(true);
        press(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(
            app.world().resource::<MapScreenState>().mode,
            MapSubMode::Markers
        );
        publish_map_close(&mut app);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    /// The picture's systems see a close in the frame the event sends it.
    #[test]
    fn an_event_close_reaches_the_picture_before_the_picture_systems_run() {
        #[derive(Resource, Default)]
        struct SeenOpen(Option<bool>);

        let mut app = map_app(true);
        app.init_resource::<SeenOpen>().add_systems(
            Update,
            (|picture: Res<kuluu_render::hud::event_picture::EventPicture>,
              mut seen: ResMut<SeenOpen>| seen.0 = Some(picture.is_open()))
                .in_set(EventPictureSet),
        );
        app.world_mut()
            .resource_mut::<kuluu_render::hud::event_picture::EventPicture>()
            .open(picture_record());
        publish_map_close(&mut app);
        assert_eq!(app.world().resource::<SeenOpen>().0, Some(false));
    }

    #[test]
    fn without_the_plugin_the_map_takes_only_cancel() {
        let mut app = map_app(false);
        publish_map_close(&mut app);
        assert_eq!(top_menu(&app), Some(MenuKind::Map));
        press(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(top_menu(&app), Some(MenuKind::Map));
        assert_eq!(
            app.world().resource::<MapScreenState>().mode,
            MapSubMode::Command
        );
        press(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(top_menu(&app), Some(MenuKind::Root));
    }

    #[test]
    fn the_plugin_registers_each_map_input_system_once() {
        let mut app = App::new();
        app.add_plugins(MapInputPlugin);
        for name in [
            "event_map_sync_system",
            "map_zoom_hold_system",
            "map_pan_hold_system",
        ] {
            let count = app.world_mut().schedule_scope(Update, |world, schedule| {
                schedule.initialize(world).unwrap();
                schedule
                    .systems()
                    .unwrap()
                    .filter(|(_, system)| system.name().as_string().ends_with(name))
                    .count()
            });
            assert_eq!(count, 1, "{name}");
        }
    }
}
