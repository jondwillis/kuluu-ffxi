use super::presenter::{rgb, LogChipText};
use super::*;
use crate::input_mode::MenuStack;

fn press(
    cursors: &mut ConfigListCursors,
    list: ConfigListId,
    values: &ConfigFieldValues,
    keys: &[PageKey],
) -> Vec<ListOutcome> {
    keys.iter()
        .map(|key| cursors.press(list, values, *key))
        .collect()
}

#[test]
fn categories_open_their_submenus_and_rows_open_pages_lists_or_nothing() {
    let submenu = |id| Some(MenuKind::ConfigSubmenu(id));
    assert_eq!(
        row_opens(MenuKind::ConfigCategories, "Windows"),
        submenu(ConfigSubmenuId::Windows)
    );
    assert_eq!(
        row_opens(MenuKind::ConfigCategories, "Log"),
        submenu(ConfigSubmenuId::Log)
    );
    assert_eq!(
        row_opens(MenuKind::ConfigCategories, "Font Colors"),
        submenu(ConfigSubmenuId::FontColors)
    );
    assert_eq!(row_opens(MenuKind::ConfigCategories, "Gameplay"), None);
    assert_eq!(
        ConfigPageId::for_category("Windows"),
        None,
        "the submenu comes first"
    );
    assert_eq!(
        row_opens(
            MenuKind::ConfigSubmenu(ConfigSubmenuId::Windows),
            "Window 2"
        ),
        Some(MenuKind::ConfigPage(ConfigPageId::WindowsTwo))
    );
    assert_eq!(
        row_opens(MenuKind::ConfigSubmenu(ConfigSubmenuId::Log), "Window 1"),
        submenu(ConfigSubmenuId::LogWindow(LogWindow::One))
    );
    assert_eq!(
        row_opens(
            MenuKind::ConfigSubmenu(ConfigSubmenuId::LogWindow(LogWindow::Two)),
            "Chat"
        ),
        Some(MenuKind::ConfigList(ConfigListId::LogChat(LogWindow::Two)))
    );
    assert_eq!(
        row_opens(MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors), "Chat"),
        Some(MenuKind::ConfigList(ConfigListId::FontColorsChat))
    );
    assert_eq!(
        row_opens(
            MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors),
            "Default"
        ),
        None
    );
    for id in [
        ConfigSubmenuId::Windows,
        ConfigSubmenuId::Log,
        ConfigSubmenuId::LogWindow(LogWindow::One),
        ConfigSubmenuId::LogWindow(LogWindow::Two),
        ConfigSubmenuId::FontColors,
    ] {
        let labels: Vec<_> = id.rows().iter().map(|row| row.label).collect();
        assert_eq!(labels, id.labels(), "{id:?}");
    }
    assert_eq!(
        ConfigSubmenuId::LogWindow(LogWindow::One).title(),
        "Log Settings"
    );
}

#[test]
fn the_windows_pages_list_the_reference_fields() {
    let labels = |page: ConfigPageId| -> Vec<_> { page.page().fields().map(|f| f.label).collect() };
    assert_eq!(
        labels(ConfigPageId::WindowsShared),
        ["Multi-window", "Timestamp", "Window Type", "Window Effect"]
    );
    let window = [
        "Reactive window sizing",
        "Maximum lines displayed",
        "Minimum lines displayed",
        "Window Width",
        "Resize Time",
    ];
    assert_eq!(labels(ConfigPageId::WindowsOne), window);
    assert_eq!(labels(ConfigPageId::WindowsTwo), window);
    assert_eq!(
        ConfigPageId::WindowsOne.page().title,
        "Window Settings (Window 1)"
    );
    assert_eq!(CHAT_TIMESTAMP.initial(), 2, "Timestamp opens on OFF");
    assert_eq!(ConfigKey::new("log1_max_lines").initial(), 10);
    assert_ne!(
        ConfigKey::new("log1_max_lines"),
        ConfigKey::new("log2_max_lines")
    );
}

