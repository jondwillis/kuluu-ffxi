use super::presenter::{
    rgb, ColorSampleText, ColorSlot, ColorSlotText, ConfigListWindow, EditorFill, EditorStop,
    LogChip, LogChipText, LogLabelText, LogLine, LogTitle, ResetBox, ResetOption,
};
use super::*;
use crate::hud::config_page::ConfigPageIdExt;
use crate::hud::menu_cell_art::MenuCellCursor;
use crate::hud::menu_list::ROW_HEIGHT;
use crate::hud::style::{self, space};
use kuluu_render_ui::input_mode::MenuStack;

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
fn categories_open_their_submenus_and_rows_open_pages_or_lists() {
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
        Some(MenuKind::ConfigList(ConfigListId::Log(
            LogWindow::Two,
            RowGroup::Chat
        )))
    );
    assert_eq!(
        row_opens(
            MenuKind::ConfigSubmenu(ConfigSubmenuId::LogWindow(LogWindow::One)),
            "System"
        ),
        Some(MenuKind::ConfigList(ConfigListId::Log(
            LogWindow::One,
            RowGroup::System
        )))
    );
    assert_eq!(
        row_opens(
            MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors),
            "For Others"
        ),
        Some(MenuKind::ConfigList(ConfigListId::FontColors(
            RowGroup::ForOthers
        )))
    );
    assert_eq!(
        row_opens(
            MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors),
            "Default"
        ),
        Some(MenuKind::ConfigList(ConfigListId::Reset(
            ResetTarget::FontColors
        )))
    );
    assert_eq!(
        row_opens(MenuKind::ConfigSubmenu(ConfigSubmenuId::Log), "Default"),
        Some(MenuKind::ConfigList(ConfigListId::Reset(ResetTarget::Log)))
    );
    for id in ConfigSubmenuId::FontColors
        .rows()
        .iter()
        .chain(ConfigSubmenuId::Log.rows())
    {
        assert!(id.opens.is_some(), "{} opens a level", id.label);
    }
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
    let spec = |name: &'static str| {
        let key = ConfigKey::new(name);
        let field = ConfigPageId::WindowsOne
            .page()
            .fields()
            .find(|field| field.key == key)
            .unwrap();
        match field.control {
            ConfigControl::Slider(slider) => (slider.min, slider.max, slider.initial),
            _ => panic!("{name} is a slider"),
        }
    };
    assert_eq!(spec("log1_max_lines"), (4, 20, 10));
    assert_eq!(spec("log1_min_lines"), (0, 20, 0));
    assert_eq!(spec("log1_width"), (0, 10, 10), "11 levels, full at first");
    assert_eq!(spec("log1_resize_time"), (0, 27, 2), "28 levels");
    assert_eq!(ConfigKey::new("log1_max_lines").admit(2), Some(4));
    assert_eq!(ConfigKey::new("log1_max_lines").initial(), 10);
    assert_ne!(
        ConfigKey::new("log1_max_lines"),
        ConfigKey::new("log2_max_lines")
    );
}

#[test]
fn the_line_sliders_push_each_other_and_do_not_pull_back() {
    let (max, min) = (
        ConfigKey::new("log2_max_lines"),
        ConfigKey::new("log2_min_lines"),
    );
    let mut values = ConfigFieldValues::default();
    assert_eq!(line_limit_follow(min, &values), None);
    values.set(min, 15);
    assert_eq!(
        line_limit_follow(min, &values),
        Some(ConfigFieldEdited {
            key: max,
            value: 15
        }),
        "Minimum above Maximum raises Maximum"
    );
    values.set(max, 15);
    values.set(min, 0);
    assert_eq!(line_limit_follow(min, &values), None, "Maximum stays up");
    values.set(min, 12);
    values.set(max, 4);
    assert_eq!(
        line_limit_follow(max, &values),
        Some(ConfigFieldEdited { key: min, value: 4 }),
        "Maximum below Minimum lowers Minimum"
    );
    assert_eq!(
        line_limit_follow(ConfigKey::new("log1_max_lines"), &values),
        None,
        "the other window is untouched"
    );
}

