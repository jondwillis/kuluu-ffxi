use bevy::input::keyboard::{Key, KeyboardInput};
use kuluu_render::hud::config_page::ConfigKey;
use kuluu_render::hud::config_page::ConfigKeyExt;
use kuluu_render::hud::config_submenu::{
    unclamped_level_color, ConfigListId, ConfigSubmenuId, LogWindow, ResetTarget, RowGroup,
    RowGroupExt,
};
use kuluu_render::input_mode::{MenuKind, MenuStack};
use kuluu_render::snapshot::SceneState;
use kuluu_snapshot::ChatChannel;

use super::*;
use crate::config_store::ConfigStore;
use crate::view_native::config_pages::{
    apply_config_edits, publish_config_values, sync_config_store, ConfigStoreRes,
};
use crate::view_native::gamepad_input::PadKeyEvent;

fn list_app(list: ConfigListId, store: Option<ConfigStore>) -> App {
    let mut app = App::new();
    app.add_message::<KeyboardInput>()
        .add_message::<PadKeyEvent>()
        .add_message::<ConfigFieldEdited>()
        .add_message::<super::super::client_options::OptionSwitchSet>()
        .init_resource::<Bindings>()
        .init_resource::<ConfigListCursors>()
        .init_resource::<ConfigFieldValues>()
        .init_resource::<WorldKeyClaims>()
        .init_resource::<ChatPalette>()
        .init_resource::<ChatLogSettings>()
        .init_resource::<super::super::client_options::ClientOptions>()
        .init_resource::<kuluu_render::audio::AudioMuteState>()
        .init_resource::<SceneState>()
        .insert_resource(ConfigStoreRes::new(store))
        .add_plugins(crate::deferred_write::StorePersistencePlugin::<
            ConfigStoreRes,
        >::default())
        .add_systems(
            Update,
            (
                config_list_input_system,
                apply_config_edits,
                sync_config_store,
                publish_config_values,
                sync_chat_palette,
                sync_chat_log,
            )
                .chain(),
        );
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = Some(7);
    let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
    stack.push(MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors));
    stack.push(MenuKind::ConfigList(list));
    app.insert_resource(InputMode::Menu(stack));
    app.update();
    app
}

fn press(app: &mut App, keys: &[Key]) {
    for key in keys {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: KeyCode::Enter,
                logical_key: key.clone(),
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
    }
    app.update();
}

fn top(app: &App) -> MenuKind {
    match app.world().resource::<InputMode>() {
        InputMode::Menu(stack) => stack.current().unwrap().kind,
        other => panic!("{other:?}"),
    }
}

fn value(app: &App, key: &'static str) -> u16 {
    app.world()
        .resource::<ConfigFieldValues>()
        .get(ConfigKey::new(key))
}

fn tmp_store(name: &str) -> ConfigStore {
    let path = std::env::temp_dir().join(format!(
        "kuluu-config-submenus-{name}-{}.json",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    ConfigStore::new(path)
}

#[test]
fn ok_recolours_chat_and_cancel_leaves_it() {
    let mut app = list_app(ConfigListId::FontColors(RowGroup::Chat), None);
    // Say, Enter, R grab, three steps down, release, Right to OK, Enter.
    press(
        &mut app,
        &[
            Key::Enter,
            Key::Enter,
            Key::ArrowLeft,
            Key::ArrowLeft,
            Key::ArrowLeft,
            Key::Escape,
            Key::ArrowRight,
            Key::Enter,
        ],
    );
    assert_eq!(value(&app, "font_color_say_r"), 29);
    let palette = app.world().resource::<ChatPalette>().clone();
    assert_eq!(
        palette.color(ChatChannel::Say),
        unclamped_level_color([29, 32, 32])
    );
    assert_eq!(
        palette.color(ChatChannel::Party),
        unclamped_level_color([8, 48, 40]),
        "an unedited channel keeps its default levels"
    );
    // The editor reopens on OK. Left to the G bar, edit it, then Cancel:
    // nothing changes.
    press(
        &mut app,
        &[
            Key::Enter,
            Key::ArrowLeft,
            Key::Enter,
            Key::ArrowLeft,
            Key::Escape,
            Key::ArrowRight,
            Key::ArrowRight,
            Key::Enter,
        ],
    );
    assert_eq!(value(&app, "font_color_say_r"), 29);
    assert_eq!(value(&app, "font_color_say_g"), 32);
    assert_eq!(
        top(&app),
        MenuKind::ConfigList(ConfigListId::FontColors(RowGroup::Chat))
    );
    // Escape closes the list to the submenu.
    press(&mut app, &[Key::Escape]);
    assert_eq!(
        top(&app),
        MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors)
    );
}

#[test]
fn default_yes_restores_the_colours_and_returns_to_the_submenu() {
    let mut app = list_app(ConfigListId::FontColors(RowGroup::Chat), None);
    press(
        &mut app,
        &[
            Key::Enter,
            Key::Enter,
            Key::ArrowLeft,
            Key::Escape,
            Key::ArrowRight,
            Key::Enter,
        ],
    );
    assert_eq!(value(&app, "font_color_say_r"), 31);
    // Escape from the list to the submenu, as the player does.
    press(&mut app, &[Key::Escape]);
    let open_default = |app: &mut App| {
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.push(MenuKind::ConfigList(ConfigListId::Reset(
                ResetTarget::FontColors,
            )));
        }
        app.update();
    };
    // Enter on No leaves the colour.
    open_default(&mut app);
    press(&mut app, &[Key::Enter]);
    assert_eq!(value(&app, "font_color_say_r"), 31);
    assert_eq!(
        top(&app),
        MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors)
    );
    // Up to Yes, Enter: the colour and the chat palette return.
    open_default(&mut app);
    press(&mut app, &[Key::ArrowUp, Key::Enter]);
    assert_eq!(value(&app, "font_color_say_r"), 32);
    assert_eq!(
        top(&app),
        MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors)
    );
    assert_eq!(
        app.world()
            .resource::<ChatPalette>()
            .color(ChatChannel::Say),
        unclamped_level_color([32, 32, 32])
    );
}

