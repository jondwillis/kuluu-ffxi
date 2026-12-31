//! The window: menu chrome around a CSS grid. The record's units are points;
//! the grid takes its column widths from the record and its row pitch from the
//! menu lists, and the frame sizes to the grid.

use bevy::prelude::*;

use super::model::{
    KeyAction, KeyboardLayout, KeyboardOwner, SoftwareKey, SoftwareKeyboardLayout,
    SoftwareKeyboardState,
};
use crate::hud::chat_input::{ChatInputBar, MODE_TAB_TOP_PX};
use crate::hud::chrome::{self, TitleRule};
use crate::hud::macro_editor::EditWindowRoot;
use crate::hud::menu_cell_art::{self, FOCUS_TINT};
use crate::hud::menu_field::{self, MenuField, MenuFieldKind};
use crate::hud::menu_list;
use crate::hud::style::{self, pt, software_keyboard as art, space, text_size, theme, Length};
use crate::hud::window_effect::WindowIdentity;

/// The reference titles the window so.
const TITLE: &str = "Keyboard";
/// The width of the shared menu frame's border, which the measured insets
/// include.
pub(super) const FRAME_BORDER: f32 = 1.0;
/// A key fills its row pitch but for the gap to the rows above and below.
pub(super) const KEY_DIAMETER: Length =
    menu_list::ROW_HEIGHT.plus(space::BADGE_OVERLAP.times(-2.0));

#[derive(Component)]
pub(super) struct KeyboardWindow {
    owner: KeyboardOwner,
}

#[derive(Component)]
pub(super) struct KeyboardTitleRow;

/// The index of a key in the layout.
#[derive(Component, Clone, Copy)]
pub(super) struct KeyCell(pub usize);

#[derive(Component, Clone, Copy)]
pub(super) struct KeyLegend(pub usize);

fn units(tracks: &[u16]) -> f32 {
    tracks.iter().map(|&t| f32::from(t)).sum()
}

/// Fixed tracks, so that a tall legend cannot grow the grid past the frame.
fn column_tracks(widths: &[u16]) -> Vec<RepeatedGridTrack> {
    widths
        .iter()
        .map(|&t| RepeatedGridTrack::rem(1, Length::points(f32::from(t)).rem()))
        .collect()
}

pub(super) fn row_tracks(rows: usize) -> Vec<RepeatedGridTrack> {
    RepeatedGridTrack::rem(
        u16::try_from(rows).unwrap_or(u16::MAX),
        menu_list::ROW_HEIGHT.rem(),
    )
}

fn placement(key: &SoftwareKey) -> (GridPlacement, GridPlacement) {
    let line = |track: usize| i16::try_from(track + 1).unwrap_or(i16::MAX);
    let span = u16::try_from(key.span).unwrap_or(1);
    (
        GridPlacement::start_span(line(key.column), span),
        GridPlacement::start(line(key.row)),
    )
}

