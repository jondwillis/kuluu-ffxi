//! Read-only access to the roster cursor for the launcher readback.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::model::RosterCursor;
use super::view::RosterRoot;

/// The cursor resource outlives the drawn roster, so it is read only while the roster is up.
#[derive(SystemParam)]
pub struct RosterReads<'w, 's> {
    cursor: Option<Res<'w, RosterCursor>>,
    roots: Query<'w, 's, (), With<RosterRoot>>,
}

impl RosterReads<'_, '_> {
    /// The highlighted roster slot, counted from 0, or `None` with no roster drawn.
    pub(crate) fn cursor_slot(&self) -> Option<usize> {
        self.cursor
            .as_deref()
            .filter(|_| !self.roots.is_empty())
            .map(|cursor| cursor.0)
    }
}

/// Stands a drawn roster at `slot` in a test world.
#[cfg(test)]
pub(crate) fn draw_for_test(world: &mut World, slot: usize) {
    world.insert_resource(RosterCursor(slot));
    world.spawn(RosterRoot);
}
