use bevy::input::keyboard::Key;
use kuluu_render::hud::config_page::ConfigPageId;
use kuluu_render::input_mode::{MenuKind, MenuStack};

use super::*;
use crate::config_store::ConfigStore;
use crate::view_native::gamepad_input::PadKeyEvent;
use crate::view_native::style_lock::StyleLockState;
use kuluu_session::state::{AgentCommand, ConfigFlag, FlagChange, StyleLockMode};

fn app() -> App {
    app_on(ConfigPageId::Gameplay)
}

fn app_on(page: ConfigPageId) -> App {
    let mut app = App::new();
    app.add_message::<KeyboardInput>()
        .add_message::<PadKeyEvent>()
        .add_message::<ConfigPagePointer>()
        .add_message::<ConfigFieldEdited>()
        .add_message::<OptionSwitchSet>()
        .add_message::<ChatFilterSwitched>()
        .init_resource::<Bindings>()
        .init_resource::<ConfigPageCursors>()
        .init_resource::<ListPageCursors>()
        .init_resource::<ConfigFieldValues>()
        .init_resource::<WorldKeyClaims>()
        .init_resource::<ClientOptions>()
        .init_resource::<AudioMuteState>()
        .init_resource::<kuluu_render::hud::macro_bar::MacroPaletteLayout>()
        .init_resource::<WindowPattern>()
        .init_resource::<IconPresentationStyle>()
        .init_resource::<SceneState>()
        .init_resource::<kuluu_render::chat_filter::ChatFilterPolicy>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<Time>()
        .init_resource::<kuluu_render::hud::config_page::KeyAssignView>()
        .init_resource::<kuluu_render::hud::config_page::KeyAssignTables>()
        .insert_resource(ConfigStoreRes::new(None))
        .add_plugins(crate::deferred_write::StorePersistencePlugin::<
            ConfigStoreRes,
        >::default())
        .add_systems(
            Update,
            (
                config_page_input_system,
                config_page_pointer_system,
                apply_config_edits,
                sync_config_store,
                apply_audio_volumes,
                apply_macro_palette_layout,
                apply_window_pattern,
                apply_icon_presentation_style,
                server_fields::dispatch_character_information,
                server_fields::follow_server_chat_filter_words,
                server_fields::dispatch_chat_filters,
                server_fields::dispatch_filter_switches,
                server_fields::dispatch_style_lock,
                key_assignment::publish_key_tables,
                publish_config_values,
                apply_scene_gamma,
                apply_camera_axes,
                apply_mouse_cam_modes,
                apply_item_auto_sort,
            )
                .chain(),
        );
    let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
    stack.push(MenuKind::ConfigPage(page));
    app.insert_resource(InputMode::Menu(stack));
    app.update();
    app
}

fn key_code(key: &Key) -> KeyCode {
    match key {
        Key::ArrowLeft => KeyCode::ArrowLeft,
        Key::ArrowRight => KeyCode::ArrowRight,
        Key::ArrowUp => KeyCode::ArrowUp,
        Key::ArrowDown => KeyCode::ArrowDown,
        Key::Escape => KeyCode::Escape,
        _ => KeyCode::Enter,
    }
}

fn send(app: &mut App, key: &Key, repeat: bool) {
    app.world_mut()
        .resource_mut::<Messages<KeyboardInput>>()
        .write(KeyboardInput {
            key_code: key_code(key),
            logical_key: key.clone(),
            state: ButtonState::Pressed,
            text: None,
            repeat,
            window: Entity::PLACEHOLDER,
        });
}

fn press(app: &mut App, keys: &[Key]) {
    for key in keys {
        send(app, key, false);
    }
    app.update();
}

fn music(app: &App) -> u16 {
    app.world()
        .resource::<ConfigFieldValues>()
        .get(ConfigKey::MUSIC_VOLUME)
}

#[test]
fn a_held_key_steps_a_grabbed_slider_at_the_reference_rate() {
    let mut app = app();
    press(&mut app, &[Key::ArrowDown, Key::ArrowDown, Key::Enter]);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowLeft);
    send(&mut app, &Key::ArrowLeft, false);
    app.update();
    assert_eq!(music(&app), 99, "the press steps once at once");
    // Hold for 1 s in 50 ms frames. System repeats are ignored.
    for _ in 0..20 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(50));
        send(&mut app, &Key::ArrowLeft, true);
        app.update();
    }
    let stepped = 100 - music(&app);
    assert!((11..=13).contains(&stepped), "{stepped} steps in 1 s");
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::ArrowLeft);
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_millis(500));
    app.update();
    assert_eq!(100 - music(&app), stepped, "release stops the steps");
}

fn switch_sets(app: &mut App) -> Vec<OptionSwitchSet> {
    let messages = app.world().resource::<Messages<OptionSwitchSet>>();
    messages.get_cursor().read(messages).copied().collect()
}

/// Pointer observations from the reference: a click applies the choice, and a
/// drag on the volume track grabs it without moving the level.
#[test]
fn a_release_applies_a_choice_grabs_a_slider_and_lets_it_go() {
    let mut app = app();
    app.world_mut().write_message(ConfigPagePointer::Choose {
        field: 0,
        option: 1,
    });
    app.update();
    assert_eq!(
        switch_sets(&mut app),
        [OptionSwitchSet {
            switch: Switch::AutoTarget,
            value: false
        }]
    );
    app.world_mut()
        .write_message(ConfigPagePointer::Grab { field: 2 });
    app.update();
    assert_eq!(music(&app), 100, "the release does not move the level");
    press(&mut app, &[Key::ArrowLeft]);
    assert_eq!(music(&app), 99, "the grabbed slider steps");
    app.world_mut().write_message(ConfigPagePointer::Choose {
        field: 0,
        option: 0,
    });
    app.update();
    assert!(
        switch_sets(&mut app).is_empty(),
        "a release on a choice only lets the slider go"
    );
    press(&mut app, &[Key::ArrowLeft]);
    assert_eq!(music(&app), 99, "the slider is no longer grabbed");
}

#[test]
fn auto_target_off_goes_to_the_option_owner_silently() {
    let mut app = app();
    press(&mut app, &[Key::ArrowRight, Key::Enter]);
    assert_eq!(
        switch_sets(&mut app),
        [OptionSwitchSet {
            switch: Switch::AutoTarget,
            value: false
        }]
    );
}

#[test]
fn a_grabbed_music_slider_sets_the_music_gain_and_shows_it() {
    let mut app = app();
    // Down twice to Music Volume, grab, three steps down.
    press(
        &mut app,
        &[
            Key::ArrowDown,
            Key::ArrowDown,
            Key::Enter,
            Key::ArrowLeft,
            Key::ArrowLeft,
            Key::ArrowLeft,
        ],
    );
    let audio = *app.world().resource::<AudioMuteState>();
    assert!((audio.music - 0.97).abs() < 1e-6, "{audio:?}");
    assert_eq!(audio.effects, 1.0);
    assert_eq!(
        app.world()
            .resource::<ConfigFieldValues>()
            .get(ConfigKey::MUSIC_VOLUME),
        97
    );
}

