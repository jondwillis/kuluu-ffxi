use ffxi_dat::KeyItemTextTable;

use super::*;
use crate::hud::menu::MainMenuPane;
use crate::hud::menu_cell_art::FOCUS_TINT;
use crate::hud::menu_list::{probe, CursorRow};

const SECTIONS: [&str; 10] = [
    "Temporary Key Items",
    "Permanent Key Items",
    "Abyssea",
    "Voidwatch",
    "Geas Fete",
    "Mounts",
    "Mog Garden",
    "Magical Maps",
    "Claim Slips",
    "Active Effects",
];

/// Index of Key Items in the Commands list.
fn key_items_row(app: &App) -> usize {
    app.world()
        .resource::<DynamicMenu>()
        .root
        .entries()
        .iter()
        .position(|label| *label == "Key Items")
        .expect("Commands has Key Items")
}

fn app(with_window: bool) -> App {
    let mut app = App::new();
    app.add_plugins(kuluu_render_core::client_settings::ClientSettingsPlugin)
        .init_resource::<crate::hud::HudPanels>()
        .init_resource::<crate::hud::network_status::NetStatusVisible>()
        .init_resource::<SceneState>()
        .init_resource::<DynamicMenu>()
        .insert_resource(KeyItemDescriptions(KeyItemTextTable::from_parts(
            Default::default(),
            SECTIONS.iter().map(|s| s.to_string()).collect(),
        )))
        .insert_resource(InputMode::World);
    #[cfg(not(target_arch = "wasm32"))]
    app.init_resource::<kuluu_render_core::audio_state::AudioMuteState>();
    app.add_systems(Startup, menu::spawn_main_menu)
        .add_systems(Update, menu::update_main_menu.before(MenuListSet));
    if with_window {
        app.world_mut()
            .resource_mut::<DynamicMenu>()
            .key_item_window = true;
        app.init_resource::<KeyItemViewport>()
            .add_systems(Startup, spawn_key_item_window)
            .add_systems(
                Update,
                (
                    (update_key_item_window, page::draw)
                        .chain()
                        .before(MenuListSet),
                    style_key_item_rows
                        .after(update_key_item_window)
                        .before(MenuListSet),
                ),
            );
    }
    probe::add_draw(&mut app);
    app.update();
    app
}

fn open(app: &mut App, levels: &[(MenuKind, usize)]) {
    let root = key_items_row(app);
    let mut stack = MenuStack::root();
    stack.current_mut().unwrap().cursor = root;
    for &(kind, cursor) in levels {
        stack.push(kind);
        stack.current_mut().unwrap().cursor = cursor;
    }
    app.insert_resource(InputMode::Menu(stack));
    app.update();
}

fn shown<F: Component>(app: &mut App) -> Vec<probe::Shown> {
    let world = app.world_mut();
    let list = world
        .query_filtered::<Entity, With<F>>()
        .single(world)
        .expect("one list");
    probe::shown(app.world(), list)
}

fn labels(rows: &[probe::Shown]) -> Vec<String> {
    rows.iter().map(|row| row.label.clone()).collect()
}

/// The cursor row's label and whether the pointer is on it.
fn cursor(rows: &[probe::Shown]) -> Option<(String, bool)> {
    rows.iter()
        .find(|row| [FOCUS_TINT, style::theme::CURSOR_ROW_TEXT].contains(&row.color))
        .map(|row| (row.label.clone(), row.pointer))
}

fn window_display(app: &mut App) -> Display {
    let world = app.world_mut();
    world
        .query_filtered::<&Node, With<KeyItemWindow>>()
        .single(world)
        .unwrap()
        .display
}

#[test]
fn the_window_covers_the_compass_and_clock() {
    crate::hud::item_screen::assert_covers_compass_clock::<super::KeyItemWindow, _>(
        super::spawn_key_item_window,
    );
}