#[test]
fn the_log_lists_start_off_in_window_one_and_on_in_window_two() {
    assert_eq!(CHAT_ROWS.len(), 13);
    let values = ConfigFieldValues::default();
    for row in CHAT_ROWS {
        assert_eq!(values.get(row.log[0]), 0);
        assert_eq!(values.get(row.log[1]), 1);
        assert!(ConfigKey::from_name(row.color[2].name()).is_some());
    }
    assert_eq!(ConfigKey::new("font_color_yell_r").admit(300), Some(255));
}

#[test]
fn left_and_right_switch_the_log_window_and_keep_the_row() {
    let values = ConfigFieldValues::default();
    let mut cursors = ConfigListCursors::default();
    let list = ConfigListId::LogChat(LogWindow::One);
    press(&mut cursors, list, &values, &[PageKey::Down; 20]);
    assert_eq!(cursors.log_row, 12, "Down stops at Yell");
    assert_eq!(
        cursors.press(list, &values, PageKey::Right),
        ListOutcome::Replace(MenuKind::ConfigList(ConfigListId::LogChat(LogWindow::Two)))
    );
    assert_eq!(
        cursors.press(
            ConfigListId::LogChat(LogWindow::Two),
            &values,
            PageKey::Left
        ),
        ListOutcome::Replace(MenuKind::ConfigList(ConfigListId::LogChat(LogWindow::One)))
    );
    assert_eq!(cursors.log_row, 12);
    assert_eq!(
        cursors.press(list, &values, PageKey::Confirm),
        ListOutcome::Edits(vec![ConfigFieldEdited {
            key: ConfigKey::new("log_window1_yell"),
            value: 1
        }])
    );
    assert_eq!(
        cursors.press(list, &values, PageKey::Cancel),
        ListOutcome::Close
    );
    assert_eq!(cursors.help(list), HelpEntry(907));
}

#[test]
fn the_rgb_editor_applies_on_ok_and_restores_on_cancel() {
    let values = ConfigFieldValues::default();
    let list = ConfigListId::FontColorsChat;
    let mut cursors = ConfigListCursors::default();
    press(&mut cursors, list, &values, &[PageKey::Down; 12]);
    assert_eq!(
        (cursors.colors.row, cursors.colors.top),
        (12, 3),
        "Yell scrolls in"
    );
    cursors.press(list, &values, PageKey::Confirm);
    let editor = cursors.colors.editor.expect("Enter opens the editor");
    assert_eq!(editor.working, [255, 128, 128]);
    assert_eq!(cursors.help(list), HelpEntry(489));
    // Down cycles R, G, B, R.
    press(&mut cursors, list, &values, &[PageKey::Down; 3]);
    assert_eq!(
        cursors.colors.editor.unwrap().focus,
        EditorFocus::Channel(0)
    );
    // Down to G, grab, three steps down, release.
    press(
        &mut cursors,
        list,
        &values,
        &[
            PageKey::Down,
            PageKey::Confirm,
            PageKey::Left,
            PageKey::Left,
            PageKey::Left,
            PageKey::Cancel,
        ],
    );
    let editor = cursors
        .colors
        .editor
        .expect("Escape releases the grab only");
    assert_eq!(editor.working, [255, 125, 128]);
    assert_eq!(
        cursors.colors.sample_rgb(&values),
        [255, 125, 128],
        "the sample previews"
    );
    // Right to OK, Right to Cancel, Enter: nothing changes.
    let outcomes = press(
        &mut cursors,
        list,
        &values,
        &[PageKey::Right, PageKey::Right, PageKey::Confirm],
    );
    assert_eq!(outcomes.last(), Some(&ListOutcome::Stay));
    assert_eq!(cursors.colors.editor, None);
    assert_eq!(
        cursors.colors.sample_rgb(&values),
        [255, 128, 128],
        "Cancel restores"
    );
    // Again, and OK applies the changed channel only.
    let outcomes = press(
        &mut cursors,
        list,
        &values,
        &[
            PageKey::Confirm,
            PageKey::Down,
            PageKey::Confirm,
            PageKey::Right,
            PageKey::Confirm,
            PageKey::Right,
            PageKey::Confirm,
        ],
    );
    assert_eq!(
        outcomes.last(),
        Some(&ListOutcome::Edits(vec![ConfigFieldEdited {
            key: ConfigKey::new("font_color_yell_g"),
            value: 129
        }]))
    );
    assert_eq!(cursors.colors.editor, None);
    assert_eq!(
        cursors.press(list, &values, PageKey::Cancel),
        ListOutcome::Close
    );
}

