use bevy::prelude::*;
use ffxi_dat::menu_layout::{MenuElement, MenuLinks};

use super::model::KeyboardLayout;
use super::view::{
    key_fill, row_tracks, KeyCell, KeyboardTitleRow, KeyboardWindow, FRAME_BORDER, KEY_DIAMETER,
};
use super::*;
use crate::hud::chat_input::{ChatInputBar, INPUT_HEIGHT_PX};
use crate::hud::chrome::{PanelChrome, TitleRow, TitleRule};
use crate::hud::menu_field::MenuField;
use crate::hud::menu_list::ROW_HEIGHT;
use crate::hud::style::{points_of, pt, software_keyboard as art, space, text_size, window_frame};

/// Elements placed and linked as a five by fifteen grid with two keys beside
/// the top row and one beside each other row, plus one hidden element.
fn elements() -> Vec<MenuElement> {
    let mut places: Vec<(u16, u16, u16)> = Vec::new();
    for row in 0..5u16 {
        let y = 5 + row * 16;
        places.extend((0..15u16).map(|column| (25 + column * 16, y, 16)));
        match row {
            0 => places.extend([(265, y, 24), (290, y, 23)]),
            1 => places.push((265, y, 24)),
            _ => places.push((265, y, 48)),
        }
    }
    let id = |index: usize| index as u8 + 1;
    let len = places.len();
    let mut elements: Vec<MenuElement> = places
        .iter()
        .enumerate()
        .map(|(index, &(x, y, width))| MenuElement {
            id: id(index),
            x,
            y,
            width,
            height: 16,
            links: Some(MenuLinks {
                left: id((index + len - 1) % len),
                right: id((index + 1) % len),
                up: id(0),
                down: id(len - 1),
            }),
        })
        .collect();
    elements.push(MenuElement {
        id: 200,
        x: 336,
        y: 0,
        width: 32,
        height: 15,
        links: None,
    });
    elements
}

fn layout() -> KeyboardLayout {
    KeyboardLayout::from_elements(&elements()).unwrap()
}

fn cursor_on(state: &mut SoftwareKeyboardState, layout: &KeyboardLayout, action: KeyAction) {
    for _ in 0..layout.keys.len() {
        if layout.keys[state.cursor()].action == action {
            return;
        }
        state.press(
            SoftwareKeyboardPress::Move(KeyboardDirection::Right),
            layout,
        );
    }
    panic!("no key {action:?}");
}

fn select(action: KeyAction) -> (SoftwareKeyboardState, Option<TextEntryAction>) {
    let layout = layout();
    let mut state = SoftwareKeyboardState::default();
    state.open(KeyboardOwner::Chat);
    cursor_on(&mut state, &layout, action);
    let sent = state.press(SoftwareKeyboardPress::Select, &layout);
    (state, sent)
}

#[test]
fn keys_take_their_legends_in_reading_order() {
    let layout = layout();
    let row = |row: usize| -> String {
        layout
            .keys
            .iter()
            .filter(|k| k.row == row)
            .map(|k| k.action.legend(false))
            .collect()
    };
    assert_eq!(row(0), "1234567890.,'\"&\u{2190}\u{2261}");
    assert_eq!(row(1), "abcdefghijklm@#TAB");
    assert_eq!(row(2), "nopqrstuvwxyz()SHIFT");
    assert!(row(3).ends_with("[]SPACE"));
    assert!(row(4).ends_with("!?\u{21b5}"));
    assert_eq!(layout.columns.len(), 18, "the hidden element adds no track");
    assert_eq!(layout.rows, [16; 5]);
}

#[test]
fn a_record_with_a_missing_key_builds_no_keyboard() {
    let mut short = elements();
    short.remove(20);
    assert_eq!(KeyboardLayout::from_elements(&short), None);
    assert_eq!(KeyboardLayout::from_elements(&[]), None);
}

#[test]
fn each_key_sends_its_text_entry_action() {
    for (key, sent) in [
        (
            KeyAction::Character('&'),
            TextEntryAction::Insert("&".into()),
        ),
        (KeyAction::Space, TextEntryAction::Insert(" ".into())),
        (KeyAction::Backspace, TextEntryAction::Backspace),
        (KeyAction::Phrases, TextEntryAction::AutoTranslate),
        (KeyAction::Tab, TextEntryAction::AutoTranslate),
    ] {
        let (state, got) = select(key);
        assert_eq!(got, Some(sent), "{key:?}");
        assert_eq!(state.owner(), Some(KeyboardOwner::Chat), "{key:?}");
    }
}

