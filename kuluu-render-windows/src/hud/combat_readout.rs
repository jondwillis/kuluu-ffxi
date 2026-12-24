//! The Attack and Defense line and the eight element resistances, as the
//! equipment screen and the monster equipment panel draw them. The values are
//! the player's s2c 0x061 ones.

use bevy::prelude::*;
use kuluu_render_ui::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

/// The element indices of each row: fire, wind, thunder and light over ice,
/// earth, water and dark.
const RESIST_ROWS: [[usize; 4]; 2] = [[0, 2, 4, 6], [1, 3, 5, 7]];
/// The fire icon's index in the element icon texture; the others follow it in
/// element order.
const RESIST_ICON_BASE: usize = 106;
const RESIST_ICON_SIZE: super::style::Length = super::style::Length::points(10.0);

#[derive(Component)]
pub(super) struct ResistIcon(usize);

pub(super) fn combat_line(attack: u16, defense: u16) -> String {
    format!("Attack {attack:>3} Defense {defense:>3}")
}

/// Spawns the two resistance rows. `value` spawns the number of one element
/// beside its icon.
pub(super) fn spawn_resist_rows(
    parent: &mut ChildSpawnerCommands,
    mut value: impl FnMut(&mut ChildSpawnerCommands, usize),
) {
    for row in RESIST_ROWS {
        parent
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                ..default()
            })
            .with_children(|line| {
                for element in row {
                    line.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        flex_basis: Val::Percent(25.0),
                        ..default()
                    })
                    .with_children(|cell| {
                        cell.spawn((
                            ResistIcon(element),
                            Node {
                                width: RESIST_ICON_SIZE.val(),
                                height: RESIST_ICON_SIZE.val(),
                                display: Display::None,
                                ..default()
                            },
                            ImageNode::default(),
                        ));
                        value(cell, element);
                    });
                }
            });
    }
}

/// Shows each element icon once the install's texture is read.
pub(super) fn load_resist_icons(
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    mut icons: Query<(&ResistIcon, &mut Node, &mut ImageNode)>,
) {
    let (Some(mut atlas), Some(dat_root), Some(mut images)) = (atlas, dat_root, images) else {
        return;
    };
    for (icon, mut node, mut image) in &mut icons {
        if node.display != Display::None {
            continue;
        }
        if let Some(handle) = atlas.ensure(
            "menu    frames  ",
            RESIST_ICON_BASE + icon.0,
            &dat_root,
            &mut images,
        ) {
            image.image = handle;
            node.display = Display::Flex;
        }
    }
}
