//! The Compact 1 key layout preview on Misc. 2 > Keyboard Size.
//!
//! The reference shows this panel only while the cursor rests on the
//! Compact 1 option, whichever option is applied. It covers the lower part
//! of the page window, starting near the control column and overhanging the
//! window's right edge. The content below is read from the reference frame
//! (docs/config-page-observations.md, Misc. 2): movement keys at the left,
//! camera keys at the right, and the shortcut commands between them.

use bevy::prelude::*;

use super::ConfigPageIdExt;
use super::{open_field_page, ConfigKey, ConfigPageCursors, ConfigPageId};
use crate::hud::chrome::{menu_frame, opaque_plate};
use crate::hud::style::{self, text_size, theme, Length};
use kuluu_render_ui::input_mode::InputMode;

/// The option of the Keyboard Size row that shows the preview.
const COMPACT_1_OPTION: usize = 1;

/// Placement inside the page window. The reference panel starts about 84 px
/// right of the window edge, ends about 11 px above its bottom and is about
/// 345 px wide, so it overhangs the 360 pt window.
const LEFT: Length = Length::points(84.0);
const BOTTOM: Length = Length::points(11.0);
const WIDTH: Length = Length::points(345.0);

const KEY_SIZE: Length = Length::points(12.0);
const WIDE_KEY_WIDTH: Length = Length::points(52.0);
const KEY_GAP: Length = Length::points(2.0);
const LABEL_GAP: Length = Length::points(3.0);
const ROW_GAP: Length = Length::points(3.0);
const COLUMN_GAP: Length = Length::points(6.0);
const SECTION_GAP: Length = Length::points(6.0);
const HAIRLINE: Length = Length::points(1.0);
const LABEL_SIZE: Length = text_size::TITLE;

const KEY_FILL: Color = Color::srgb_u8(98, 108, 178);
const KEY_EDGE: Color = Color::srgb_u8(41, 46, 87);

/// One labelled group of key caps. A cap wider than one letter draws as a
/// pill, like the reference "space" key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct KeyEntry {
    pub keys: &'static [&'static str],
    pub label: &'static str,
}

const fn entry(keys: &'static [&'static str], label: &'static str) -> KeyEntry {
    KeyEntry { keys, label }
}

const NONE: KeyEntry = entry(&[], "");

/// Column headings over the movement and camera keys.
pub(super) const HEADINGS: [&str; 2] = ["Move", "Move Camera/Cursor"];

/// Three rows of four columns: movement keys, two command columns, camera
/// keys.
pub(super) const GRID: [[KeyEntry; 4]; 3] = [
    [
        entry(&["W"], ""),
        entry(&["R"], "Autorun"),
        entry(&["Y"], "Confirm"),
        entry(&["I"], ""),
    ],
    [
        entry(&["A", "S", "D"], ""),
        entry(&["F"], "Select Window"),
        entry(&["H"], "Heal"),
        entry(&["J", "K", "L"], ""),
    ],
    [
        NONE,
        entry(&["V"], "Change View"),
        entry(&["N"], "Cancel"),
        entry(&[",", "."], "Zoom"),
    ],
];

/// Below the grid: a left and a right column of commands.
pub(super) const LOWER_LEFT: [KeyEntry; 2] = [
    entry(&["Z"], "Toggle Walk/Run"),
    entry(&["space"], "Open Input Window"),
];
pub(super) const LOWER_RIGHT: [KeyEntry; 3] = [
    entry(&["-"], "Open Menu"),
    entry(&["["], "Screenshot"),
    entry(&["]"], "Hide Windows"),
];

#[derive(Component)]
pub struct KeyboardLayoutPreview;

/// Spawns the hidden preview as a child of the page window.
pub(super) fn spawn(window: &mut ChildSpawnerCommands) {
    let (mut node, background, border) = menu_frame();
    node.position_type = PositionType::Absolute;
    node.left = LEFT.val();
    node.bottom = BOTTOM.val();
    node.width = WIDTH.val();
    node.row_gap = ROW_GAP.val();
    window
        .spawn((
            KeyboardLayoutPreview,
            node,
            background,
            border,
            GlobalZIndex(style::WINDOW_Z + 1),
            Visibility::Hidden,
            bevy::picking::Pickable::IGNORE,
        ))
        .with_children(|panel| {
            // The reference panel hides the rows it overlaps; the frame fill
            // alone lets them show through.
            panel.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::ZERO,
                    right: Val::ZERO,
                    top: Val::ZERO,
                    bottom: Val::ZERO,
                    ..default()
                },
                opaque_plate().0,
                bevy::picking::Pickable::IGNORE,
            ));
            panel
                .spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                })
                .with_children(|row| {
                    for heading in HEADINGS {
                        row.spawn(label(heading));
                    }
                });
            panel
                .spawn(Node {
                    display: Display::Grid,
                    grid_template_columns: vec![
                        RepeatedGridTrack::auto(1),
                        RepeatedGridTrack::flex(2, 1.0),
                        RepeatedGridTrack::auto(1),
                    ],
                    row_gap: ROW_GAP.val(),
                    column_gap: COLUMN_GAP.val(),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|grid| {
                    for row in &GRID {
                        for (column, item) in row.iter().enumerate() {
                            // Key-only cells centre their caps, like the
                            // reference W over A S D.
                            let centred = item.label.is_empty() && column != 1 && column != 2;
                            spawn_entry(grid, item, centred);
                        }
                    }
                });
            panel
                .spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    margin: UiRect::top(SECTION_GAP.val()),
                    ..default()
                })
                .with_children(|lower| {
                    for column in [&LOWER_LEFT[..], &LOWER_RIGHT[..]] {
                        lower
                            .spawn(Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: ROW_GAP.val(),
                                ..default()
                            })
                            .with_children(|column_node| {
                                for item in column {
                                    spawn_entry(column_node, item, false);
                                }
                            });
                    }
                });
        });
}