#[test]
fn window_one_starts_with_the_message_groups_and_window_two_with_chat() {
    let lens = RowGroup::ALL.map(|group| group.rows().len());
    assert_eq!(lens, [13, 6, 6, 3]);
    let values = ConfigFieldValues::default();
    for group in RowGroup::ALL {
        let chat = u16::from(group == RowGroup::Chat);
        for row in group.rows() {
            assert_eq!(values.get(row.log[0]), 1 - chat, "{}", row.label);
            assert_eq!(values.get(row.log[1]), chat, "{}", row.label);
            assert!(ConfigKey::from_name(row.color[2].name()).is_some());
            assert_eq!(row.color.map(|key| values.get(key)), row.initial);
        }
    }
    assert_eq!(ConfigKey::new("font_color_yell_r").admit(300), Some(63));
    let system: Vec<_> = RowGroup::System
        .rows()
        .iter()
        .map(|r| r.log_label)
        .collect();
    assert_eq!(
        system,
        ["Battle Messages", "Calls for help", "Basic system messages"]
    );
    assert_eq!(RowGroup::System.rows()[0].label, "Standard battle messages");
}

#[test]
fn left_and_right_switch_the_log_window_and_keep_the_row() {
    let values = ConfigFieldValues::default();
    let mut cursors = ConfigListCursors::default();
    let list = ConfigListId::Log(LogWindow::One, RowGroup::Chat);
    press(&mut cursors, list, &values, &[PageKey::Down; 20]);
    assert_eq!(cursors.log_row, 12, "Down stops at Yell");
    assert_eq!(
        cursors.press(list, &values, PageKey::Right),
        ListOutcome::Replace(MenuKind::ConfigList(ConfigListId::Log(
            LogWindow::Two,
            RowGroup::Chat
        )))
    );
    assert_eq!(
        cursors.press(
            ConfigListId::Log(LogWindow::Two, RowGroup::Chat),
            &values,
            PageKey::Left
        ),
        ListOutcome::Replace(MenuKind::ConfigList(ConfigListId::Log(
            LogWindow::One,
            RowGroup::Chat
        )))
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
fn the_chat_colour_list_shows_eleven_rows_and_scrolls_after_the_tenth_step() {
    let values = ConfigFieldValues::default();
    let list = ConfigListId::FontColors(RowGroup::Chat);
    let mut cursors = ConfigListCursors::default();
    press(&mut cursors, list, &values, &[PageKey::Down; 10]);
    assert_eq!(
        (cursors.colors.row, cursors.colors.top),
        (10, 0),
        "the 11th row is still in view"
    );
    press(&mut cursors, list, &values, &[PageKey::Down]);
    assert_eq!((cursors.colors.row, cursors.colors.top), (11, 1));
    press(&mut cursors, list, &values, &[PageKey::Down; 5]);
    assert_eq!(
        (cursors.colors.row, cursors.colors.top),
        (12, 2),
        "the last view runs Party to Yell"
    );
}

#[test]
fn the_rgb_editor_applies_on_ok_and_restores_on_cancel() {
    let values = ConfigFieldValues::default();
    let list = ConfigListId::FontColors(RowGroup::Chat);
    let mut cursors = ConfigListCursors::default();
    press(&mut cursors, list, &values, &[PageKey::Down; 12]);
    assert_eq!(
        (cursors.colors.row, cursors.colors.top),
        (12, 2),
        "Yell scrolls in"
    );
    cursors.press(list, &values, PageKey::Confirm);
    let editor = cursors.colors.editor.expect("Enter opens the editor");
    assert_eq!(editor.working, [40, 16, 12]);
    assert_eq!(editor.focus, EditorFocus::Channel(0));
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
    assert_eq!(editor.working, [40, 13, 12]);
    let rows = RowGroup::Chat.rows();
    assert_eq!(
        cursors.colors.sample_rgb(rows, &values),
        [40, 13, 12],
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
        cursors.colors.sample_rgb(rows, &values),
        [40, 16, 12],
        "Cancel restores"
    );
    // The next editor opens where the cursor was: on Cancel. Left to OK,
    // Left to the G bar, one step up, then Right to OK applies that channel.
    let outcomes = press(
        &mut cursors,
        list,
        &values,
        &[
            PageKey::Confirm,
            PageKey::Left,
            PageKey::Left,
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
            value: 17
        }]))
    );
    assert_eq!(cursors.colors.editor, None);
    assert_eq!(
        cursors.press(list, &values, PageKey::Cancel),
        ListOutcome::Close
    );
}

