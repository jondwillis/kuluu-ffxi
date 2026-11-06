use super::*;

/// Owns chat line input (kuluu-next-7m8.7): editing keys, history recall,
/// submission through slash dispatch or chat send, the mode change that
/// follows, and logout cleanup. Opening chat stays with the world handlers
/// that choose a prefix; the session keeps text encoding and packet limits.
/// Without this plugin chat mode takes no keys.
pub struct ChatInputPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ChatInputDispatchSet;

impl Plugin for ChatInputPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.init_resource::<ChatKeyHandoff>()
            .add_systems(
                Update,
                chat_input_system
                    .in_set(ChatInputDispatchSet)
                    .after(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), release_chat_input);
    }
}

/// How many of this frame's key events `text_input_system` handled before
/// chat mode began. A world key that opens chat must not also reach the chat
/// line, and keys typed after it in the same frame still belong to the line.
#[derive(Resource, Debug, Default)]
pub struct ChatKeyHandoff {
    pub(super) consumed: Option<usize>,
}

fn chat_input_system(
    mut events: KeyEventStreams,
    cmd_tx: Res<CommandTx>,
    mut bindings: ResMut<Bindings>,
    mut keybinds_state: ResMut<KeybindsStateRes>,
    mut mode: ResMut<InputMode>,
    mut target: ResMut<Target>,
    mut scene_state: ResMut<SceneState>,
    mut navmesh: NavmeshOverlay,
    session_gates: SessionGates,
    mut slash_writers: SlashWriters,
    mut draw_distance: ResMut<kuluu_render::dat_mzb::DrawDistance>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
) {
    let skip = slash_writers
        .chat_handoff
        .as_mut()
        .and_then(|handoff| handoff.consumed.take())
        .unwrap_or(0);
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<KeyboardInput> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .skip(skip)
        .cloned()
        .collect();
    for ev in keys {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if dialog::cutscene_input_locked(&cutscene_mode, &scene_state) {
            continue;
        }
        // Keys after the one that ends the line are dropped for this frame.
        let InputMode::Chat(buffer) = &mut *mode else {
            return;
        };
        let action = handle_chat_key(
            &ev.logical_key,
            &bindings,
            buffer,
            &slash_writers.chat_history,
        );
        let entities = scene_state.snapshot.entities.clone();
        let self_pos = scene_state.snapshot.self_pos.pos;
        let current_target = target.id;
        let fishing_gate = slash_writers.fishing_spot.0;
        apply_chat_action(
            action,
            &mut mode,
            &entities,
            self_pos,
            current_target,
            &mut target,
            &cmd_tx.0,
            &mut scene_state,
            &mut navmesh.visible,
            &navmesh.state,
            &mut bindings,
            &mut keybinds_state,
            #[cfg(unix)]
            session_gates.agent_paused.as_deref(),
            session_gates.session_event_tx.as_deref(),
            fishing_gate,
            &mut slash_writers,
            &mut draw_distance,
        );
    }
}

/// A line open at logout is discarded; history is kept.
fn release_chat_input(mut mode: ResMut<InputMode>, mut handoff: ResMut<ChatKeyHandoff>) {
    if matches!(*mode, InputMode::Chat(_)) {
        *mode = InputMode::World;
    }
    handoff.consumed = None;
}

#[cfg(test)]
mod plugin_tests {
    use super::*;
    use crate::view_native::AppPhase;

    fn app(with_plugin: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(InputMode::World);
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        if with_plugin {
            app.add_plugins(ChatInputPlugin);
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        (app, cmd_rx)
    }

    fn write(app: &mut App, key: Key) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: bevy::input::keyboard::KeyCode::KeyA,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
    }