#[test]
fn log_switches_flip_per_window_and_persist() {
    let store = tmp_store("log");
    let mut app = list_app(
        ConfigListId::Log(LogWindow::One, RowGroup::Chat),
        Some(store.clone()),
    );
    press(&mut app, &[Key::ArrowDown, Key::Enter]);
    assert_eq!(value(&app, "log_window1_tell"), 1, "Tell is ON in Window 1");
    press(&mut app, &[Key::ArrowRight]);
    assert_eq!(
        top(&app),
        MenuKind::ConfigList(ConfigListId::Log(LogWindow::Two, RowGroup::Chat))
    );
    press(&mut app, &[Key::Enter]);
    assert_eq!(value(&app, "log_window2_tell"), 0, "the row stays on Tell");
    app.update();
    let saved = store.load_for(7).unwrap();
    assert_eq!(saved.get(&ConfigKey::new("log_window1_tell")), Some(&1));
    assert_eq!(saved.get(&ConfigKey::new("log_window2_tell")), Some(&0));
    // A relaunch shows the stored switches.
    let mut relaunch = list_app(
        ConfigListId::Log(LogWindow::One, RowGroup::Chat),
        Some(store.clone()),
    );
    relaunch.update();
    assert_eq!(value(&relaunch, "log_window1_tell"), 1);
    let _ = std::fs::remove_file(store.path());
}

#[test]
fn the_timestamp_field_and_the_command_share_one_state() {
    let mut app = list_app(ConfigListId::Log(LogWindow::One, RowGroup::Chat), None);
    app.world_mut().resource_mut::<SceneState>().chat_timestamp = ChatTimestamp::Seconds;
    app.update();
    assert_eq!(value(&app, "chat_timestamp"), 1);
    app.world_mut()
        .resource_mut::<Messages<ConfigFieldEdited>>()
        .write(ConfigFieldEdited {
            key: kuluu_render::hud::config_submenu::CHAT_TIMESTAMP,
            value: 0,
        });
    app.update();
    assert_eq!(
        app.world().resource::<SceneState>().chat_timestamp,
        ChatTimestamp::Minutes
    );
    for mode in [
        ChatTimestamp::Off,
        ChatTimestamp::Minutes,
        ChatTimestamp::Seconds,
    ] {
        assert_eq!(timestamp_from_value(timestamp_value(mode)), mode);
    }
}