#[test]
fn escape_releases_the_grab_then_returns_to_the_category_row() {
    let mut app = app();
    press(&mut app, &[Key::ArrowDown, Key::Enter, Key::Escape]);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::Menu(stack) if matches!(stack.current().unwrap().kind, MenuKind::ConfigPage(_))
    ));
    press(&mut app, &[Key::Escape]);
    let mode = app.world().resource::<InputMode>();
    let InputMode::Menu(stack) = mode else {
        panic!("{mode:?}");
    };
    assert_eq!(stack.current().unwrap().kind, MenuKind::ConfigCategories);
    // The page keeps its cursor for the next visit.
    let cursor = app
        .world()
        .resource::<ConfigPageCursors>()
        .get(ConfigPageId::Gameplay);
    assert_eq!((cursor.field, cursor.grabbed), (1, false));
}

#[test]
fn unowned_fields_are_kept_per_character_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-config.json");
    let run = |keys: &[Key]| {
        let mut app = app();
        app.insert_resource(ConfigStoreRes::new(Some(ConfigStore::new(&path))));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(17);
        app.update();
        press(&mut app, keys);
        app.update();
        app.world()
            .resource::<ConfigFieldValues>()
            .get(ConfigKey::INVENTORY_SORT)
    };
    // Up wraps to Type, Up again to Sort; Enter applies ON.
    assert_eq!(run(&[Key::ArrowUp, Key::ArrowUp, Key::Enter]), 1);
    assert_eq!(run(&[]), 1, "the next session restores Sort ON");
    let saved = ConfigStore::new(&path).load_for(18).unwrap();
    assert!(saved.is_empty(), "another character keeps its own values");
}

/// An older build's client-wide volume reaches each stored character that has none of
/// its own, once; from then on each keeps its own.
#[test]
fn each_character_keeps_its_own_volumes_after_taking_the_old_ones() {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(dir.path().join("client-config.json"));
    let old = BTreeMap::from([(ConfigKey::EFFECTS_VOLUME, 92)]);
    for played in [17, 18] {
        store.save_for(played, &BTreeMap::new()).unwrap();
    }
    let mut app = app();
    app.insert_resource(ConfigStoreRes::new(Some(store.clone())).inheriting(old));
    assert_eq!(login(&mut app, 17), 0.92);
    assert_eq!(store.load_for(17).unwrap()[&ConfigKey::EFFECTS_VOLUME], 92);
    app.world_mut().write_message(ConfigFieldEdited {
        key: ConfigKey::EFFECTS_VOLUME,
        value: 40,
    });
    app.update();
    assert_eq!(app.world().resource::<AudioMuteState>().effects, 0.4);
    assert_eq!(login(&mut app, 18), 0.92);
    assert_eq!(login(&mut app, 17), 0.4);

    app.world_mut()
        .run_system_cached(leave_character)
        .expect("leave the world");
    assert_eq!(app.world().resource::<AudioMuteState>().effects, 1.0);
    assert_eq!(login(&mut app, 17), 0.4, "a second login reads it again");
}

/// Logs in as `id` and returns the effects volume that plays.
fn login(app: &mut App, id: u32) -> f32 {
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = Some(id);
    // The load frame applies the values; the next one saves them.
    app.update();
    app.update();
    app.world().resource::<AudioMuteState>().effects
}

/// Settings Reset removes the character's entry, so a reset character looks like a new one.
#[test]
fn a_new_or_reset_character_does_not_take_the_old_volumes() {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(dir.path().join("client-config.json"));
    let old = BTreeMap::from([(ConfigKey::EFFECTS_VOLUME, 92)]);
    let mut app = app();
    app.insert_resource(ConfigStoreRes::new(Some(store.clone())).inheriting(old));
    for session in ["first", "second"] {
        assert_eq!(login(&mut app, 17), 1.0, "{session} login");
        assert_eq!(
            store.load_for(17).unwrap()[&ConfigKey::EFFECTS_VOLUME],
            ConfigKey::EFFECTS_VOLUME.initial()
        );
        app.world_mut()
            .run_system_cached(leave_character)
            .expect("leave the world");
    }
}

#[test]
fn the_search_area_view_is_kept_for_each_character() {
    use crate::config_store::SEARCH_AREA_ZONES;
    use kuluu_render::hud::player_search::AreaListView;

    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(dir.path().join("client-config.json"));
    let mut app = app();
    app.init_resource::<AreaListView>()
        .insert_resource(ConfigStoreRes::new(Some(store.clone())));
    let log_in = |app: &mut App, id| {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(id);
        app.update();
        *app.world().resource::<AreaListView>()
    };
    assert_eq!(log_in(&mut app, 17), AreaListView::Regions);
    app.insert_resource(AreaListView::Zones);
    app.update();
    assert_eq!(store.load_for(17).unwrap()[&SEARCH_AREA_ZONES], 1);
    assert_eq!(log_in(&mut app, 18), AreaListView::Regions);
    assert_eq!(log_in(&mut app, 17), AreaListView::Zones);
}

#[test]
fn ordinary_map_zoom_survives_a_character_switch_and_ignores_event_views() {
    use crate::config_store::MAP_ZOOM;
    use kuluu_render::hud::map_screen::{MapScreenState, MapZoom};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-config.json");
    let store = ConfigStore::new(&path);
    store.save_for(17, &[(MAP_ZOOM, 1750)].into()).unwrap();
    let mut app = app();
    app.init_resource::<MapScreenState>()
        .insert_resource(ConfigStoreRes::new(Some(store.clone())));
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = Some(17);
    app.update();
    assert_eq!(app.world().resource::<MapScreenState>().zoom.get(), 1.75);
    app.world_mut()
        .resource_mut::<MapScreenState>()
        .enter_event_view();
    app.update();
    assert_eq!(store.load_for(17).unwrap()[&MAP_ZOOM], 1750);
    app.world_mut()
        .resource_mut::<MapScreenState>()
        .leave_event_view();
    app.insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Map)));
    app.world_mut().resource_mut::<MapScreenState>().zoom = MapZoom::from_thousandths(2011);
    app.update();
    assert_eq!(store.load_for(17).unwrap()[&MAP_ZOOM], 1750);
    app.insert_resource(InputMode::World);
    app.update();
    assert_eq!(store.load_for(17).unwrap()[&MAP_ZOOM], 2011);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = Some(18);
    app.update();
    assert_eq!(
        app.world().resource::<MapScreenState>().zoom.get(),
        MapZoom::DEFAULT
    );
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = Some(17);
    app.update();
    assert_eq!(
        app.world().resource::<MapScreenState>().zoom.thousandths(),
        2011
    );
}

#[test]
fn stored_values_outside_a_field_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-config.json");
    std::fs::write(
        &path,
        r#"{"version":1,"chars":{"5":{"inventory_sort_type":9,"gamma_red":30,"unknown":1}}}"#,
    )
    .unwrap();
    let saved = ConfigStore::new(&path).load_for(5).unwrap();
    assert_eq!(
        saved.into_iter().collect::<Vec<_>>(),
        [(ConfigKey::GAMMA_RED, 30)]
    );
}