#[test]
fn the_editor_ring_wraps_and_enters_the_bars_on_g() {
    let values = ConfigFieldValues::default();
    let list = ConfigListId::FontColors(RowGroup::ForSelf);
    let mut cursors = ConfigListCursors::default();
    let focus = |cursors: &ConfigListCursors| cursors.colors.editor.unwrap().focus;
    // Open on R, Down twice to B.
    press(
        &mut cursors,
        list,
        &values,
        &[PageKey::Confirm, PageKey::Down, PageKey::Down],
    );
    assert_eq!(focus(&cursors), EditorFocus::Channel(2));
    cursors.press(list, &values, PageKey::Left);
    assert_eq!(focus(&cursors), EditorFocus::Cancel, "Left wraps to Cancel");
    cursors.press(list, &values, PageKey::Right);
    assert_eq!(focus(&cursors), EditorFocus::Channel(1), "Cancel to G");
    press(&mut cursors, list, &values, &[PageKey::Right, PageKey::Up]);
    assert_eq!(focus(&cursors), EditorFocus::Ok, "Up on OK stays");
    cursors.press(list, &values, PageKey::Left);
    assert_eq!(focus(&cursors), EditorFocus::Channel(1), "OK to G");
    // A grabbed bar clamps at both ends: 63 presses span it.
    cursors.press(list, &values, PageKey::Confirm);
    press(&mut cursors, list, &values, &[PageKey::Left; 70]);
    assert_eq!(cursors.colors.editor.unwrap().working[1], 0);
    press(&mut cursors, list, &values, &[PageKey::Right; 63]);
    assert_eq!(cursors.colors.editor.unwrap().working[1], COLOR_LEVELS);
    press(&mut cursors, list, &values, &[PageKey::Right; 5]);
    assert_eq!(cursors.colors.editor.unwrap().working[1], COLOR_LEVELS);
    // Escape releases the grab; a second Escape discards the edit.
    press(&mut cursors, list, &values, &[PageKey::Cancel]);
    assert!(cursors.colors.editor.is_some());
    assert_eq!(
        cursors.press(list, &values, PageKey::Cancel),
        ListOutcome::Stay
    );
    assert_eq!(cursors.colors.editor, None);
    assert_eq!(
        cursors.colors.sample_rgb(RowGroup::ForSelf.rows(), &values),
        RowGroup::ForSelf.rows()[0].initial
    );
}

#[test]
fn a_list_opens_on_its_first_row_and_clamps() {
    let values = ConfigFieldValues::default();
    let mut cursors = ConfigListCursors::default();
    let system = ConfigListId::FontColors(RowGroup::System);
    press(&mut cursors, system, &values, &[PageKey::Down; 9]);
    assert_eq!(cursors.colors.row, 2, "Down stops at the last row");
    cursors.follow(None);
    let own = ConfigListId::FontColors(RowGroup::ForSelf);
    cursors.follow(Some(own));
    assert_eq!(cursors.colors.row, 0, "a reopened list forgets its row");
    press(&mut cursors, own, &values, &[PageKey::Up]);
    assert_eq!(cursors.colors.row, 0);
    // The log row survives a window switch and no other change of list.
    let log = |window| ConfigListId::Log(window, RowGroup::ForOthers);
    press(
        &mut cursors,
        log(LogWindow::One),
        &values,
        &[PageKey::Down; 2],
    );
    cursors.follow(Some(log(LogWindow::Two)));
    assert_eq!(cursors.log_row, 2);
    cursors.follow(Some(ConfigListId::Log(LogWindow::Two, RowGroup::System)));
    assert_eq!(cursors.log_row, 0);
}