#[test]
fn the_multi_window_field_and_the_chat_layout_share_one_state() {
    use kuluu_render::hud_settings::{ChatLayout, HudSettings};
    let mut app = list_app(ConfigListId::Log(LogWindow::One, RowGroup::Chat), None);
    app.insert_resource(HudSettings {
        chat_layout: ChatLayout::Tabbed,
        ..Default::default()
    });
    app.update();
    let layout = |app: &App| app.world().resource::<HudSettings>().chat_layout;
    assert_eq!(value(&app, "multi_window"), 2, "Tabbed reads as OFF");
    assert_eq!(
        layout(&app),
        ChatLayout::Tabbed,
        "reading does not overwrite"
    );
    let edit = |app: &mut App, value: u16| {
        app.world_mut()
            .resource_mut::<Messages<ConfigFieldEdited>>()
            .write(ConfigFieldEdited {
                key: kuluu_render::hud::config_submenu::MULTI_WINDOW,
                value,
            });
        app.update();
    };
    for (option, want) in [
        (0, ChatLayout::Vertical),
        (1, ChatLayout::SideBySide),
        (2, ChatLayout::Unified),
    ] {
        edit(&mut app, option);
        assert_eq!(layout(&app), want);
        assert_eq!(value(&app, "multi_window"), option);
    }
    app.world_mut().resource_mut::<HudSettings>().chat_layout = ChatLayout::SideBySide;
    app.update();
    assert_eq!(
        value(&app, "multi_window"),
        1,
        "the graphics menu edits it too"
    );
    for layout in [
        ChatLayout::Unified,
        ChatLayout::Vertical,
        ChatLayout::SideBySide,
    ] {
        assert_eq!(multi_window_layout(multi_window_value(layout)), layout);
    }
}

#[test]
fn initial_fields_give_the_built_in_chat_log_settings() {
    assert_eq!(
        chat_log_settings(&ConfigFieldValues::default()),
        ChatLogSettings::default()
    );
}

#[test]
fn window_fields_set_their_log_window() {
    let mut values = ConfigFieldValues::default();
    values.set(ConfigKey::new("log1_max_lines"), 7);
    values.set(ConfigKey::new("log1_min_lines"), 3);
    values.set(ConfigKey::new("log1_width"), 4);
    values.set(ConfigKey::new("log1_resize_time"), 10);
    values.set(ConfigKey::new("log2_reactive"), 0);
    let log = chat_log_settings(&values);
    assert_eq!(
        *log.window(LogWindow::One),
        LogWindowSettings {
            reactive: true,
            max_lines: 7,
            min_lines: 3,
            width_level: 4,
            resize_level: 10,
        }
    );
    assert_eq!(
        *log.window(LogWindow::Two),
        LogWindowSettings {
            reactive: false,
            ..Default::default()
        }
    );
}

#[test]
fn the_npc_and_party_rows_route_and_recolour_talk_lines() {
    let game = |log_mode| ChatChannel::GameMessage {
        log_mode: Some(log_mode),
    };
    let mut values = ConfigFieldValues::default();
    values.set(ConfigKey::new("log_window1_npc"), 1);
    values.set(ConfigKey::new("log_window2_npc"), 0);
    let log = chat_log_settings(&values);
    for mode in [142, 152, 190] {
        assert!(log.route(LogWindow::One).shows(game(mode)));
        assert!(!log.route(LogWindow::Two).shows(game(mode)));
    }
    assert!(log.route(LogWindow::Two).shows(game(210)));

    let mut app = list_app(ConfigListId::FontColors(RowGroup::Chat), None);
    let before = app.world().resource::<ChatPalette>().clone();
    for key in ["font_color_npc_g", "font_color_party_b"] {
        app.world_mut()
            .resource_mut::<Messages<ConfigFieldEdited>>()
            .write(ConfigFieldEdited {
                key: ConfigKey::new(key),
                value: 0,
            });
    }
    app.update();
    app.update();
    let palette = app.world().resource::<ChatPalette>().clone();
    for mode in [142, 152, 190] {
        assert_eq!(
            palette.color(game(mode)),
            unclamped_level_color([32, 0, 32])
        );
    }
    assert_eq!(palette.color(game(210)), unclamped_level_color([8, 48, 0]));
    assert_eq!(palette.color(game(208)), before.color(game(208)));
}

