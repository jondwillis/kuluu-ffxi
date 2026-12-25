//! Login confirmation view: a centred box over the roster with the warning
//! mark, the prompt and the Yes and No answers at its lower right.

use bevy::picking::events::PointerClick;
use bevy::prelude::*;

use super::super::cursor_row;
use super::super::question_box;
use super::super::warning_mark;
use super::input::Submit;
use super::model::{Choice, LoginConfirm, LoginConfirmState};
use crate::view_native::launcher_ui::lobby_dialog::dialog_text;

#[derive(Component)]
pub(super) struct LoginConfirmRoot;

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
            screen.spawn(question_box::frame()).with_children(|panel| {
                warning_mark::spawn_prompt_line(panel, dialog_text(confirm.prompt.text.clone()));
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
