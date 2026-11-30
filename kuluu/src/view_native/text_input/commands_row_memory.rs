//! The row the Commands menu reopens on. The reference stores it when the
//! player closes the list. A close forced by a zone change or a lost session
//! leaves the stored row alone, as does a close with a child window open.

use super::*;
use kuluu_render::hud::menu::root_entries;

/// The Commands row of the last player-driven close. A new session opens on
/// the first row.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandsRowMemory {
    pub row: usize,
}

#[derive(Default)]
struct Watch {
    /// A menu was open on the previous frame.
    open: bool,
    /// The Commands list alone was on screen, with its row and zone.
    root_alone: Option<(usize, u64)>,
}

pub struct CommandsRowMemoryPlugin;

impl Plugin for CommandsRowMemoryPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<CommandsRowMemory>().add_systems(
            Update,
            remember_commands_row
                .after(handle_input_system)
                .after(super::text_input_system)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

fn remember_commands_row(
    mut mode: ResMut<InputMode>,
    scene: Res<SceneState>,
    mut memory: ResMut<CommandsRowMemory>,
    mut watch: Local<Watch>,
) {
    let zone = scene.snapshot.zone_generation;
    let InputMode::Menu(stack) = &mut *mode else {
        // Only a close from the bare list stores its row. A child window open
        // at the close, or a new zone, means the player did not close it.
        if let Some((row, was_zone)) = watch.root_alone.take() {
            if watch.open && was_zone == zone && memory.row != row {
                memory.row = row;
            }
        }
        watch.open = false;
        return;
    };
    let bare = stack.commands.is_none()
        && stack.levels.len() == 1
        && stack.levels[0].kind == MenuKind::Root;
    if bare && !watch.open {
        let last = root_entries().len().saturating_sub(1);
        stack.levels[0].cursor = memory.row.min(last);
    }
    watch.open = true;
    watch.root_alone = bare.then(|| (stack.levels[0].cursor, zone));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<CommandsRowMemory>()
            .insert_resource(InputMode::World)
            .insert_resource(SceneState::default())
            .add_systems(Update, remember_commands_row);
        app
    }

    fn open(app: &mut App) -> usize {
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(MenuStack::root());
        app.update();
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.current().unwrap().cursor,
            _ => unreachable!(),
        }
    }

    fn set_cursor(app: &mut App, cursor: usize) {
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.levels[0].cursor = cursor;
        }
        app.update();
    }

    fn close(app: &mut App) {
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
    }

    /// Reference sequence: Escape on one row, a child window open, then a
    /// zone change closes the list. The next open shows the Escape row.
    #[test]
    fn a_zone_forced_close_keeps_the_row_of_the_last_escape() {
        let mut app = app();
        assert_eq!(open(&mut app), 0, "first open");
        set_cursor(&mut app, 7);
        close(&mut app);
        assert_eq!(open(&mut app), 7, "reopens on the escape row");
        set_cursor(&mut app, 11);
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.push(MenuKind::Items);
        }
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        close(&mut app);
        assert_eq!(open(&mut app), 7, "the forced close stored nothing");
    }

    #[test]
    fn a_zone_change_with_only_the_list_open_stores_nothing() {
        let mut app = app();
        open(&mut app);
        set_cursor(&mut app, 5);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        close(&mut app);
        assert_eq!(open(&mut app), 0);
    }
}