#[test]
fn a_message_row_routes_and_recolours_its_own_log_modes() {
    let game = |log_mode| ChatChannel::GameMessage {
        log_mode: Some(log_mode),
    };
    let mut values = ConfigFieldValues::default();
    let log = chat_log_settings(&values);
    assert!(log.route(LogWindow::One).shows(game(122)));
    assert!(!log.route(LogWindow::Two).shows(game(122)));
    // Standard battle messages OFF in Window 1 hides modes 90 and 122 only.
    values.set(ConfigKey::new("log_window1_system_battle"), 0);
    values.set(ConfigKey::new("log_window2_system_help"), 1);
    let log = chat_log_settings(&values);
    assert!(!log.route(LogWindow::One).shows(game(122)));
    assert!(!log.route(LogWindow::One).shows(game(90)));
    assert!(!log.route(LogWindow::One).shows(game(110)));
    assert!(
        log.route(LogWindow::One).shows(game(112)),
        "112 is on Detrimental effects others receive"
    );
    assert!(log.route(LogWindow::One).shows(game(129)));
    assert!(log.route(LogWindow::One).shows(game(40)));
    assert!(log.route(LogWindow::One).shows(game(41)));
    assert!(log.route(LogWindow::One).shows(game(69)));
    assert!(
        log.route(LogWindow::One).shows(game(123)),
        "no row: Window 1"
    );
    assert!(!log.route(LogWindow::Two).shows(game(123)));
    assert!(log.route(LogWindow::One).shows(ChatChannel::Battle));
    assert!(log.route(LogWindow::Two).shows(game(16)));
    // Basic system messages OFF in Window 1 hides the /clock lines (mode
    // 140); echo and errors (mode 123) stay.
    values.set(ConfigKey::new("log_window1_system_basic"), 0);
    let log = chat_log_settings(&values);
    assert!(!log.route(LogWindow::One).shows(game(140)));
    assert!(log.route(LogWindow::One).shows(game(123)));
    assert!(log.route(LogWindow::One).shows(ChatChannel::Echo));

    let mut app = list_app(ConfigListId::FontColors(RowGroup::System), None);
    let before = app.world().resource::<ChatPalette>().color(game(129));
    app.world_mut()
        .resource_mut::<Messages<ConfigFieldEdited>>()
        .write(ConfigFieldEdited {
            key: ConfigKey::new("font_color_system_basic_g"),
            value: 0,
        });
    app.update();
    app.update();
    let palette = app.world().resource::<ChatPalette>().clone();
    assert_ne!(palette.color(game(129)), before);
    assert_eq!(palette.color(game(129)), palette.color(game(133)));
    assert_eq!(
        palette.color(game(122)),
        kuluu_render::hud::chat_panel::channel_color(game(122)),
        "another row keeps its colour"
    );
}

#[test]
fn effect_rows_recolour_their_own_log_modes_for_self_and_others() {
    let game = |log_mode| ChatChannel::GameMessage {
        log_mode: Some(log_mode),
    };
    let mut app = list_app(ConfigListId::FontColors(RowGroup::ForSelf), None);
    let before = app.world().resource::<ChatPalette>().clone();
    for (key, value) in [
        ("font_color_self_beneficial_r", 63),
        ("font_color_self_beneficial_g", 0),
        ("font_color_self_beneficial_b", 0),
        ("font_color_others_beneficial_r", 0),
        ("font_color_others_beneficial_g", 0),
        ("font_color_others_beneficial_b", 63),
        ("font_color_self_resist_r", 0),
    ] {
        app.world_mut()
            .resource_mut::<Messages<ConfigFieldEdited>>()
            .write(ConfigFieldEdited {
                key: ConfigKey::new(key),
                value,
            });
    }
    app.update();
    app.update();
    let palette = app.world().resource::<ChatPalette>().clone();
    assert_eq!(palette.color(game(101)), unclamped_level_color([63, 0, 0]));
    assert_eq!(palette.color(game(111)), unclamped_level_color([0, 0, 63]));
    assert_ne!(palette.color(game(59)), before.color(game(59)));
    assert_eq!(palette.color(game(69)), before.color(game(69)));
    assert_eq!(palette.color(game(102)), before.color(game(102)));
}

#[test]
fn log_rows_route_each_window() {
    let game = |log_mode| ChatChannel::GameMessage {
        log_mode: Some(log_mode),
    };
    let mut values = ConfigFieldValues::default();
    values.set(ConfigKey::new("log_window1_say"), 1);
    let log = chat_log_settings(&values);
    assert!(log.route(LogWindow::One).shows(ChatChannel::Say));
    assert!(log.route(LogWindow::Two).shows(ChatChannel::Say), "in both");
    assert!(!log.route(LogWindow::One).shows(ChatChannel::Tell));
    assert!(log.route(LogWindow::One).shows(ChatChannel::Battle));
    assert!(!log.route(LogWindow::Two).shows(ChatChannel::Battle));

    // Lines with no Log row stay in Window 1 under every row setting.
    for group in [RowGroup::ForSelf, RowGroup::ForOthers, RowGroup::System] {
        for row in group.rows() {
            values.set(row.log[LogWindow::One.index()], 0);
        }
    }
    values.set(ConfigKey::new("log_window1_system_help"), 1);
    assert!(chat_log_settings(&values)
        .route(LogWindow::One)
        .shows(ChatChannel::System));
    values.set(ConfigKey::new("log_window1_system_help"), 0);
    let log = chat_log_settings(&values);
    assert!(log.route(LogWindow::One).shows(ChatChannel::System));
    assert!(log.route(LogWindow::One).shows(ChatChannel::Echo));
    assert!(!log.route(LogWindow::Two).shows(ChatChannel::System));
    assert!(!log.route(LogWindow::Two).shows(ChatChannel::Echo));
    assert!(log.route(LogWindow::One).shows(game(123)));
    assert!(!log.route(LogWindow::Two).shows(game(123)));
}

