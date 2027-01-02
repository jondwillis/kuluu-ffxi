//! A page turn of an open list, asked for by the menu input and applied by the window that keeps
//! the list's first row (docs/charts/input-window-gamepad.md).

use bevy::prelude::*;
use kuluu_render_ui::list_cursor::ListViewport;

/// Turns the list on top one page.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListPageTurn {
    /// Toward the end of the list.
    pub forward: bool,
}

/// Applies `turns` to a list of `total` rows with `visible` rows in view: the cursor keeps its drawn
/// row, and at an end of the list goes to the first or last row. Returns whether a turn arrived.
pub(crate) fn apply(
    turns: &mut MessageReader<ListPageTurn>,
    start: &mut usize,
    cursor: &mut usize,
    total: usize,
    visible: usize,
) -> bool {
    let mut turned = false;
    for turn in turns.read() {
        let rows = visible.min(total);
        let mut window = ListViewport { start: *start };
        *cursor = window.page_rows_keeping_row(*cursor, total, rows, turn.forward);
        *start = window.start;
        turned = true;
    }
    turned
}
