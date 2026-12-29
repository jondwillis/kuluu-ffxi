use super::super::presenter::ConfigPageWindow;
use super::super::ConfigPagePresenterPlugin;
use super::*;
use crate::hud::menu_list::{probe, WrappedQuestion, QUESTION_BOX_HEIGHT, QUESTION_BOX_WIDTH};
use ffxi_dat::MenuTextTable;
use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

fn tables(preset: Preset) -> KeyAssignTables {
    KeyAssignTables {
        assignments: KeyAssignments::default(),
        preset,
        char_id: None,
    }
}

fn down(view: &mut KeyAssignView, tables: &KeyAssignTables, times: usize) {
    for _ in 0..times {
        view.press(tables, KeyCode::ArrowDown, Some(PageKey::Down));
    }
}

#[test]
fn buttons_open_their_windows_on_the_first_row() {
    let mut view = KeyAssignView {
        cursor: ListCursor { row: 9, top: 3 },
        ..default()
    };
    view.open(MOVEMENT_BUTTON);
    assert_eq!(view.list(), Some(AssignList::Movement));
    assert_eq!(view.cursor, ListCursor::default());
    view.open(COMMANDS_BUTTON);
    assert_eq!(view.list(), Some(AssignList::Commands));
    view.open(DEFAULT_BUTTON);
    assert_eq!(
        view.screen,
        Some(KeyAssignScreen::ResetPrompt { yes: false }),
        "the prompt opens on No"
    );
}

#[test]
fn the_list_clamps_and_scrolls_like_the_reference() {
    let tables = tables(Preset::Compact2);
    let mut view = KeyAssignView::default();
    view.open(MOVEMENT_BUTTON);
    view.press(&tables, KeyCode::ArrowUp, Some(PageKey::Up));
    assert_eq!(view.cursor, ListCursor::default());
    down(&mut view, &tables, 14);
    assert_eq!((view.cursor.row, view.cursor.top), (14, 1));
    down(&mut view, &tables, 40);
    assert_eq!((view.cursor.row, view.cursor.top), (29, 16), "Turn Left");
    let full = KeyAssignTables {
        preset: Preset::Standard,
        ..tables.clone()
    };
    let mut view = KeyAssignView::default();
    view.open(MOVEMENT_BUTTON);
    down(&mut view, &full, 40);
    assert_eq!(view.cursor.row, 27, "Full ends at Take Screenshot");
}

#[test]
fn right_and_left_page_like_the_reference() {
    let tables = tables(Preset::Compact2);
    let mut view = KeyAssignView::default();
    let press = |view: &mut KeyAssignView, key: PageKey| {
        let code = match key {
            PageKey::Left => KeyCode::ArrowLeft,
            PageKey::Right => KeyCode::ArrowRight,
            PageKey::Up => KeyCode::ArrowUp,
            _ => KeyCode::ArrowDown,
        };
        view.press(&tables, code, Some(key));
        (view.cursor.top, view.cursor.row)
    };

    view.open(COMMANDS_BUTTON);
    assert_eq!(
        press(&mut view, PageKey::Right),
        (15, 15),
        "no lone last row"
    );
    assert_eq!(press(&mut view, PageKey::Right), (15, 28));
    assert_eq!(press(&mut view, PageKey::Right), (15, 28));
    assert_eq!(press(&mut view, PageKey::Left), (1, 14));
    assert_eq!(press(&mut view, PageKey::Left), (0, 13));
    assert_eq!(press(&mut view, PageKey::Left), (0, 0));

    view.open(MOVEMENT_BUTTON);
    assert_eq!(press(&mut view, PageKey::Right), (14, 14));
    assert_eq!(press(&mut view, PageKey::Right), (16, 16));
    assert_eq!(press(&mut view, PageKey::Left), (2, 2));
    assert_eq!(press(&mut view, PageKey::Up), (1, 1));
    assert_eq!(press(&mut view, PageKey::Left), (0, 13), "top-row cursor");

    view.open(MOVEMENT_BUTTON);
    down(&mut view, &tables, 3);
    assert_eq!(press(&mut view, PageKey::Right), (14, 17));
    assert_eq!(press(&mut view, PageKey::Right), (16, 19));
    assert_eq!(press(&mut view, PageKey::Left), (2, 5));
    assert_eq!(press(&mut view, PageKey::Left), (0, 3));
}

