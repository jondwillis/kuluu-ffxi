//! The row the Commands menu reopens on. The reference stores it when the
//! player closes the list. A close forced by a zone change or a lost session
//! leaves the stored row alone, as does a close with a child window open. A
//! server lock or an event start is the exception: it stores the root row,
//! also with a submenu open, through [`CommandsRowMemory::store_forced_close`].
//! The engaged Commands list keeps its own row, by command, because its rows
//! differ from the bare list's. The menus below Commands keep their rows in
//! [`super::menu_row_memory`].

use super::*;
use kuluu_render::hud::menu::root_page_bounds;
use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
use kuluu_render::hud::world_commands::{command_rows, WorldCommand};

/// The page-relative Commands row of the last player-driven close. A new
/// session opens on the first row. The reference reopens on page one at this
/// row even when the close happened on page two (kuluu-next-vxne.56).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandsRowMemory {
    pub row: usize,
}

impl CommandsRowMemory {
    /// Stores the root row of the Commands menu that `mode` holds, before a
    /// server lock or an event start closes it.
    pub(crate) fn store_forced_close(&mut self, mode: &InputMode) {
        let stack = match mode {
            InputMode::Menu(stack) => stack,
            InputMode::SubTarget(state) => match &*state.return_to {
                InputMode::Menu(stack) => stack,
                _ => return,
            },
            _ => return,
        };
        if stack.commands.is_some() {
            return;
        }
        let Some(root) = stack
            .levels
            .first()
            .filter(|level| level.kind == MenuKind::Root)
        else {
            return;
        };
        let (start, _) = root_page_bounds(root.cursor);
        self.row = root.cursor - start;
    }
}

#[derive(Default)]
struct Watch {
    /// A menu was open on the previous frame.
    open: bool,
    /// The Commands list alone was on screen, with its row and zone.
    root_alone: Option<(usize, u64)>,
}

/// The command of the engaged Commands list's last player-driven departure
/// (docs: reference frames win0/win1-menu reopen on Abilities after a
/// weapon skill).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngagedCommandMemory {
    pub command: Option<WorldCommand>,
}

/// The inventory row the Items list reopens on. The reference reopens on the
/// last row used and scrolls it to the top
/// (docs/items-cursor-row-rule-implement-084c-w78-20261224.json). A new character starts on row 1.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemsRowMemory {
    pub row: usize,
    owner: Option<u32>,
}

#[derive(Default)]
struct EngagedWatch {
    open: bool,
    /// The cursor's command the last time the engaged list was alone on screen, in this zone.
    /// A page opened from the list leaves it in place until the menu closes.
    last_root: Option<(WorldCommand, u64)>,
}

pub struct CommandsRowMemoryPlugin;

impl Plugin for CommandsRowMemoryPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        super::menu_row_memory::MenuRowMemoryPlugin::ensure(app);
        app.init_resource::<CommandsRowMemory>()
            .init_resource::<EngagedCommandMemory>()
            .init_resource::<ItemsRowMemory>()
            .add_systems(
                Update,
                (
                    remember_commands_row,
                    remember_engaged_command,
                    remember_items_row,
                )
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
        // A target step holds the menu underneath. Its confirm returns to the
        // Commands row it left (docs/abilities-menu-level99-observations.json).
        if matches!(&*mode, InputMode::SubTarget(_)) {
            return;
        }
        // Only a close from the bare list stores its row. A child window open
        // at the close, or a new zone, means the player did not close it.
        if let Some((row, was_zone)) = watch.root_alone.take() {
            let (start, _) = root_page_bounds(row);
            let page_row = row - start;
            if watch.open && was_zone == zone && memory.row != page_row {
                memory.row = page_row;
            }
        }
        watch.open = false;
        return;
    };
    let bare = stack.commands.is_none()
        && stack.levels.len() == 1
        && stack.levels[0].kind == MenuKind::Root;
    if bare && !watch.open {
        let (start, end) = root_page_bounds(0);
        stack.levels[0].cursor = start + memory.row.min(end - start - 1);
    }
    watch.open = true;
    watch.root_alone = bare.then(|| (stack.levels[0].cursor, zone));
}

