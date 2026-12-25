//! Login confirmation view: a centred box over the roster with the warning
//! mark, the prompt and the Yes and No answers at its lower right.

use bevy::picking::events::PointerClick;
use bevy::prelude::*;
use kuluu_render::hud::style::space;

use super::super::cursor_row;
use super::super::text::label;
use super::super::warning_mark;
use super::input::Submit;
use super::model::{Choice, LoginConfirm, LoginConfirmState};

#[derive(Component)]
pub(super) struct LoginConfirmRoot;

const BOX_FILL: Color = kuluu_render::hud::style::theme::FRAME_BG;
const BOX_EDGE: Color = kuluu_render::hud::style::theme::FRAME_EDGE;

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
                    warning_mark::spawn_prompt_line(panel, label(confirm.prompt.text.clone()));
                    panel.spawn(cursor_row::answers()).with_children(|answers| {
                        for choice in confirm.prompt.choices {
                            spawn_answer(answers, choice, choice == confirm.cursor);
                        }
                    });
                });
        });
}

fn spawn_answer(answers: &mut ChildSpawnerCommands, choice: Choice, on: bool) {
    cursor_row::spawn(answers, choice.label(), on).observe(
        move |_: On<PointerClick>, mut state: ResMut<LoginConfirmState>, mut submit: Submit| {
            let Some(outcome) = state.0.as_ref().map(|confirm| confirm.answer(choice)) else {
                return;
            };
            submit.finish(&mut state, outcome);
        },
    );
}
