use crate::hud::style::pt;
use bevy::prelude::*;

use super::{chrome::menu_frame, style, typography::MenuLabelFace};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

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
    spawn_current_gil_marked(parent, pt(width), height, (), (), overlay);
}

/// A pending amount that replaces the balance in the box, such as the total of
/// a purchase being confirmed. Its window sets it on the value line.
#[derive(Component, Default)]
pub(crate) struct GilPending(pub Option<(String, Color)>);

/// The one Current Gil box. `box_marker` and `value_marker` tag the frame and
/// the amount line for the window that owns them, and `overlay` is the
/// window's own control over the box.
pub(crate) fn spawn_current_gil_marked(
    parent: &mut ChildSpawnerCommands,
    width: Val,
    height: f32,
    box_marker: impl Bundle,
    value_marker: impl Bundle,
    overlay: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let (mut node, background, border) = menu_frame();
    node.width = width;
    node.min_height = pt(height);
    node.flex_direction = FlexDirection::Column;
    node.justify_content = JustifyContent::SpaceBetween;
    node.padding = UiRect::all(pt(4.0));
    parent
        .spawn((box_marker, node, background, border))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: pt(2.0),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        GilText,
                        MenuLabelFace,
                        Text::new("Current Gil"),
                        style::text_font(12.0),
                        TextColor(style::theme::TEXT),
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
                        GilPending::default(),
                        value_marker,
                        GilText,
                        MenuLabelFace,
                        Text::new(""),
                        style::text_font(13.0),
                        TextColor(style::theme::TEXT),
                    ));
                });
            overlay(panel);
        });
}

fn update_gil(
    state: Res<SceneState>,
    mut values: Query<(&mut Text, &mut TextColor, &GilPending), With<GilValue>>,
) {
    let balance = format!(
        "{} G",
        ffxi_vocab::gil::group_digits(super::delivery::current_gil(&state.snapshot))
    );
    for (mut text, mut color, pending) in &mut values {
        let (want, tint) = match &pending.0 {
            Some((total, tint)) => (total.as_str(), *tint),
            None => (balance.as_str(), style::theme::TEXT),
        };
        if **text != want {
            **text = want.to_string();
        }
        if color.0 != tint {
            color.0 = tint;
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
    fn the_box_draws_label_and_coin_over_a_right_aligned_amount() {
        let mut app = App::new();
        app.add_plugins(OwnedVectorArtPlugin);
        let root = app.world_mut().spawn(Node::default()).id();
        app.world_mut()
            .commands()
            .entity(root)
            .with_children(|p| spawn_current_gil(p, 116.0, 56.0));
        app.update();
        let world = app.world_mut();
        let mut labels =
            world.query_filtered::<(&Text, &TextColor), (With<GilText>, Without<GilValue>)>();
        let (label, tint) = labels.single(world).unwrap();
        assert_eq!(label.0, "Current Gil");
        assert_eq!(tint.0, style::theme::TEXT);
        assert_eq!(world.query::<&GilCoin>().iter(world).count(), 1);
        let mut values = world.query_filtered::<&ChildOf, With<GilValue>>();
        let parent = values.single(world).unwrap().parent();
        let line = world.entity(parent).get::<Node>().unwrap();
        assert_eq!(line.justify_content, JustifyContent::FlexEnd);
        assert_eq!(line.align_self, AlignSelf::Stretch);
    }

    /// The reference letters the box in its proportional slanted face, not the fixed-pitch
    /// one (artifacts/implement-084c-w87/equipment_ref.png).
    #[test]
    fn the_box_takes_the_proportional_slanted_face() {
        use crate::hud::typography::MenuLabelFace;
        let mut app = App::new();
        let root = app.world_mut().spawn(Node::default()).id();
        app.world_mut()
            .commands()
            .entity(root)
            .with_children(|p| spawn_current_gil(p, 116.0, 56.0));
        app.update();
        let world = app.world_mut();
        let faces: Vec<bool> = world
            .query_filtered::<Has<MenuLabelFace>, With<GilText>>()
            .iter(world)
            .collect();
        assert_eq!(faces, [true, true]);
    }

    #[test]
    fn a_pending_total_replaces_the_balance_with_its_tint() {
        let mut app = App::new();
        app.add_plugins(CurrentGilPlugin)
            .init_resource::<SceneState>();
        let id = app
            .world_mut()
            .spawn((
                GilValue,
                GilPending(Some(("1,200 G?".into(), style::theme::DANGER))),
                Text::new(""),
                TextColor(style::theme::TEXT),
            ))
            .id();
        app.update();
        let value = app.world().entity(id);
        assert_eq!(value.get::<Text>().unwrap().0, "1,200 G?");
        assert_eq!(value.get::<TextColor>().unwrap().0, style::theme::DANGER);
        app.world_mut()
            .entity_mut(id)
            .get_mut::<GilPending>()
            .unwrap()
            .0 = None;
        app.update();
        assert_eq!(app.world().entity(id).get::<Text>().unwrap().0, "0 G");
    }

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