#[test]
fn timer_display_off_goes_to_the_status_timer_switch() {
    let mut app = app_on(ConfigPageId::Misc3);
    // Weapon Effect, Style Lock, Area Display, Target Expressions, Party Icon
    // Display, then Timer Display.
    let mut keys = vec![Key::ArrowDown; 5];
    keys.extend([Key::ArrowRight, Key::Enter]);
    press(&mut app, &keys);
    assert_eq!(
        switch_sets(&mut app),
        [OptionSwitchSet {
            switch: Switch::StatusTimers,
            value: false
        }]
    );
}

#[test]
fn the_axis_rows_drive_the_camera_axes() {
    let mut app = app_on(ConfigPageId::MouseCam);
    app.update();
    assert_eq!(
        *app.world().resource::<CameraAxes>(),
        CameraAxes::default(),
        "the initial rows match a fresh character"
    );
    // Third-Person Y Axis: Normal.
    let mut keys = vec![Key::ArrowDown; 3];
    keys.push(Key::Enter);
    press(&mut app, &keys);
    app.update();
    let axes = *app.world().resource::<CameraAxes>();
    assert_eq!(axes.third_person_y, AxisSense::Normal);
    assert_eq!(axes.third_person_x, AxisSense::Inverted);
}

#[test]
fn mouse_control_and_camera_view_drive_their_owners() {
    let mut app = app_on(ConfigPageId::MouseCam);
    app.update();
    app.update();
    assert_eq!(*app.world().resource::<MouseControl>(), MouseControl::Type1);
    assert_eq!(*app.world().resource::<CameraView>(), CameraView::Normal);
    // Mouse Control is the first row; Type 2 is its second option.
    press(&mut app, &[Key::ArrowRight, Key::Enter]);
    app.update();
    assert_eq!(value(&app, MOUSE_CONTROL), 1);
    assert_eq!(*app.world().resource::<MouseControl>(), MouseControl::Type2);
    assert_eq!(*app.world().resource::<CameraView>(), CameraView::Normal);
    // Camera View is two rows down, past Screen Edge Panning; the cursor keeps the second column.
    press(&mut app, &[Key::ArrowDown, Key::ArrowDown, Key::Enter]);
    app.update();
    assert_eq!(value(&app, CAMERA_VIEW), 1);
    assert_eq!(*app.world().resource::<CameraView>(), CameraView::ChaseCam);
}

fn list_app(page: ConfigPageId) -> App {
    let mut app = app();
    let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
    stack.push(MenuKind::ConfigPage(page));
    app.insert_resource(InputMode::Menu(stack));
    app
}

fn value(app: &App, key: ConfigKey) -> u16 {
    app.world().resource::<ConfigFieldValues>().get(key)
}

#[test]
fn a_list_page_cycles_a_row_and_escape_returns_to_the_category_row() {
    let mut app = list_app(ConfigPageId::ChatFilters);
    let say = ConfigKey::new("chat_filter_say");
    press(&mut app, &[Key::Enter]);
    assert_eq!(value(&app, say), 1);
    press(&mut app, &[Key::Enter]);
    assert_eq!(value(&app, say), 2, "Hold");
    press(&mut app, &[Key::Enter]);
    assert_eq!(value(&app, say), 0);
    press(&mut app, &[Key::ArrowDown, Key::ArrowDown, Key::Escape]);
    let mode = app.world().resource::<InputMode>();
    let InputMode::Menu(stack) = mode else {
        panic!("{mode:?}");
    };
    assert_eq!(stack.current().unwrap().kind, MenuKind::ConfigCategories);
    let cursor = app
        .world()
        .resource::<ListPageCursors>()
        .get(ConfigPageId::ChatFilters);
    assert_eq!(cursor.row, 2, "the page keeps its cursor");
}

#[test]
fn list_rows_are_kept_per_character_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-config.json");
    let shaking = ConfigKey::new("effect_screen_shaking");
    let run = |keys: &[Key]| {
        let mut app = list_app(ConfigPageId::Effects);
        app.insert_resource(ConfigStoreRes::new(Some(ConfigStore::new(&path))));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(21);
        app.update();
        press(&mut app, keys);
        app.update();
        value(&app, shaking)
    };
    let mut keys = vec![Key::ArrowDown; 20];
    keys.push(Key::Enter);
    assert_eq!(run(&keys), 1);
    assert_eq!(run(&[]), 1, "the next session restores Screen shaking ON");
    assert!(ConfigStore::new(&path).load_for(22).unwrap().is_empty());
}

#[test]
fn a_stored_chat_filter_hold_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-config.json");
    let party = ConfigKey::new("chat_filter_party");
    let run = |keys: &[Key]| {
        let mut app = list_app(ConfigPageId::ChatFilters);
        app.insert_resource(ConfigStoreRes::new(Some(ConfigStore::new(&path))));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(21);
        app.update();
        press(&mut app, keys);
        app.update();
        value(&app, party)
    };
    assert_eq!(run(&[]), 0, "a fresh character starts at OFF");
    let saved = ConfigStore::new(&path).load_for(21).unwrap();
    assert!(
        !saved.contains_key(&party),
        "an untouched row is not stored"
    );
    assert_eq!(run(&[Key::ArrowDown, Key::ArrowDown, Key::Enter]), 2);
    assert_eq!(run(&[]), 2, "the next session restores Party Hold");
}

#[test]
fn the_inventory_rows_drive_item_auto_sort() {
    let mut app = app_on(ConfigPageId::Gameplay);
    app.update();
    assert_eq!(
        *app.world().resource::<ItemAutoSort>(),
        ItemAutoSort::default(),
        "a fresh character has Sort OFF and Type 1"
    );
    let mut store = app.world_mut().resource_mut::<ConfigStoreRes>();
    store.values.insert(ConfigKey::INVENTORY_SORT, 1);
    store.values.insert(ConfigKey::INVENTORY_SORT_TYPE, 1);
    app.update();
    assert_eq!(
        *app.world().resource::<ItemAutoSort>(),
        ItemAutoSort {
            enabled: true,
            kind: ItemSortType::Two,
        }
    );
}

fn keyboard_app(path: &std::path::Path, saved: Option<kuluu_render::Preset>) -> App {
    use crate::keybinds_store::{KeybindsStateRes, KeybindsStore, PersistedKeybinds};
    let store = KeybindsStore::new(path);
    if let Some(preset) = saved {
        store.save(&PersistedKeybinds::from_preset(preset)).unwrap();
    }
    let persisted = store.load().unwrap().unwrap_or_else(|| {
        crate::keybinds_store::PersistedKeybinds::from_preset(kuluu_render::Preset::FIRST_RUN)
    });
    let mut app = app_on(ConfigPageId::Misc2);
    app.insert_resource(persisted.clone().into_bindings())
        .insert_resource(KeybindsStateRes { store, persisted })
        .add_plugins(crate::view_native::client_configuration::KeybindsPersistencePlugin);
    app.update();
    app
}