#[test]
fn a_key_assigns_on_the_cursor_row_and_enter_does_nothing() {
    let tables = tables(Preset::Compact2);
    let mut view = KeyAssignView::default();
    view.open(MOVEMENT_BUTTON);
    down(&mut view, &tables, 29);
    assert_eq!(
        view.press(&tables, KeyCode::Enter, Some(PageKey::Confirm)),
        KeyAssignOutcome::Stay
    );
    let KeyAssignOutcome::Assign { list, row, key } = view.press(&tables, KeyCode::KeyQ, None)
    else {
        panic!("Q assigns");
    };
    assert_eq!(
        (list, row.label, key),
        (AssignList::Movement, "Turn Left", KeyCode::KeyQ)
    );
    // N cancels on the compact layouts, but it assigns in a list.
    assert!(matches!(
        view.press(&tables, KeyCode::KeyN, Some(PageKey::Cancel)),
        KeyAssignOutcome::Assign { .. }
    ));
    assert!(view.is_open());
    view.press(&tables, KeyCode::Escape, Some(PageKey::Cancel));
    assert!(!view.is_open(), "Escape returns to Misc. 2");
}

#[test]
fn the_prompt_resets_only_on_yes() {
    let tables = tables(Preset::Compact2);
    let mut view = KeyAssignView::default();
    view.open(DEFAULT_BUTTON);
    assert_eq!(
        view.press(&tables, KeyCode::Enter, Some(PageKey::Confirm)),
        KeyAssignOutcome::Stay
    );
    assert!(!view.is_open(), "No closes the prompt");
    view.open(DEFAULT_BUTTON);
    view.press(&tables, KeyCode::Escape, Some(PageKey::Cancel));
    assert!(!view.is_open(), "Escape closes the prompt");
    view.open(DEFAULT_BUTTON);
    view.press(&tables, KeyCode::ArrowLeft, Some(PageKey::Left));
    assert_eq!(
        view.screen,
        Some(KeyAssignScreen::ResetPrompt { yes: true })
    );
    assert_eq!(
        view.press(&tables, KeyCode::Enter, Some(PageKey::Confirm)),
        KeyAssignOutcome::Reset
    );
    assert!(!view.is_open());
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(ConfigPagePresenterPlugin::new(Startup));
    probe::add_draw(&mut app);
    let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
    stack.push(MenuKind::ConfigPage(ConfigPageId::Misc2));
    app.insert_resource(InputMode::Menu(stack));
    app.world_mut().resource_mut::<ConfigPageText>().help =
        MenuTextTable::from_entries((0..1000).map(|i| format!("help {i}")).collect());
    app.insert_resource(tables(Preset::Compact2));
    app.update();
    app
}

fn list_entity(app: &mut App) -> Entity {
    let mut query = app
        .world_mut()
        .query_filtered::<Entity, With<KeyAssignList>>();
    query.single(app.world()).unwrap()
}

fn actions(app: &mut App) -> Vec<String> {
    let mut query = app.world_mut().query::<(&KeyAssignAction, &Text)>();
    let mut rows: Vec<_> = query
        .iter(app.world())
        .map(|(slot, text)| (slot.0, text.0.clone()))
        .collect();
    rows.sort();
    rows.into_iter()
        .map(|(_, text)| text)
        .filter(|text| !text.is_empty())
        .collect()
}

fn page_display(app: &mut App) -> Display {
    let mut query = app
        .world_mut()
        .query_filtered::<&Node, With<ConfigPageWindow>>();
    query.single(app.world()).unwrap().display
}

fn window_display(app: &mut App) -> Display {
    let mut query = app
        .world_mut()
        .query_filtered::<&Node, With<KeyAssignWindow>>();
    query.single(app.world()).unwrap().display
}

#[test]
fn the_movement_window_replaces_the_page_and_shows_keys_and_actions() {
    let mut app = app();
    assert_eq!(window_display(&mut app), Display::None);
    app.world_mut()
        .resource_mut::<KeyAssignView>()
        .open(MOVEMENT_BUTTON);
    app.update();
    app.update();
    assert_eq!(window_display(&mut app), Display::Flex);
    assert_eq!(page_display(&mut app), Display::None);
    let list = list_entity(&mut app);
    let shown = probe::shown(app.world(), list);
    assert_eq!(shown.len(), VISIBLE_ROWS);
    let keys: Vec<_> = shown.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(keys[..4], ["[W]", "[S]", "[A]", "[D]"]);
    assert_eq!(keys[8], "[ ]");
    assert!(shown[0].pointer, "the pointer starts on the first row");
    let actions = actions(&mut app);
    assert_eq!(actions[0], "Move Up");
    assert_eq!(actions[13], "Zoom Out");
    assert_eq!(
        app.world().resource::<ConfigPageHelp>().0,
        Some((KEYBOARD_TITLE.into(), "help 277".into()))
    );
    let mut title = app.world_mut().query::<(&KeyAssignTitle, &Text)>();
    assert_eq!(
        title.single(app.world()).unwrap().1 .0,
        AssignList::Movement.title()
    );
}

