//! The button-assignment window, over the title Config window.

use bevy::prelude::*;
use kuluu_render::hud::style::{space, theme};
use kuluu_render::PadBindings;

use super::super::text::label;
use super::super::PadConfigOpen;
use super::model::{value_text, PadCursor, PadRow, BUTTON_ROWS, DIRECTION_ROWS};

#[derive(Component)]
pub(super) struct PadConfigRoot;

/// The value bar of a row.
#[derive(Component)]
struct PadValue;

/// The window's place and width, as shares of the screen.
const WINDOW_LEFT_PERCENT: f32 = 1.25;
const WINDOW_TOP_PERCENT: f32 = 6.5;
const WINDOW_WIDTH_PERCENT: f32 = 33.0;
/// The value column's share of a row.
const VALUE_WIDTH_PERCENT: f32 = 35.0;

/// Opens, redraws and closes the window as the open marker, the cursor and the bindings change.
pub(super) fn sync_pad_config_view(
    mut commands: Commands,
    open: Option<Res<PadConfigOpen>>,
    cursor: Res<PadCursor>,
    bindings: Res<PadBindings>,
    roots: Query<Entity, With<PadConfigRoot>>,
) {
    let missing = open.is_some() == roots.is_empty();
    if !missing && !(open.is_some() && (cursor.is_changed() || bindings.is_changed())) {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    if open.is_none() {
        return;
    }
    commands
        .spawn((
            PadConfigRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(WINDOW_LEFT_PERCENT),
                top: Val::Percent(WINDOW_TOP_PERCENT),
                width: Val::Percent(WINDOW_WIDTH_PERCENT),
                flex_direction: FlexDirection::Column,
                row_gap: space::GUTTER.times(2.0).val(),
                padding: UiRect::all(space::GUTTER.times(4.0).val()),
                ..default()
            },
            BackgroundColor(theme::OPAQUE_FRAME_BG),
            GlobalZIndex(1),
            Pickable::IGNORE,
        ))
        .with_children(|window| {
            window.spawn(label("Gamepad"));
            spawn_section(window, "Buttons", &BUTTON_ROWS, 0, *cursor, &bindings);
            spawn_section(
                window,
                "Menu Directions",
                &DIRECTION_ROWS,
                BUTTON_ROWS.len(),
                *cursor,
                &bindings,
            );
        });
}

fn spawn_section(
    window: &mut ChildSpawnerCommands,
    header: &str,
    rows: &[PadRow],
    first: usize,
    cursor: PadCursor,
    bindings: &PadBindings,
) {
    window
        .spawn((
            Node {
                padding: UiRect::horizontal(space::GUTTER.times(2.0).val()),
                ..default()
            },
            BackgroundColor(theme::CELL_BG),
        ))
        .with_children(|strip| {
            strip
                .spawn(label(header))
                .insert(TextColor(theme::PILL_CURSOR_TEXT));
        });
    for (offset, &row) in rows.iter().enumerate() {
        let on_cursor = first + offset == cursor.row;
        spawn_row(
            window,
            row,
            on_cursor,
            on_cursor && cursor.capturing,
            bindings,
        );
    }
}

fn spawn_row(
    window: &mut ChildSpawnerCommands,
    row: PadRow,
    on_cursor: bool,
    capturing: bool,
    bindings: &PadBindings,
) {
    let name = match row {
        PadRow::Function(_, name) | PadRow::Direction(name, _) => name,
        PadRow::Map => "Map",
    };
    let value = if capturing {
        "Press a button".to_owned()
    } else {
        value_text(row, bindings)
    };
    window
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: space::GUTTER.times(3.0).val(),
            padding: UiRect::left(space::MARGIN.val()),
            ..default()
        })
        .with_children(|line| {
            line.spawn(Node {
                flex_grow: 1.0,
                ..default()
            })
            .with_children(|cell| {
                cell.spawn((label(name), TextLayout::no_wrap()));
            });
            // Its room is kept on every row, so the value column does not move.
            line.spawn((
                Node {
                    width: space::GUTTER.times(5.0).val(),
                    height: space::GUTTER.times(3.0).val(),
                    border_radius: BorderRadius::right(Val::Percent(50.0)),
                    ..default()
                },
                BackgroundColor(if on_cursor {
                    theme::CURSOR
                } else {
                    Color::NONE
                }),
            ));
            line.spawn((
                PadValue,
                Node {
                    width: Val::Percent(VALUE_WIDTH_PERCENT),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(if capturing {
                    theme::PILL_CURSOR_FILL
                } else {
                    theme::PILL_FILL
                }),
            ))
            .with_children(|cell| {
                cell.spawn((label(value), TextLayout::no_wrap()));
            });
        });
}

pub(super) fn close_pad_config(mut commands: Commands, roots: Query<Entity, With<PadConfigRoot>>) {
    for root in &roots {
        commands.entity(root).despawn();
    }
    commands.remove_resource::<PadConfigOpen>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn the_window_draws_every_row_of_the_reference() {
        let mut world = World::new();
        world.insert_resource(PadConfigOpen);
        world.init_resource::<PadCursor>();
        world.insert_resource(PadBindings::retail());
        world.run_system_once(sync_pad_config_view).unwrap();
        world.flush();
        let values = world
            .query_filtered::<(), With<PadValue>>()
            .iter(&world)
            .count();
        assert_eq!(values, BUTTON_ROWS.len() + DIRECTION_ROWS.len());
    }
}
