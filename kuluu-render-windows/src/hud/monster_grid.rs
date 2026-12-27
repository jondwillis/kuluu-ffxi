//! The monster equipment panel: the species icon, the 12-slot instinct grid,
//! Attack, Defense and the element resistances. It stands between the status
//! panel and the list window. A feature fills [`MonsterGrid`]; the panel is
//! hidden while it is empty or the status panel is closed.
//!
//! The order and placement are in
//! docs/monstrosity-naming-and-faculties-filters-reference-implement-084c-w77-20261224.json.

use bevy::prelude::*;

use super::chrome::grid_cell_colors;
use super::combat_readout::{combat_line, load_resist_icons, spawn_resist_rows};
use super::item_dat_root::{ItemDatRoot, ItemIconCache};
use super::item_grid::{spawn_item_cell_sized, CellOverlay, CellSize};
use super::item_ui::set_icon;
use super::style::{self, space, theme};
use kuluu_render_ui::input_mode::InputMode;

pub const GRID_SLOTS: usize = 12;
/// The reference lays the slots out four wide.
const GRID_COLUMNS: u16 = 4;
const CELL: CellSize = CellSize {
    frame: 32.0,
    icon: 30.0,
};
const TEXT_SIZE: style::Length = style::Length::points(11.0);

/// The player's s2c 0x061 combat values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MonsterCombat {
    pub attack: u16,
    pub defense: u16,
    pub resist: [i16; 8],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MonsterGridModel {
    /// The item whose icon pictures the current species.
    pub species: Option<u16>,
    /// The instinct item in each slot.
    pub items: [Option<u16>; GRID_SLOTS],
    pub cost: u32,
    pub limit: u32,
    /// The cost takes the place of the experience block of the status panel.
    pub show_cost: bool,
    /// The highlighted slot.
    pub cursor: Option<usize>,
    /// The arrows move the highlight; a held slot draws dimmer.
    pub focused: bool,
    /// Absent until the server has sent the values.
    pub combat: Option<MonsterCombat>,
}

impl MonsterGridModel {
    pub fn cost_value(&self) -> String {
        format!("{}/{}", self.cost, self.limit)
    }
}

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MonsterGrid(pub Option<MonsterGridModel>);

/// The Customization windows draw the panel beside the status panel. The
/// Status list draws the status panel alone, in a field zone and in the
/// Feretory (docs/monstrosity-menu-window-lifetime-implement-d433-w214-20261227.json,
/// docs/monstrosity-paired-observations-20261202.json step 4).
pub(super) fn equip_panel_shown(grid: &MonsterGrid, mode: Option<&InputMode>) -> bool {
    grid.0.is_some() && mode.is_some_and(super::status_sidebar::customization_is_open)
}

#[derive(Component)]
struct EquipPanel;

/// What a cell of the panel pictures.
#[derive(Component, Clone, Copy)]
enum PanelIcon {
    Species,
    Slot(usize),
}

#[derive(Component)]
struct GridCell(usize);

#[derive(Component)]
struct CombatText;

#[derive(Component)]
struct ResistText(usize);

pub(super) fn register(app: &mut App) {
    app.init_resource::<MonsterGrid>()
        .add_systems(Update, (update_equip_panel, load_resist_icons));
}

fn value_text(parent: &mut ChildSpawnerCommands, mark: impl Bundle) {
    parent.spawn((
        mark,
        Text::new(""),
        style::text_font(TEXT_SIZE),
        TextColor(theme::TEXT),
        style::text_outline(),
    ));
}

pub(super) fn spawn_equip_panel(row: &mut ChildSpawnerCommands) {
    let (mut node, fill, border) = super::chrome::menu_frame();
    node.width = space::MONSTER_LIST_WIDTH.val();
    node.flex_direction = FlexDirection::Column;
    node.align_items = AlignItems::Center;
    node.row_gap = space::GUTTER.val();
    node.display = Display::None;
    row.spawn((EquipPanel, node, fill, border))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexStart,
                    row_gap: space::GUTTER.val(),
                    ..default()
                })
                .with_children(|cells| {
                    spawn_item_cell_sized(
                        cells,
                        (),
                        PanelIcon::Species,
                        (),
                        CellOverlay::Name(""),
                        Handle::default(),
                        CELL,
                        |_| {},
                    );
                    cells
                        .spawn(Node {
                            display: Display::Grid,
                            grid_template_columns: RepeatedGridTrack::auto(GRID_COLUMNS),
                            ..default()
                        })
                        .with_children(|grid| {
                            for slot in 0..GRID_SLOTS {
                                spawn_item_cell_sized(
                                    grid,
                                    GridCell(slot),
                                    PanelIcon::Slot(slot),
                                    (),
                                    CellOverlay::Name(""),
                                    Handle::default(),
                                    CELL,
                                    |_| {},
                                );
                            }
                        });
                });
            value_text(panel, CombatText);
            // Stretched, so that the four columns share the panel's width.
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_self: AlignSelf::Stretch,
                    padding: UiRect::horizontal(space::GUTTER.val()),
                    ..default()
                })
                .with_children(|resists| {
                    spawn_resist_rows(resists, |cell, element| {
                        value_text(cell, ResistText(element));
                    });
                });
        });
}

