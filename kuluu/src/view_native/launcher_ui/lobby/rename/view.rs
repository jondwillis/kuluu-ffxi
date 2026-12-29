//! Rename view: the creation name stage over the roster for the name entry,
//! and a centred box for the notice, the progress line or the refusal.

use bevy::picking::events::PointerClick;
use bevy::prelude::*;
use bevy::ui_widgets::ValueChange;
use kuluu_render::hud::style::{space, theme};

use super::super::creation::{
    filtered_entry, name_help, name_panel, size_name_field, spawn_field_display,
    spawn_random_name_callout,
};
use super::super::help_bar::{self, LobbyHelpText};
use super::super::login_confirm::Choice;
use super::super::text::{entry, label, lobby_entry};
use super::super::{cursor_row, question_box, warning_mark};
use super::model::{RenameState, Stage};
use super::plugin::RenameAnswered;
use crate::view_native::launcher_ui::char_create::name_entry;
use crate::view_native::launcher_ui::common::{CommitSendsEnter, DefaultFocusTarget};
use crate::view_native::launcher_ui::lobby_dialog::{dialog_text, register_prompt};
use crate::view_native::widgets::text_field::text_field;
use crate::view_native::widgets::{TextField, TextFieldProps};
use crate::view_native::DatRootRes;

#[derive(Component)]
pub(super) struct RenameRoot(Shown);

/// The stage the box was built for, so typing does not rebuild the field.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shown {
    Notice,
    Entry,
    Confirm(Choice),
    Checking,
    Refused,
}

pub(super) fn sync_rename_view(
    state: Res<RenameState>,
    dat: Option<Res<DatRootRes>>,
    roots: Query<(Entity, &RenameRoot)>,
    mut commands: Commands,
) {
    let want = state.0.as_ref().map(|rename| match rename.stage {
        Stage::Notice => Shown::Notice,
        Stage::Entry => Shown::Entry,
        Stage::Confirm(cursor) => Shown::Confirm(cursor),
        Stage::Checking(_) => Shown::Checking,
        Stage::Refused(_) => Shown::Refused,
    });
    if roots.iter().next().map(|(_, root)| root.0) == want {
        return;
    }
    for (root, _) in &roots {
        commands.entity(root).despawn();
    }
    let (Some(rename), Some(stage)) = (&state.0, want) else {
        return;
    };
    if stage == Shown::Entry {
        spawn_entry_screen(&mut commands, stage, dat.as_deref());
        return;
    }
    commands
        .spawn((
            RenameRoot(stage),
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
        .with_children(|screen| match &rename.stage {
            Stage::Notice => {
                let text = lobby_entry(dat.as_deref(), entry::RENAME_PROMPT);
                spawn_notice(screen, text);
            }
            Stage::Entry => {}
            Stage::Confirm(cursor) => {
                let text = register_prompt(dat.as_deref(), &rename.name);
                spawn_confirm(screen, text, *cursor);
            }
            Stage::Checking(_) => {
                spawn_progress(screen, lobby_entry(dat.as_deref(), entry::CHECKING_NAME));
            }
            Stage::Refused(text) => spawn_notice(screen, text.clone()),
        });
}

/// The reference asks its creation register question here too: the same two
/// lines, warning mark, Yes and No (docs/charts/lobby-rename-required.md).
fn spawn_confirm(screen: &mut ChildSpawnerCommands, text: String, cursor: Choice) {
    screen.spawn(question_box::frame()).with_children(|panel| {
        warning_mark::spawn_prompt_line(panel, dialog_text(text));
        panel.spawn(cursor_row::answers()).with_children(|answers| {
            for choice in [Choice::Yes, Choice::No] {
                cursor_row::spawn(answers, choice.label(), choice == cursor).observe(
                    move |_: On<PointerClick>, mut answered: MessageWriter<RenameAnswered>| {
                        answered.write(RenameAnswered(choice));
                    },
                );
            }
        });
    });
}

/// The progress line in a small frame of its own.
fn spawn_progress(screen: &mut ChildSpawnerCommands, text: String) {
    screen
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(space::MARGIN.val()),
                min_width: space::PANEL_WIDTH.times(3.0).val(),
                border: UiRect::all(space::PANEL_COLUMN_GAP.val()),
                border_radius: BorderRadius::all(space::GUTTER.times(3.0).val()),
                ..default()
            },
            BackgroundColor(theme::FRAME_BG),
            BorderColor::all(theme::FRAME_EDGE),
        ))
        .with_children(|panel| {
            panel.spawn(label(text));
        });
}

/// The notice or refusal in the shared notice box, over its OK.
fn spawn_notice(screen: &mut ChildSpawnerCommands, text: String) {
    screen
        .spawn(question_box::notice_frame())
        .with_children(|panel| {
            panel.spawn(question_box::notice_body(dialog_text(text)));
            spawn_ok(panel);
        });
}

/// The name window at the top left, its hint, and the name help along the
/// bottom, as the creation name stage lays them out.
fn spawn_entry_screen(commands: &mut Commands, stage: Shown, dat: Option<&DatRootRes>) {
    commands
        .spawn((
            RenameRoot(stage),
            super::super::screen_root(),
            GlobalZIndex(10),
            Pickable::IGNORE,
        ))
        .with_children(|screen| {
            screen
                .spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexStart,
                        row_gap: space::MARGIN.val(),
                        padding: UiRect::all(space::MARGIN.val()),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|left| {
                    spawn_name_field(left);
                    spawn_random_name_callout(left);
                });
            help_bar::spawn_scrolling(screen, &name_help(dat));
        });
}