#[test]
fn keyboard_size_shows_compact_2_without_a_saved_preset_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keybinds.json");
    let mut app = keyboard_app(&path, None);
    // Down to Keyboard Size, then Right over its options.
    press(
        &mut app,
        &[
            Key::ArrowDown,
            Key::ArrowDown,
            Key::ArrowDown,
            Key::ArrowRight,
        ],
    );
    assert_eq!(value(&app, ConfigKey::KEYBOARD_SIZE), 2, "Compact 2");
    assert!(!path.exists(), "showing the row saves no preset");
}

#[test]
fn keyboard_size_shows_the_saved_preset_over_a_stale_config_entry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keybinds.json");
    let config = dir.path().join("client-config.json");
    std::fs::write(
        &config,
        r#"{"version":1,"chars":{"3":{"keyboard_size":2}}}"#,
    )
    .unwrap();
    let mut app = keyboard_app(&path, Some(kuluu_render::Preset::Compact1));
    app.insert_resource(ConfigStoreRes::new(Some(ConfigStore::new(&config))));
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = Some(3);
    app.update();
    app.update();
    assert_eq!(value(&app, ConfigKey::KEYBOARD_SIZE), 1, "Compact 1");
    let saved = crate::keybinds_store::KeybindsStore::new(&path)
        .load()
        .unwrap()
        .unwrap();
    assert_eq!(saved.preset, kuluu_render::Preset::Compact1);
}

#[test]
fn enter_on_a_keyboard_size_option_applies_and_saves_its_preset() {
    use kuluu_render::{KeyBind, Preset};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keybinds.json");
    let mut app = keyboard_app(&path, None);
    // From the Animation Frame Rate slider the cursor lands on Full while
    // the underline stays on Compact 2.
    press(
        &mut app,
        &[
            Key::ArrowDown,
            Key::ArrowDown,
            Key::ArrowDown,
            Key::ArrowRight,
            Key::Enter,
        ],
    );
    app.update();
    assert_eq!(value(&app, ConfigKey::KEYBOARD_SIZE), 1, "Compact 1");
    let saved = crate::keybinds_store::KeybindsStore::new(&path)
        .load()
        .unwrap()
        .unwrap();
    assert_eq!(saved.preset, Preset::Compact1);
    press(&mut app, &[Key::ArrowRight, Key::Enter]);
    app.update();
    assert_eq!(value(&app, ConfigKey::KEYBOARD_SIZE), 2, "Compact 2");
    assert_eq!(
        app.world().resource::<Bindings>().get(Action::MoveForward),
        Some(KeyBind::new(KeyCode::KeyW))
    );

    // Left twice to Full: each Enter replaces the preset.
    press(&mut app, &[Key::ArrowLeft, Key::ArrowLeft, Key::Enter]);
    app.update();
    assert_eq!(value(&app, ConfigKey::KEYBOARD_SIZE), 0);
    assert_eq!(
        app.world().resource::<Bindings>().get(Action::MoveForward),
        Some(KeyBind::new(KeyCode::Numpad8))
    );
    assert!(
        !app.world()
            .resource::<ConfigStoreRes>()
            .values
            .contains_key(&ConfigKey::KEYBOARD_SIZE),
        "the per-character store never holds the row"
    );
}

#[test]
fn a_custom_preset_shows_as_compact_2() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keybinds.json");
    let app = keyboard_app(&path, Some(kuluu_render::Preset::Custom));
    assert_eq!(value(&app, ConfigKey::KEYBOARD_SIZE), 2);
}

fn palette_layout(app: &App) -> MacroPaletteLayout {
    *app.world().resource::<MacroPaletteLayout>()
}

#[test]
fn a_fresh_character_has_the_full_dynamic_palette() {
    let mut app = app_on(ConfigPageId::Misc2);
    app.update();
    assert_eq!(palette_layout(&app), MacroPaletteLayout::default());
}

#[test]
fn the_palette_rows_publish_the_confirmed_size_and_position() {
    let mut app = app_on(ConfigPageId::Misc2);
    app.update();
    // Keyboard Size is 3 rows down; Key Assignment and Macro Palette Size
    // follow it.
    let mut keys = vec![Key::ArrowDown; 5];
    keys.extend([Key::ArrowRight, Key::Enter]);
    press(&mut app, &keys);
    assert_eq!(value(&app, MACRO_PALETTE_SIZE), 1);
    assert_eq!(palette_layout(&app).size, MacroPaletteSize::Compact);
    assert_eq!(palette_layout(&app).position, MacroPalettePosition::Dynamic);
    // The cursor keeps its option column between choice rows, so Compact's
    // column is already Static on the next row.
    press(&mut app, &[Key::ArrowDown, Key::Enter]);
    assert_eq!(value(&app, MACRO_PALETTE_POSITION), 1);
    assert_eq!(
        palette_layout(&app),
        MacroPaletteLayout {
            size: MacroPaletteSize::Compact,
            position: MacroPalettePosition::Static,
        }
    );
}

#[test]
fn the_palette_choice_is_kept_per_character_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-config.json");
    let run = |id: u32, edit: bool| {
        let mut app = app_on(ConfigPageId::Misc2);
        app.insert_resource(ConfigStoreRes::new(Some(ConfigStore::new(&path))));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(id);
        app.update();
        if edit {
            let mut keys = vec![Key::ArrowDown; 6];
            keys.extend([Key::ArrowRight, Key::Enter]);
            press(&mut app, &keys);
        }
        app.update();
        palette_layout(&app)
    };
    let static_full = MacroPaletteLayout {
        size: MacroPaletteSize::Full,
        position: MacroPalettePosition::Static,
    };
    assert_eq!(run(31, true), static_full);
    assert_eq!(run(31, false), static_full, "the next session restores it");
    assert_eq!(
        run(32, false),
        MacroPaletteLayout::default(),
        "another character starts from the defaults"
    );
}

fn edit_window(app: &mut App, key: ConfigKey, value: u16) {
    app.world_mut()
        .resource_mut::<Messages<ConfigFieldEdited>>()
        .write(ConfigFieldEdited { key, value });
    app.update();
}

fn window_pattern(app: &App) -> WindowPattern {
    *app.world().resource::<WindowPattern>()
}

#[test]
fn a_fresh_character_has_window_type_one_with_the_effect_on() {
    let mut app = app_on(ConfigPageId::Gameplay);
    app.update();
    assert_eq!(window_pattern(&app), WindowPattern::default());
}

#[test]
fn window_type_and_effect_edits_publish_the_pattern() {
    let mut app = app_on(ConfigPageId::Gameplay);
    app.update();
    edit_window(&mut app, WINDOW_TYPE, 6);
    assert_eq!(window_pattern(&app).kind, WindowType::Parchment);
    assert!(window_pattern(&app).effect);
    edit_window(&mut app, WINDOW_EFFECT, 0);
    assert!(!window_pattern(&app).effect);
    edit_window(&mut app, WINDOW_TYPE, 0);
    assert_eq!(window_pattern(&app).kind, WindowType::BlueStripes);
}