#[test]
fn a_default_row_asks_first_and_yes_restores_its_fields_only() {
    let mut values = ConfigFieldValues::default();
    let say_r = ConfigKey::new("font_color_say_r");
    let self_g = ConfigKey::new("font_color_self_recover_g");
    let say_log = ConfigKey::new("log_window1_say");
    values.set(say_r, 0);
    values.set(self_g, 1);
    values.set(say_log, 1);
    let colors = ConfigListId::Reset(ResetTarget::FontColors);
    let mut cursors = ConfigListCursors::default();
    cursors.follow(Some(colors));
    assert!(!cursors.reset_yes, "the cursor starts on No");
    assert_eq!(cursors.help(colors), HelpEntry(239));
    assert_eq!(colors.title(), "Default");
    assert_eq!(
        cursors.press(colors, &values, PageKey::Confirm),
        ListOutcome::Close,
        "No changes nothing"
    );
    cursors.follow(None);
    let outcomes = press(
        &mut cursors,
        colors,
        &values,
        &[PageKey::Up, PageKey::Confirm],
    );
    let ListOutcome::EditsThenClose(mut edits) = outcomes[1].clone() else {
        panic!("Yes restores and closes: {outcomes:?}");
    };
    edits.sort_by_key(|edit| edit.key.name());
    assert_eq!(
        edits,
        vec![
            ConfigFieldEdited {
                key: say_r,
                value: say_r.initial()
            },
            ConfigFieldEdited {
                key: self_g,
                value: self_g.initial()
            },
        ]
    );
    let log = ConfigListId::Reset(ResetTarget::Log);
    cursors.follow(None);
    cursors.follow(Some(log));
    assert!(!cursors.reset_yes, "each box starts on No again");
    let outcomes = press(
        &mut cursors,
        log,
        &values,
        &[PageKey::Down, PageKey::Confirm],
    );
    assert_eq!(
        outcomes[1],
        ListOutcome::EditsThenClose(vec![ConfigFieldEdited {
            key: say_log,
            value: 0
        }])
    );
    assert_eq!(
        cursors.press(log, &values, PageKey::Cancel),
        ListOutcome::Close
    );
}

#[test]
fn message_rows_list_the_reference_log_modes_once() {
    let map: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../docs/font-colors-mode-to-row-map-implement-1462-w15-20261222.json"
    ))
    .unwrap();
    let mut all = Vec::new();
    for group in [RowGroup::ForSelf, RowGroup::ForOthers, RowGroup::System] {
        for row in group.rows() {
            let modes: Vec<u8> = row
                .channels
                .iter()
                .map(|channel| match channel {
                    kuluu_snapshot::ChatChannel::GameMessage { log_mode } => log_mode.unwrap(),
                    other => panic!("{}: {other:?}", row.label),
                })
                .collect();
            let name = row.color[0].name();
            let id = name
                .strip_prefix("font_color_")
                .and_then(|name| name.strip_suffix("_r"))
                .unwrap();
            let want: Vec<u8> = serde_json::from_value(map["rows"][id]["reference_modes"].clone())
                .unwrap_or_else(|e| panic!("{id}: {e}"));
            assert_eq!(modes, want, "{id}");
            all.extend(modes);
        }
    }
    let unique = all.len();
    all.sort_unstable();
    all.dedup();
    assert_eq!(unique, all.len(), "a log mode is listed twice");
    assert_eq!(all.len(), 115);
}

