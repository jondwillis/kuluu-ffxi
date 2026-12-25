use crate::hud::style::pt;
use bevy::ecs::system::EntityCommands;
use bevy::picking::hover::Hovered;
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use crate::hud::item_grid;
use crate::hud::item_ui::{text_font, theme};
use crate::hud::style::text_size;
use crate::hud::typography::{CatalogueItalic, MenuLabelFace, ProportionalFace};
use bevy::text::LetterSpacing;

use kuluu_render_ui::ui_element_atlas::{UiAlphaMaterial, UiElementAtlas, UiElementDatRoot};

pub(crate) const COMPACT_ICON_PX: f32 = 16.0;

#[derive(Component)]
pub(crate) struct CompactSlot;

#[derive(Component)]
pub(super) struct PlateReady;

#[derive(Component)]
pub(super) struct PlateArt;

pub(crate) fn compact_row_node() -> Node {
    Node {
        column_gap: pt(2.0),
        ..super::row_node()
    }
}

pub(crate) fn compact_row_bar() -> (super::ListRowBar, Node, BackgroundGradient, Visibility) {
    let (bar, mut node, gradient, visibility) = super::row_bar();
    node.bottom = Val::Auto;
    node.height = pt(COMPACT_ICON_PX);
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
    node.width = pt(COMPACT_ICON_PX);
    node.height = pt(COMPACT_ICON_PX);
    node.align_self = AlignSelf::FlexStart;
    (CompactSlot, slot, node, background, border)
}

/// Placement of the stack count over a compact row's icon.
pub(crate) fn compact_count_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        right: pt(1.0),
        bottom: pt(0.0),
        display: Display::None,
        ..default()
    }
}

/// The item picture over its whole slot plate, bevel included.
pub(crate) fn compact_icon_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: pt(-1.0),
        top: pt(-2.0),
        width: pt(COMPACT_ICON_PX),
        height: pt(COMPACT_ICON_PX),
        ..default()
    }
}

/// Spawns one compact item row: the cursor bar, the slot plate with the item
/// icon and its stack count, and the clipped name. Each bundle carries the
/// owner's marks for the part it updates. The returned row takes further
/// children, such as [`row_value`].
pub(crate) fn spawn_compact_item_row<'a>(
    list: &'a mut ChildSpawnerCommands,
    placeholder: Handle<Image>,
    row: impl Bundle,
    bar: impl Bundle,
    icon: impl Bundle,
    count: impl Bundle,
    name: impl Bundle,
) -> EntityCommands<'a> {
    let mut row = list.spawn((row, Button, Hovered::default(), compact_row_node()));
    row.with_children(|row| {
        row.spawn((bar, compact_row_bar()));
        row.spawn(compact_slot_plate()).with_children(|plate| {
            plate
                .spawn((icon, compact_icon_node(), ImageNode::new(placeholder)))
                .with_children(|icon| {
                    item_grid::spawn_stack_count(
                        icon,
                        (count, item_grid::CompactStackCount),
                        compact_count_node(),
                    );
                });
        });
        row.spawn(super::row_label_clip()).with_children(|clip| {
            clip.spawn((
                name,
                Text::new(""),
                item_text_style(),
                TextColor(theme::TEXT),
                super::row_label_layout(),
            ));
        });
    });
    row
}

/// The face, size and tracking of a list row's name outside the item lists.
pub(crate) fn list_row_text_style() -> impl Bundle {
    (
        text_font(text_size::LIST),
        ProportionalFace,
        LetterSpacing::Px(text_size::LIST_ROW_TRACKING_PX),
    )
}

/// The face and tracking of a bold oblique heading over a list. The owner sets the size.
pub(crate) fn list_heading_style() -> impl Bundle {
    (
        MenuLabelFace,
        LetterSpacing::Px(text_size::FORM_TRACKING_PX),
    )
}

/// Point size of the "Storage Options" heading over an item list.
pub(crate) const STORAGE_HEADING_SIZE: f32 = 11.0;

/// The "Storage Options" heading with the arrow that shows it opens a list.
pub(crate) fn storage_heading_label(label: &str) -> String {
    format!("{label} \u{25B6}")
}

/// The "Storage Options" heading of the Equipment and Edit Equip. Set item lists: bold oblique,
/// white and centred. The owner sets the node that gives it the width to centre in.
///
/// The heading keeps a wrapping line break: Bevy UI lays out no-wrap text without a width
/// bound, and `Justify::Center` then has nothing to centre in.
pub(crate) fn storage_heading_style() -> impl Bundle {
    (
        text_font(STORAGE_HEADING_SIZE),
        list_heading_style(),
        TextColor(theme::TEXT),
        TextLayout {
            justify: Justify::Center,
            linebreak: LineBreak::WordBoundary,
        },
    )
}

/// The small slanted face of a list's value column, as the reference draws
/// totals and prices.
pub(crate) fn slanted_value_style() -> impl Bundle {
    (text_font(text_size::VALUE), CatalogueItalic)
}

/// The face, size and spacing of an item row's name and value.
pub(crate) fn item_text_style() -> impl Bundle {
    (
        text_font(text_size::LIST),
        ProportionalFace,
        LetterSpacing::Px(text_size::ITEM_TRACKING_PX),
    )
}

