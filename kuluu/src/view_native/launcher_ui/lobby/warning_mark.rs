//! The warning mark of a lobby question box: a yellow triangle with an
//! exclamation mark, at the box's top left, beside the prompt. The reference
//! draws it on the register and login questions, and not on an error box
//! (docs/character-creation-pose-and-name-stage-paired-implement-084c-w221-20261224.json,
//! `warning_mark_boxes`).
//!
//! It is Kuluu's own drawing, in one-point rows, so it scales with the UI and
//! needs no glyph.

use bevy::prelude::*;
use kuluu_render::hud::style::{space, theme, Length};

/// The mark's width at its base.
const WIDTH: Length = Length::points(28.0);
/// The mark's height, in rows of one point.
const ROWS: u8 = 24;
const ROW: Length = Length::points(1.0);
/// The width of the exclamation mark's stroke and dot.
const STROKE: Length = space::GUTTER.times(1.5);

#[derive(Component)]
pub(crate) struct WarningMark;

/// A question's first line: the mark at the left, then the prompt centred in
/// the rest of the line, a little below the mark's top.
pub(crate) fn spawn_prompt_line(parent: &mut ChildSpawnerCommands, prompt: impl Bundle) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: space::MARGIN.val(),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|line| {
            spawn_mark(line);
            line.spawn((
                Node {
                    flex_grow: 1.0,
                    justify_content: JustifyContent::Center,
                    margin: UiRect::top(space::MARGIN.val()),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|text| {
                text.spawn((prompt, Pickable::IGNORE));
            });
        });
}

fn spawn_mark(line: &mut ChildSpawnerCommands) {
    line.spawn((
        WarningMark,
        Node {
            width: WIDTH.val(),
            height: ROW.times(f32::from(ROWS)).val(),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|mark| {
        for row in 1..=ROWS {
            mark.spawn((
                Node {
                    width: WIDTH.times(f32::from(row) / f32::from(ROWS)).val(),
                    height: ROW.val(),
                    flex_shrink: 0.0,
                    ..default()
                },
                BackgroundColor(theme::WARN),
                Pickable::IGNORE,
            ));
        }
        spawn_exclamation(mark);
    });
}

/// A bar over a dot, in the lower part of the triangle.
fn spawn_exclamation(mark: &mut ChildSpawnerCommands) {
    mark.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::FlexEnd,
            row_gap: space::GUTTER.val(),
            padding: UiRect::bottom(space::GUTTER.val()),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|ink| {
        for height in [STROKE.times(3.0), STROKE] {
            ink.spawn((
                Node {
                    width: STROKE.val(),
                    height: height.val(),
                    ..default()
                },
                BackgroundColor(Color::BLACK),
                Pickable::IGNORE,
            ));
        }
    });
}
