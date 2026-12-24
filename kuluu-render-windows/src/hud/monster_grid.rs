//! The 12-slot instinct grid and the cost line of the monster status panel. A
//! feature fills [`MonsterGrid`]; the panel is hidden while it is empty.

use bevy::prelude::*;

use super::item_dat_root::{ItemDatRoot, ItemIconCache};
use super::item_ui::set_icon;
use super::style::{self, space, theme};

pub const GRID_SLOTS: usize = 12;
/// The reference lays the slots out four wide.
const GRID_COLUMNS: u16 = 4;
const CELL: style::Length = style::Length::points(24.0);
const TEXT_SIZE: style::Length = style::Length::points(11.0);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MonsterGridModel {
    /// The instinct item in each slot.
    pub items: [Option<u16>; GRID_SLOTS],
    pub cost: u32,
    pub limit: u32,
}

impl MonsterGridModel {
    pub fn cost_line(&self) -> String {
        format!("Cost {}/{}", self.cost, self.limit)
    }
}

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MonsterGrid(pub Option<MonsterGridModel>);

#[derive(Component)]
pub(super) struct GridRoot;

#[derive(Component)]
pub(super) struct GridIcon(usize);

#[derive(Component)]
pub(super) struct GridCost;

pub(super) fn spawn_monster_grid(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            GridRoot,
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: space::GUTTER.val(),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn(Node {
                display: Display::Grid,
                grid_template_columns: RepeatedGridTrack::auto(GRID_COLUMNS),
                ..default()
            })
            .with_children(|grid| {
                for slot in 0..GRID_SLOTS {
                    grid.spawn((
                        Node {
                            width: CELL.val(),
                            height: CELL.val(),
                            border: UiRect::all(style::pt(1.0)),
                            ..default()
                        },
                        BorderColor::all(theme::FRAME_EDGE),
                    ))
                    .with_child((
                        GridIcon(slot),
                        ImageNode::default().with_color(Color::NONE),
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                    ));
                }
            });
            root.spawn((
                GridCost,
                Text::new(""),
                style::text_font(TEXT_SIZE),
                TextColor(theme::TEXT),
                style::text_outline(),
            ));
        });
}

pub(super) fn update_monster_grid(
    grid: Res<MonsterGrid>,
    dat_root: Option<Res<ItemDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    mut cache: ResMut<ItemIconCache>,
    mut root: Query<&mut Node, With<GridRoot>>,
    mut icons: Query<(&GridIcon, &mut ImageNode)>,
    mut cost: Query<&mut Text, With<GridCost>>,
) {
    let display = if grid.0.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut root {
        if node.display != display {
            node.display = display;
        }
    }
    let Some(model) = grid.0 else {
        return;
    };
    for mut text in &mut cost {
        let want = model.cost_line();
        if **text != want {
            **text = want;
        }
    }
    let (Some(dat_root), Some(mut images)) = (dat_root, images) else {
        return;
    };
    for (slot, mut image) in &mut icons {
        let handle =
            model.items[slot.0].and_then(|item| cache.ensure(item, &dat_root, &mut images));
        set_icon(&mut image, handle);
    }
}