#[test]
fn the_window_pattern_is_kept_per_character_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-config.json");
    let run = |id: u32, edit: bool| {
        let mut app = app_on(ConfigPageId::Gameplay);
        app.insert_resource(ConfigStoreRes::new(Some(ConfigStore::new(&path))));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(id);
        app.update();
        if edit {
            edit_window(&mut app, WINDOW_TYPE, 3);
            edit_window(&mut app, WINDOW_EFFECT, 0);
        }
        app.update();
        window_pattern(&app)
    };
    let chosen = WindowPattern {
        kind: WindowType::GreenGrey,
        effect: false,
    };
    assert_eq!(run(41, true), chosen);
    assert_eq!(run(41, false), chosen, "the next session restores it");
    assert_eq!(run(42, false), WindowPattern::default());
}

fn icon_style(app: &App) -> IconPresentationStyle {
    *app.world().resource::<IconPresentationStyle>()
}

#[test]
fn a_fresh_character_uses_icon_type_two() {
    let mut app = app_on(ConfigPageId::Misc);
    app.update();
    assert_eq!(icon_style(&app), IconPresentationStyle::TypeTwo);
}

#[test]
fn icon_type_edits_publish_the_icon_presentation_style() {
    let mut app = app_on(ConfigPageId::Misc);
    app.update();
    edit_window(&mut app, ICON_TYPE, 0);
    assert_eq!(icon_style(&app), IconPresentationStyle::TypeOne);
    edit_window(&mut app, ICON_TYPE, 1);
    assert_eq!(icon_style(&app), IconPresentationStyle::TypeTwo);
}

#[test]
fn the_icon_type_is_kept_per_character_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-config.json");
    let run = |id: u32, edit: bool| {
        let mut app = app_on(ConfigPageId::Misc);
        app.insert_resource(ConfigStoreRes::new(Some(ConfigStore::new(&path))));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(id);
        app.update();
        if edit {
            edit_window(&mut app, ICON_TYPE, 0);
        }
        app.update();
        icon_style(&app)
    };
    assert_eq!(run(51, true), IconPresentationStyle::TypeOne);
    assert_eq!(run(51, false), IconPresentationStyle::TypeOne);
    assert_eq!(run(52, false), IconPresentationStyle::TypeTwo);
}

fn server_app(page: ConfigPageId) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
    let mut app = app_on(page);
    if page == ConfigPageId::ChatFilters {
        let scene = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
        scene.self_char_id = Some(11);
        scene.chat_filter_words = Some([0, 0x19_0000]);
        app.update();
    }
    let (tx, rx) = tokio::sync::mpsc::channel(16);
    app.insert_resource(crate::view_native::input::CommandTx(tx));
    crate::view_native::style_lock::add_style_lock_state(&mut app);
    app.insert_resource(Time::<Real>::default());
    (app, rx)
}

