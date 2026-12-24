//! The lobby's answer rows: a rounded bar with a pointer at its left edge,
//! lit on the answer the cursor is on.

use bevy::prelude::*;
use kuluu_render::hud::style::{space, theme};

use super::text::label;

const ANSWER_FILL: Color = theme::CELL_BG;
const ANSWER_CURSOR_FILL: Color = theme::CURSOR_BG;
const POINTER_COLOR: Color = theme::CURSOR;

#[derive(Component)]
pub(crate) struct AnswerRow;

/// The pointer of an [`AnswerRow`], shown on the lit one only.
#[derive(Component)]
pub(crate) struct AnswerPointer;

/// The line that holds a prompt's answers, at its right.
pub(crate) fn answers() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        justify_content: JustifyContent::FlexEnd,
        column_gap: space::GUTTER.times(3.0).val(),
        ..default()
    }
}

fn fill(lit: bool) -> Color {
    if lit {
        ANSWER_CURSOR_FILL
    } else {
        ANSWER_FILL
    }
}

fn shown(lit: bool) -> Visibility {
    if lit {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// One answer. The caller adds what activates it.
pub(crate) fn spawn<'a>(
    answers: &'a mut ChildSpawnerCommands,
    text: &str,
    lit: bool,
) -> EntityCommands<'a> {
    let mut row = answers.spawn((
        AnswerRow,
        Node {
            min_width: space::PANEL_WIDTH.times(0.6).val(),
            justify_content: JustifyContent::Center,
            padding: UiRect::axes(space::MARGIN.val(), space::GUTTER.val()),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(fill(lit)),
    ));
    row.with_children(|answer| {
        // The pointer at the answer's left edge, as on the title rows.
        answer.spawn((
            AnswerPointer,
            Node {
                position_type: PositionType::Absolute,
                left: -space::MARGIN.val(),
                width: space::GUTTER.times(5.0).val(),
                height: space::GUTTER.times(3.0).val(),
                align_self: AlignSelf::Center,
                border_radius: BorderRadius::right(Val::Percent(50.0)),
                ..default()
            },
            BackgroundColor(POINTER_COLOR),
            shown(lit),
            Pickable::IGNORE,
        ));
        answer.spawn((label(text), Pickable::IGNORE));
    });
    row
}

/// Lights the row `on` and clears the others.
pub(crate) fn light(
    on: Entity,
    rows: &mut Query<(Entity, &mut BackgroundColor, &Children), With<AnswerRow>>,
    pointers: &mut Query<&mut Visibility, With<AnswerPointer>>,
) {
    for (row, mut color, children) in rows {
        let lit = row == on;
        color.set_if_neq(BackgroundColor(fill(lit)));
        for &child in children {
            if let Ok(mut visibility) = pointers.get_mut(child) {
                visibility.set_if_neq(shown(lit));
            }
        }
    }
}