fn label(text: &str) -> impl Bundle {
    (
        Text::new(text),
        style::text_font(LABEL_SIZE),
        TextColor(theme::TEXT),
        style::text_outline(),
        TextLayout::no_wrap(),
        bevy::picking::Pickable::IGNORE,
    )
}

fn spawn_entry(parent: &mut ChildSpawnerCommands, item: &KeyEntry, centred: bool) {
    parent
        .spawn(Node {
            align_items: AlignItems::Center,
            justify_content: if centred {
                JustifyContent::Center
            } else {
                JustifyContent::FlexStart
            },
            column_gap: KEY_GAP.val(),
            ..default()
        })
        .with_children(|row| {
            for key in item.keys {
                let wide = key.chars().count() > 1;
                row.spawn((
                    Node {
                        min_width: if wide { WIDE_KEY_WIDTH } else { KEY_SIZE }.val(),
                        height: KEY_SIZE.val(),
                        border: UiRect::all(HAIRLINE.val()),
                        border_radius: BorderRadius::all(Val::Percent(50.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        ..default()
                    },
                    BackgroundColor(KEY_FILL),
                    BorderColor::all(KEY_EDGE),
                ))
                .with_child(label(key));
            }
            if !item.label.is_empty() {
                row.spawn((
                    Node {
                        margin: UiRect::left(LABEL_GAP.val()),
                        ..default()
                    },
                    label(item.label),
                ));
            }
        });
}

/// Whether the cursor rests on Keyboard Size > Compact 1 of an open Misc. 2.
pub(super) fn wanted(mode: &InputMode, cursors: &ConfigPageCursors) -> bool {
    let Some(page) = open_field_page(mode).filter(|page| *page == ConfigPageId::Misc2) else {
        return false;
    };
    let cursor = cursors.get(page);
    page.page()
        .fields()
        .position(|field| field.key == ConfigKey::KEYBOARD_SIZE)
        .is_some_and(|field| cursor.field == field && cursor.option == COMPACT_1_OPTION)
}

pub(super) fn show_keyboard_preview(
    mode: Res<InputMode>,
    cursors: Res<ConfigPageCursors>,
    mut preview: Query<&mut Visibility, With<KeyboardLayoutPreview>>,
) {
    let want = if wanted(&mode, &cursors) {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut preview {
        visibility.set_if_neq(want);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ConfigPagePresenterPlugin, PageCursor};
    use super::*;
    use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

    #[test]
    fn the_preview_backs_its_rows_with_an_opaque_plate() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(spawn);
        });
        app.update();
        let want = opaque_plate().0;
        let world = app.world_mut();
        let mut fills = world.query::<&BackgroundColor>();
        assert!(fills.iter(world).any(|fill| *fill == want));
    }

    fn app(page: ConfigPageId) -> App {
        let mut app = App::new();
        app.add_plugins(ConfigPagePresenterPlugin::new(Startup));
        let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
        stack.push(MenuKind::ConfigPage(page));
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        app.update();
        app
    }

    fn set_cursor(app: &mut App, page: ConfigPageId, field: usize, option: usize) {
        *app.world_mut()
            .resource_mut::<ConfigPageCursors>()
            .get_mut(page) = PageCursor {
            field,
            option,
            grabbed: false,
        };
        app.update();
    }

    fn shown(app: &mut App) -> bool {
        let mut query = app
            .world_mut()
            .query_filtered::<&Visibility, With<KeyboardLayoutPreview>>();
        let visibility: Vec<_> = query.iter(app.world()).copied().collect();
        assert_eq!(visibility.len(), 1, "one preview under the page window");
        visibility[0] == Visibility::Inherited
    }

    fn keyboard_size_field() -> usize {
        ConfigPageId::Misc2
            .page()
            .fields()
            .position(|field| field.key == ConfigKey::KEYBOARD_SIZE)
            .unwrap()
    }

    #[test]
    fn only_the_compact_1_cursor_shows_the_preview() {
        let mut app = app(ConfigPageId::Misc2);
        assert!(!shown(&mut app), "hidden on the first field");
        let field = keyboard_size_field();
        for (option, want) in [(0, false), (1, true), (2, false)] {
            set_cursor(&mut app, ConfigPageId::Misc2, field, option);
            assert_eq!(shown(&mut app), want, "option {option}");
        }
        set_cursor(&mut app, ConfigPageId::Misc2, field + 1, 1);
        assert!(!shown(&mut app), "leaving the row hides it");
    }

    #[test]
    fn the_same_cursor_on_another_page_shows_nothing() {
        let mut app = app(ConfigPageId::Misc);
        set_cursor(&mut app, ConfigPageId::Misc, keyboard_size_field(), 1);
        assert!(!shown(&mut app));
    }

    #[test]
    fn the_preview_draws_the_observed_compact_1_keys() {
        let mut app = app(ConfigPageId::Misc2);
        let mut query = app.world_mut().query::<&Text>();
        let texts: Vec<String> = query.iter(app.world()).map(|t| t.0.clone()).collect();
        for want in [
            "Move",
            "Move Camera/Cursor",
            "Autorun",
            "Select Window",
            "Heal",
            "Change View",
            "Toggle Walk/Run",
            "Open Input Window",
            "space",
            "Hide Windows",
            "J",
            "K",
            "L",
        ] {
            assert!(texts.iter().any(|t| t == want), "missing {want}");
        }
    }
}
