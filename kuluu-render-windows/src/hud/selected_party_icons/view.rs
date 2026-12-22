//! The panel's nodes: the name over a row of status icons.

use bevy::prelude::*;

use super::model::PanelModel;
use crate::hud::status_ribbon::{StatusIconCache, StatusIconDatRoot};
use crate::hud::style::{self, pt, space, theme};

const NAME_FONT_PT: f32 = 12.0;
/// Icon edge. The reference panel's icons are smaller than the ribbon's.
const ICON_SIZE_PT: f32 = 14.0;
const ICON_GAP_PT: f32 = 0.0;
/// The row wraps after sixteen icons.
const ICONS_PER_ROW: f32 = 16.0;

#[derive(Component)]
pub(super) struct SelectedPartyIconsPanel;

#[derive(Component)]
pub(super) struct SelectedPartyIconsName;

#[derive(Component)]
pub(super) struct SelectedPartyIconsRow;

/// Spawns the hidden panel. In the lower-left tool row it follows the compass
/// and clock column and stands on the row's bottom.
pub(super) fn spawn_panel(tools: &mut ChildSpawnerCommands) {
    tools
        .spawn((
            SelectedPartyIconsPanel,
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                align_self: AlignSelf::FlexEnd,
                row_gap: pt(ICON_GAP_PT),
                margin: UiRect {
                    left: space::MARGIN.times(4.0).val(),
                    bottom: space::GUTTER.val(),
                    ..default()
                },
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|panel| {
            style::spawn_outlined(
                panel,
                Node::default(),
                SelectedPartyIconsName,
                "",
                NAME_FONT_PT,
                theme::TEXT,
            );
            panel.spawn((
                SelectedPartyIconsRow,
                Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: pt(ICON_GAP_PT),
                    row_gap: pt(ICON_GAP_PT),
                    max_width: pt(ICONS_PER_ROW * (ICON_SIZE_PT + ICON_GAP_PT)),
                    ..default()
                },
            ));
        });
}

/// Writes `model` into the panel. `redraw` says the icons changed or their art
/// may now load.
pub(super) fn show(
    commands: &mut Commands,
    model: Option<&PanelModel>,
    redraw: bool,
    panel: &mut Node,
    names: &mut Query<&mut Text, With<SelectedPartyIconsName>>,
    rows: &Query<Entity, With<SelectedPartyIconsRow>>,
    icons: &mut StatusIconCache,
    dat_root: &StatusIconDatRoot,
    images: &mut Assets<Image>,
) {
    let display = if model.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if panel.display != display {
        panel.display = display;
    }
    let Some(model) = model else {
        return;
    };
    for mut text in names.iter_mut() {
        if text.0 != model.name {
            text.0 = model.name.clone();
        }
    }
    if !redraw {
        return;
    }
    for row in rows {
        commands
            .entity(row)
            .despawn_related::<Children>()
            .with_children(|row| {
                for &icon in &model.icons {
                    if let Some(image) = icons.ensure(icon, dat_root, images) {
                        row.spawn((
                            ImageNode::new(image),
                            Node {
                                width: pt(ICON_SIZE_PT),
                                height: pt(ICON_SIZE_PT),
                                ..default()
                            },
                        ));
                    }
                }
            });
    }
}
