//! When a list row under the pointer takes focus.
//!
//! A row that appears under a resting pointer must not take focus from the
//! row the list opened on, so hover counts only on a mouse movement.

use bevy::ecs::message::MessageCursor;
use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::KeyboardInput;
use bevy::picking::pointer::{PointerAction, PointerId, PointerInput};
use bevy::prelude::*;

/// One hover system's view of the mouse. Each system keeps its own.
#[derive(SystemParam)]
pub struct ListHover<'w, 's> {
    pointer: Option<Res<'w, Messages<PointerInput>>>,
    keys: Option<Res<'w, Messages<KeyboardInput>>>,
    pointer_cursor: Local<'s, MessageCursor<PointerInput>>,
    key_cursor: Local<'s, MessageCursor<KeyboardInput>>,
    taken: Local<'s, Option<Entity>>,
}

impl ListHover<'_, '_> {
    /// The row that takes focus this run, from `(row, hovered)` pairs.
    ///
    /// The mouse must have moved. Movement inside the row that last took focus
    /// answers again only after a key press, a button press or a wheel turn: a
    /// list that scrolls to its cursor would otherwise run on under a pointer
    /// that stays on one row. Call it on every run, before any early return,
    /// so that movement made while the list is inactive is not replayed.
    pub(crate) fn take(
        &mut self,
        rows: impl IntoIterator<Item = (Entity, bool)>,
    ) -> Option<Entity> {
        let mut moved = false;
        let mut rearm = false;
        if let Some(events) = self.pointer.as_deref() {
            for event in self.pointer_cursor.read(events) {
                if event.pointer_id != PointerId::Mouse {
                    continue;
                }
                match event.action {
                    PointerAction::Move { delta } => {
                        moved |= delta.is_finite() && delta != Vec2::ZERO;
                    }
                    PointerAction::Press(_) | PointerAction::Scroll { .. } => rearm = true,
                    _ => {}
                }
            }
        }
        if let Some(events) = self.keys.as_deref() {
            for event in self.key_cursor.read(events) {
                rearm |= event.state.is_pressed();
            }
        }
        if rearm {
            *self.taken = None;
        }
        if !moved {
            return None;
        }
        let row = rows
            .into_iter()
            .find_map(|(row, hovered)| hovered.then_some(row));
        if *self.taken == row {
            return None;
        }
        *self.taken = row;
        row
    }
}

#[cfg(test)]
pub(crate) mod test_pointer {
    use super::*;
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::pointer::Location;

    /// One real movement of the mouse. The app must hold `Messages<PointerInput>`.
    pub(crate) fn move_mouse(app: &mut App) {
        write(app, PointerAction::Move { delta: Vec2::X });
    }

    pub(crate) fn write(app: &mut App, action: PointerAction) {
        let location = Location {
            target: NormalizedRenderTarget::None {
                width: 1280,
                height: 720,
            },
            position: Vec2::ZERO,
        };
        app.world_mut()
            .write_message(PointerInput::new(PointerId::Mouse, location, action));
    }
}

#[cfg(test)]
mod tests {
    use super::test_pointer::{move_mouse, write};
    use super::*;
    use bevy::picking::hover::Hovered;
    use bevy::picking::pointer::PointerButton;

    #[derive(Resource, Default)]
    struct Taken(Vec<Entity>);

    fn record(mut hover: ListHover, rows: Query<(Entity, &Hovered)>, mut taken: ResMut<Taken>) {
        taken
            .0
            .extend(hover.take(rows.iter().map(|(row, hovered)| (row, hovered.0))));
    }

    fn drain(app: &mut App) -> Vec<Entity> {
        app.update();
        std::mem::take(&mut app.world_mut().resource_mut::<Taken>().0)
    }

    #[test]
    fn a_row_takes_focus_on_movement_and_not_by_appearing_under_the_pointer() {
        let mut app = App::new();
        app.add_message::<PointerInput>()
            .init_resource::<Taken>()
            .add_systems(Update, record);
        let first = app.world_mut().spawn(Hovered(true)).id();
        assert!(drain(&mut app).is_empty());
        move_mouse(&mut app);
        assert_eq!(drain(&mut app), [first]);
        move_mouse(&mut app);
        assert!(
            drain(&mut app).is_empty(),
            "a scrolled list must not run on"
        );
        write(&mut app, PointerAction::Press(PointerButton::Primary));
        assert!(drain(&mut app).is_empty());
        move_mouse(&mut app);
        assert_eq!(drain(&mut app), [first]);
        app.world_mut().entity_mut(first).insert(Hovered(false));
        let second = app.world_mut().spawn(Hovered(true)).id();
        assert!(drain(&mut app).is_empty());
        move_mouse(&mut app);
        assert_eq!(drain(&mut app), [second]);
    }
}