#[test]
fn a_long_window_title_is_tracked_to_fit_the_panel() {
    let mut app = app();
    app.world_mut()
        .resource_mut::<KeyAssignView>()
        .open(MOVEMENT_BUTTON);
    app.update();
    let title = AssignList::Movement.title();
    let mut texts = app
        .world_mut()
        .query_filtered::<(&Text, &TextFont, &bevy::text::LetterSpacing), With<KeyAssignTitle>>();
    let (text, font, spacing) = texts.single(app.world()).unwrap();
    assert_eq!(text.0, title);
    let bevy::text::LetterSpacing::Px(spacing) = *spacing else {
        panic!("title tracking is in pixels");
    };
    assert_eq!(font.font_size, menu_list::LABEL_SIZE.into());
    let width = kuluu_render_ui::ui_font::menu_text_width_px(title, menu_list::LABEL_SIZE.pt())
        + spacing * title.chars().count() as f32;
    assert!(
        width < crate::hud::style::space::LIST_PANE_WIDTH.pt(),
        "{width}"
    );
}

#[test]
fn the_list_window_takes_the_shared_list_width() {
    let mut app = app();
    app.update();
    let width = app
        .world_mut()
        .query_filtered::<&Node, With<KeyAssignWindow>>()
        .single(app.world())
        .unwrap()
        .width;
    assert_eq!(width, crate::hud::style::space::LIST_PANE_WIDTH.val());
}

#[test]
fn an_assignment_and_the_end_of_the_list_redraw() {
    let mut app = app();
    {
        let mut view = app.world_mut().resource_mut::<KeyAssignView>();
        view.open(COMMANDS_BUTTON);
        view.cursor = ListCursor { row: 28, top: 15 };
    }
    let ranged = &AssignList::Commands.all_rows()[15];
    app.world_mut()
        .resource_mut::<KeyAssignTables>()
        .assignments
        .press(AssignList::Commands, ranged, KeyCode::KeyG);
    app.update();
    app.update();
    let list = list_entity(&mut app);
    let shown = probe::shown(app.world(), list);
    assert_eq!(shown[0].label, "[G]");
    assert!(shown[13].pointer);
    let actions = actions(&mut app);
    assert_eq!(actions[0], "Ranged Attack");
    assert_eq!(actions[13], "Chat: /AssistE or /AssistJ");
    assert_eq!(
        app.world().resource::<ConfigPageHelp>().0,
        Some((KEYBOARD_TITLE.into(), "help 278".into()))
    );
}

#[test]
fn the_prompt_keeps_the_page_and_empties_the_help_bar() {
    let mut app = app();
    app.world_mut()
        .resource_mut::<KeyAssignView>()
        .open(DEFAULT_BUTTON);
    app.update();
    app.update();
    assert_eq!(window_display(&mut app), Display::None);
    assert_eq!(page_display(&mut app), Display::Flex);
    let mut prompt = app
        .world_mut()
        .query_filtered::<Entity, With<ResetPrompt>>();
    let prompt = prompt.single(app.world()).unwrap();
    assert_eq!(
        probe::question(app.world(), prompt).as_deref(),
        Some(RESET_QUESTION)
    );
    let answers = probe::shown(app.world(), prompt);
    assert_eq!(answers.len(), 2);
    assert!(answers[1].pointer, "No takes the cursor");
    assert_eq!(
        app.world().resource::<ConfigPageHelp>().0,
        Some((String::new(), String::new()))
    );
}

/// The reference asks this question in the in-game question box and wraps it
/// onto two lines
/// (docs/fence-mogsafe-question-reference-frames-implement-084c-w412-20261225.json).
#[test]
fn the_reset_question_wraps_inside_the_question_box() {
    let mut app = app();
    app.world_mut()
        .resource_mut::<KeyAssignView>()
        .open(DEFAULT_BUTTON);
    app.update();
    app.update();
    let world = app.world_mut();
    let (node, wrapped) = world
        .query_filtered::<(&Node, Has<WrappedQuestion>), With<ResetPrompt>>()
        .single(world)
        .unwrap();
    assert!(wrapped);
    assert_eq!(node.width, QUESTION_BOX_WIDTH.val());
    assert_eq!(node.min_width, QUESTION_BOX_WIDTH.val());
    assert_eq!(node.min_height, QUESTION_BOX_HEIGHT.val());
}

