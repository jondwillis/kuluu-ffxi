//! Optional bag tab strip above the Items list (enhancement).
//!
//! The reference Items window has no tab strip, and its window-change key only
//! toggles the list and the Options box. This plugin adds one tab per pane for
//! pointer jumps and lets the window-change key
//! (`item_screen::select_active_window`) step through the panes too. It
//! registers no transfer or sort command of its own, so omitting it leaves the
//! baseline window unchanged.

use bevy::picking::events::PointerPress;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::px;
use bevy::ui_widgets::Button;

use crate::hud::item_detail::SortOptions;
use crate::hud::item_screen::{
    item_screen_mode, items_open, items_window_bags, set_display, unleased_locker_pane,
    ItemScreenContainer, ItemScreenMode, ItemWindowRoot, BAG_DISPLAY_ORDER, LIST_WIDTH_PX,
};
use crate::hud::item_ui::{text_font, theme};
use crate::hud::menu_cell_art::{bare_cell, BareCell, MenuCellFocus};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;

/// Adds the Inv|Satchel tab strip to the Items window. The HUD presentation
/// group includes it only when the `enhanced-item-bag-tabs` feature is built,
/// so the reference baseline window has no strip.
pub struct ItemBagTabsPlugin;

/// Ordering label for the tab systems.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ItemBagTabsSet;

impl Plugin for ItemBagTabsPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .get_resource_or_init::<SortOptions>()
            .window_key_cycles_bags = true;
        app.add_systems(
            Update,
            (
                attach_bag_tab_strip,
                update_bag_tabs.after(crate::hud::item_screen::ItemsWindowSet::Rows),
                bag_tab_mouse_system,
            )
                .in_set(ItemBagTabsSet),
        );
    }
}

/// Inserts the strip as the first child of each new Items window root.
fn attach_bag_tab_strip(mut commands: Commands, roots: Query<Entity, Added<ItemWindowRoot>>) {
    for root in &roots {
        let mut strip = Entity::PLACEHOLDER;
        commands.entity(root).with_children(|col| {
            strip = spawn_bag_tabs(col);
        });
        commands.entity(root).insert_children(0, &[strip]);
    }
}

/// Short bag names for the tab strip; the header still shows the full
/// `container::name`.
pub fn tab_label(id: u8) -> &'static str {
    use ffxi_proto::map::container as c;
    match id {
        c::LOC_INVENTORY => "Inv",
        c::LOC_MOGSAFE => "Safe",
        c::LOC_MOGSAFE2 => "Safe2",
        c::LOC_STORAGE => "Storage",
        c::LOC_MOGLOCKER => "Locker",
        c::LOC_MOGSATCHEL => "Satchel",
        c::LOC_MOGSACK => "Sack",
        c::LOC_MOGCASE => "Case",
        c::LOC_WARDROBE => "Wdr1",
        c::LOC_WARDROBE2 => "Wdr2",
        c::LOC_WARDROBE3 => "Wdr3",
        c::LOC_WARDROBE4 => "Wdr4",
        c::LOC_WARDROBE5 => "Wdr5",
        c::LOC_WARDROBE6 => "Wdr6",
        c::LOC_WARDROBE7 => "Wdr7",
        c::LOC_WARDROBE8 => "Wdr8",
        c::LOC_TEMPITEMS => "Temp",
        c::LOC_RECYCLEBIN => "Bin",
        _ => "?",
    }
}

/// The bag tab strip above the item list; hidden while only one bag is
/// accessible.
#[derive(Component)]
pub(crate) struct BagTabRow;

/// One tab in the strip; the index is a position into
/// `accessible_containers`, not a container id.
#[derive(Component, Clone, Copy)]
pub(crate) struct BagTab(usize);

#[derive(Component, Clone, Copy)]
pub(crate) struct BagTabText(usize);

fn spawn_bag_tabs(col: &mut ChildSpawnerCommands) -> Entity {
    col.spawn((
        BagTabRow,
        Node {
            width: px(LIST_WIDTH_PX),
            max_width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: px(3.0),
            row_gap: px(3.0),
            display: Display::None,
            ..default()
        },
    ))
    .with_children(|strip| {
        for i in 0..BAG_DISPLAY_ORDER.len() {
            strip
                .spawn((
                    BagTab(i),
                    Button,
                    Hovered::default(),
                    bare_cell(
                        Node {
                            padding: UiRect::axes(px(6.0), px(2.0)),
                            border: UiRect::all(px(1.0)),
                            display: Display::None,
                            ..default()
                        },
                        BareCell::default(),
                    ),
                ))
                .with_children(|tab| {
                    tab.spawn((
                        BagTabText(i),
                        Text::new(""),
                        text_font(11.0),
                        TextColor(theme::MUTED),
                    ));
                });
        }
    })
    .id()
}