/// Spawns the window of the open keyboard under its owner's line and despawns
/// it when the keyboard closes.
pub(super) fn sync_window(
    mut commands: Commands,
    state: Res<SoftwareKeyboardState>,
    layout: Res<SoftwareKeyboardLayout>,
    windows: Query<(Entity, &KeyboardWindow)>,
    chat_bars: Query<&ChildOf, With<ChatInputBar>>,
    editors: Query<Entity, With<EditWindowRoot>>,
) {
    let want = state.owner().filter(|_| layout.0.is_some());
    let mut shown = false;
    for (entity, window) in &windows {
        if Some(window.owner) == want && !shown && !layout.is_changed() {
            shown = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    let (Some(owner), Some(layout), false) = (want, layout.0.as_ref(), shown) else {
        return;
    };
    // The reference draws the window above the chat input line's mode tab, and
    // under the macro editor's lines.
    let (parent, top, bottom) = match owner {
        KeyboardOwner::Chat => {
            let Ok(stack) = chat_bars.single() else {
                return;
            };
            (Some(stack.parent()), Val::Auto, pt(MODE_TAB_TOP_PX))
        }
        KeyboardOwner::MacroLine => {
            let Ok(editor) = editors.single() else {
                return;
            };
            (Some(editor), Val::Percent(100.0), Val::Auto)
        }
        // The reference's place over these fields is unread: the keyboard takes the chat line's.
        KeyboardOwner::Field => (None, Val::Auto, pt(MODE_TAB_TOP_PX)),
    };
    spawn_window(&mut commands, parent, top, bottom, owner, layout);
}

fn spawn_window(
    commands: &mut Commands,
    parent: Option<Entity>,
    top: Val,
    bottom: Val,
    owner: KeyboardOwner,
    layout: &KeyboardLayout,
) {
    let (mut frame, fill, border) = chrome::menu_frame();
    frame.position_type = PositionType::Absolute;
    frame.left = Val::ZERO;
    frame.top = top;
    frame.bottom = bottom;
    frame.padding = frame_padding(layout);
    let mut window = commands.spawn((
        KeyboardWindow { owner },
        WindowIdentity::numbered("software-keyboard", owner as u64),
        frame,
        fill,
        border,
        GlobalZIndex(style::WINDOW_Z),
    ));
    if let Some(parent) = parent {
        window.insert(ChildOf(parent));
    }
    window.with_children(|window| {
        let title = chrome::spawn_title_row(window, |row| style::spawn_title(row, (), TITLE));
        window.commands().entity(title).insert(KeyboardTitleRow);
        window
            .spawn(Node {
                display: Display::Grid,
                width: pt(units(&layout.columns)),
                grid_template_columns: column_tracks(&layout.columns),
                grid_template_rows: row_tracks(layout.rows.len()),
                ..default()
            })
            .with_children(|grid| {
                for (index, key) in layout.keys.iter().enumerate() {
                    spawn_key(grid, index, key);
                }
            });
    });
}

fn frame_padding(layout: &KeyboardLayout) -> UiRect {
    let inside = |outer: f32| pt((outer - FRAME_BORDER).max(0.0));
    UiRect {
        left: inside(f32::from(layout.origin.0)),
        top: inside(f32::from(layout.origin.1)),
        right: inside(art::END.pt()),
        bottom: inside(art::FOOT.pt()),
    }
}

/// A key is a shared field box, so it takes the shared pointer, with the
/// shaded round fill of the menu lists' icons.
fn spawn_key(grid: &mut ChildSpawnerCommands, index: usize, key: &SoftwareKey) {
    let (state, mut node, fill, border) = menu_field::field(MenuFieldKind::Label);
    (node.grid_column, node.grid_row) = placement(key);
    node.margin = UiRect::all(space::BADGE_OVERLAP.val());
    node.height = KEY_DIAMETER.val();
    node.justify_content = JustifyContent::Center;
    node.border_radius = BorderRadius::MAX;
    grid.spawn((
        KeyCell(index),
        state,
        node,
        fill,
        border,
        key_fill(key.action, false),
    ))
    .with_children(|cell| {
        cell.spawn((
            KeyLegend(index),
            Text::new(""),
            style::text_font(text_size::NAME),
            style::text_outline(),
            TextLayout::no_wrap(),
            TextColor(theme::TEXT),
        ));
        menu_field::spawn_pointer(cell);
    });
}

/// The key's body colour, warmed by the reference's focus tint under the
/// cursor.
pub(super) fn key_fill(action: KeyAction, cursor: bool) -> BackgroundGradient {
    let body = match action {
        KeyAction::Character(_) if !action.enabled() => art::KEY_DIM,
        KeyAction::Character(_) | KeyAction::Phrases => art::KEY,
        KeyAction::Backspace | KeyAction::Enter => art::KEY_EDIT,
        KeyAction::Tab | KeyAction::Shift | KeyAction::Space => art::KEY_MODE,
    };
    menu_list::note_icon_fill(if cursor {
        menu_cell_art::tinted(body, FOCUS_TINT)
    } else {
        body
    })
}

/// The reference's title stands toward the right end of the top rule, and the
/// shared title row centres it, so the rule after it gets a fixed length.
pub(super) fn place_title(
    rows: Query<&Children, (With<KeyboardTitleRow>, Changed<Children>)>,
    mut rules: Query<&mut Node, With<TitleRule>>,
) {
    for children in &rows {
        let Some(tail) = children.iter().rfind(|&child| rules.contains(child)) else {
            continue;
        };
        if let Ok(mut node) = rules.get_mut(tail) {
            node.flex_grow = 0.0;
            node.flex_basis = art::TITLE_TAIL.val();
        }
    }
}

/// Writes the legends and the cursor. Runs on newly spawned keys too.
pub(super) fn paint_keys(
    state: Res<SoftwareKeyboardState>,
    layout: Res<SoftwareKeyboardLayout>,
    mut cells: Query<(&KeyCell, &mut MenuField, &mut BackgroundGradient)>,
    mut legends: Query<(&KeyLegend, &mut Text, &mut TextColor)>,
) {
    let Some(layout) = layout.0.as_ref() else {
        return;
    };
    for (cell, mut field, mut fill) in &mut cells {
        let Some(key) = layout.keys.get(cell.0) else {
            continue;
        };
        let cursor = cell.0 == state.cursor();
        MenuField::set(&mut field, cursor, cursor);
        fill.set_if_neq(key_fill(key.action, cursor));
    }
    for (legend, mut text, mut color) in &mut legends {
        let Some(key) = layout.keys.get(legend.0) else {
            continue;
        };
        let want = key.action.legend(state.shift());
        if text.0 != want {
            text.0 = want;
        }
        let ink = if key.action.enabled() || legend.0 == state.cursor() {
            theme::TEXT
        } else {
            art::KEY_DIM_INK
        };
        color.set_if_neq(TextColor(ink));
    }
}