#[test]
fn categories_open_beside_the_commands_column() {
    let mut app = app(true);
    assert_eq!(window_display(&mut app), Display::None);
    open(&mut app, &[(MenuKind::KeyItemCategories, 0)]);
    assert_eq!(window_display(&mut app), Display::Flex);
    let rows = shown::<KeyItemWindowList>(&mut app);
    assert_eq!(
        labels(&rows),
        SECTIONS[..PAGE_ROWS]
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        cursor(&rows),
        Some(("Temporary Key Items".to_string(), true))
    );
    // Commands stays drawn, with Key Items in the cursor colour and no pointer.
    let commands = shown::<MainMenuPane>(&mut app);
    assert_eq!(cursor(&commands), Some(("Key Items".into(), false)));
}

#[test]
fn the_window_scrolls_one_row_past_its_page_and_resets_on_wrap() {
    let mut app = app(true);
    open(&mut app, &[(MenuKind::KeyItemCategories, PAGE_ROWS)]);
    let rows = shown::<KeyItemWindowList>(&mut app);
    assert_eq!(rows[0].label, "Permanent Key Items".to_string());
    assert_eq!(cursor(&rows), Some(("Claim Slips".to_string(), true)));
    // Down on the last row wraps the cursor; the page returns to the top.
    open(
        &mut app,
        &[(MenuKind::KeyItemCategories, SECTIONS.len() - 1)],
    );
    assert_eq!(
        shown::<KeyItemWindowList>(&mut app)[0].label,
        "Abyssea".to_string()
    );
    let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
        unreachable!()
    };
    stack.current_mut().unwrap().cursor = 0;
    app.update();
    let rows = shown::<KeyItemWindowList>(&mut app);
    assert_eq!(rows[0].label, "Temporary Key Items".to_string());
    assert_eq!(
        cursor(&rows),
        Some(("Temporary Key Items".to_string(), true))
    );
}

#[test]
fn an_empty_category_shows_its_text_without_a_cursor() {
    let mut app = app(true);
    open(
        &mut app,
        &[
            (MenuKind::KeyItemCategories, 0),
            (MenuKind::KeyItems { section: Some(0) }, 0),
        ],
    );
    let rows = shown::<KeyItemWindowList>(&mut app);
    assert_eq!(labels(&rows), [KEY_ITEMS_EMPTY]);
    assert_eq!(cursor(&rows), None);
    assert_eq!(
        cursor(&shown::<MainMenuPane>(&mut app)),
        Some(("Key Items".into(), false))
    );
}

/// The window with one owned, unseen key item and Examine open on it.
fn examining(top: MenuKind) -> App {
    let mut app = app(true);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .key_items = vec![1];
    open(
        &mut app,
        &[
            (MenuKind::KeyItemCategories, 0),
            (MenuKind::KeyItems { section: None }, 0),
            (top, 0),
        ],
    );
    app
}

/// The picture of each drawn row of the key item list.
fn row_art(app: &mut App) -> Vec<Option<LeadingArt>> {
    let world = app.world_mut();
    world
        .query_filtered::<&MenuList, With<KeyItemWindowList>>()
        .single(world)
        .unwrap()
        .rows
        .iter()
        .map(|row| row.leading_art)
        .collect()
}

#[test]
fn categories_and_seen_items_carry_the_bead_and_new_items_the_orb() {
    let mut app = app(true);
    {
        let snapshot = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
        snapshot.key_items = vec![1, 8];
        snapshot.key_items_seen = vec![8];
    }
    open(&mut app, &[(MenuKind::KeyItemCategories, 0)]);
    assert_eq!(row_art(&mut app), [Some(LeadingArt::Bead); PAGE_ROWS]);
    open(
        &mut app,
        &[
            (MenuKind::KeyItemCategories, 0),
            (MenuKind::KeyItems { section: None }, 0),
        ],
    );
    assert_eq!(
        labels(&shown::<KeyItemWindowList>(&mut app)),
        ["Zeruhn Report", "Airship Pass"]
    );
    assert_eq!(
        row_art(&mut app),
        [Some(LeadingArt::NewOrb), Some(LeadingArt::Bead)]
    );
}