#[test]
fn log_window_routes_modes_by_their_rows_and_log_default_resets_them() {
    let game = |log_mode| ChatChannel::GameMessage {
        log_mode: Some(log_mode),
    };
    let mut values = ConfigFieldValues::default();
    // Window 1: For Others resist and evade ON, lose OFF, System all OFF.
    // Window 2: For Others lose ON, resist and evade OFF, System all ON.
    for (key, value) in [
        ("log_window1_others_lose", 0),
        ("log_window1_others_resist", 1),
        ("log_window1_others_evade", 1),
        ("log_window1_system_battle", 0),
        ("log_window1_system_help", 0),
        ("log_window1_system_basic", 0),
        ("log_window2_others_lose", 1),
        ("log_window2_others_resist", 0),
        ("log_window2_others_evade", 0),
        ("log_window2_system_battle", 1),
        ("log_window2_system_help", 1),
        ("log_window2_system_basic", 1),
    ] {
        values.set(ConfigKey::new(key), value);
    }
    let log = chat_log_settings(&values);
    let one = |mode| log.route(LogWindow::One).shows(game(mode));
    let two = |mode| log.route(LogWindow::Two).shows(game(mode));
    for mode in [69, 41, 112] {
        assert!(one(mode), "mode {mode} stays in Window 1");
        assert!(!two(mode), "mode {mode} stays out of Window 2");
    }
    for mode in [40, 110, 122] {
        assert!(!one(mode), "mode {mode} leaves Window 1");
        assert!(two(mode), "mode {mode} goes to Window 2");
    }
    for mode in [123, 157, 200, 206] {
        assert!(one(mode), "unrouted mode {mode} stays in Window 1");
        assert!(!two(mode), "unrouted mode {mode} stays out of Window 2");
    }
    // Log > Default > Yes restores every Log row to its initial switch.
    for row in all_rows() {
        for key in row.log {
            values.set(key, key.initial());
        }
    }
    let log = chat_log_settings(&values);
    assert_eq!(log, ChatLogSettings::default());
    for mode in [40, 41, 59, 69, 110, 112, 122] {
        assert!(log.route(LogWindow::One).shows(game(mode)));
        assert!(!log.route(LogWindow::Two).shows(game(mode)));
    }
    assert!(!log.route(LogWindow::One).shows(ChatChannel::Say));
    assert!(log.route(LogWindow::Two).shows(ChatChannel::Say));
}

fn shows_say(app: &App, window: LogWindow) -> bool {
    app.world()
        .resource::<ChatLogSettings>()
        .route(window)
        .shows(ChatChannel::Say)
}

#[test]
fn a_log_switch_reaches_the_chat_log_when_the_list_page_is_left() {
    for leave in [Key::ArrowRight, Key::ArrowLeft, Key::Escape] {
        let mut app = list_app(ConfigListId::Log(LogWindow::One, RowGroup::Chat), None);
        assert!(!shows_say(&app, LogWindow::One));
        press(&mut app, &[Key::Enter]);
        app.update();
        assert!(
            !shows_say(&app, LogWindow::One),
            "the list is still open ({leave:?})"
        );
        press(&mut app, std::slice::from_ref(&leave));
        assert!(shows_say(&app, LogWindow::One), "left with {leave:?}");
    }
}

#[test]
fn the_log_default_box_reaches_the_chat_log_at_once() {
    let mut app = list_app(ConfigListId::Log(LogWindow::One, RowGroup::Chat), None);
    press(&mut app, &[Key::Enter]);
    press(&mut app, &[Key::Escape]);
    assert!(shows_say(&app, LogWindow::One));
    if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
        stack.push(MenuKind::ConfigList(ConfigListId::Reset(ResetTarget::Log)));
    }
    press(&mut app, &[Key::ArrowUp]);
    press(&mut app, &[Key::Enter]);
    assert!(!shows_say(&app, LogWindow::One));
}
