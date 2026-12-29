//! The command menu row the Map keeps from one open to the next. The reference
//! saves the row when the menu closes and reads it back when it opens; the row
//! goes with the session, not with the zone
//! (docs/map-auction-emote-rules-20261228.md).

use super::{MapScreenState, MapSubMode};

impl MapScreenState {
    /// The command menu row the player is on or left. A submode and an event
    /// view use `cursor` for their own lists.
    pub(super) fn command_row(&self) -> usize {
        if self.mode == MapSubMode::Command && !self.event_view {
            self.cursor
        } else {
            self.command_cursor
        }
    }

    /// The session ended: the next open, and its empty slot menu, start on the first row.
    pub fn forget_command_row(&mut self) {
        self.reset();
        self.cursor = 0;
        self.command_cursor = 0;
        self.empty_menu_cursor = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_close_from_the_menu_or_a_submode_reopens_on_the_same_row() {
        let mut state = MapScreenState {
            cursor: 2,
            ..Default::default()
        };
        state.reset();
        state.reset();
        assert_eq!(state.cursor, 2);

        state.mode = MapSubMode::WideScan;
        state.command_cursor = 1;
        state.cursor = 7;
        state.reset();
        assert_eq!((state.mode, state.cursor), (MapSubMode::Command, 1));
    }

    #[test]
    fn an_event_view_keeps_the_row_and_a_session_end_drops_it() {
        let mut state = MapScreenState {
            cursor: 2,
            ..Default::default()
        };
        state.reset();
        state.enter_event_view();
        state.cursor = 5;
        state.empty_menu_cursor = 1;
        state.reset();
        assert_eq!((state.cursor, state.empty_menu_cursor), (2, 1));

        state.forget_command_row();
        assert_eq!((state.cursor, state.command_cursor), (0, 0));
        assert_eq!(state.empty_menu_cursor, 0);
    }
}