fn slot_nodes(app: &mut App) -> Vec<(usize, Val, Val)> {
    let world = app.world_mut();
    world
        .query::<(&KeyItemWindowRow, &Node)>()
        .iter(world)
        .map(|(row, node)| (row.0, node.height, node.margin.left))
        .collect()
}

#[test]
fn the_examine_answers_stand_further_apart_than_the_rows() {
    let mut app = examining(MenuKind::KeyItemExamine { id: 1 });
    for (_, height, _) in slot_nodes(&mut app) {
        assert_eq!(height, EXAMINE_ROW_HEIGHT.val());
    }
}

/// The reference stands the question and its answers lower in the window than
/// the lists, with the answers further apart.
#[test]
fn the_examine_question_stands_lower_with_open_answers() {
    let mut app = examining(MenuKind::KeyItemExamine { id: 1 });
    assert_eq!(list_padding(&mut app).top, EXAMINE_TOP.val());
    for (slot, top) in slot_tops(&mut app) {
        let want = if slot == 0 {
            EXAMINE_ANSWER_GAP.val()
        } else {
            Val::ZERO
        };
        assert_eq!(top, want, "slot {slot}");
    }
    // A list keeps neither gap.
    open(&mut app, &[(MenuKind::KeyItemCategories, 0)]);
    assert_eq!(list_padding(&mut app).top, Val::ZERO);
    assert!(slot_tops(&mut app).iter().all(|&(_, top)| top == Val::ZERO));
}

fn list_padding(app: &mut App) -> UiRect {
    let world = app.world_mut();
    world
        .query_filtered::<&Node, With<KeyItemWindowList>>()
        .single(world)
        .unwrap()
        .padding
}

fn slot_tops(app: &mut App) -> Vec<(usize, Val)> {
    let world = app.world_mut();
    world
        .query::<(&KeyItemWindowRow, &Node)>()
        .iter(world)
        .map(|(row, node)| (row.0, node.margin.top))
        .collect()
}

/// The reference answers stand twice as far from the frame as the question
/// does.
#[test]
fn examine_answers_sit_right_of_the_question_and_inside_the_frame() {
    let mut app = examining(MenuKind::KeyItemExamine { id: 1 });
    let world = app.world_mut();
    let list = world
        .query_filtered::<&Node, With<KeyItemWindowList>>()
        .single(world)
        .unwrap()
        .padding
        .left;
    assert_eq!(list, QUESTION_INDENT.val());
    for (_, _, margin) in slot_nodes(&mut app) {
        assert_eq!(margin, style::space::MARGIN.times(1.5).val());
    }
}

#[test]
fn the_examine_prompt_replaces_the_list_inside_the_window() {
    let mut app = examining(MenuKind::KeyItemExamine { id: 1 });
    assert_eq!(window_display(&mut app), Display::Flex);
    let rows = shown::<KeyItemWindowList>(&mut app);
    assert_eq!(labels(&rows), ["Yes", "No"]);
    let selected: Vec<(&str, bool)> = rows
        .iter()
        .filter(|row| row.color == style::theme::CURSOR_ROW_TEXT)
        .map(|row| (row.label.as_str(), row.pointer))
        .collect();
    assert_eq!(selected, [("Yes", true)]);
    let world = app.world_mut();
    let list = world
        .query_filtered::<&MenuList, With<KeyItemWindowList>>()
        .single(world)
        .unwrap();
    assert_eq!(list.question.as_deref(), Some("Examine Zeruhn Report?"));
    // The general pane keeps off the right edge and Commands stays drawn.
    assert_eq!(
        cursor(&shown::<MainMenuPane>(&mut app)),
        Some(("Key Items".into(), false))
    );
}

