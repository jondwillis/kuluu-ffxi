use bevy::prelude::*;

use super::{chrome::menu_frame, style};
use crate::snapshot::SceneState;
use crate::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

#[derive(Component)]
pub(super) struct GilText;

#[derive(Component)]
struct GilValue;

#[derive(Component)]
pub(super) struct GilCoin;

pub(super) const COIN_SIZE: style::Length = style::Length::points(14.0);

pub(super) fn gil_coin() -> impl Bundle {
    let face: BackgroundGradient = LinearGradient::to_bottom_right(vec![
        ColorStop::percent(style::theme::COIN_HIGHLIGHT, 0.0),
        ColorStop::percent(style::theme::COIN_FACE, 47.0),
        ColorStop::percent(style::theme::COIN_EDGE, 100.0),
    ])
    .into();
    (
        GilCoin,
        Node {
            width: COIN_SIZE.val(),
            height: COIN_SIZE.val(),
            flex_shrink: 0.0,
            border: UiRect::all(style::Length::points(1.0).val()),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor::all(style::theme::COIN_EDGE),
        face,
        Pickable::IGNORE,
    )
}

pub(crate) struct CurrentGilPlugin;

impl Plugin for CurrentGilPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, update_gil);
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
                    row.spawn(gil_coin());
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

pub(super) fn load_comparison_coins(
    mut commands: Commands,
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    mut pending: Query<(Entity, &mut Node), (With<GilCoin>, Without<ImageNode>)>,
) {
    if pending.is_empty() {
        return;
    }
    let (Some(mut atlas), Some(dat_root), Some(mut images)) = (atlas, dat_root, images) else {
        return;
    };
    let Some(coin) = atlas
        .ensure_element("menu    keytops3", 174, &dat_root, &mut images)
        .and_then(|quads| quads.into_iter().next())
    else {
        return;
    };
    for (entity, mut node) in &mut pending {
        node.border = UiRect::ZERO;
        node.border_radius = BorderRadius::ZERO;
        commands
            .entity(entity)
            .remove::<BackgroundGradient>()
            .insert(ImageNode {
                color: coin.color,
                ..ImageNode::new(coin.image.clone())
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::art::{ClientDatArtPlugin, OwnedVectorArtPlugin};

    #[test]
    fn owned_coin_keeps_a_scalable_face_without_an_image() {
        let mut app = App::new();
        app.add_plugins(OwnedVectorArtPlugin);
        let id = app.world_mut().spawn(gil_coin()).id();
        app.update();
        let coin = app.world().entity(id);
        let node = coin.get::<Node>().unwrap();
        assert_eq!(node.width, COIN_SIZE.val());
        assert_eq!(node.height, node.width);
        assert_eq!(node.flex_shrink, 0.0);
        assert_eq!(node.border_radius, BorderRadius::MAX);
        assert!(coin.contains::<BackgroundGradient>());
        assert!(!coin.contains::<ImageNode>());
    }

    #[test]
    fn comparison_waits_for_the_install_then_replaces_the_face_in_place() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.add_plugins(ClientDatArtPlugin)
            .init_resource::<Assets<Image>>()
            .init_resource::<UiElementAtlas>();
        let id = app.world_mut().spawn(gil_coin()).id();
        app.update();
        assert!(app.world().entity(id).contains::<BackgroundGradient>());
        app.insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
        app.update();
        let coin = app.world().entity(id);
        let node = coin.get::<Node>().unwrap();
        assert_eq!(node.width, COIN_SIZE.val());
        assert_eq!(node.height, node.width);
        assert_eq!(node.border, UiRect::ZERO);
        assert_eq!(node.border_radius, BorderRadius::ZERO);
        assert!(coin.contains::<ImageNode>());
        assert!(!coin.contains::<BackgroundGradient>());
    }
}
