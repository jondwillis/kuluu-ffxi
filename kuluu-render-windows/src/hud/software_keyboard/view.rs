//! The window: a CSS grid whose tracks keep the record's proportions.

use bevy::prelude::*;

use super::model::{
    KeyboardLayout, KeyboardOwner, SoftwareKey, SoftwareKeyboardLayout, SoftwareKeyboardState,
};
use crate::hud::chat_input::{ChatInputBar, INPUT_HEIGHT_PX};
use crate::hud::macro_editor::EditWindowRoot;
use crate::hud::style::{self, pt, space, text_size, theme};

/// The reference titles the window so.
const TITLE: &str = "Keyboard";

#[derive(Component)]
pub(super) struct KeyboardWindow {
    owner: KeyboardOwner,
}

/// The index of a key in the layout.
#[derive(Component, Clone, Copy)]
pub(super) struct KeyCell(pub usize);

#[derive(Component, Clone, Copy)]
pub(super) struct KeyLegend(pub usize);

fn units(tracks: &[u16]) -> f32 {
    tracks.iter().map(|&t| f32::from(t)).sum()
}

fn grid_tracks(tracks: &[u16]) -> Vec<RepeatedGridTrack> {
    tracks
        .iter()
        .map(|&t| RepeatedGridTrack::fr(1, f32::from(t)))
        .collect()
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
    // The reference draws the window on the chat input line, and under the
    // macro editor's lines.
    let (parent, top, bottom) = match owner {
        KeyboardOwner::Chat => {
            let Ok(stack) = chat_bars.single() else {
                return;
            };
            (stack.parent(), Val::Auto, pt(INPUT_HEIGHT_PX))
        }
        KeyboardOwner::MacroLine => {
            let Ok(editor) = editors.single() else {
                return;
            };
            (editor, Val::Percent(100.0), Val::Auto)
        }
    };
    spawn_window(&mut commands, parent, top, bottom, owner, layout);
}

fn spawn_window(
    commands: &mut Commands,
    parent: Entity,
    top: Val,
    bottom: Val,
    owner: KeyboardOwner,
    layout: &KeyboardLayout,
) {
    let (mut frame, fill, border) = style::window_frame();
    frame.position_type = PositionType::Absolute;
    frame.left = Val::ZERO;
    frame.top = top;
    frame.bottom = bottom;
    commands
        .spawn((
            KeyboardWindow { owner },
            frame,
            fill,
            border,
            ChildOf(parent),
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            window.spawn((
                Node {
                    align_self: AlignSelf::FlexEnd,
                    ..default()
                },
                Text::new(TITLE),
                style::text_font(text_size::TITLE.pt()),
                style::text_outline(),
                TextColor(theme::TEXT),
            ));
            window
                .spawn(Node {
                    display: Display::Grid,
                    width: pt(units(&layout.columns)),
                    height: pt(units(&layout.rows)),
                    grid_template_columns: grid_tracks(&layout.columns),
                    grid_template_rows: grid_tracks(&layout.rows),
                    ..default()
                })
                .with_children(|grid| {
                    for (index, key) in layout.keys.iter().enumerate() {
                        let (grid_column, grid_row) = placement(key);
                        grid.spawn((
                            KeyCell(index),
                            Node {
                                grid_column,
                                grid_row,
                                margin: UiRect::all(space::BADGE_OVERLAP.val()),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(theme::CELL_BG),
                        ))
                        .with_child((
                            KeyLegend(index),
                            Text::new(""),
                            style::text_font(text_size::SMALL.pt()),
                            TextLayout::no_wrap(),
                            TextColor(theme::TEXT),
                        ));
                    }
                });
        });
}

/// Writes the legends and the cursor. Runs on newly spawned keys too.
pub(super) fn paint_keys(
    state: Res<SoftwareKeyboardState>,
    layout: Res<SoftwareKeyboardLayout>,
    mut cells: Query<(&KeyCell, &mut BackgroundColor)>,
    mut legends: Query<(&KeyLegend, &mut Text, &mut TextColor)>,
) {
    let Some(layout) = layout.0.as_ref() else {
        return;
    };
    for (cell, mut fill) in &mut cells {
        let want = if cell.0 == state.cursor() {
            theme::CURSOR
        } else {
            theme::CELL_BG
        };
        fill.set_if_neq(BackgroundColor(want));
    }
    for (legend, mut text, mut color) in &mut legends {
        let Some(key) = layout.keys.get(legend.0) else {
            continue;
        };
        let want = key.action.legend(state.shift());
        if text.0 != want {
            text.0 = want;
        }
        let ink = if legend.0 == state.cursor() {
            theme::FRAME_BG
        } else if key.action.enabled() {
            theme::TEXT
        } else {
            theme::FAINT
        };
        color.set_if_neq(TextColor(ink));
    }
}