/// Hides the roster's help bar while the name help takes its place.
pub(super) fn sync_roster_help(
    state: Res<RenameState>,
    texts: Query<&ChildOf, With<LobbyHelpText>>,
    mut bands: Query<&mut Visibility>,
) {
    let entry = matches!(state.0.as_ref().map(|r| &r.stage), Some(Stage::Entry));
    let want = if entry {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for text in &texts {
        if let Ok(mut band) = bands.get_mut(text.parent()) {
            band.set_if_neq(want);
        }
    }
}

fn spawn_name_field(parent: &mut ChildSpawnerCommands) {
    parent.spawn(name_panel()).with_children(|list| {
        list.spawn(label("Name"));
        let mut field = list.spawn(text_field(TextFieldProps::default()));
        field
            .insert((DefaultFocusTarget, CommitSendsEnter))
            .with_children(spawn_field_display);
        size_name_field(&mut field);
        field.observe(
            |ev: On<ValueChange<String>>,
             mut state: ResMut<RenameState>,
             mut fields: Query<&mut TextField>| {
                let filtered = filtered_entry(&ev, name_entry(&ev.value), &mut fields);
                if let Some(rename) = state.0.as_mut() {
                    rename.name = filtered;
                }
            },
        );
    });
}

/// OK answers a click as Enter does.
fn spawn_ok(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn(question_box::notice_answers())
        .with_children(|answers| {
            cursor_row::spawn_ok(answers, "OK", true).observe(
                |_: On<PointerClick>,
                 mut state: ResMut<RenameState>,
                 mut prompt: ResMut<super::super::LobbyPromptOpen>| {
                    match state.0.as_mut() {
                        Some(rename) if matches!(rename.stage, Stage::Notice) => {
                            rename.stage = Stage::Entry;
                        }
                        _ => {
                            state.0 = None;
                            prompt.0 = false;
                        }
                    }
                },
            );
        });
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_session::lobby_client::CharSlot;

    use super::super::model::Rename;
    use super::*;

    /// The exit of the roster runs its own copy of the system.
    #[test]
    fn a_system_that_did_not_draw_the_box_still_removes_it() {
        let mut world = World::new();
        world.insert_resource(RenameState(Some(Rename::new(CharSlot::default()))));
        world.run_system_once(sync_rename_view).unwrap();
        let roots = |world: &mut World| {
            world
                .query_filtered::<Entity, With<RenameRoot>>()
                .iter(world)
                .collect::<Vec<_>>()
        };
        let drawn = roots(&mut world);
        assert_eq!(drawn.len(), 1);
        world.run_system_once(sync_rename_view).unwrap();
        assert_eq!(roots(&mut world), drawn, "the same stage keeps its box");

        world.resource_mut::<RenameState>().0 = None;
        world.run_system_once(sync_rename_view).unwrap();
        assert!(roots(&mut world).is_empty());
    }

    #[test]
    fn the_notice_and_the_refusal_stand_in_the_shared_notice_box() {
        use super::super::super::question_box::{notice_sizes, reference_notice_size};
        for stage in [Stage::Notice, Stage::Refused("Refused.".into())] {
            let mut world = World::new();
            let mut rename = Rename::new(CharSlot::default());
            rename.stage = stage;
            world.insert_resource(RenameState(Some(rename)));
            world.run_system_once(sync_rename_view).unwrap();
            world.flush();
            assert_eq!(notice_sizes(&mut world), [reference_notice_size()]);
        }
    }

    #[test]
    fn the_register_question_names_the_entry_in_the_shared_question_box() {
        let mut world = World::new();
        let mut rename = Rename::new(CharSlot::default());
        rename.name = "Newname".into();
        rename.stage = Stage::Confirm(Choice::No);
        world.insert_resource(RenameState(Some(rename)));
        world.run_system_once(sync_rename_view).unwrap();
        world.flush();

        assert_eq!(
            world
                .query_filtered::<Entity, With<warning_mark::WarningMark>>()
                .iter(&world)
                .count(),
            1
        );
        assert!(world
            .query::<&Text>()
            .iter(&world)
            .any(|text| text.0 == "Register \"Newname\"\nand begin play?"));
        assert_eq!(
            world
                .query_filtered::<Entity, With<cursor_row::AnswerRow>>()
                .iter(&world)
                .count(),
            2
        );
    }

    #[test]
    fn the_notice_and_the_refusal_answer_with_the_lobby_ok_pill() {
        use super::super::super::cursor_row::pill_fills;
        for stage in [Stage::Notice, Stage::Refused("Refused.".into())] {
            let mut world = World::new();
            let mut rename = Rename::new(CharSlot::default());
            rename.stage = stage;
            world.insert_resource(RenameState(Some(rename)));
            world.run_system_once(sync_rename_view).unwrap();
            world.flush();
            assert_eq!(pill_fills(&mut world), [theme::PILL_CURSOR_FILL]);
        }
    }
}
