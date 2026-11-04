use bevy::picking::Pickable;
use bevy::prelude::*;

use crate::ui_element_atlas::{UiAlphaMaterial, UiElementAtlas, UiElementDatRoot};

pub(crate) const COMPACT_ICON_PX: f32 = 16.0;

#[derive(Component)]
pub(crate) struct CompactSlot;

#[derive(Component)]
pub(super) struct PlateReady;

#[derive(Component)]
pub(super) struct PlateArt;

pub(crate) fn compact_row_node() -> Node {
    Node {
        column_gap: Val::Px(2.0),
        ..super::row_node()
    }
}

pub(crate) fn compact_row_bar() -> (super::ListRowBar, Node, BackgroundGradient, Visibility) {
    let (bar, mut node, gradient, visibility) = super::row_bar();
    node.bottom = Val::Auto;
    node.height = Val::Px(COMPACT_ICON_PX);
    (bar, node, gradient, visibility)
}

pub(crate) fn compact_slot_plate() -> (
    CompactSlot,
    super::ListSlot,
    Node,
    BackgroundColor,
    BorderColor,
) {
    let (slot, mut node, background, border) = super::slot_plate();
    node.width = Val::Px(COMPACT_ICON_PX);
    node.height = Val::Px(COMPACT_ICON_PX);
    node.align_self = AlignSelf::FlexStart;
    (CompactSlot, slot, node, background, border)
}

pub(super) fn load_plates(
    mut commands: Commands,
    atlas: Option<ResMut<UiElementAtlas>>,
    root: Option<Res<UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    materials: Option<ResMut<Assets<UiAlphaMaterial>>>,
    slots: Query<Entity, (With<CompactSlot>, Without<PlateReady>)>,
) {
    if slots.is_empty() {
        return;
    }
    let (Some(mut atlas), Some(root), Some(mut materials)) = (atlas, root, materials) else {
        return;
    };
    let Some(quad) = atlas
        .ensure_element_texture(
            "menu    framesus",
            6,
            "menu    itemslot",
            &root,
            &mut images,
        )
        .and_then(|quads| quads.into_iter().next())
    else {
        return;
    };
    if quad.additive {
        return;
    }
    for slot in &slots {
        let art = commands
            .spawn((
                PlateArt,
                Pickable::IGNORE,
                // Cancel the fallback border so the authored sprite fills the plate.
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(-1.0),
                    top: Val::Px(-2.0),
                    width: Val::Px(COMPACT_ICON_PX),
                    height: Val::Px(COMPACT_ICON_PX),
                    ..default()
                },
                MaterialNode(materials.add(UiAlphaMaterial::for_quad(&quad))),
            ))
            .id();
        commands
            .entity(slot)
            .insert(PlateReady)
            .insert_children(0, &[art]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_geometry_preserves_row_hits_and_legacy_trade_dimensions() {
        let (_, _, plate, _, _) = compact_slot_plate();
        assert_eq!((plate.width, plate.height), (Val::Px(16.0), Val::Px(16.0)));
        let row = compact_row_node();
        assert_eq!((row.height, row.column_gap), (Val::Px(18.0), Val::Px(2.0)));
        assert_eq!(compact_row_bar().1.height, Val::Px(16.0));
        let legacy = super::super::slot_plate().1;
        assert_eq!(
            (legacy.width, legacy.height),
            (Val::Px(18.0), Val::Px(18.0))
        );
        assert_eq!(super::super::row_node().column_gap, Val::Px(5.0));
    }

    #[test]
    fn late_original_art_has_one_owner_preserves_focus_and_cleans_up_with_its_slot() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<UiAlphaMaterial>>()
            .init_resource::<UiElementAtlas>()
            .init_resource::<UiElementDatRoot>()
            .add_plugins(super::super::ListCursorPlugin);
        let mut slots = Vec::new();
        let mut icons = Vec::new();
        for focused in [false, true] {
            let row = app.world_mut().spawn(compact_row_node()).id();
            let (bar, node, gradient, _) = compact_row_bar();
            app.world_mut().spawn((
                bar,
                node,
                gradient,
                if focused {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                ChildOf(row),
            ));
            let slot = app
                .world_mut()
                .spawn((compact_slot_plate(), ChildOf(row)))
                .id();
            let icon = app
                .world_mut()
                .spawn((
                    ImageNode {
                        color: Color::WHITE.with_alpha(0.5),
                        ..default()
                    },
                    ChildOf(slot),
                ))
                .id();
            slots.push(slot);
            icons.push(icon);
        }
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&PlateReady>()
                .iter(app.world())
                .count(),
            0
        );
        assert_ne!(
            app.world().get::<BackgroundColor>(slots[0]).unwrap().0,
            Color::NONE
        );
        app.world_mut().resource_mut::<UiElementDatRoot>().0 = Some(std::sync::Arc::new(root));
        app.update();
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&PlateArt>().iter(world).count(), 2);
        assert_eq!(
            world.get::<BackgroundColor>(slots[0]).unwrap().0,
            Color::NONE
        );
        assert_eq!(
            world.get::<BackgroundColor>(slots[1]).unwrap().0,
            super::super::SLOT_FOCUS_FACE
        );
        for (i, slot) in slots.iter().enumerate() {
            let art = world.get::<Children>(*slot).unwrap()[0];
            assert!(world.get::<PlateArt>(art).is_some());
            assert_eq!(world.get::<Pickable>(art), Some(&Pickable::IGNORE));
            let handle = world.get::<MaterialNode<UiAlphaMaterial>>(art).unwrap();
            let material = world
                .resource::<Assets<UiAlphaMaterial>>()
                .get(&handle.0)
                .unwrap();
            assert_eq!(material.color.alpha, if i == 0 { 1.0 } else { 0.0 });
            assert_eq!(
                world
                    .resource::<Assets<Image>>()
                    .get(&material.texture)
                    .unwrap()
                    .size(),
                UVec2::splat(32)
            );
            let tint = world.get::<ImageNode>(icons[i]).unwrap().color.to_linear();
            assert_eq!(
                tint,
                if i == 0 {
                    LinearRgba::WHITE.with_alpha(0.5)
                } else {
                    super::super::SLOT_FOCUS_ICON_GAIN.with_alpha(0.5)
                }
            );
        }
        world.despawn(slots[0]);
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&PlateArt>()
                .iter(app.world())
                .count(),
            1
        );
        app.world_mut().despawn(slots[1]);
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&PlateArt>()
                .iter(app.world())
                .count(),
            0
        );
    }
}