/// Reopens the Items list of the inventory on the row where it was left.
fn remember_items_row(
    mut mode: ResMut<InputMode>,
    scene: Res<SceneState>,
    bag: Option<Res<kuluu_render::hud::item_screen::ItemScreenContainer>>,
    viewport: Option<ResMut<kuluu_render::hud::item_screen::ItemListViewport>>,
    mut memory: ResMut<ItemsRowMemory>,
    mut was_open: Local<bool>,
) {
    let (Some(bag), Some(mut viewport)) = (bag, viewport) else {
        return;
    };
    let owner = scene.snapshot.self_char_id;
    if memory.owner != owner {
        *memory = ItemsRowMemory {
            owner,
            ..Default::default()
        };
    }
    // A target step keeps the list underneath and returns to it.
    if matches!(&*mode, InputMode::SubTarget(_)) {
        return;
    }
    let level = match &mut *mode {
        InputMode::Menu(stack) => stack
            .levels
            .iter_mut()
            .find(|level| level.kind == MenuKind::Items),
        _ => None,
    };
    let Some(level) = level else {
        *was_open = false;
        return;
    };
    let inventory = bag.0 == ffxi_proto::map::container::LOC_INVENTORY;
    if !std::mem::replace(&mut *was_open, true) && inventory && level.cursor == 0 {
        let total = kuluu_render::hud::menu::items_window_rows(&scene.snapshot, bag.0, &[]).len();
        level.cursor = memory.row.min(total.saturating_sub(1));
        viewport.0 = kuluu_render::hud::item_screen::ListViewport::reopened(level.cursor, total);
    }
    if inventory {
        memory.row = level.cursor;
    }
}

const WORLD_COMMANDS_ROOT: MenuKind = MenuKind::Provided {
    route: MenuRoute::WorldCommands,
    page: MenuPageId::ROOT,
};