#[test]
fn chat_rows_list_the_charted_log_modes_once() {
    let expected: [(&str, &[u8]); 13] = [
        ("say", &[1, 9]),
        ("tell", &[4, 12]),
        ("party", &[5, 13, 210]),
        ("linkshell", &[6, 14, 205]),
        ("linkshell2", &[213, 214, 217]),
        ("assist_j", &[219, 220]),
        ("assist_e", &[221, 222]),
        ("unity", &[211, 212]),
        ("emotes", &[7, 15, 208]),
        ("messages", &[]),
        (
            "npc",
            &[
                142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 190,
            ],
        ),
        ("shout", &[2, 10]),
        ("yell", &[3, 11]),
    ];
    for (index, (row, (id, want))) in CHAT_ROWS.iter().zip(expected).enumerate() {
        assert_eq!(row.color[0].name(), format!("font_color_{id}_r"));
        let modes: Vec<u8> = row
            .channels
            .iter()
            .filter_map(|channel| match channel {
                kuluu_snapshot::ChatChannel::GameMessage { log_mode } => *log_mode,
                _ => None,
            })
            .collect();
        assert_eq!(modes, want, "{id}");
        // `row_of` gives the first row, so a mode listed twice fails here.
        for channel in row.channels {
            assert_eq!(super::row_of(*channel), Some(index), "{id}: {channel:?}");
        }
    }
    // A log route holds one bit for each row.
    assert_eq!(super::all_rows().count(), 28);
}

#[test]
fn chat_rows_hold_the_reference_default_levels() {
    let expected = [
        ("say", [32, 32, 32]),
        ("tell", [40, 16, 40]),
        ("party", [8, 48, 40]),
        ("linkshell", [20, 63, 24]),
        ("linkshell2", [0, 51, 0]),
        ("assist_j", [0, 20, 63]),
        ("assist_e", [0, 28, 63]),
        ("unity", [63, 43, 15]),
        ("emotes", [24, 20, 40]),
        ("messages", [40, 52, 52]),
        ("npc", [32, 32, 32]),
        ("shout", [40, 20, 16]),
        ("yell", [40, 16, 12]),
    ];
    assert_eq!(CHAT_ROWS.len(), expected.len());
    for (row, (id, want)) in CHAT_ROWS.iter().zip(expected) {
        assert_eq!(row.color[0].name(), format!("font_color_{id}_r"));
        assert_eq!(row.initial, want, "{id}");
    }
}

#[test]
fn message_rows_hold_the_reference_default_levels() {
    use super::rows::{OTHERS_ROWS, SELF_ROWS, SYSTEM_ROWS};
    let expected = [
        ("self_recover", [24, 36, 48]),
        ("self_lose", [40, 16, 16]),
        ("self_beneficial", [32, 32, 32]),
        ("self_detrimental", [32, 32, 32]),
        ("self_resist", [32, 32, 20]),
        ("self_evade", [32, 32, 32]),
        ("others_recover", [36, 48, 60]),
        ("others_lose", [48, 32, 32]),
        ("others_beneficial", [32, 32, 32]),
        ("others_detrimental", [32, 32, 32]),
        ("others_resist", [40, 32, 16]),
        ("others_evade", [28, 28, 28]),
        ("system_battle", [32, 32, 4]),
        ("system_help", [48, 24, 52]),
        ("system_basic", [48, 48, 20]),
    ];
    let rows: Vec<_> = [SELF_ROWS, OTHERS_ROWS, SYSTEM_ROWS].concat();
    assert_eq!(rows.len(), expected.len());
    for (row, (id, want)) in rows.iter().zip(expected) {
        assert_eq!(row.color[0].name(), format!("font_color_{id}_r"));
        assert_eq!(row.initial, want, "{id}");
    }
}

