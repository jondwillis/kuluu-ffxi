use bevy::prelude::*;

use super::{chrome::menu_frame, style};
use crate::snapshot::SceneState;
use crate::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

#[derive(Component)]
pub(super) struct GilText;

#[derive(Component)]
struct GilValue;

/// A coin image node, hidden until the coin sprite loads.
#[derive(Component)]
pub(super) struct GilCoin;

pub(crate) struct CurrentGilPlugin;

impl Plugin for CurrentGilPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (update_gil, load_coin));
    }
}

pub(crate) fn spawn_current_gil(parent: &mut ChildSpawnerCommands, width: f32, height: f32) {
    spawn_current_gil_with(parent, width, height, |_| {});
}

/// [`spawn_current_gil`] with `overlay` spawned as the panel's last child, for
/// a control that takes over the box (an absolute node covers the gil lines).
pub(crate) fn spawn_current_gil_with(
    parent: &mut ChildSpawnerCommands,
    width: f32,
    height: f32,
    overlay: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let (mut node, background, border) = menu_frame();
    node.width = Val::Px(width);
    node.min_height = Val::Px(height);
    node.flex_direction = FlexDirection::Column;
    node.justify_content = JustifyContent::SpaceBetween;
    node.padding = UiRect::all(Val::Px(4.0));
    parent
        .spawn((node, background, border))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(2.0),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        GilText,
                        Text::new("Current Gil"),
                        style::text_font(12.0),
                        TextColor(style::theme::MUTED),
                    ));
                    row.spawn((
                        GilCoin,
                        Node {
                            width: Val::Px(14.0),
                            height: Val::Px(14.0),
                            display: Display::None,
                            ..default()
                        },
                        ImageNode::default(),
                    ));
                });
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::FlexEnd,
                    align_self: AlignSelf::Stretch,
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        GilValue,
                        GilText,
                        Text::new(""),
                        style::text_font(13.0),
                        TextColor(style::theme::TEXT),
                    ));
                });
            overlay(panel);
        });
}

fn update_gil(state: Res<SceneState>, mut values: Query<&mut Text, With<GilValue>>) {
    let value = format!("{} G", super::delivery::current_gil(&state.snapshot));
    for mut text in &mut values {
        if **text != value {
            **text = value.clone();
        }
    }
}

fn load_coin(
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    mut coins: Query<(&mut Node, &mut ImageNode), With<GilCoin>>,
) {
    if coins.iter().all(|(node, _)| node.display != Display::None) {
        return;
    }
    let (Some(mut atlas), Some(dat_root)) = (atlas, dat_root) else {
        return;
    };
    let Some(coin) = atlas
        .ensure_element("menu    keytops3", 174, &dat_root, &mut images)
        .and_then(|quads| quads.into_iter().next())
    else {
        return;
    };
    for (mut node, mut image) in &mut coins {
        *image = ImageNode {
            color: coin.color,
            ..ImageNode::new(coin.image.clone())
        };
        node.display = Display::Flex;
    }
}