/// Unlike the in-game question box, the reference stacks this question's Yes and
/// No as plain rows inside the key item window
/// (docs/fence-mogsafe-question-reference-frames-implement-084c-w412-20261225.json).
#[test]
fn the_examine_question_is_stacked_plain_rows_in_the_key_item_window() {
    let mut app = examining(MenuKind::KeyItemExamine { id: 1 });
    let world = app.world_mut();
    let (list, layout, node, children) = world
        .query_filtered::<(&MenuList, &AnswerLayout, &Node, &Children), With<KeyItemWindowList>>()
        .single(world)
        .unwrap();
    assert!(*layout == AnswerLayout::Stacked);
    assert_eq!(node.flex_direction, FlexDirection::Column);
    assert!(list.rows.iter().all(|row| !row.pill));
    let answers: Vec<Entity> = children.iter().collect();
    for child in answers {
        let Some(node) = world.get::<Node>(child) else {
            continue;
        };
        if world.get::<KeyItemWindowRow>(child).is_some() {
            assert_eq!(node.min_width, Val::ZERO);
            assert_eq!(node.margin.right, Val::ZERO);
        }
    }
}

fn list_entity(app: &mut App) -> Entity {
    app.world_mut()
        .query_filtered::<Entity, With<KeyItemWindowList>>()
        .single(app.world())
        .expect("one list")
}

/// The reference draws the answers in the upright list text with the selected one pink and
/// no bar; the lists keep the command face and take the same mark.
#[test]
fn every_page_takes_the_list_text_and_tints_the_cursor_row() {
    let list_size = style::text_font(style::text_size::LIST).font_size;
    let mut app = examining(MenuKind::KeyItemExamine { id: 1 });
    let list = list_entity(&mut app);
    let styles = probe::label_styles(app.world(), list);
    assert!(!styles.is_empty());
    for (size, _, menu_face, proportional) in styles {
        assert_eq!(size, list_size);
        assert!(!menu_face);
        assert!(proportional);
    }
    let spacings = probe::shown_label_spacings(app.world(), list);
    assert!(!spacings.is_empty());
    for spacing in spacings {
        assert_eq!(spacing, style::text_size::LIST_ROW_TRACKING_PX);
    }
    assert_eq!(
        app.world().get::<CursorRow>(list),
        Some(&CursorRow::Tinted(style::theme::CURSOR_ROW_TEXT))
    );

    open(&mut app, &[(MenuKind::KeyItemCategories, 0)]);
    for (size, _, menu_face, proportional) in probe::label_styles(app.world(), list) {
        assert_eq!(size, list_size);
        assert!(!menu_face);
        assert!(proportional);
    }
    assert_eq!(
        app.world().get::<CursorRow>(list),
        Some(&CursorRow::Tinted(style::theme::CURSOR_ROW_TEXT))
    );
}

#[test]
fn the_detail_shows_the_page_in_place_of_the_list() {
    fn displays(app: &mut App) -> (Display, Display) {
        let world = app.world_mut();
        let list = world
            .query_filtered::<&Node, With<KeyItemWindowList>>()
            .single(world);
        let list = list.expect("one list").display;
        let mut page = world.query_filtered::<&Node, With<KeyItemPage>>();
        (list, page.single(world).expect("one page").display)
    }
    let mut app = examining(MenuKind::KeyItemDetail { id: 1 });
    assert_eq!(displays(&mut app), (Display::None, Display::Flex));
    let rows = shown::<page::PageName>(&mut app);
    assert_eq!(rows[0].label, "Zeruhn Report");
    assert_eq!(cursor(&rows), None);
    open(&mut app, &[(MenuKind::KeyItemCategories, 0)]);
    assert_eq!(displays(&mut app), (Display::Flex, Display::None));
}