#[test]
fn mapped_rows_start_near_the_chat_log_colours() {
    for row in CHAT_ROWS {
        let Some(&channel) = row.channels.first() else {
            continue;
        };
        if matches!(channel, kuluu_snapshot::ChatChannel::GameMessage { .. }) {
            continue;
        }
        let want = crate::hud::chat_panel::channel_color(channel).to_srgba();
        let got = rgb(row.initial).to_srgba();
        for (a, b) in [
            (want.red, got.red),
            (want.green, got.green),
            (want.blue, got.blue),
        ] {
            assert!(
                (a - b).abs() <= 4.0 / 255.0 + 1e-6,
                "{}: {want:?} vs {got:?}",
                row.label
            );
        }
    }
    assert_eq!(
        rgb([32, 40, 63]),
        Color::srgb_u8(255, 255, 255),
        "levels from half the bar draw at full brightness"
    );
    assert_eq!(rgb([0, 1, 31]), Color::srgb_u8(0, 8, 248));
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

fn parent_node<M: Component>(app: &mut App, levels: usize) -> Node {
    let world = app.world_mut();
    let mut entity = world
        .query_filtered::<Entity, With<M>>()
        .iter(world)
        .next()
        .expect("spawned");
    for _ in 0..levels {
        entity = world.get::<ChildOf>(entity).expect("a parent").parent();
    }
    world.get::<Node>(entity).expect("a node").clone()
}

#[test]
fn a_colour_list_points_at_its_first_row_on_first_open_after_a_list_page() {
    let mut app = App::new();
    app.add_plugins((
        crate::hud::config_page::ConfigPagePresenterPlugin::new(Startup),
        ConfigSubmenuPresenterPlugin::new(Startup),
    ));
    let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
    stack.push(MenuKind::ConfigPage(ConfigPageId::ChatFilters));
    app.insert_resource(InputMode::Menu(stack));
    app.update();
    let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
    stack.push(MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors));
    stack.push(MenuKind::ConfigList(ConfigListId::FontColors(
        RowGroup::Chat,
    )));
    app.insert_resource(InputMode::Menu(stack));
    app.update();
    let world = app.world_mut();
    let mut cells = world.query::<(&MenuCellCursor, Option<&ColorSlot>)>();
    let asking: Vec<_> = cells
        .iter(world)
        .filter(|(cursor, _)| **cursor != MenuCellCursor::Hidden)
        .map(|(_, slot)| slot.map(|slot| slot.slot))
        .collect();
    assert_eq!(asking, [Some(0)]);
}

#[test]
fn log_rows_take_the_menu_pitch_in_the_shared_list_pane() {
    let mut app = app(ConfigListId::Log(LogWindow::One, RowGroup::Chat));
    assert_eq!(parent_node::<LogChip>(&mut app, 1).height, ROW_HEIGHT.val());
    let panel = parent_node::<LogChip>(&mut app, 2);
    assert_eq!(panel.row_gap, Val::ZERO);
    assert_eq!(panel.min_height, space::LIST_PANE_HEIGHT.val());
    assert_eq!(
        parent_node::<ConfigListWindow>(&mut app, 0).width,
        space::LIST_PANE_WIDTH.val()
    );
}

#[test]
fn colour_rows_and_editor_parts_take_the_reference_sizes() {
    let mut app = app(ConfigListId::FontColors(RowGroup::Chat));
    assert_eq!(
        parent_node::<ColorSlot>(&mut app, 0).height,
        ROW_HEIGHT.plus(space::GUTTER).val()
    );
    assert_eq!(parent_node::<ColorSlot>(&mut app, 1).row_gap, Val::ZERO);
    assert_eq!(
        parent_node::<ColorSampleText>(&mut app, 1).min_height,
        ROW_HEIGHT.times(3.0).val()
    );
    assert_eq!(
        parent_node::<EditorFill>(&mut app, 1).height,
        ROW_HEIGHT.times(0.5).val()
    );
    let world = app.world_mut();
    let buttons: Vec<_> = world
        .query::<(&EditorStop, &Node)>()
        .iter(world)
        .filter(|(stop, _)| matches!(stop.0, EditorFocus::Ok | EditorFocus::Cancel))
        .map(|(_, node)| (node.width, node.height))
        .collect();
    let square = ROW_HEIGHT.times(2.0).val();
    assert_eq!(buttons, [(square, square); 2]);
}