/// The reset question takes the same box, pills and column as the other
/// in-game questions
/// (docs/question-roe-stage4-kuluu-check-implement-084c-w448-20261225.json).
#[test]
fn the_reset_question_has_pill_answers_in_the_list_column() {
    let mut app = app();
    app.world_mut()
        .resource_mut::<KeyAssignView>()
        .open(DEFAULT_BUTTON);
    app.update();
    app.update();
    let world = app.world_mut();
    let (node, list) = world
        .query_filtered::<(&Node, &MenuList), With<ResetPrompt>>()
        .single(world)
        .unwrap();
    assert!(list.rows.iter().all(|row| row.pill));
    assert_eq!(node.margin.left, space::LIST_COLUMN_INDENT.val());
}

#[test]
fn leaving_the_page_closes_the_window() {
    let mut app = app();
    app.world_mut()
        .resource_mut::<KeyAssignView>()
        .open(MOVEMENT_BUTTON);
    app.update();
    app.insert_resource(InputMode::Menu(MenuStack::direct(
        MenuKind::ConfigCategories,
    )));
    app.update();
    app.update();
    assert!(!app.world().resource::<KeyAssignView>().is_open());
    assert_eq!(window_display(&mut app), Display::None);
    let list = list_entity(&mut app);
    assert_eq!(
        app.world().get::<MenuList>(list).unwrap().cursor,
        None,
        "a closed list leaves the shared pointer"
    );
}

/// The window draws whole rows clear of the log and keeps the cursor's row
/// drawn through its pages; at scale 1 it draws fourteen.
#[test]
fn the_list_stays_clear_of_the_log_at_each_size_and_scale() {
    use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
    for (window, scale) in cases() {
        let mut laid = app(window, scale);
        laid.add_plugins(ConfigPagePresenterPlugin::new(Startup));
        probe::add_draw(&mut laid);
        let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
        stack.push(MenuKind::ConfigPage(ConfigPageId::Misc2));
        laid.insert_resource(InputMode::Menu(stack));
        laid.insert_resource(tables(Preset::Compact2));
        laid.world_mut()
            .resource_mut::<KeyAssignView>()
            .open(COMMANDS_BUTTON);
        settle(&mut laid);
        let mut keys = vec![None];
        keys.extend([Some(PageKey::Right); 40]);
        keys.extend([Some(PageKey::Left); 40]);
        for key in keys {
            if let Some(nav) = key {
                let tables = laid.world().resource::<KeyAssignTables>().clone();
                laid.world_mut().resource_mut::<KeyAssignView>().press(
                    &tables,
                    KeyCode::F24,
                    Some(nav),
                );
            }
            settle(&mut laid);
            let case = format!("{window} x{scale} {key:?}");
            let frame = rects::<With<KeyAssignWindow>>(&mut laid)[0];
            let list = list_entity(&mut laid);
            let height = menu_list::ROW_HEIGHT.pt() * scale;
            let mut rows = Vec::new();
            let top = frame.min.y;
            let children: Vec<Entity> = laid
                .world()
                .get::<Children>(list)
                .expect("slots")
                .iter()
                .collect();
            for child in children {
                let world = laid.world();
                let node = world.get::<Node>(child).expect("a node");
                let computed = world
                    .get::<bevy::ui::ComputedNode>(child)
                    .expect("laid out");
                if node.display == Display::None || computed.is_empty() {
                    continue;
                }
                let at = world
                    .get::<bevy::ui::UiGlobalTransform>(child)
                    .expect("placed");
                rows.push(Rect::from_center_size(at.translation, computed.size()));
            }
            assert!(rows.iter().all(|row| row.min.y >= top), "{case}");
            assert_rows_clear(&mut laid, frame, &rows, height, &case);
            let view = laid.world().resource::<KeyAssignView>();
            let drawn = view.cursor.top..view.cursor.top + rows.len();
            assert!(
                drawn.contains(&view.cursor.row),
                "{case}: {:?}",
                view.cursor
            );
            if scale == 1.0 {
                assert_eq!(rows.len(), VISIBLE_ROWS, "{case}");
            }
        }
        // A cut list at its end, then a smaller UI Scale: the page fills.
        let tables = laid.world().resource::<KeyAssignTables>().clone();
        for _ in 0..80 {
            laid.world_mut().resource_mut::<KeyAssignView>().press(
                &tables,
                KeyCode::F24,
                Some(PageKey::Down),
            );
        }
        settle(&mut laid);
        laid.insert_resource(UiScale(1.0));
        settle(&mut laid);
        let view = laid.world().resource::<KeyAssignView>();
        let list = view.list().expect("an open list");
        let count = tables.rows(list).len();
        let page = view.page_rows();
        assert!(
            view.cursor.top + page <= count.max(page),
            "{window} x{scale}: {:?} {page}",
            view.cursor
        );
    }
}