#[test]
fn mapped_rows_start_from_the_chat_log_colours() {
    for row in CHAT_ROWS {
        let Some(channel) = row.channel else {
            continue;
        };
        let want = crate::hud::chat_panel::channel_color(channel).to_srgba();
        let got = rgb(row.initial_rgb.map(u16::from)).to_srgba();
        for (a, b) in [
            (want.red, got.red),
            (want.green, got.green),
            (want.blue, got.blue),
        ] {
            assert!(
                (a - b).abs() <= 0.5 / 255.0 + 1e-6,
                "{}: {want:?} vs {got:?}",
                row.label
            );
        }
    }
}

fn app(list: ConfigListId) -> App {
    let mut app = App::new();
    app.add_plugins(ConfigSubmenuPresenterPlugin::new(Startup));
    let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
    stack.push(MenuKind::ConfigSubmenu(ConfigSubmenuId::Log));
    stack.push(MenuKind::ConfigList(list));
    app.insert_resource(InputMode::Menu(stack));
    app.world_mut()
        .resource_mut::<crate::hud::config_page::ConfigPageText>()
        .help =
        ffxi_dat::MenuTextTable::from_entries((0..1000).map(|i| format!("help {i}")).collect());
    app.update();
    app.update();
    app
}

#[test]
fn the_log_list_draws_each_window_state_and_publishes_its_help() {
    let mut app = app(ConfigListId::LogChat(LogWindow::One));
    let mut chips = app.world_mut().query::<(&LogChipText, &Text)>();
    let states: Vec<_> = chips.iter(app.world()).map(|(_, t)| t.0.clone()).collect();
    assert_eq!(states.len(), 13);
    assert!(states.iter().all(|s| s == "OFF"), "{states:?}");
    assert_eq!(
        app.world().resource::<ConfigSubmenuHelp>().0,
        Some(("Log Settings".into(), "help 907".into()))
    );
    if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
        stack.current_mut().unwrap().kind =
            MenuKind::ConfigList(ConfigListId::LogChat(LogWindow::Two));
    }
    app.update();
    let mut chips = app.world_mut().query::<(&LogChipText, &Text)>();
    assert!(chips.iter(app.world()).all(|(_, t)| t.0 == "ON"));
    let mut texts = app.world_mut().query::<&Text>();
    assert!(texts
        .iter(app.world())
        .any(|t| t.0 == "Log Settings (Window 2)"));
}

#[test]
fn a_submenu_publishes_its_title_and_row_help() {
    let mut app = app(ConfigListId::FontColorsChat);
    if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
        stack.pop();
        stack.pop();
        stack.push(MenuKind::ConfigSubmenu(ConfigSubmenuId::Windows));
        stack.current_mut().unwrap().cursor = 1;
    }
    app.update();
    assert_eq!(
        app.world().resource::<ConfigSubmenuHelp>().0,
        Some(("Windows".into(), "help 895".into()))
    );
    let dynamic = app
        .world()
        .resource::<crate::hud::menu::DynamicMenu>()
        .clone();
    assert_eq!(
        dynamic.config_row_opens(MenuKind::ConfigCategories, "Font Colors"),
        Some(MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors))
    );
}