#[test]
fn without_the_plugin_the_general_pane_draws_the_categories() {
    let mut app = app(false);
    open(&mut app, &[(MenuKind::KeyItemCategories, 0)]);
    app.world_mut().resource_mut::<DynamicMenu>().rows =
        menu::key_item_category_rows(Some(app.world().resource::<KeyItemDescriptions>()));
    app.update();
    let rows = shown::<MainMenuPane>(&mut app);
    assert_eq!(rows[0].label, "Temporary Key Items");
    assert_eq!(cursor(&rows), Some(("Temporary Key Items".into(), true)));
}

/// The orb follows the snapshot's seen set by id, not the row label.
#[test]
fn unseen_rows_come_from_the_seen_set() {
    let snap = kuluu_snapshot::SceneSnapshot {
        key_items: vec![1, 2],
        key_items_seen: vec![1],
        ..Default::default()
    };
    assert_eq!(
        unseen_rows(MenuKind::KeyItems { section: None }, &snap, None),
        [false, true]
    );
    assert!(unseen_rows(MenuKind::KeyItemCategories, &snap, None).is_empty());
}

/// The window on a full section list over a chat log.
fn laid_out(window: UVec2, scale: f32) -> App {
    let mut app = crate::hud::row_budget_probe::app(window, scale);
    app.add_plugins(kuluu_render_core::client_settings::ClientSettingsPlugin)
        .init_resource::<crate::hud::HudPanels>()
        .init_resource::<crate::hud::network_status::NetStatusVisible>()
        .init_resource::<SceneState>()
        .init_resource::<DynamicMenu>()
        .init_resource::<KeyItemViewport>()
        .insert_resource(KeyItemDescriptions(KeyItemTextTable::from_parts(
            Default::default(),
            SECTIONS.iter().map(|s| s.to_string()).collect(),
        )))
        .insert_resource(InputMode::World)
        .add_systems(Startup, spawn_key_item_window)
        .add_systems(Update, update_key_item_window.before(MenuListSet));
    #[cfg(not(target_arch = "wasm32"))]
    app.init_resource::<kuluu_render_core::audio_state::AudioMuteState>();
    probe::add_draw(&mut app);
    app
}

/// The list draws whole rows clear of the log, pages with them and keeps the
/// cursor's row on the page; at scale 1 it keeps its full page.
#[test]
fn the_list_stays_clear_of_the_log_at_each_size_and_scale() {
    use crate::hud::row_budget_probe::{assert_rows_clear, cases, rects, settle};
    for (window, scale) in cases() {
        let mut app = laid_out(window, scale);
        for cursor in [0, SECTIONS.len() - 1, 0] {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::KeyItemCategories);
            stack.current_mut().unwrap().cursor = cursor;
            app.insert_resource(InputMode::Menu(stack));
            settle(&mut app);
            let case = format!("{window} x{scale} cursor {cursor}");
            let frame = rects::<With<KeyItemWindow>>(&mut app)[0];
            let rows = rects::<With<KeyItemWindowRow>>(&mut app);
            let pitch = KEY_ITEM_ROW_HEIGHT.pt() * scale;
            assert_rows_clear(&mut app, frame, &rows, pitch, &case);
            let visible = app
                .world_mut()
                .query::<&RowBudget>()
                .single(app.world())
                .unwrap()
                .visible();
            assert_eq!(rows.len(), visible, "{case}");
            let start = app.world().resource::<KeyItemViewport>().start;
            assert!(
                (start..start + visible).contains(&cursor),
                "{case}: {start}"
            );
            let paged = app
                .world()
                .resource::<DynamicMenu>()
                .page_rows(MenuKind::KeyItemCategories);
            if scale == 1.0 {
                assert_eq!(visible, PAGE_ROWS, "{case}");
                assert_eq!(
                    paged,
                    menu::list_page_rows(MenuKind::KeyItemCategories),
                    "{case}"
                );
            } else if visible < PAGE_ROWS {
                assert_eq!(paged, visible, "{case}");
            }
        }
    }
}