#[test]
fn a_dim_key_sends_nothing_and_shift_raises_letters() {
    assert_eq!(select(KeyAction::Character('é')).1, None);
    let layout = layout();
    let (mut state, sent) = select(KeyAction::Shift);
    assert_eq!(sent, None);
    cursor_on(&mut state, &layout, KeyAction::Character('q'));
    assert_eq!(
        state.press(SoftwareKeyboardPress::Select, &layout),
        Some(TextEntryAction::Insert("Q".into()))
    );
}

#[test]
fn enter_and_cancel_close_the_keyboard() {
    let (state, sent) = select(KeyAction::Enter);
    assert_eq!(sent, Some(TextEntryAction::Commit));
    assert_eq!(state.owner(), None);
    assert!(!state.captures_pad);

    let layout = layout();
    let mut state = SoftwareKeyboardState::default();
    state.open(KeyboardOwner::MacroLine);
    assert_eq!(
        state.press(SoftwareKeyboardPress::Cancel, &layout),
        Some(TextEntryAction::Cancel)
    );
    assert_eq!(state.owner(), None);
    assert_eq!(state.press(SoftwareKeyboardPress::Select, &layout), None);
}

#[test]
fn the_cursor_follows_the_record_links() {
    let layout = layout();
    let mut state = SoftwareKeyboardState::default();
    state.open(KeyboardOwner::Chat);
    let go = |state: &mut SoftwareKeyboardState, direction| {
        state.press(SoftwareKeyboardPress::Move(direction), &layout);
        state.cursor()
    };
    assert_eq!(state.cursor(), 0);
    assert_eq!(go(&mut state, KeyboardDirection::Left), 80);
    assert_eq!(go(&mut state, KeyboardDirection::Right), 0);
    assert_eq!(go(&mut state, KeyboardDirection::Down), 80);
    assert_eq!(go(&mut state, KeyboardDirection::Up), 0);
}

#[test]
fn the_window_lives_only_while_the_keyboard_is_open() {
    let mut app = App::new();
    app.add_plugins(SoftwareKeyboardViewPlugin);
    app.world_mut().resource_mut::<SoftwareKeyboardLayout>().0 = Some(layout());
    let stack = app.world_mut().spawn(Node::default()).id();
    app.world_mut().spawn((ChatInputBar, ChildOf(stack)));
    let count = |app: &mut App| {
        let world = app.world_mut();
        let windows = world.query::<&KeyboardWindow>().iter(world).count();
        let keys = world.query::<&KeyCell>().iter(world).count();
        (windows, keys)
    };
    app.update();
    assert_eq!(count(&mut app), (0, 0));
    app.world_mut()
        .resource_mut::<SoftwareKeyboardState>()
        .open(KeyboardOwner::Chat);
    app.update();
    app.update();
    assert_eq!(count(&mut app), (1, 81));
    app.world_mut()
        .resource_mut::<SoftwareKeyboardState>()
        .close();
    app.update();
    assert_eq!(count(&mut app), (0, 0));
}

/// The app with the keyboard open over a chat line.
fn open_window() -> App {
    let mut app = App::new();
    app.add_plugins(SoftwareKeyboardViewPlugin);
    app.world_mut().resource_mut::<SoftwareKeyboardLayout>().0 = Some(layout());
    let stack = app.world_mut().spawn(Node::default()).id();
    app.world_mut().spawn((ChatInputBar, ChildOf(stack)));
    app.world_mut()
        .resource_mut::<SoftwareKeyboardState>()
        .open(KeyboardOwner::Chat);
    app.update();
    app.update();
    app
}

