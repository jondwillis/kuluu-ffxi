//! Title Config view: a window at the upper left of the title menu with the
//! six rows, and the help line of the cursor row.

use bevy::prelude::*;
use kuluu_render::hud::style::{space, text_size, theme};

use super::super::help_bar::{self, LobbyHelpText};
use super::super::text::{entry, label, lobby_entry};
use super::model::{ConfigCursor, ConfigRow, TitleSettings, MUSIC_CHOICES};
use super::TitleConfigOpen;
use crate::launcher_store::TitleConfig;
use crate::view_native::DatRootRes;

#[derive(Component)]
pub(super) struct TitleConfigRoot;

const POINTER_COLOR: Color = theme::CURSOR;
const CHOICE_FILL: Color = theme::CURSOR_BG;
const TRACK_FILL: Color = theme::FRAME_EDGE;
const TRACK_BACK: Color = theme::CELL_BG;

/// Opens, redraws and closes the window as the open marker, the cursor and
/// the values change, and keeps the help bar on the cursor row.
pub(super) fn sync_title_config_view(
    mut commands: Commands,
    open: Option<Res<TitleConfigOpen>>,
    cursor: Res<ConfigCursor>,
    settings: Res<TitleSettings>,
    dat: Option<Res<DatRootRes>>,
    roots: Query<Entity, With<TitleConfigRoot>>,
    mut help: Query<&mut Text, With<LobbyHelpText>>,
    was_open: Local<bool>,
) {
    let mut was_open = was_open;
    let is_open = open.is_some();
    let changed = open.as_ref().is_some_and(|open| open.is_changed())
        || cursor.is_changed()
        || settings.is_changed();
    if is_open == *was_open && !(is_open && changed) {
        return;
    }
    *was_open = is_open;
    for root in &roots {
        commands.entity(root).despawn();
    }
    if !is_open {
        help_bar::show(&mut help, &lobby_entry(dat.as_deref(), entry::CONFIG_HELP));
        return;
    }
    let line = lobby_entry(dat.as_deref(), cursor.row().help(&settings.0, cursor.music));
    help_bar::show(&mut help, &line);
    commands
        .spawn((
            TitleConfigRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(8.0),
                top: Val::Percent(14.0),
                width: Val::Percent(29.0),
                flex_direction: FlexDirection::Column,
                row_gap: space::MARGIN.val(),
                padding: UiRect::all(space::MARGIN.val()),
                ..default()
            },
            BackgroundColor(theme::FRAME_BG),
            Pickable::IGNORE,
        ))
        .with_children(|window| {
            window.spawn(label("Config"));
            for (index, row) in ConfigRow::ALL.into_iter().enumerate() {
                spawn_row(window, row, index == cursor.row, *cursor, &settings.0);
            }
        });
}

fn spawn_row(
    window: &mut ChildSpawnerCommands,
    row: ConfigRow,
    on_cursor: bool,
    cursor: ConfigCursor,
    settings: &TitleConfig,
) {
    window
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: space::GUTTER.val(),
            ..default()
        })
        .with_children(|column| {
            column.spawn(label(row.label()));
            column
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: space::MARGIN.val(),
                    padding: UiRect::left(space::MARGIN.times(2.0).val()),
                    ..default()
                })
                .with_children(|controls| {
                    // Inside a slider and on the icons, the row pointer is not drawn.
                    if on_cursor && !cursor.editing && row != ConfigRow::TitleMusic {
                        controls.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: space::GUTTER.val(),
                                width: space::GUTTER.times(5.0).val(),
                                height: space::GUTTER.times(3.0).val(),
                                border_radius: BorderRadius::right(Val::Percent(50.0)),
                                ..default()
                            },
                            BackgroundColor(POINTER_COLOR),
                            Pickable::IGNORE,
                        ));
                    }
                    spawn_controls(controls, row, on_cursor, cursor, settings);
                });
        });
}

fn spawn_controls(
    controls: &mut ChildSpawnerCommands,
    row: ConfigRow,
    on_cursor: bool,
    cursor: ConfigCursor,
    settings: &TitleConfig,
) {
    match row {
        ConfigRow::TitleMusic => {
            for choice in 0..MUSIC_CHOICES {
                let text = match choice {
                    0 => "*".to_owned(),
                    7 => "?".to_owned(),
                    n => n.to_string(),
                };
                let pointed = on_cursor && choice == usize::from(cursor.music);
                spawn_choice(
                    controls,
                    &text,
                    choice == usize::from(settings.music),
                    pointed,
                );
            }
        }
        ConfigRow::Volume => spawn_slider(controls, settings.volume, None),
        ConfigRow::AspectRatio => spawn_slider(controls, settings.aspect, Some("(16:9)")),
        ConfigRow::LogoutDestination => {
            spawn_choice(controls, "Title Screen", !settings.logout_to_roster, false);
            spawn_choice(
                controls,
                "Select Character",
                settings.logout_to_roster,
                false,
            );
        }
        ConfigRow::Gamepad => spawn_choice(controls, "Gamepad", false, false),
        ConfigRow::Display => spawn_choice(controls, "Display", false, false),
    }
}

fn spawn_choice(controls: &mut ChildSpawnerCommands, text: &str, selected: bool, pointed: bool) {
    controls
        .spawn((
            Node {
                padding: UiRect::axes(space::MARGIN.val(), space::GUTTER.val()),
                border: UiRect::all(space::GUTTER.val()),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(if selected { CHOICE_FILL } else { Color::NONE }),
            BorderColor::all(if pointed { POINTER_COLOR } else { Color::NONE }),
        ))
        .with_children(|choice| {
            choice.spawn(label(text));
        });
}

/// A Min to Max track filled to `percent`, with an optional note under it.
fn spawn_slider(controls: &mut ChildSpawnerCommands, percent: u8, note: Option<&str>) {
    controls
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            ..default()
        })
        .with_children(|column| {
            column
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: space::GUTTER.times(2.0).val(),
                    ..default()
                })
                .with_children(|bar| {
                    bar.spawn(label("Min"));
                    bar.spawn((
                        Node {
                            flex_grow: 1.0,
                            height: text_size::BODY.val(),
                            ..default()
                        },
                        BackgroundColor(TRACK_BACK),
                    ))
                    .with_children(|track| {
                        track.spawn((
                            Node {
                                width: Val::Percent(f32::from(percent)),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(TRACK_FILL),
                        ));
                    });
                    bar.spawn(label("Max"));
                });
            if let Some(note) = note {
                column.spawn((
                    label(note),
                    Node {
                        align_self: AlignSelf::FlexEnd,
                        ..default()
                    },
                ));
            }
        });
}

pub(super) fn despawn_title_config(
    mut commands: Commands,
    roots: Query<Entity, With<TitleConfigRoot>>,
) {
    for root in &roots {
        commands.entity(root).despawn();
    }
    commands.remove_resource::<TitleConfigOpen>();
}
