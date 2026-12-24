//! The one shared menu cell: a slot or button box, its art layer, and the flat
//! face it shows where no art draws.

use bevy::ecs::system::EntityCommands;
use bevy::prelude::*;

use super::{spawn_art_layer, MenuCellArt, MenuCellArtLoaded, MenuCellCursor, MenuCellFocus};
use crate::hud::exchange_panes::GIL_FIELD_BG;
use crate::hud::style::theme;

/// Fades a dimmed cell toward the pane behind it.
pub(crate) const DIM_FILL: Color = theme::FRAME_BG;

/// The resting face of a shared cell. Loaded art replaces it.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct BareCell {
    /// `None` leaves the fill to the box's own chrome.
    pub fill: Option<Color>,
    pub edge: Color,
}

impl Default for BareCell {
    fn default() -> Self {
        Self {
            fill: Some(theme::CELL_BG),
            edge: theme::CELL_EDGE,
        }
    }
}

impl BareCell {
    pub(crate) fn filled(fill: Color) -> Self {
        Self {
            fill: Some(fill),
            ..default()
        }
    }

    fn for_art(art: MenuCellArt) -> Self {
        match art {
            MenuCellArt::GilField => Self::filled(GIL_FIELD_BG),
            _ => Self::default(),
        }
    }
}

/// A cell box with no art, such as a form field. The owning window writes
/// its [`MenuCellFocus`].
pub(crate) fn bare_cell(node: Node, face: BareCell) -> impl Bundle {
    (
        face,
        MenuCellFocus(false),
        node,
        BorderColor::all(face.edge),
        BackgroundColor(face.fill.unwrap_or(Color::NONE)),
    )
}

/// Spawns a cell: its art first, then `content` (icon, count, label) over it.
/// The owning window writes [`MenuCellFocus`] and [`MenuCellCursor`], and
/// hides the cursor when it closes.
pub(crate) fn spawn_menu_cell<'a>(
    parent: &'a mut ChildSpawnerCommands,
    marker: impl Bundle,
    art: MenuCellArt,
    node: Node,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) -> EntityCommands<'a> {
    let mut cell = parent.spawn((
        marker,
        MenuCellCursor::Hidden,
        bare_cell(node, BareCell::for_art(art)),
    ));
    cell.with_children(|cell| {
        spawn_art_layer(cell, art);
        content(cell);
    });
    cell
}

/// Draws every cell's face: nothing under loaded art, else the flat box with
/// its focus mark.
pub(crate) fn paint_bare_cells(
    mut cells: Query<(
        &BareCell,
        &MenuCellFocus,
        Has<MenuCellArtLoaded>,
        &mut BorderColor,
        &mut BackgroundColor,
    )>,
) {
    for (face, focus, art_loaded, mut border, mut background) in &mut cells {
        let (edge, fill) = match (art_loaded, focus.0) {
            (true, _) => (Color::NONE, Some(Color::NONE)),
            (false, false) => (face.edge, face.fill),
            (false, true) => (
                theme::CURSOR,
                face.fill.map(|fill| {
                    if fill == theme::CELL_BG {
                        theme::CURSOR_BG
                    } else {
                        fill
                    }
                }),
            ),
        };
        let want = BorderColor::all(edge);
        if *border != want {
            *border = want;
        }
        if let Some(fill) = fill {
            if background.0 != fill {
                background.0 = fill;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(app: &App, cell: Entity) -> (Color, Color) {
        let world = app.world();
        (
            world.get::<BorderColor>(cell).unwrap().left,
            world.get::<BackgroundColor>(cell).unwrap().0,
        )
    }

    #[test]
    fn a_bare_cell_marks_focus_and_loaded_art_clears_the_box() {
        let mut app = App::new();
        app.add_systems(Update, paint_bare_cells);
        let cell = app
            .world_mut()
            .spawn(bare_cell(Node::default(), BareCell::default()))
            .id();
        app.update();
        assert_eq!(face(&app, cell), (theme::CELL_EDGE, theme::CELL_BG));
        app.world_mut().get_mut::<MenuCellFocus>(cell).unwrap().0 = true;
        app.update();
        assert_eq!(face(&app, cell), (theme::CURSOR, theme::CURSOR_BG));
        app.world_mut().entity_mut(cell).insert(MenuCellArtLoaded);
        app.update();
        assert_eq!(face(&app, cell), (Color::NONE, Color::NONE));
    }
}