/// Reopens the engaged list on the stored command and stores the command the
/// player leaves it on. A list the engaged-menu owner holds opens on Switch
/// Target through that owner, so only a fresh player-opened list is restored.
fn remember_engaged_command(
    mut mode: ResMut<InputMode>,
    scene: Res<SceneState>,
    mut memory: ResMut<EngagedCommandMemory>,
    mut watch: Local<EngagedWatch>,
) {
    let zone = scene.snapshot.zone_generation;
    let engaged_root = match &mut *mode {
        InputMode::Menu(stack) => stack
            .commands
            .filter(|context| context.engaged)
            .filter(|_| stack.levels.first().map(|level| level.kind) == Some(WORLD_COMMANDS_ROOT))
            .map(|context| (context, stack)),
        _ => None,
    };
    let Some((context, stack)) = engaged_root else {
        if let Some((command, was_zone)) = watch.last_root.take() {
            if watch.open && was_zone == zone {
                memory.command = Some(command);
            }
        }
        watch.open = false;
        return;
    };
    let rows = command_rows(&context);
    let bare = stack.levels.len() == 1;
    if bare && !watch.open && context.engaged_menu.is_none() {
        if let Some(at) = memory
            .command
            .and_then(|command| rows.iter().position(|row| row.command == command))
        {
            stack.levels[0].cursor = at;
        }
    }
    watch.open = true;
    if bare {
        watch.last_root = rows
            .get(stack.levels[0].cursor)
            .map(|row| match row.command {
                // The next list opens with the row unswapped.
                WorldCommand::CallForHelp => (WorldCommand::Disengage, zone),
                command => (command, zone),
            });
    }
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

    /// An ability's target step holds the menu open underneath. The confirm
    /// returns to the Commands row it left.
    #[test]
    fn a_target_step_and_confirm_keep_the_commands_row() {
        let mut app = app();
        open(&mut app);
        set_cursor(&mut app, 5);
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::SubTarget(kuluu_render::input_mode::SubTargetState::open(
                kuluu_render::input_mode::SubTargetAction::Ability(245),
                0,
                InputMode::World,
            ));
        app.update();
        let mut returned = MenuStack::root();
        returned.levels[0].cursor = 5;
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(returned);
        app.update();
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => assert_eq!(stack.current().unwrap().cursor, 5),
            _ => unreachable!(),
        }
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

    /// Reference (kuluu-next-vxne.56, goldens commands-cursor-after-zone-*):
    /// a close on page two reopens on page one at the same page-relative row,
    /// including after a zone change.
    #[test]
    fn a_page_two_close_reopens_on_page_one_at_the_same_row() {
        let mut app = app();
        assert_eq!(open(&mut app), 0, "first open");
        set_cursor(&mut app, 15);
        close(&mut app);
        assert_eq!(open(&mut app), 3, "page two row three reopens as Items");
        set_cursor(&mut app, 12);
        close(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        assert_eq!(open(&mut app), 0, "page two row zero reopens as Status");
    }

    fn engaged_context() -> kuluu_render::hud::commands_context::CommandsContext {
        use kuluu_render::hud::commands_context::{CommandsContext, CommandsTargetKind};
        CommandsContext {
            entry: kuluu_render::input_mode::WorldCommandsEntry {
                self_id: 7,
                zone_generation: 0,
            },
            target: Some(9),
            target_kind: CommandsTargetKind::Mob,
            in_range: true,
            engaged: true,
            can_fish: false,
            treasure: false,
            mounted: false,
            chocobo: false,
            dig_refused: false,
            monipulator: false,
            call_for_help: false,
            conflict: None,
            engaged_menu: None,
        }
    }

    fn engaged_app() -> App {
        let mut app = App::new();
        app.init_resource::<EngagedCommandMemory>()
            .insert_resource(InputMode::World)
            .insert_resource(SceneState::default())
            .add_systems(Update, remember_engaged_command);
        app
    }

    fn engaged_cursor_command(app: &App) -> WorldCommand {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu expected");
        };
        command_rows(&stack.commands.unwrap())[stack.levels[0].cursor].command
    }

    /// Reference frames win0/win1-menu: after a weapon skill the engaged list
    /// reopens on Abilities, not its first row.
    #[test]
    fn the_engaged_list_reopens_on_the_last_command() {
        let mut app = engaged_app();
        let open = |app: &mut App| {
            *app.world_mut().resource_mut::<InputMode>() =
                InputMode::Menu(MenuStack::commands(engaged_context()));
            app.update();
        };
        open(&mut app);
        assert_eq!(engaged_cursor_command(&app), WorldCommand::SwitchTarget);
        let abilities = command_rows(&engaged_context())
            .iter()
            .position(|row| row.command == WorldCommand::Abilities)
            .unwrap();
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.levels[0].cursor = abilities;
        }
        app.update();
        // The weapon skill's target pick takes the list off screen.
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        open(&mut app);
        assert_eq!(engaged_cursor_command(&app), WorldCommand::Abilities);
    }

    /// A page opened from the list, then closed with the menu, still stores the row.
    #[test]
    fn a_page_opened_from_the_engaged_list_keeps_its_row() {
        let mut app = engaged_app();
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Menu(MenuStack::commands(engaged_context()));
        app.update();
        let abilities = command_rows(&engaged_context())
            .iter()
            .position(|row| row.command == WorldCommand::Abilities)
            .unwrap();
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.levels[0].cursor = abilities;
        }
        app.update();
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.push(MenuKind::Items);
        }
        app.update();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(
            app.world().resource::<EngagedCommandMemory>().command,
            Some(WorldCommand::Abilities)
        );
    }

    #[test]
    fn a_bare_list_close_does_not_feed_the_engaged_memory() {
        let mut app = engaged_app();
        open_plain(&mut app);
        assert_eq!(app.world().resource::<EngagedCommandMemory>().command, None);
    }

    fn open_plain(app: &mut App) {
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(MenuStack::root());
        app.update();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
    }

    #[test]
    fn the_items_list_reopens_on_its_last_row_at_the_top_of_the_page() {
        use kuluu_render::hud::item_screen::{ItemListViewport, ItemScreenContainer};
        let mut app = App::new();
        app.init_resource::<ItemsRowMemory>()
            .init_resource::<ItemScreenContainer>()
            .init_resource::<ItemListViewport>()
            .insert_resource(InputMode::World)
            .insert_resource(SceneState {
                snapshot: inventory_of(28),
                ..Default::default()
            })
            .add_systems(Update, remember_items_row);
        let open = |app: &mut App| {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Items);
            *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
            app.update();
        };
        open(&mut app);
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.levels.last_mut().unwrap().cursor = 14;
        }
        app.world_mut().resource_mut::<ItemListViewport>().0.start = 5;
        app.update();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.world_mut().resource_mut::<ItemListViewport>().0.start = 0;
        app.update();
        open(&mut app);
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.levels.last().unwrap().cursor, 14);
        assert_eq!(app.world().resource::<ItemListViewport>().start, 14);
    }

    fn inventory_of(count: u16) -> kuluu_snapshot::SceneSnapshot {
        let items = (0..count)
            .map(|i| kuluu_snapshot::InventoryItem {
                container: 0,
                index: i as u8 + 1,
                item_no: 4096 + i,
                quantity: 1,
                locked: false,
                unselectable: false,
                lock_flg: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
                bazaar_price: 0,
            })
            .collect();
        kuluu_snapshot::SceneSnapshot {
            containers: vec![kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 30,
                items,
            }],
            ..Default::default()
        }
    }
}