fn set_text(text: &mut Mut<Text>, want: String) {
    if text.0 != want {
        text.0 = want;
    }
}

fn update_equip_panel(
    grid: Res<MonsterGrid>,
    mode: Option<Res<InputMode>>,
    dat_root: Option<Res<ItemDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    mut cache: ResMut<ItemIconCache>,
    mut panel: Query<&mut Node, (With<EquipPanel>, Without<PanelIcon>)>,
    mut icons: Query<(&PanelIcon, &mut ImageNode, &mut Node), Without<EquipPanel>>,
    mut combat: Query<&mut Text, (With<CombatText>, Without<ResistText>)>,
    mut resists: Query<(&ResistText, &mut Text), Without<CombatText>>,
    mut cells: Query<(&GridCell, &mut BackgroundColor, &mut BorderColor)>,
) {
    let display = if equip_panel_shown(&grid, mode.as_deref()) {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut panel {
        if node.display != display {
            node.display = display;
        }
    }
    let Some(model) = grid.0 else {
        return;
    };
    for (cell, mut fill, mut edge) in &mut cells {
        let (want_fill, want_edge) = grid_cell_colors(model.cursor == Some(cell.0), model.focused);
        fill.set_if_neq(want_fill);
        edge.set_if_neq(want_edge);
    }
    for mut text in &mut combat {
        let want = model.combat.map_or_else(
            || "Attack   — Defense   —".to_owned(),
            |combat| combat_line(combat.attack, combat.defense),
        );
        set_text(&mut text, want);
    }
    for (resist, mut text) in &mut resists {
        let want = model.combat.map_or_else(
            || "—".to_owned(),
            |combat| combat.resist[resist.0].to_string(),
        );
        set_text(&mut text, want);
    }
    let (Some(dat_root), Some(mut images)) = (dat_root, images) else {
        return;
    };
    for (icon, mut image, mut node) in &mut icons {
        let item = match *icon {
            PanelIcon::Species => model.species,
            PanelIcon::Slot(slot) => model.items[slot],
        };
        let handle = item.and_then(|item| cache.ensure(item, &dat_root, &mut images));
        let shown = if handle.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != shown {
            node.display = shown;
        }
        set_icon(&mut image, handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_navigation::{MenuPageId, MenuRoute};
    use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

    fn panel(app: &mut App) -> Display {
        app.world_mut()
            .query_filtered::<&Node, With<EquipPanel>>()
            .single(app.world())
            .unwrap()
            .display
    }

    fn texts<C: Component>(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query_filtered::<&Text, With<C>>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect()
    }

    #[test]
    fn the_panel_shows_the_combat_values_beside_the_status_panel() {
        let mut app = App::new();
        app.init_resource::<ItemIconCache>()
            .insert_resource(InputMode::World)
            .add_systems(Startup, |mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(spawn_equip_panel);
            });
        register(&mut app);
        app.world_mut().resource_mut::<MonsterGrid>().0 = Some(MonsterGridModel {
            combat: Some(MonsterCombat {
                attack: 554,
                defense: 725,
                resist: [1, 2, 3, 4, 5, 6, 7, 8],
            }),
            ..default()
        });
        app.update();
        assert_eq!(panel(&mut app), Display::None, "no status panel");

        app.insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Status)));
        app.update();
        assert_eq!(panel(&mut app), Display::None, "Status list");

        app.insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Provided {
            route: MenuRoute::Customization,
            page: MenuPageId::ROOT,
        })));
        app.update();
        assert_eq!(panel(&mut app), Display::Flex);
        assert_eq!(texts::<CombatText>(&mut app), [combat_line(554, 725)]);
        let mut resists = texts::<ResistText>(&mut app);
        resists.sort();
        assert_eq!(resists, ["1", "2", "3", "4", "5", "6", "7", "8"]);
    }
}