/// Drives the tab strip: one tab per accessible bag in display order, active
/// bag highlighted. Split from `update_item_screen` so the tab queries stay
/// disjoint from the window's text/icon queries.
pub(crate) fn update_bag_tabs(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    active_bag: Res<ItemScreenContainer>,
    mut strip_q: Query<&mut Node, (With<BagTabRow>, Without<BagTab>)>,
    mut tab_q: Query<(&BagTab, &mut Node, &mut MenuCellFocus), Without<BagTabRow>>,
    mut text_q: Query<(&BagTabText, &mut Text, &mut TextColor)>,
) {
    if !items_open(&mode) {
        return;
    }
    // Bag tabs belong to the full inventory browser; the action-ring Usable list
    // is a flat cross-container list with no bags to flip.
    let inventory = item_screen_mode(&mode) == Some(ItemScreenMode::Inventory);
    let bags = items_window_bags(&state.snapshot);
    let strip_visible =
        inventory && bags.len() > 1 && !unleased_locker_pane(&state.snapshot, active_bag.0);
    if let Ok(mut node) = strip_q.single_mut() {
        set_display(&mut node, strip_visible);
    }
    for (tab, mut node, mut focus) in tab_q.iter_mut() {
        let visible = strip_visible && tab.0 < bags.len();
        set_display(&mut node, visible);
        if visible {
            let want = MenuCellFocus(bags[tab.0] == active_bag.0);
            if *focus != want {
                *focus = want;
            }
        }
    }
    for (tag, mut text, mut color) in text_q.iter_mut() {
        let Some(&id) = bags.get(tag.0) else {
            continue;
        };
        let want = tab_label(id);
        if **text != want {
            **text = want.to_string();
        }
        let want_color = if id == active_bag.0 {
            theme::TITLE
        } else {
            theme::MUTED
        };
        if color.0 != want_color {
            color.0 = want_color;
        }
    }
}

/// Clicking a tab jumps straight to that bag (the keyboard path is the
/// "Select active window" key, which this plugin lets step through the panes).
pub(crate) fn bag_tab_mouse_system(
    mut mode: ResMut<InputMode>,
    state: Res<SceneState>,
    mut active_bag: ResMut<ItemScreenContainer>,
    tabs: Query<&BagTab>,
    mut presses: MessageReader<PointerPress>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = crate::hud::primary_pressed_rows(&mut presses, &tabs, &parents);
    // A chat line over the window leaves the pointer nothing to act on.
    if !matches!(*mode, InputMode::Menu(_)) || !items_open(&mode) {
        return;
    }
    for tab in pressed_rows {
        let bags = items_window_bags(&state.snapshot);
        let Some(&id) = bags.get(tab.0) else {
            continue;
        };
        if id != active_bag.0 {
            active_bag.0 = id;
            if let InputMode::Menu(stack) = &mut *mode {
                if let Some(level) = stack.current_mut() {
                    level.cursor = 0;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(with_tabs: bool) -> App {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<ItemScreenContainer>()
            .insert_resource(InputMode::World)
            .add_message::<PointerPress>();
        app.world_mut().spawn((ItemWindowRoot, Node::default()));
        if with_tabs {
            app.add_plugins(ItemBagTabsPlugin);
        }
        app
    }

    #[test]
    fn every_tab_is_a_shared_cell() {
        let mut app = app(true);
        app.update();
        app.update();
        let world = app.world_mut();
        let cells = world
            .query_filtered::<&BareCell, With<BagTab>>()
            .iter(world)
            .count();
        assert_eq!(cells, BAG_DISPLAY_ORDER.len());
    }

    #[test]
    fn every_display_order_bag_has_a_tab_label() {
        for &id in BAG_DISPLAY_ORDER {
            assert_ne!(tab_label(id), "?", "container {id} missing a tab label");
        }
    }

    #[test]
    fn only_the_plugin_lets_the_window_key_cycle_bags() {
        for with_tabs in [false, true] {
            let mut app = app(with_tabs);
            let sort = app.world_mut().get_resource_or_init::<SortOptions>();
            assert_eq!(sort.window_key_cycles_bags, with_tabs);
        }
    }

    #[test]
    fn the_baseline_window_has_no_tab_strip() {
        let mut app = app(false);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&BagTabRow>().iter(world).count(), 0);
    }

    #[test]
    fn the_plugin_adds_one_strip_as_the_first_child_of_the_window() {
        let mut app = app(true);
        app.update();
        app.update();
        let world = app.world_mut();
        let strips: Vec<Entity> = world
            .query_filtered::<Entity, With<BagTabRow>>()
            .iter(world)
            .collect();
        assert_eq!(strips.len(), 1);
        let root = world
            .query_filtered::<Entity, With<ItemWindowRoot>>()
            .single(world)
            .unwrap();
        let children = world.get::<Children>(root).unwrap();
        assert_eq!(children[0], strips[0]);
        assert_eq!(
            world.query::<&BagTab>().iter(world).count(),
            BAG_DISPLAY_ORDER.len()
        );
    }
}
