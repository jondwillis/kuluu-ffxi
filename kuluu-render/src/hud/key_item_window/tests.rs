use bevy::prelude::*;
use ffxi_dat::KeyItemTextTable;

use super::*;
use crate::hud::menu::MainMenuPane;
use crate::hud::menu_cell_art::FOCUS_TINT;
use crate::hud::menu_list::probe;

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
    app.init_resource::<crate::graphics_settings::GraphicsSettings>()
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
    app.init_resource::<crate::audio::AudioMuteState>();
    app.add_systems(Startup, menu::spawn_main_menu)
        .add_systems(Update, menu::update_main_menu.before(MenuListSet));
    if with_window {
        app.world_mut().resource_mut::<DynamicMenu>().key_item_window = true;
        app.init_resource::<KeyItemViewport>()
            .add_systems(Startup, spawn_key_item_window)
            .add_systems(Update, update_key_item_window.before(MenuListSet));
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
        .find(|row| row.color == FOCUS_TINT)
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
            .map(|s| format!("{BULLET}{s}"))
            .collect::<Vec<_>>()
    );
    assert_eq!(cursor(&rows), Some((format!("{BULLET}Temporary Key Items"), true)));
    // Commands stays drawn, with Key Items in the cursor colour and no pointer.
    let commands = shown::<MainMenuPane>(&mut app);
    assert_eq!(cursor(&commands), Some(("Key Items".into(), false)));
}

#[test]
fn the_window_scrolls_one_row_past_its_page_and_resets_on_wrap() {
    let mut app = app(true);
    open(&mut app, &[(MenuKind::KeyItemCategories, PAGE_ROWS)]);
    let rows = shown::<KeyItemWindowList>(&mut app);
    assert_eq!(rows[0].label, format!("{BULLET}Permanent Key Items"));
    assert_eq!(cursor(&rows), Some((format!("{BULLET}Claim Slips"), true)));
    // Down on the last row wraps the cursor; the page returns to the top.
    open(&mut app, &[(MenuKind::KeyItemCategories, SECTIONS.len() - 1)]);
    assert_eq!(
        shown::<KeyItemWindowList>(&mut app)[0].label,
        format!("{BULLET}Abyssea")
    );
    let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
        unreachable!()
    };
    stack.current_mut().unwrap().cursor = 0;
    app.update();
    let rows = shown::<KeyItemWindowList>(&mut app);
    assert_eq!(rows[0].label, format!("{BULLET}Temporary Key Items"));
    assert_eq!(cursor(&rows), Some((format!("{BULLET}Temporary Key Items"), true)));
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

#[test]
fn the_examine_prompt_keeps_its_list_in_the_window_without_the_pointer() {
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
            (MenuKind::KeyItemExamine { id: 1 }, 0),
        ],
    );
    let rows = shown::<KeyItemWindowList>(&mut app);
    assert_eq!(rows.len(), 1);
    assert!(cursor(&rows).is_some_and(|(_, pointer)| !pointer));
    // The general pane draws the prompt, not Commands.
    assert!(!labels(&shown::<MainMenuPane>(&mut app)).contains(&"Key Items".to_string()));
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