fn drain(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

fn anonymous(change: FlagChange) -> AgentCommand {
    AgentCommand::SetConfigFlag {
        flag: ConfigFlag::Anonymous,
        change,
    }
}

fn leave_page(app: &mut App) {
    app.world_mut().insert_resource(InputMode::World);
    app.update();
}

#[test]
fn character_information_sends_one_request_when_the_page_closes() {
    let (mut app, mut rx) = server_app(ConfigPageId::Misc);
    press(&mut app, &[Key::ArrowDown, Key::ArrowRight, Key::Enter]);
    assert!(drain(&mut rx).is_empty(), "Enter sends nothing");
    app.update();
    assert!(drain(&mut rx).is_empty(), "the page is still open");
    leave_page(&mut app);
    assert_eq!(drain(&mut rx), [anonymous(FlagChange::Raise)]);
    leave_page(&mut app);
    assert!(drain(&mut rx).is_empty(), "one request per visit");
}

#[test]
fn reconfirming_character_information_still_sends_on_exit() {
    let (mut app, mut rx) = server_app(ConfigPageId::Misc);
    press(&mut app, &[Key::ArrowDown, Key::Enter]);
    leave_page(&mut app);
    assert_eq!(drain(&mut rx), [anonymous(FlagChange::Lower)]);
}

#[test]
fn a_visit_without_a_character_information_confirm_sends_nothing() {
    let (mut app, mut rx) = server_app(ConfigPageId::Misc);
    press(&mut app, &[Key::ArrowDown, Key::ArrowRight]);
    leave_page(&mut app);
    assert!(drain(&mut rx).is_empty());
}

#[test]
fn say_filter_is_sent_when_the_chat_filters_page_closes() {
    let (mut app, mut rx) = server_app(ConfigPageId::ChatFilters);
    press(&mut app, &[Key::Enter]);
    assert!(drain(&mut rx).is_empty(), "the page is still open");
    leave_page(&mut app);
    assert_eq!(
        drain(&mut rx),
        [AgentCommand::SetChatFilters {
            low: 1,
            high: 0x19_0000,
            system: 0
        }]
    );
    let (mut app, mut rx) = server_app(ConfigPageId::ChatFilters);
    press(&mut app, &[Key::Enter, Key::Enter]);
    leave_page(&mut app);
    assert_eq!(
        drain(&mut rx),
        [AgentCommand::SetChatFilters {
            low: 0,
            high: 0x19_0000,
            system: 0
        }],
        "Hold clears the Say bit"
    );
    let (mut app, mut rx) = server_app(ConfigPageId::ChatFilters);
    press(&mut app, &[Key::ArrowDown, Key::Enter]);
    leave_page(&mut app);
    assert!(drain(&mut rx).is_empty(), "another row sends nothing");
}

#[test]
fn battle_filter_restore_and_edit_keep_unassigned_bits() {
    let (mut app, mut rx) = server_app(ConfigPageId::ChatFilters);
    let scene = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
    scene.self_char_id = Some(11);
    scene.chat_filter_words = Some([0x8000_0110, 0x8000_0001]);
    app.update();
    let row = |index: usize| ConfigPageId::ChatFilters.list().unwrap().rows[index].key;
    assert_eq!(value(&app, row(11)), 1);
    assert_eq!(value(&app, row(15)), 1);
    assert_eq!(value(&app, row(39)), 1);
    assert_eq!(value(&app, row(10)), 0);
    press(&mut app, &[Key::Enter]);
    leave_page(&mut app);
    assert_eq!(
        drain(&mut rx),
        [AgentCommand::SetChatFilters {
            low: 0x8000_0111,
            high: 0x8000_0001,
            system: 0,
        }]
    );
}

#[test]
fn the_chat_filter_policy_follows_received_and_sent_words_and_clears_with_them() {
    use kuluu_render::chat_filter::ChatFilterPolicy;
    let (mut app, mut rx) = server_app(ConfigPageId::ChatFilters);
    let scene = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
    scene.self_char_id = Some(11);
    scene.chat_filter_words = Some([0x10, 0]);
    app.update();
    let words = |app: &App| app.world().resource::<ChatFilterPolicy>().words;
    assert_eq!(words(&app), Some([0x10, 0]));
    press(&mut app, &[Key::Enter]);
    leave_page(&mut app);
    let sent = drain(&mut rx);
    let [AgentCommand::SetChatFilters { low, high, .. }] = sent[..] else {
        panic!("expected one send, got {sent:?}");
    };
    assert_eq!(
        words(&app),
        Some([low, high]),
        "the sent words govern at once"
    );
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .chat_filter_words = None;
    app.update();
    assert_eq!(words(&app), None, "character replacement clears the policy");
}

#[test]
fn filter_edit_waits_for_server_words_and_survives_their_arrival() {
    let (mut app, mut rx) = server_app(ConfigPageId::ChatFilters);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .chat_filter_words = None;
    press(&mut app, &[Key::Enter]);
    leave_page(&mut app);
    assert!(drain(&mut rx).is_empty());
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .chat_filter_words = Some([1 << 9, 1 << 31]);
    app.update();
    assert_eq!(
        drain(&mut rx),
        [AgentCommand::SetChatFilters {
            low: (1 << 9) | 1,
            high: 1 << 31,
            system: 0
        }]
    );
}

/// One slash filter switch from the received words, as the reference
/// trial of kuluu-next-1yjl.20.1 ran it: the sent words and the line.
fn slash_filter(
    app: &mut App,
    rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>,
    switch: Switch,
    words: [u32; 2],
) -> Vec<AgentCommand> {
    use crate::view_native::client_options::{OptionCommand, OptionCommandIssued, OptionRequest};
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .chat_filter_words = Some(words);
    app.update();
    app.world_mut()
        .write_message(OptionCommandIssued(OptionRequest {
            command: OptionCommand::Switch(switch),
            word: None,
            line: "/filtersw".into(),
        }));
    app.update();
    app.update();
    drain(rx)
}

#[test]
fn slash_filter_switches_send_only_their_bit_at_once() {
    let (mut app, mut rx) = server_app(ConfigPageId::ChatFilters);
    app.add_plugins(crate::view_native::client_options::OptionCommandsPlugin);
    leave_page(&mut app);
    drain(&mut rx);
    let sent = |high| {
        [AgentCommand::SetChatFilters {
            low: 2,
            high,
            system: 0,
        }]
    };
    assert_eq!(
        slash_filter(&mut app, &mut rx, Switch::YellFilter, [2, 0x18_0000]),
        sent(0x19_0000)
    );
    assert_eq!(
        slash_filter(&mut app, &mut rx, Switch::YellFilter, [2, 0x19_0000]),
        sent(0x18_0000)
    );
    assert_eq!(
        slash_filter(&mut app, &mut rx, Switch::AssistJFilter, [2, 0x10_0000]),
        sent(0x18_0000)
    );
    assert_eq!(
        slash_filter(&mut app, &mut rx, Switch::AssistEFilter, [2, 0x08_0000]),
        sent(0x18_0000)
    );
    let options = app.world().resource::<ClientOptions>();
    assert!(
        options.get(Switch::AssistEFilter),
        "the switch follows the sent state"
    );
}

#[test]
fn a_slash_filter_switch_without_the_sender_still_sets_and_reports() {
    let mut app = App::new();
    app.add_plugins(crate::view_native::client_options::OptionCommandsPlugin)
        .init_resource::<SceneState>();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .chat_filter_words = Some([2, 0x18_0000]);
    app.update();
    assert!(!app
        .world()
        .resource::<ClientOptions>()
        .get(Switch::YellFilter));
    app.world_mut()
        .write_message(crate::view_native::client_options::OptionCommandIssued(
            crate::view_native::client_options::OptionRequest {
                command: crate::view_native::client_options::OptionCommand::Switch(
                    Switch::YellFilter,
                ),
                word: None,
                line: "/yellsw".into(),
            },
        ));
    app.update();
    assert!(app
        .world()
        .resource::<ClientOptions>()
        .get(Switch::YellFilter));
}

fn style_modes(commands: Vec<AgentCommand>) -> Vec<StyleLockMode> {
    commands
        .into_iter()
        .filter_map(|cmd| match cmd {
            AgentCommand::StyleLock { mode } => Some(mode),
            _ => None,
        })
        .collect()
}

#[test]
fn style_lock_sends_its_mode_on_enter_and_repeats_wait() {
    let (mut app, mut rx) = server_app(ConfigPageId::Misc3);
    press(&mut app, &[Key::ArrowDown, Key::ArrowRight, Key::Enter]);
    assert_eq!(style_modes(drain(&mut rx)), [StyleLockMode::On]);
    assert_eq!(value(&app, server_fields::STYLE_LOCK), 1);
    press(&mut app, &[Key::Enter]);
    assert!(style_modes(drain(&mut rx)).is_empty(), "inside the wait");
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .advance_by(Duration::from_secs(12));
    press(&mut app, &[Key::ArrowLeft, Key::Enter]);
    assert_eq!(style_modes(drain(&mut rx)), [StyleLockMode::Off]);
    assert_eq!(value(&app, server_fields::STYLE_LOCK), 0);
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .advance_by(Duration::from_secs(12));
    press(&mut app, &[Key::Enter]);
    assert_eq!(
        style_modes(drain(&mut rx)),
        [StyleLockMode::Off],
        "an unchanged confirm after the wait sends again"
    );
}

/// The reference refused the other option inside the wait without a request
/// or a line. The underline stayed on the lock it held
/// (docs/config-style-lock-character-information-pairing-20261123.json).
#[test]
fn a_refused_change_keeps_the_held_lock_underlined() {
    let (mut app, mut rx) = server_app(ConfigPageId::Misc3);
    press(&mut app, &[Key::ArrowDown, Key::ArrowRight, Key::Enter]);
    assert_eq!(style_modes(drain(&mut rx)), [StyleLockMode::On]);
    press(&mut app, &[Key::ArrowLeft, Key::Enter]);
    app.update();
    assert!(style_modes(drain(&mut rx)).is_empty(), "inside the wait");
    assert_eq!(value(&app, server_fields::STYLE_LOCK), 1);
}

#[test]
fn the_page_shows_the_lock_a_slash_command_set() {
    let (mut app, _rx) = server_app(ConfigPageId::Misc3);
    app.world_mut()
        .resource_mut::<StyleLockState>()
        .note_sent(StyleLockMode::On);
    app.update();
    assert_eq!(value(&app, server_fields::STYLE_LOCK), 1);
}

#[test]
fn effect_relation_rows_publish_to_the_effect_filter() {
    use kuluu_render::effect_filter::EffectParty;
    let rows = ConfigPageId::Effects.list().unwrap().rows;
    let mut app = App::new();
    app.init_resource::<EffectFilter>()
        .insert_resource(ConfigStoreRes::new(None))
        .add_systems(Update, apply_effect_filter);
    app.update();
    let removes = |app: &App, source, target| {
        app.world()
            .resource::<EffectFilter>()
            .removes(source, target)
    };
    assert!(!removes(&app, EffectParty::Monster, EffectParty::You));
    // Row 6 of the page is Monster -> you; the All row and Screen shaking do
    // not publish.
    let mut store = app.world_mut().resource_mut::<ConfigStoreRes>();
    store.values.insert(rows[5].key, 1);
    store.values.insert(rows[0].key, 1);
    store.values.insert(rows[17].key, 1);
    app.update();
    for source in EffectParty::ALL {
        for target in EffectParty::ALL {
            assert_eq!(
                removes(&app, source, target),
                (source, target) == (EffectParty::Monster, EffectParty::You)
            );
        }
    }
}

/// Sends a printable key, as a letter or symbol key arrives.
fn type_key(app: &mut App, code: KeyCode, text: &str) {
    app.world_mut()
        .resource_mut::<Messages<KeyboardInput>>()
        .write(KeyboardInput {
            key_code: code,
            logical_key: Key::Character(text.into()),
            state: ButtonState::Pressed,
            text: Some(text.into()),
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    app.update();
}

fn key_view(app: &App) -> kuluu_render::hud::config_page::KeyAssignView {
    *app.world()
        .resource::<kuluu_render::hud::config_page::KeyAssignView>()
}

fn saved_assignments(path: &std::path::Path) -> kuluu_render::KeyAssignments {
    crate::keybinds_store::KeybindsStore::new(path)
        .load()
        .unwrap()
        .unwrap_or_default()
        .assignments
}

const TO_KEY_ASSIGNMENT: [Key; 4] = [
    Key::ArrowDown,
    Key::ArrowDown,
    Key::ArrowDown,
    Key::ArrowDown,
];

#[test]
fn movement_opens_its_window_assigns_a_key_and_escape_returns_to_the_button() {
    use kuluu_render::AssignList;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keybinds.json");
    let mut app = keyboard_app(&path, Some(kuluu_render::Preset::Compact2));
    press(&mut app, &TO_KEY_ASSIGNMENT);
    press(&mut app, &[Key::Enter]);
    assert_eq!(key_view(&app).list(), Some(AssignList::Movement));
    // Move Camera Up is the ninth row and starts unbound.
    press(&mut app, &[const { Key::ArrowDown }; 8]);
    type_key(&mut app, KeyCode::KeyP, "p");
    let row = &AssignList::Movement.all_rows()[8];
    assert_eq!(
        saved_assignments(&path).key(AssignList::Movement, row),
        Some(KeyCode::KeyP)
    );
    assert_eq!(
        app.world()
            .resource::<ConfigPageCursors>()
            .get(ConfigPageId::Misc2)
            .field,
        4,
        "keys in the window leave the page cursor alone"
    );
    type_key(&mut app, KeyCode::KeyP, "p");
    assert!(
        saved_assignments(&path).is_default(),
        "P again clears the row"
    );
    press(&mut app, &[Key::Escape]);
    assert!(!key_view(&app).is_open());
    let cursor = app
        .world()
        .resource::<ConfigPageCursors>()
        .get(ConfigPageId::Misc2);
    assert_eq!((cursor.field, cursor.option), (4, 0), "back on Movement");
    assert!(
        open_page(app.world().resource::<InputMode>()).is_some(),
        "Escape closes only the window"
    );
}

#[test]
fn default_asks_first_and_yes_resets_both_tables() {
    use kuluu_render::AssignList;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keybinds.json");
    let mut app = keyboard_app(&path, Some(kuluu_render::Preset::Compact1));
    press(&mut app, &TO_KEY_ASSIGNMENT);
    press(&mut app, &[Key::ArrowRight, Key::Enter]);
    assert_eq!(key_view(&app).list(), Some(AssignList::Commands));
    press(&mut app, &[const { Key::ArrowDown }; 15]);
    type_key(&mut app, KeyCode::KeyG, "g");
    assert!(!saved_assignments(&path).is_default());
    press(&mut app, &[Key::Escape, Key::ArrowRight, Key::Enter]);
    assert!(key_view(&app).is_open());
    press(&mut app, &[Key::Enter]);
    assert!(!key_view(&app).is_open());
    assert!(
        !saved_assignments(&path).is_default(),
        "No keeps the tables"
    );
    press(&mut app, &[Key::Enter, Key::ArrowLeft, Key::Enter]);
    assert!(saved_assignments(&path).is_default());
    assert_eq!(
        crate::keybinds_store::KeybindsStore::new(&path)
            .load()
            .unwrap()
            .unwrap()
            .preset,
        kuluu_render::Preset::Compact1,
        "Default keeps the keyboard size"
    );
}

#[test]
fn the_enter_that_opens_a_list_page_does_not_toggle_its_first_row() {
    let mut app = app_on(ConfigPageId::ChatFilters);
    let page = app.world().resource::<InputMode>().clone();
    app.world_mut().insert_resource(InputMode::World);
    app.update();
    // One frame: the Enter and the page opening it.
    send(&mut app, &Key::Enter, false);
    app.world_mut().insert_resource(page);
    app.update();
    assert_eq!(value(&app, ConfigKey::new("chat_filter_say")), 0);
    press(&mut app, &[Key::Enter]);
    app.update();
    assert_eq!(value(&app, ConfigKey::new("chat_filter_say")), 1, "ON");
}

#[test]
fn the_gamma_rows_drive_the_scene_gamma() {
    let mut app = app();
    app.update();
    assert_eq!(
        *app.world().resource::<SceneGamma>(),
        SceneGamma::default(),
        "a fresh character has a neutral gamma"
    );
    // Down three times to Gamma R, grab, five steps down.
    press(
        &mut app,
        &[
            Key::ArrowDown,
            Key::ArrowDown,
            Key::ArrowDown,
            Key::Enter,
            Key::ArrowLeft,
            Key::ArrowLeft,
            Key::ArrowLeft,
            Key::ArrowLeft,
            Key::ArrowLeft,
            Key::Escape,
        ],
    );
    app.update();
    let gamma = *app.world().resource::<SceneGamma>();
    assert_eq!(
        gamma,
        SceneGamma {
            red: 45,
            green: 50,
            blue: 50
        }
    );
    assert_eq!(
        gamma.gains()[0],
        kuluu_render::scene_gamma::channel_gain(45)
    );
    assert_eq!(gamma.gains()[1], 1.0);
    // Down to Gamma G, grab, ten steps up.
    let mut keys = vec![Key::ArrowDown, Key::Enter];
    keys.extend(std::iter::repeat_n(Key::ArrowRight, 10));
    keys.push(Key::Escape);
    press(&mut app, &keys);
    app.update();
    assert_eq!(
        *app.world().resource::<SceneGamma>(),
        SceneGamma {
            red: 45,
            green: 60,
            blue: 50
        }
    );
}

#[test]
fn the_gamma_is_kept_per_character_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-config.json");
    let store = ConfigStore::new(&path);
    store
        .save_for(
            17,
            &[(ConfigKey::GAMMA_RED, 0), (ConfigKey::GAMMA_BLUE, 100)].into(),
        )
        .unwrap();
    let mut app = app();
    app.insert_resource(ConfigStoreRes::new(Some(store)));
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = Some(17);
    app.update();
    assert_eq!(
        *app.world().resource::<SceneGamma>(),
        SceneGamma {
            red: 0,
            green: 50,
            blue: 100
        }
    );
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = Some(18);
    app.update();
    assert_eq!(*app.world().resource::<SceneGamma>(), SceneGamma::default());
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = Some(17);
    app.update();
    assert_eq!(
        *app.world().resource::<SceneGamma>(),
        SceneGamma {
            red: 0,
            green: 50,
            blue: 100
        }
    );
}

const ISOLATION_CHAR: u32 = 7;

/// The Config app with every setting file Config can reach kept below `dir`, each written by the
/// store that owns it.
fn persisted_app(dir: &std::path::Path) -> App {
    use crate::audio_store::{AudioStateRes, AudioStore};
    use crate::graphics_store::{GraphicsStateRes, GraphicsStore};
    use crate::option_store::{sync_client_options, OptionStore, OptionStoreRes};
    use crate::view_native::client_configuration::{
        AudioPersistencePlugin, GraphicsPersistencePlugin,
    };
    use crate::view_native::client_options::{OptionCommandSet, OptionCommandsPlugin};

    std::fs::write(
        dir.join("client-config.json"),
        r#"{"version":1,"chars":{}}"#,
    )
    .unwrap();
    let lists = dir.join("ffxiuser");
    std::fs::create_dir(&lists).unwrap();
    std::fs::write(lists.join("prohibited.txt"), "a").unwrap();
    std::fs::write(lists.join("allowed.txt"), "b").unwrap();

    let mut app = keyboard_app(&dir.join("keybinds.json"), None);
    app.insert_resource(ConfigStoreRes::new(Some(ConfigStore::new(
        dir.join("client-config.json"),
    ))))
    .insert_resource(AudioStateRes {
        store: AudioStore::new(dir.join("audio.json")),
    })
    .insert_resource(GraphicsStateRes {
        store: GraphicsStore::new(dir.join("graphics.json")),
        preserved_chat_layout: None,
        stored_camera: Default::default(),
    })
    .init_resource::<kuluu_render::GraphicsSettings>()
    .init_resource::<kuluu_render::InputFeedbackSettings>()
    .init_resource::<HudSettings>()
    .insert_resource(OptionStoreRes::new(Some(OptionStore::new(
        dir.join("client-options.json"),
    ))))
    .insert_resource(Time::<Real>::default())
    .add_plugins((
        AudioPersistencePlugin,
        GraphicsPersistencePlugin,
        OptionCommandsPlugin,
        term_filter::TermFilterPlugin::at_path(lists.join("prohibited.txt")),
    ))
    .add_systems(Update, sync_client_options.after(OptionCommandSet))
    .add_plugins(crate::deferred_write::StorePersistencePlugin::<
        OptionStoreRes,
    >::default());
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = Some(ISOLATION_CHAR);
    app.update();
    // The options file is written only on a change: move the timestamp and put it back.
    for value in [0, 2] {
        edit_window(&mut app, CHAT_TIMESTAMP, value);
        app.update();
    }
    app
}

/// Every persisted value, as "file/key/..." to its JSON text.
fn persisted(dir: &std::path::Path) -> BTreeMap<String, String> {
    fn flatten(path: String, value: &serde_json::Value, out: &mut BTreeMap<String, String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (name, value) in map {
                    flatten(format!("{path}/{name}"), value, out);
                }
            }
            value => {
                out.insert(path, value.to_string());
            }
        }
    }
    let mut out = BTreeMap::new();
    for file in [
        "client-config.json",
        "client-options.json",
        "audio.json",
        "graphics.json",
        "keybinds.json",
    ] {
        let Ok(bytes) = std::fs::read(dir.join(file)) else {
            continue;
        };
        let value = serde_json::from_slice(&bytes).unwrap();
        flatten(file.to_owned(), &value, &mut out);
    }
    out
}