#[test]
fn the_window_wears_menu_chrome_at_the_reference_size() {
    let mut app = open_window();
    let world = app.world_mut();
    let mut windows =
        world.query_filtered::<(&Node, &PanelChrome, &Children), With<KeyboardWindow>>();
    let (frame, chrome, children) = windows.single(world).unwrap();
    assert!(chrome.is_menu_window());
    let points = |val: Val| points_of(val).unwrap();
    assert_eq!(frame.border, window_frame().0.border);
    assert_eq!(frame.border, UiRect::all(px(FRAME_BORDER)));
    let grid = children
        .iter()
        .filter_map(|child| world.get::<Node>(child))
        .find(|node| node.display == Display::Grid)
        .unwrap();
    let near = |got: f32, want: f32| assert!((got - want).abs() < 0.01, "{got} is not {want}");
    let outer =
        |a: Val, size: Val, b: Val| FRAME_BORDER * 2.0 + points(a) + points(size) + points(b);
    let padding = frame.padding;
    near(outer(padding.left, grid.width, padding.right), 334.0);
    assert_eq!(grid.height, Val::Auto, "the grid sizes to its rows");
    assert_eq!(grid.grid_template_rows, row_tracks(5));
    let rows = pt(5.0 * ROW_HEIGHT.pt());
    near(outer(padding.top, rows, padding.bottom), 88.0);
    near(FRAME_BORDER + points(padding.left), 25.0);
    near(FRAME_BORDER + points(padding.top), 5.0);
}

#[test]
fn every_key_fits_its_row() {
    let mut app = open_window();
    let world = app.world_mut();
    let mut cells = world.query_filtered::<&Node, With<KeyCell>>();
    for node in cells.iter(world) {
        assert_eq!(node.height, KEY_DIAMETER.val());
        assert_eq!(node.margin, UiRect::all(space::BADGE_OVERLAP.val()));
    }
    assert_eq!(
        KEY_DIAMETER.pt() + 2.0 * space::BADGE_OVERLAP.pt(),
        ROW_HEIGHT.pt()
    );
}

#[test]
fn tab_is_as_wide_as_the_wide_keys_and_holds_its_label() {
    let layout = layout();
    let key = |action: KeyAction| *layout.keys.iter().find(|k| k.action == action).unwrap();
    let (tab, shift) = (key(KeyAction::Tab), key(KeyAction::Shift));
    assert_eq!((tab.column, tab.span), (shift.column, shift.span));
    assert_eq!(tab.column + tab.span, layout.columns.len());
    let width: u16 = layout.columns[tab.column..][..tab.span].iter().sum();
    let room = f32::from(width) - 2.0 * space::BADGE_OVERLAP.pt();
    let label = kuluu_render_ui::ui_font::text_width_px("TAB", text_size::NAME.pt());
    assert!(label <= room, "{label} does not fit {room}");
}

#[test]
fn the_window_stands_above_the_chat_input_where_the_record_places_it() {
    let mut app = open_window();
    let world = app.world_mut();
    let mut windows = world.query_filtered::<&Node, With<KeyboardWindow>>();
    let frame = windows.single(world).unwrap();
    let above_stack = INPUT_HEIGHT_PX + art::ABOVE_CHAT_INPUT.pt();
    assert_eq!(frame.bottom, pt(above_stack));
    // The recorded frame ends at row 670 of 720.
    assert_eq!(720.0 - space::BOTTOM.pt() - above_stack, 670.0);
}

#[test]
fn the_title_stands_on_the_top_rule_toward_its_right_end() {
    let mut app = open_window();
    let world = app.world_mut();
    let mut rows = world.query_filtered::<&Children, (With<KeyboardTitleRow>, With<TitleRow>)>();
    let children = rows.single(world).unwrap();
    let rules: Vec<&Node> = children
        .iter()
        .filter(|&child| world.get::<TitleRule>(child).is_some())
        .map(|child| world.get::<Node>(child).unwrap())
        .collect();
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].flex_grow, 1.0);
    assert_eq!(rules[1].flex_grow, 0.0);
    assert_eq!(rules[1].flex_basis, art::TITLE_TAIL.val());
}

#[test]
fn only_the_cursor_key_takes_the_shared_pointer_and_the_tint() {
    let mut app = open_window();
    app.world_mut()
        .resource_mut::<SoftwareKeyboardState>()
        .press(
            SoftwareKeyboardPress::Move(KeyboardDirection::Right),
            &layout(),
        );
    app.update();
    let layout = layout();
    let world = app.world_mut();
    for (cell, field, fill) in world
        .query::<(&KeyCell, &MenuField, &BackgroundGradient)>()
        .iter(world)
    {
        let cursor = cell.0 == 1;
        assert_eq!((field.lit, field.pointed), (cursor, cursor), "{}", cell.0);
        assert_eq!(*fill, key_fill(layout.keys[cell.0].action, cursor));
    }
    assert_ne!(
        key_fill(KeyAction::Character('2'), true),
        key_fill(KeyAction::Character('2'), false)
    );
    assert_ne!(
        key_fill(KeyAction::Character('é'), false),
        key_fill(KeyAction::Character('e'), false)
    );
}