#[test]
fn colour_rows_take_the_item_list_text() {
    let mut app = app(ConfigListId::FontColors(RowGroup::Chat));
    let mut rows = app
        .world_mut()
        .query_filtered::<&TextFont, With<ColorSlotText>>();
    let size: bevy::text::FontSize = crate::hud::style::text_size::LIST.into();
    let fonts: Vec<_> = rows.iter(app.world()).map(|font| font.font_size).collect();
    assert_eq!(fonts, vec![size; COLOR_LIST_ROWS]);
}

#[test]
fn the_colour_editor_letters_take_their_channel_tints() {
    let mut app = app(ConfigListId::Log(LogWindow::One, RowGroup::Chat));
    let mut texts = app.world_mut().query::<(&Text, &TextColor)>();
    for (letter, tint) in ["R", "G", "B"]
        .into_iter()
        .zip(crate::hud::style::theme::CHANNEL_LETTERS)
    {
        let colors: Vec<Color> = texts
            .iter(app.world())
            .filter(|(text, _)| text.0 == letter)
            .map(|(_, color)| color.0)
            .collect();
        assert_eq!(colors, [tint], "{letter}");
    }
}

#[test]
fn the_log_list_draws_each_window_state_and_publishes_its_help() {
    let mut app = app(ConfigListId::Log(LogWindow::One, RowGroup::Chat));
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
            MenuKind::ConfigList(ConfigListId::Log(LogWindow::Two, RowGroup::Chat));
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
fn a_short_log_group_draws_its_own_rows_and_hides_the_rest() {
    let mut app = app(ConfigListId::Log(LogWindow::One, RowGroup::System));
    let mut labels = app.world_mut().query::<(&LogLabelText, &Text)>();
    let mut drawn: Vec<_> = labels
        .iter(app.world())
        .filter(|(_, text)| !text.0.is_empty())
        .map(|(label, text)| (label.row, text.0.clone()))
        .collect();
    drawn.sort();
    assert_eq!(
        drawn,
        [
            (0, "Battle Messages".to_string()),
            (1, "Calls for help".to_string()),
            (2, "Basic system messages".to_string()),
        ]
    );
    let mut chips = app.world_mut().query::<(&LogChipText, &Text)>();
    let on = chips
        .iter(app.world())
        .filter(|(chip, text)| chip.row < 3 && text.0 == "ON")
        .count();
    assert_eq!(on, 3, "Window 1 shows the system rows");
}

#[test]
fn the_reset_box_shows_only_for_a_default_row_with_the_cursor_on_no() {
    let mut app = app(ConfigListId::Reset(ResetTarget::Log));
    let mut boxes = app.world_mut().query_filtered::<&Node, With<ResetBox>>();
    assert_eq!(boxes.single(app.world()).unwrap().display, Display::Flex);
    let mut options = app.world_mut().query::<(&ResetOption, &MenuCellCursor)>();
    for (option, cursor) in options.iter(app.world()) {
        assert_eq!(
            *cursor == MenuCellCursor::Side,
            !option.yes,
            "the pointer is on No"
        );
    }
    assert_eq!(
        app.world().resource::<ConfigSubmenuHelp>().0,
        Some(("Default Log Settings".into(), "help 239".into()))
    );
    if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
        stack.pop();
    }
    app.update();
    let mut boxes = app.world_mut().query_filtered::<&Node, With<ResetBox>>();
    assert_eq!(boxes.single(app.world()).unwrap().display, Display::None);
}

