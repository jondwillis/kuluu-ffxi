//! The treasure-pool marker in the Party title row: a small chest drawn from
//! UI nodes. The reference shows a chest at the left of the "Party" title
//! while the pool holds items, and nothing when it is empty. The art is
//! Kuluu's own: a lid, a body, and a gold band and lock, sized in title-text
//! units so that it scales with the HUD.

use bevy::prelude::*;

use super::style::{self, theme, Length};

/// The chest. Its owner shows it while the pool holds items.
#[derive(Component)]
pub struct PoolMarker;

/// Chest wood. The trim uses the HUD's gold cursor colour.
const WOOD: Color = Color::srgb(0.55, 0.33, 0.16);
const SIZE: Length = style::text_size::TITLE.times(1.1);
const EDGE: Length = Length::points(1.0);
const GAP: Length = Length::points(2.0);

/// Spawns the hidden chest as a flex item. In the title row it sits between
/// the left rule and the title text.
pub fn spawn_pool_marker(row: &mut ChildSpawnerCommands) {
    let edge = EDGE.val();
    let part = |height: f32, radius: BorderRadius| {
        (
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(height),
                border: UiRect::all(edge),
                border_radius: radius,
                ..default()
            },
            BackgroundColor(WOOD),
            BorderColor::all(style::OUTLINE_STROKE),
        )
    };
    row.spawn((
        PoolMarker,
        Pickable::IGNORE,
        Node {
            display: Display::None,
            position_type: PositionType::Relative,
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            width: SIZE.times(1.25).val(),
            height: SIZE.val(),
            margin: UiRect::right(GAP.val()),
            ..default()
        },
    ))
    .with_children(|chest| {
        chest.spawn(part(42.0, BorderRadius::top(SIZE.times(0.3).val())));
        chest.spawn(part(58.0, BorderRadius::ZERO));
        // The band across the seam, then the lock over its middle.
        chest.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                right: Val::ZERO,
                top: Val::Percent(38.0),
                height: Val::Percent(10.0),
                ..default()
            },
            BackgroundColor(theme::CURSOR),
        ));
        chest.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(40.0),
                width: Val::Percent(20.0),
                top: Val::Percent(32.0),
                height: Val::Percent(30.0),
                border: UiRect::all(edge),
                ..default()
            },
            BackgroundColor(theme::CURSOR),
            BorderColor::all(style::OUTLINE_STROKE),
        ));
    });
}

/// Shows the chest while `pool_has_items`.
pub fn set_pool_marker(node: &mut Mut<Node>, pool_has_items: bool) {
    let want = if pool_has_items {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != want {
        node.display = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::party_frame::{
        spawn_party_frames, update_party_frame_system, PartyFrameSettings, PartyTitle,
    };
    use kuluu_render_core::snapshot::SceneState;
    use kuluu_render_core::target_state::Target;
    use kuluu_render_ui::nameplate_color::NameColorTable;

    fn marker(app: &mut App) -> (Display, bool) {
        app.update();
        let world = app.world_mut();
        let (entity, node) = world
            .query_filtered::<(Entity, &Node), With<PoolMarker>>()
            .single(world)
            .expect("one marker, on the Party A window");
        let row = world.get::<ChildOf>(entity).unwrap().parent();
        let beside_title = world
            .get::<Children>(row)
            .unwrap()
            .iter()
            .flat_map(|child| {
                std::iter::once(child).chain(
                    world
                        .get::<Children>(child)
                        .into_iter()
                        .flat_map(|c| c.iter()),
                )
            })
            .any(|entity| world.get::<PartyTitle>(entity).is_some());
        (node.display, beside_title)
    }

    #[test]
    fn the_chest_shows_beside_the_title_only_while_the_pool_holds_items() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
            .init_resource::<PartyFrameSettings>()
            .init_resource::<NameColorTable>()
            .add_systems(Startup, spawn_party_frames)
            .add_systems(Update, update_party_frame_system);
        assert_eq!(marker(&mut app), (Display::None, true));

        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene
            .snapshot
            .treasure_pool
            .push(kuluu_snapshot::TreasurePoolSlot {
                item_id: 4096,
                ..Default::default()
            });
        scene.dirty = true;
        assert_eq!(marker(&mut app), (Display::Flex, true));

        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.treasure_pool.clear();
        scene.dirty = true;
        assert_eq!(marker(&mut app), (Display::None, true));
    }
}