    fn sent(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    fn chat_text(app: &App) -> Option<String> {
        match app.world().resource::<InputMode>() {
            InputMode::Chat(buffer) => Some(buffer.text.clone()),
            _ => None,
        }
    }

    fn map_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        use crate::view_native::input::{AutoRun, TabCycleStack, WorldInputClaim};
        let (mut app, rx) = app(true);
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::view_native::gamepad_input::PadPressed>()
            .init_resource::<WorldInputClaim>()
            .init_resource::<AutoRun>()
            .init_resource::<TabCycleStack>()
            .init_resource::<kuluu_render::CameraMode>()
            .init_resource::<kuluu_render::CameraTransition>()
            .init_resource::<kuluu_render::ChaseCamera>()
            .init_resource::<kuluu_render::CursorLockRequest>()
            .init_resource::<kuluu_render::combat_stance::WalkMode>()
            .init_resource::<kuluu_render::hud_hide::HudHidden>()
            .add_message::<bevy::window::WindowCloseRequested>()
            .add_systems(
                Update,
                crate::view_native::input::handle_input_system
                    .before(super::super::text_input_system),
            );
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
            scene.snapshot.self_char_id = Some(3);
            scene.snapshot.zone_id = Some(231);
        }
        app.update();
        (app, rx)
    }

    fn map_key(app: &mut App, key_code: KeyCode, logical_key: Key) {
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.clear();
            keys.press(key_code);
        }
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
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
    }

    fn type_menu_command(app: &mut App, command: &str) {
        map_key(app, KeyCode::Slash, Key::Character("/".into()));
        assert_eq!(chat_text(app).as_deref(), Some("/"));
        for c in command.chars() {
            let code = match c {
                'a' => KeyCode::KeyA,
                'e' => KeyCode::KeyE,
                'i' => KeyCode::KeyI,
                'm' => KeyCode::KeyM,
                'p' => KeyCode::KeyP,
                'q' => KeyCode::KeyQ,
                's' => KeyCode::KeyS,
                'o' => KeyCode::KeyO,
                'r' => KeyCode::KeyR,
                't' => KeyCode::KeyT,
                'd' => KeyCode::KeyD,
                'k' => KeyCode::KeyK,
                'h' => KeyCode::KeyH,
                'l' => KeyCode::KeyL,
                'u' => KeyCode::KeyU,
                _ => panic!("test command key not specified: {c}"),
            };
            map_key(app, code, Key::Character(c.to_string().into()));
        }
        assert_eq!(chat_text(app), Some(format!("/{command}")));
        map_key(app, KeyCode::Enter, Key::Enter);
    }

    fn menu_kinds(app: &App) -> Vec<MenuKind> {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("expected an open menu");
        };
        stack.levels.iter().map(|level| level.kind).collect()
    }

    fn help_desk_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        use kuluu_render::hud::menu_navigation::MenuNavigationPlugin;
        let (mut app, rx) = map_app();
        app.insert_resource(crate::view_native::slash_commands::SlashCommandRegistry::default())
            .insert_resource(kuluu_render::hud::help_desk::HelpDeskPresentationReady(true))
            .add_plugins((
                MenuNavigationPlugin,
                super::super::provider_menu::NativeProviderMenuInputPlugin,
                super::super::help_desk::HelpDeskMenuPlugin,
            ));
        // Synthetic family identity exercises alias dispatch without asserting an original command ID.
        let entries = ["supportdesk", "sd", "helpdesk"].into_iter().map(|name| {
            ffxi_dat::main_dll::ClientCommand { name: name.into(), id: 42, flags: 0 }
        }).collect();
        app.insert_resource(crate::view_native::command_surface::CommandSurface::new(
            ffxi_dat::main_dll::CommandTable::from_entries(entries),
        ));
        app.update();
        (app, rx)
    }

    fn help_desk_cursor(app: &App) -> usize {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("expected Help Desk menu");
        };
        stack.current().unwrap().cursor
    }

    #[test]
    fn ordinary_help_desk_aliases_open_silently_and_escape_to_world() {
        use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
        for word in ["supportdesk", "sd", "helpdesk"] {
            let (mut app, mut rx) = help_desk_app();
            type_menu_command(&mut app, word);
            assert_eq!(menu_kinds(&app), [MenuKind::Provided { route: MenuRoute::HelpDesk, page: MenuPageId::ROOT }]);
            assert_eq!(help_desk_cursor(&app), 0);
            map_key(&mut app, KeyCode::Enter, Key::Enter);
            assert_eq!(help_desk_cursor(&app), 0);
            map_key(&mut app, KeyCode::ArrowUp, Key::ArrowUp);
            assert_eq!(help_desk_cursor(&app), 0);
            map_key(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
            assert_eq!(help_desk_cursor(&app), 1);
            map_key(&mut app, KeyCode::Escape, Key::Escape);
            assert!(matches!(app.world().resource::<InputMode>(), InputMode::World));
            assert!(app.world().resource::<SceneState>().local_toasts.is_empty(), "{word}");
            assert!(sent(&mut rx).is_empty(), "{word}");
        }
    }

    #[test]
    fn help_desk_back_preserves_root_origin_and_direct_back_reaches_world() {
        for direct in [false, true] {
            let (mut app, mut rx) = help_desk_app();
            if direct {
                type_menu_command(&mut app, "supportdesk");
            } else {
                let mut stack = MenuStack::root();
                stack.current_mut().unwrap().cursor = 19;
                app.insert_resource(InputMode::Menu(stack));
                map_key(&mut app, KeyCode::Enter, Key::Enter);
            }
            assert_eq!(help_desk_cursor(&app), 0);
            for _ in 0..6 { map_key(&mut app, KeyCode::ArrowDown, Key::ArrowDown); }
            assert_eq!(help_desk_cursor(&app), 5);
            map_key(&mut app, KeyCode::Enter, Key::Enter);
            if direct {
                assert!(matches!(app.world().resource::<InputMode>(), InputMode::World));
            } else {
                assert_eq!(menu_kinds(&app), [MenuKind::Root]);
                assert_eq!(help_desk_cursor(&app), 19);
                map_key(&mut app, KeyCode::Enter, Key::Enter);
                assert_eq!(help_desk_cursor(&app), 0);
                map_key(&mut app, KeyCode::Escape, Key::Escape);
                assert_eq!(help_desk_cursor(&app), 19);
                map_key(&mut app, KeyCode::Escape, Key::Escape);
                assert!(matches!(app.world().resource::<InputMode>(), InputMode::World));
            }
            assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
            assert!(sent(&mut rx).is_empty());
        }
    }

    #[test]
    fn unavailable_help_desk_presentation_cannot_open_a_dangling_direct_stack() {
        let (mut app, mut rx) = help_desk_app();
        app.world_mut().resource_mut::<kuluu_render::hud::help_desk::HelpDeskPresentationReady>().0 = false;
        app.update();
        type_menu_command(&mut app, "supportdesk");
        assert!(matches!(app.world().resource::<InputMode>(), InputMode::World));
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
        type_menu_command(&mut app, "map");
        assert_eq!(menu_kinds(&app), [MenuKind::Map]);
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn direct_provider_chat_entry_requires_current_owner_input_and_projection() {
        use kuluu_render::hud::menu_navigation::{
            MenuProviders, MenuRoute, ProviderMenuInputAvailable,
        };
        for missing in ["owner", "input", "projection"] {
            let (mut app, mut rx) = help_desk_app();
            match missing {
                "owner" => {
                    app.world_mut()
                        .resource_mut::<kuluu_render::hud::help_desk::HelpDeskPresentationReady>()
                        .0 = false;
                    let owner = app
                        .world()
                        .resource::<MenuProviders>()
                        .owner(MenuRoute::HelpDesk)
                        .unwrap();
                    app.world_mut()
                        .resource_mut::<MenuProviders>()
                        .unregister(MenuRoute::HelpDesk, owner)
                        .unwrap();
                }
                "input" => {
                    app.world_mut()
                        .remove_resource::<ProviderMenuInputAvailable>();
                }
                "projection" => {
                    app.world_mut()
                        .resource_mut::<kuluu_render::hud::help_desk::HelpDeskPresentationReady>()
                        .0 = false;
                }
                _ => unreachable!(),
            }
            app.update();
            type_menu_command(&mut app, "sd");
            assert!(
                matches!(app.world().resource::<InputMode>(), InputMode::World),
                "{missing}"
            );
            assert!(
                app.world().resource::<SceneState>().local_toasts.is_empty(),
                "{missing}"
            );
            assert!(sent(&mut rx).is_empty(), "{missing}");
        }
    }

    #[test]
    fn direct_provider_submit_drops_buffered_keys_and_retains_lifecycle_cleanup() {
        use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
        let (mut app, mut rx) = help_desk_app();
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("/supportdesk")));
        write(&mut app, Key::Enter);
        write(&mut app, Key::Enter);
        write(&mut app, Key::ArrowDown);
        write(&mut app, Key::Escape);
        app.update();
        assert_eq!(
            menu_kinds(&app),
            [MenuKind::Provided {
                route: MenuRoute::HelpDesk,
                page: MenuPageId::ROOT
            }]
        );
        assert_eq!(help_desk_cursor(&app), 0);
        map_key(&mut app, KeyCode::Escape, Key::Escape);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        type_menu_command(&mut app, "helpdesk");
        assert_eq!(help_desk_cursor(&app), 0);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage =
            kuluu_snapshot::Stage::Disconnected;
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn ordinary_map_command_opens_silently_and_closes_directly_to_world() {
        use kuluu_render::hud::map_screen::{MapScreenState, MapSubMode};
        let (mut app, mut rx) = map_app();
        app.world_mut().resource_mut::<Target>().id = Some(77);
        let before_chat = app.world().resource::<SceneState>().snapshot.chat.len();
        let before_toasts = app.world().resource::<SceneState>().local_toasts.len();
        type_menu_command(&mut app, "map");
        assert_eq!(menu_kinds(&app), [MenuKind::Map]);
        let map = app.world().resource::<MapScreenState>();
        assert_eq!(map.mode, MapSubMode::Command);
        assert_eq!(map.cursor, 0);
        assert_eq!(app.world().resource::<Target>().id, Some(77));
        assert_eq!(
            app.world().resource::<SceneState>().snapshot.chat.len(),
            before_chat
        );
        assert_eq!(
            app.world().resource::<SceneState>().local_toasts.len(),
            before_toasts
        );
        assert!(sent(&mut rx).is_empty());
        map_key(&mut app, KeyCode::Escape, Key::Escape);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert_eq!(app.world().resource::<Target>().id, Some(77));
        assert_eq!(
            app.world().resource::<SceneState>().local_toasts.len(),
            before_toasts
        );
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn root_map_cancel_retains_its_parent_row() {
        let (mut app, mut rx) = map_app();
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 11;
        app.insert_resource(InputMode::Menu(stack));
        map_key(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(menu_kinds(&app), [MenuKind::Root, MenuKind::Map]);
        map_key(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(menu_kinds(&app), [MenuKind::Root]);
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().cursor, 11);
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn direct_map_nested_cancel_returns_to_map_before_world() {
        use kuluu_render::hud::map_screen::{MapScreenState, MapSubMode};
        let (mut app, mut rx) = map_app();
        type_menu_command(&mut app, "map");
        map_key(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(
            app.world().resource::<MapScreenState>().mode,
            MapSubMode::Markers
        );
        map_key(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(menu_kinds(&app), [MenuKind::Map]);
        assert_eq!(
            app.world().resource::<MapScreenState>().mode,
            MapSubMode::Command
        );
        assert_eq!(app.world().resource::<MapScreenState>().cursor, 0);
        map_key(&mut app, KeyCode::Escape, Key::Escape);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(sent(&mut rx).is_empty());
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
    }

    #[test]
    fn non_map_menu_command_keeps_its_existing_parent_and_feedback() {
        let (mut app, mut rx) = map_app();
        type_menu_command(&mut app, "equip");
        assert_eq!(menu_kinds(&app), [MenuKind::Root, MenuKind::Equipment]);
        assert_eq!(
            app.world()
                .resource::<SceneState>()
                .local_toasts
                .last()
                .unwrap()
                .text,
            "[menu] opened Equipment"
        );
        assert!(sent(&mut rx).is_empty());
    }

    /// Space opens the line in the shared world handler; letters typed in the
    /// same frame land in the line, and the opening Space does not.
    #[test]
    fn keys_after_the_opening_key_in_one_frame_reach_the_line() {
        let (mut app, _rx) = app(true);
        write(&mut app, Key::Space);
        write(&mut app, Key::Character("h".into()));
        write(&mut app, Key::Character("i".into()));
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some("hi"));
    }

    #[test]
    fn enter_submits_once_and_returns_to_the_world() {
        let (mut app, mut rx) = app(true);
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("hello")));
        write(&mut app, Key::Enter);
        write(&mut app, Key::Enter);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        let chats: Vec<_> = sent(&mut rx)
            .into_iter()
            .filter(|c| matches!(c, AgentCommand::Chat { .. }))
            .collect();
        assert_eq!(
            chats,
            [AgentCommand::Chat {
                kind: 0,
                text: "hello".into()
            }],
            "the second Enter is dropped with the frame, not sent again"
        );
        assert_eq!(app.world().resource::<ChatHistory>().len(), 1);
    }

    /// The first Escape clears a typed line; the next one closes it.
    #[test]
    fn escape_clears_then_closes_the_line() {
        let (mut app, mut rx) = app(true);
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("draft")));
        write(&mut app, Key::Escape);
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some(""));
        write(&mut app, Key::Escape);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn logout_closes_an_open_line() {
        let (mut app, _rx) = app(true);
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("draft")));
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    /// Without the plugin, chat mode takes no keys and world input still
    /// opens it.
    #[test]
    fn omitting_the_plugin_leaves_the_line_unedited() {
        let (mut app, mut rx) = app(false);
        write(&mut app, Key::Space);
        write(&mut app, Key::Character("h".into()));
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some(""));
        write(&mut app, Key::Enter);
        app.update();
        assert!(sent(&mut rx).is_empty());
    }
}