#[test]
fn a_submenu_publishes_its_title_and_row_help() {
    let mut app = app(ConfigListId::FontColors(RowGroup::Chat));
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

#[test]
fn the_log_panel_title_takes_the_page_title_face() {
    let mut app = app(ConfigListId::Log(LogWindow::One, RowGroup::Chat));
    let mut titles = app
        .world_mut()
        .query_filtered::<(&Text, Has<crate::hud::typography::MenuLabelFace>), With<LogTitle>>();
    let (text, menu_face) = titles.single(app.world()).unwrap();
    assert_eq!(text.0, "Log Settings (Window 1)");
    assert!(menu_face);
}

#[test]
fn log_rows_take_the_shared_proportional_list_face() {
    let mut app = app(ConfigListId::Log(LogWindow::One, RowGroup::Chat));
    let world = app.world_mut();
    let mut rows = world.query_filtered::<(
        &TextFont,
        Has<crate::hud::typography::ProportionalFace>,
    ), With<LogLabelText>>();
    let rows: Vec<_> = rows.iter(world).collect();
    assert!(!rows.is_empty());
    for (font, proportional) in rows {
        assert!(proportional);
        assert_eq!(font.font_size, style::text_size::LIST.into());
    }
}

#[test]
fn the_font_colour_sample_takes_the_shared_proportional_list_face() {
    let mut app = app(ConfigListId::FontColors(RowGroup::Chat));
    let world = app.world_mut();
    let mut samples = world
        .query_filtered::<Has<crate::hud::typography::ProportionalFace>, With<ColorSampleText>>();
    assert!(samples.single(world).unwrap());
}

#[test]
fn the_log_panel_title_draws_the_shared_page_arrows() {
    let mut app = app(ConfigListId::Log(LogWindow::One, RowGroup::Chat));
    let world = app.world_mut();
    let mut sides: Vec<bool> = world
        .query::<&crate::hud::pixel_shape::PageArrow>()
        .iter(world)
        .map(|arrow| arrow.points_left)
        .collect();
    sides.sort_unstable();
    assert_eq!(sides, [false, true]);
}

/// Both lists draw whole rows clear of the log and keep the cursor's row
/// drawn; at scale 1 the Log list draws its group and Font Colors eleven rows.
#[test]
fn the_lists_stay_clear_of_the_log_at_each_size_and_scale() {
    use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
    let log = ConfigListId::Log(LogWindow::One, RowGroup::Chat);
    let fonts = ConfigListId::FontColors(RowGroup::Chat);
    for (window, scale) in cases() {
        for list in [log, fonts] {
            let mut laid = app(window, scale);
            laid.add_plugins(ConfigSubmenuPresenterPlugin::new(Startup));
            let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
            stack.push(MenuKind::ConfigList(list));
            laid.insert_resource(InputMode::Menu(stack));
            settle(&mut laid);
            let count = RowGroup::Chat.rows().len();
            for cursor in [0, count - 1, 0] {
                let mut cursors = laid.world_mut().resource_mut::<ConfigListCursors>();
                cursors.log_row = cursor;
                cursors.colors.row = cursor;
                settle(&mut laid);
                let case = format!("{window} x{scale} {list:?} cursor {cursor}");
                let frame = rects::<With<ConfigListWindow>>(&mut laid)[0];
                let (rows, height, drawn) = if list == log {
                    let drawn: Vec<usize> = laid
                        .world_mut()
                        .query::<(&LogLine, &Node)>()
                        .iter(laid.world())
                        .filter(|(_, node)| node.display != Display::None)
                        .map(|(line, _)| line.row)
                        .collect();
                    (rects::<With<LogLine>>(&mut laid), ROW_HEIGHT, drawn)
                } else {
                    let top = laid.world().resource::<ConfigListCursors>().colors.top;
                    let drawn: Vec<usize> = laid
                        .world_mut()
                        .query::<(&ColorSlot, &Node)>()
                        .iter(laid.world())
                        .filter(|(_, node)| node.display != Display::None)
                        .map(|(slot, _)| top + slot.slot)
                        .collect();
                    let height = ROW_HEIGHT.plus(space::GUTTER);
                    (rects::<With<ColorSlot>>(&mut laid), height, drawn)
                };
                assert_rows_clear(&mut laid, frame, &rows, height.pt() * scale, &case);
                assert!(drawn.contains(&cursor), "{case}: {drawn:?}");
                if scale == 1.0 {
                    let full = if list == log { count } else { COLOR_LIST_ROWS };
                    assert_eq!(rows.len(), full, "{case}");
                }
            }
        }
    }
}