/// A value at the right edge of a compact item row, such as a price.
pub(crate) fn row_value(mark: impl Bundle) -> impl Bundle {
    (
        mark,
        Text::new(""),
        item_text_style(),
        TextColor(theme::TEXT),
        TextLayout {
            justify: Justify::Right,
            linebreak: LineBreak::NoWrap,
        },
        Node {
            flex_shrink: 0.0,
            ..default()
        },
    )
}

/// [`row_value`] in [`slanted_value_style`].
pub(crate) fn slanted_value(mark: impl Bundle) -> impl Bundle {
    (
        mark,
        Text::new(""),
        slanted_value_style(),
        TextColor(theme::TEXT),
        TextLayout {
            justify: Justify::Right,
            linebreak: LineBreak::NoWrap,
        },
        Node {
            flex_shrink: 0.0,
            ..default()
        },
    )
}

/// Shows `handle` on a slot icon, or leaves the empty plate.
pub(crate) fn set_slot_icon(
    node: &mut Mut<Node>,
    image: &mut Mut<ImageNode>,
    handle: Option<Handle<Image>>,
) {
    let want = if handle.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != want {
        node.display = want;
    }
    if let Some(handle) = handle {
        if image.image != handle {
            image.image = handle;
        }
    }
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
    if quad.additive() {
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
                    left: pt(-1.0),
                    top: pt(-2.0),
                    width: pt(COMPACT_ICON_PX),
                    height: pt(COMPACT_ICON_PX),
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

pub(super) fn remove_dat_plates(
    mut commands: Commands,
    art: Query<(Entity, &ChildOf), With<PlateArt>>,
) {
    for (overlay, slot) in &art {
        commands.entity(slot.parent()).remove::<PlateReady>();
        commands.entity(overlay).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_row_names_and_values_take_the_proportional_list_face() {
        let mut world = World::new();
        for entity in [
            world.spawn(item_text_style()).id(),
            world.spawn(row_value(())).id(),
        ] {
            assert!(world.get::<ProportionalFace>(entity).is_some());
            assert_eq!(
                world.get::<LetterSpacing>(entity),
                Some(&LetterSpacing::Px(text_size::ITEM_TRACKING_PX))
            );
        }
    }

    /// Widths at 1280x720 with [`MEASURED_TRACKING_PX`]: Kuluu against the reference
    /// (docs/ui-check-batch19-record-implement-084c-w364-20261225.json). Letter spacing
    /// changes an ink width once per gap between glyphs.
    #[test]
    fn item_row_names_lay_out_within_tolerance_of_the_reference() {
        const MEASURED_TRACKING_PX: f32 = -0.4;
        for (name, kuluu_px, reference_px) in [
            ("Fire Crystal", 77.0, 89.0),
            ("Troll Gun", 61.0, 69.0),
            ("Willow Fish. Rod", 112.0, 127.0),
            ("Mandraguard", 94.0, 92.0),
        ] {
            let gaps = (name.chars().count() - 1) as f32;
            let width = kuluu_px + (text_size::ITEM_TRACKING_PX - MEASURED_TRACKING_PX) * gaps;
            let ratio: f32 = width / reference_px;
            assert!((0.9..=1.1).contains(&ratio), "{name}: {ratio}");
        }
    }

    #[test]
    fn a_compact_stack_count_sits_at_the_lower_right_of_its_icon() {
        let node = compact_count_node();
        assert_eq!((node.left, node.top), (Val::Auto, Val::Auto));
        assert_eq!((node.right, node.bottom), (pt(1.0), pt(0.0)));
    }

    #[test]
    fn compact_geometry_preserves_row_hits_and_legacy_trade_dimensions() {
        let (_, _, plate, _, _) = compact_slot_plate();
        assert_eq!((plate.width, plate.height), (pt(16.0), pt(16.0)));
        let row = compact_row_node();
        assert_eq!((row.height, row.column_gap), (pt(18.0), pt(2.0)));
        assert_eq!(compact_row_bar().1.height, pt(16.0));
        let legacy = super::super::slot_plate().1;
        assert_eq!((legacy.width, legacy.height), (pt(18.0), pt(18.0)));
        assert_eq!(super::super::row_node().column_gap, pt(5.0));
    }

    #[test]
    fn compact_plate_selection_preserves_focus_and_releases_only_its_decorations() {
        use crate::hud::art::ClientDatCellArt;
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
        let world = app.world_mut();
        assert_eq!(world.query::<&PlateArt>().iter(world).count(), 0);
        assert_eq!(
            world.get::<BackgroundColor>(slots[0]).unwrap().0,
            super::super::SLOT_FACE
        );

        app.insert_resource(ClientDatCellArt);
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
        world.remove_resource::<ClientDatCellArt>();
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&PlateArt>().iter(world).count(), 0);
        assert_eq!(world.query::<&PlateReady>().iter(world).count(), 0);
        assert_eq!(
            world.get::<BackgroundColor>(slots[0]).unwrap().0,
            super::super::SLOT_FACE
        );
        assert_eq!(
            world.get::<BackgroundColor>(slots[1]).unwrap().0,
            super::super::SLOT_FOCUS_FACE
        );
        assert!(icons
            .iter()
            .all(|icon| world.get::<ImageNode>(*icon).is_some()));
        let root = world.resource_mut::<UiElementDatRoot>().0.take();
        app.insert_resource(ClientDatCellArt);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&PlateArt>().iter(world).count(), 0);
        world.resource_mut::<UiElementDatRoot>().0 = root;
        app.update();
        app.world_mut().despawn(slots[0]);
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