/// The one persisted value an edit of `key` may change. Keyboard Size selects a whole key
/// preset, so it owns every value in the keybind file.
fn owned_setting(key: ConfigKey) -> String {
    let option = |name: &str| format!("client-options.json/chars/{ISOLATION_CHAR}/{name}");
    match key {
        MULTI_WINDOW => "graphics.json/chat_layout".into(),
        ConfigKey::KEYBOARD_SIZE => "keybinds.json/".into(),
        CHAT_TIMESTAMP => option("timestamp"),
        ConfigKey::AUTO_TARGET => option("switches/auto_target"),
        AREA_DISPLAY => option("switches/area_effect"),
        TARGET_EXPRESSIONS => option("switches/target_effects"),
        PARTY_ICON_DISPLAY => option("switches/party_status_icons"),
        TIMER_DISPLAY => option("switches/status_timers"),
        FURNITURE_CAMERA_COLLISION => option("switches/furnishing_camera_collision"),
        key => format!("client-config.json/chars/{ISOLATION_CHAR}/{}", key.name()),
    }
}

#[test]
fn an_edit_of_each_field_changes_no_other_persisted_setting() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = persisted_app(dir.path());
    let mut failures = Vec::new();
    let mut without_value = Vec::new();
    for key in ConfigKey::all() {
        let current = value(&app, key);
        let Some(next) = (0..=1000).find(|v| *v != current && key.admit(*v) == Some(*v)) else {
            without_value.push(key);
            continue;
        };
        let before = persisted(dir.path());
        edit_window(&mut app, key, next);
        app.update();
        let after = persisted(dir.path());
        let changed: Vec<&String> = before
            .keys()
            .chain(after.keys().filter(|path| !before.contains_key(*path)))
            .filter(|path| before.get(*path) != after.get(*path))
            .collect();
        let owned = owned_setting(key);
        let within = |path: &&String| match owned.strip_suffix('/') {
            Some(_) => path.starts_with(&owned),
            None => **path == owned,
        };
        if changed.is_empty() || !changed.iter().all(within) {
            failures.push(format!(
                "{} -> {next}: owns {owned}, changed {changed:?}",
                key.name()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // The Key Assignment row holds buttons, which open a window and edit nothing.
    assert_eq!(without_value, [KEY_ASSIGNMENT]);
}

#[test]
fn only_the_persistence_member_writes_the_config_values() {
    for persists in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("client-config.json");
        let mut scene = SceneState::default();
        scene.snapshot.self_char_id = Some(7);
        let inherited = [(crate::config_store::MAP_ZOOM, 1750)].into();
        let mut app = App::new();
        app.insert_resource(scene)
            .insert_resource(
                ConfigStoreRes::new(Some(ConfigStore::new(&path))).inheriting(inherited),
            )
            .add_systems(Update, sync_config_store);
        if persists {
            app.add_plugins(crate::deferred_write::StorePersistencePlugin::<
                ConfigStoreRes,
            >::default());
        }
        // The load frame records nothing; the next frame records the inherited value.
        app.update();
        app.update();
        assert_eq!(path.exists(), persists);
    }
}
