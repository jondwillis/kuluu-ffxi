//! Login confirmation view: a centred box over the roster with a notice
//! mark, the prompt and the Yes and No answers at its lower right.

use bevy::picking::events::PointerClick;
use bevy::prelude::*;
use kuluu_render::hud::style::{space, text_size};

use super::super::text::label;
use super::input::Submit;
use super::model::{Choice, LoginConfirm, LoginConfirmState};

#[derive(Component)]
pub(super) struct LoginConfirmRoot;

const BOX_FILL: Color = kuluu_render::hud::style::theme::FRAME_BG;
const BOX_EDGE: Color = kuluu_render::hud::style::theme::FRAME_EDGE;
const ANSWER_FILL: Color = kuluu_render::hud::style::theme::CELL_BG;
const ANSWER_CURSOR_FILL: Color = kuluu_render::hud::style::theme::CURSOR_BG;
const MARK_FILL: Color = kuluu_render::hud::style::theme::WARN;
const POINTER_COLOR: Color = kuluu_render::hud::style::theme::CURSOR;

/// Rebuilds the box whenever the prompt opens, closes or moves its cursor.
pub(super) fn sync_login_confirm_view(
    state: Res<LoginConfirmState>,
    roots: Query<Entity, With<LoginConfirmRoot>>,
    mut commands: Commands,
) {
    if !state.is_changed() {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    if let Some(confirm) = &state.0 {
        spawn_box(&mut commands, confirm);
    }
}

fn spawn_box(commands: &mut Commands, confirm: &LoginConfirm) {
    commands
        .spawn((
            LoginConfirmRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            GlobalZIndex(10),
            Pickable::IGNORE,
        ))
        .with_children(|screen| {
            screen
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: space::MARGIN.val(),
                        padding: UiRect::all(space::MARGIN.val()),
                        min_width: space::PANEL_WIDTH.times(3.0).val(),
                        border: UiRect::all(space::PANEL_COLUMN_GAP.val()),
                        border_radius: BorderRadius::all(space::GUTTER.times(3.0).val()),
                        ..default()
                    },
                    BackgroundColor(BOX_FILL),
                    BorderColor::all(BOX_EDGE),
                ))
                .with_children(|panel| {
                    panel
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: space::MARGIN.val(),
                            ..default()
                        })
                        .with_children(|line| {
                            spawn_mark(line);
                            line.spawn((label(confirm.prompt.text.clone()), Pickable::IGNORE));
                        });
                    panel
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::FlexEnd,
                            column_gap: space::GUTTER.times(3.0).val(),
                            ..default()
                        })
                        .with_children(|answers| {
                            for choice in confirm.prompt.choices {
                                spawn_answer(answers, choice, choice == confirm.cursor);
                            }
                        });
                });
        });
}

/// A round notice mark in Kuluu's own drawing.
fn spawn_mark(line: &mut ChildSpawnerCommands) {
    let size = text_size::BODY.times(1.6);
    line.spawn((
        Node {
            width: size.val(),
            height: size.val(),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::MAX,
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(MARK_FILL),
        Pickable::IGNORE,
    ))
    .with_children(|mark| {
        mark.spawn((
            Text::new("!"),
            TextFont {
                font_size: text_size::BODY.into(),
                ..default()
            },
            TextColor(Color::BLACK),
            Pickable::IGNORE,
        ));
    });
}

fn spawn_answer(answers: &mut ChildSpawnerCommands, choice: Choice, on: bool) {
    answers
        .spawn((
            Node {
                min_width: space::PANEL_WIDTH.times(0.6).val(),
                justify_content: JustifyContent::Center,
                padding: UiRect::axes(space::MARGIN.val(), space::GUTTER.val()),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(if on { ANSWER_CURSOR_FILL } else { ANSWER_FILL }),
        ))
        .with_children(|answer| {
            // The pointer at the answer's left edge, as on the title rows.
            answer.spawn((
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
                if on {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                Pickable::IGNORE,
            ));
            answer.spawn((label(choice.label()), Pickable::IGNORE));
        })
        .observe(
            move |_: On<PointerClick>, mut state: ResMut<LoginConfirmState>, mut submit: Submit| {
                let Some(outcome) = state.0.as_ref().map(|confirm| confirm.answer(choice)) else {
                    return;
                };
                submit.finish(&mut state, outcome);
            },
        );
}
