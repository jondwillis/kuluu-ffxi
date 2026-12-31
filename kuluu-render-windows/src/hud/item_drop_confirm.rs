//! The Yes | No panel under the Item submenu's Drop row. The general menu keeps
//! the submenu drawn without focus (`menu::generic_menu_suppressed`), and this
//! panel stands below it in the same column.

use crate::hud::list_hover::ListHover;
use bevy::picking::events::PointerRelease;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu::{MenuRowActivated, DROP_CONFIRM_ENTRIES};
use crate::hud::menu_list::{self, MenuList, MenuListRow};
use crate::hud::style::{self, space};
use kuluu_render_core::components::InGameEntity;
use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};

/// Room between the submenu and the panel. The reference leaves 34 pixels at
/// 1280x720; the column's row gap supplies the rest.
const GAP_ABOVE: style::Length = style::Length::points(34.0 - space::GUTTER.pt());

/// The panel's frame.
#[derive(Component)]
struct ItemDropConfirmPanel;

#[derive(Component)]
struct ItemDropConfirmRow(usize);

/// The confirm level on top of `mode`: its title and cursor.
fn confirm_level(mode: &InputMode) -> Option<(MenuKind, usize)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    stack
        .current()
        .filter(|level| matches!(level.kind, MenuKind::ItemDropConfirm { .. }))
        .map(|level| (level.kind, level.cursor))
}

fn spawn_item_drop_confirm(mut commands: Commands) {
    let (list, mut node, fill, border) = menu_list::frame();
    menu_list::place_titled_pane(&mut node);
    node.margin.top = GAP_ABOVE.val();
    commands
        .spawn((
            InGameEntity,
            ItemDropConfirmPanel,
            // Below the general menu, which holds the Item submenu.
            HudPlace::at(HudRegion::RightMenus).order(1),
            style::command_menu_layer(),
            list,
            node,
            fill,
            border,
        ))
        .with_children(|panel| {
            crate::hud::chrome::spawn_title_row(panel, |row| {
                style::spawn_title(row, (), "Commands");
            });
            menu_list::spawn_slots(panel, DROP_CONFIRM_ENTRIES.len(), |row, slot| {
                row.insert(ItemDropConfirmRow(slot));
            });
        });
}

fn update_item_drop_confirm(
    mode: Res<InputMode>,
    mut panel: Query<(&mut MenuList, &mut Node), With<ItemDropConfirmPanel>>,
) {
    let want = confirm_level(&mode).map(|(_, cursor)| MenuList {
        rows: DROP_CONFIRM_ENTRIES
            .iter()
            .map(|label| MenuListRow::pill(*label))
            .collect(),
        cursor: Some(cursor.min(DROP_CONFIRM_ENTRIES.len() - 1)),
        focused: true,
        ..default()
    });
    for (mut list, mut node) in &mut panel {
        menu_list::present(&mut node, &mut list, want.clone());
    }
}

fn hover_item_drop_confirm(
    mut mode: ResMut<InputMode>,
    mut hover: ListHover,
    rows: Query<(Entity, &Hovered, &ItemDropConfirmRow)>,
) {
    let pointed = hover.take(rows.iter().map(|(row, hovered, _)| (row, hovered.0)));
    let Some((_, cursor)) = confirm_level(&mode) else {
        return;
    };
    let Some((_, _, row)) = pointed.and_then(|row| rows.get(row).ok()) else {
        return;
    };
    if row.0 == cursor {
        return;
    }
    if let InputMode::Menu(stack) = &mut *mode {
        set_cursor(stack, row.0);
    }
}

fn set_cursor(stack: &mut MenuStack, cursor: usize) {
    if let Some(level) = stack.current_mut() {
        level.cursor = cursor;
    }
}

fn click_item_drop_confirm(
    mode: Res<InputMode>,
    rows: Query<&ItemDropConfirmRow>,
    parents: Query<&ChildOf>,
    mut releases: MessageReader<PointerRelease>,
    mut out: MessageWriter<MenuRowActivated>,
) {
    let pressed = super::primary_released_rows(&mut releases, &rows, &parents);
    if confirm_level(&mode).is_none() {
        return;
    }
    for row in pressed {
        out.write(MenuRowActivated {
            slot: row.0,
            provider: None,
        });
    }
}

/// Draws the drop confirm and turns pointer input on its rows into cursor moves
/// and [`MenuRowActivated`]. `schedule` spawns the panel; the host despawns
/// `InGameEntity` roots.
pub struct ItemDropConfirmPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl ItemDropConfirmPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for ItemDropConfirmPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.add_systems(self.spawn_schedule, spawn_item_drop_confirm)
            .add_systems(
                Update,
                (
                    update_item_drop_confirm
                        .before(menu_list::MenuListSet)
                        .before(crate::hud::chrome::apply_panel_chrome),
                    (hover_item_drop_confirm, click_item_drop_confirm)
                        .in_set(super::menu_navigation::MenuNavigationSet::Pointer),
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu;

    const CONFIRM: MenuKind = MenuKind::ItemDropConfirm {
        container: 0,
        index: 1,
        item_no: 4096,
        quantity: 1,
    };

    fn panel(app: &mut App) -> (HudPlace, Node, MenuList) {
        let world = app.world_mut();
        let mut q =
            world.query_filtered::<(&HudPlace, &Node, &MenuList), With<ItemDropConfirmPanel>>();
        let (place, node, list) = q.single(world).expect("one drop confirm");
        (*place, node.clone(), list.clone())
    }

    #[test]
    fn the_confirm_panel_stacks_under_the_item_submenu_at_the_panel_width() {
        let mut stack = MenuStack::direct(MenuKind::ItemAction {
            container: 0,
            index: 1,
            item_no: 4096,
        });
        stack.push(CONFIRM);
        stack.current_mut().unwrap().cursor = menu::DROP_CONFIRM_DEFAULT;
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .add_systems(Startup, spawn_item_drop_confirm)
            .add_systems(Update, update_item_drop_confirm);
        app.update();
        let (place, node, list) = panel(&mut app);
        assert_eq!(place, HudPlace::at(HudRegion::RightMenus).order(1));
        assert_eq!(node.display, Display::Flex);
        assert_eq!(node.min_width, space::PANEL_WIDTH.val());
        assert_eq!(node.margin.top, GAP_ABOVE.val());
        assert_eq!(list.cursor, Some(menu::DROP_CONFIRM_DEFAULT));
        assert_eq!(
            list.rows
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            DROP_CONFIRM_ENTRIES
        );
        let world = app.world_mut();
        assert!(world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.0 == menu::menu_title(CONFIRM)));

        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(panel(&mut app).1.display, Display::None);
    }
}
