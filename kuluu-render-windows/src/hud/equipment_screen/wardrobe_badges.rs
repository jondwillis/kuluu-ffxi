use crate::hud::style::pt;
use bevy::picking::Pickable;
use bevy::prelude::*;

use super::{screen_state, EquipCellFrame, ScreenState};
use crate::hud::{menu::EQUIPMENT_STORAGE_IDS, style};
use kuluu_render_core::equip_slot::EquipmentIndex;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::ui_element_atlas::{UiElementAtlas, UiElementDatRoot, UiElementQuad};

const CORNER_FRAMES: [usize; 8] = [188, 189, 190, 191, 204, 205, 206, 207];
const BADGE_OPACITY: f32 = 1.5;

/// Plate colour of each wardrobe bag number 1-8, measured from the reference badges.
const BAG_COLORS: [[u8; 3]; 8] = [
    [32, 32, 126],
    [126, 126, 1],
    [32, 126, 32],
    [126, 32, 32],
    [96, 1, 96],
    [64, 95, 126],
    [126, 126, 126],
    [32, 32, 32],
];

fn bag_color(number: usize) -> Color {
    let [r, g, b] = BAG_COLORS[number.clamp(1, 8) - 1];
    Color::srgb_u8(r, g, b)
}

#[derive(Component)]
struct BadgeReady;

#[derive(Component)]
struct BadgePart {
    slot: EquipmentIndex,
    kind: Part,
}

#[derive(Clone, Copy)]
enum Part {
    Corner,
    Number,
    Fallback,
}

struct BadgeArt {
    corner: UiElementQuad,
    number: UiElementQuad,
}

#[derive(Resource, Default)]
struct BadgeAssets(Vec<BadgeArt>);

pub(super) fn install(app: &mut App) {
    app.init_resource::<BadgeAssets>().add_systems(
        Update,
        (
            spawn_badges,
            load_art.run_if(crate::hud::client_dat_lettering),
            update_badges,
        )
            .chain()
            .after(super::update_equipment_screen),
    );
}

fn wardrobe_number(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    slot: EquipmentIndex,
) -> Option<usize> {
    snapshot.equipped[slot as usize].filter(|&item| item != 0)?;
    let reference = snapshot.equipped_refs[slot as usize]?;
    if reference.container_index == 0 {
        return None;
    }
    EQUIPMENT_STORAGE_IDS
        .iter()
        .position(|&bag| bag == reference.container)
        .filter(|&number| (1..=8).contains(&number))
}

fn spawn_badges(
    mut commands: Commands,
    cells: Query<(Entity, &EquipCellFrame), Without<BadgeReady>>,
) {
    for (entity, cell) in &cells {
        commands
            .entity(entity)
            .insert(BadgeReady)
            .with_children(|cell_ui| {
                for kind in [Part::Corner, Part::Number] {
                    cell_ui.spawn((
                        BadgePart { slot: cell.0, kind },
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            display: Display::None,
                            ..default()
                        },
                        UiTransform::default(),
                        ImageNode::default(),
                    ));
                }
                cell_ui.spawn((
                    BadgePart {
                        slot: cell.0,
                        kind: Part::Fallback,
                    },
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: style::Length::points(18.0).val(),
                        top: style::Length::points(0.0).val(),
                        width: style::Length::points(12.0).val(),
                        height: style::Length::points(14.0).val(),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::all(style::Length::points(1.0).val()),
                        border_radius: BorderRadius::all(style::Length::points(3.0).val()),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    BorderColor::all(style::theme::CELL_EDGE),
                    Text::new(""),
                    style::text_font(11.0),
                    TextColor(Color::WHITE),
                    style::text_outline(),
                ));
            });
    }
}

fn load_art(
    mut assets: ResMut<BadgeAssets>,
    atlas: Option<ResMut<UiElementAtlas>>,
    root: Option<Res<UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
) {
    if !assets.0.is_empty() {
        return;
    }
    let (Some(mut atlas), Some(root)) = (atlas, root) else {
        return;
    };
    if root.0.is_none() {
        return;
    }
    let mut loaded = Vec::with_capacity(8);
    for (index, frame) in CORNER_FRAMES.into_iter().enumerate() {
        let corner = atlas
            .ensure_element_texture_gradient(
                "menu    framesus",
                frame,
                "menu    itemslot",
                &root,
                &mut images,
            )
            .and_then(|quads| quads.into_iter().next());
        let number = atlas
            .ensure_element("font    fontshp", 17 + index, &root, &mut images)
            .and_then(|quads| quads.into_iter().next());
        let (Some(corner), Some(number)) = (corner, number) else {
            return;
        };
        loaded.push(BadgeArt { corner, number });
    }
    assets.0 = loaded;
}

#[allow(clippy::type_complexity)]
fn update_badges(
    mode: Res<kuluu_render_ui::input_mode::InputMode>,
    scene: Res<SceneState>,
    assets: Res<BadgeAssets>,
    mut parts: Query<(
        &BadgePart,
        &mut Node,
        Option<&mut ImageNode>,
        Option<&mut Text>,
        Option<&mut UiTransform>,
        Option<&mut BackgroundColor>,
    )>,
) {
    let selected = match screen_state(&mode) {
        ScreenState::Closed => None,
        ScreenState::SlotPicker { selected_slot }
        | ScreenState::StoragePicker { selected_slot, .. } => Some(selected_slot),
    };
    for (part, mut node, image, text, transform, plate) in &mut parts {
        let number = selected.and_then(|_| wardrobe_number(&scene.snapshot, part.slot));
        let art = number.and_then(|number| assets.0.get(number - 1));
        let visible = match part.kind {
            Part::Fallback => number.is_some() && art.is_none(),
            _ => art.is_some(),
        };
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if let (Some(mut text), Some(number)) = (text, number) {
            let value = number.to_string();
            if **text != value {
                **text = value;
            }
        }
        if let (Some(mut plate), Some(number), None) = (plate, number, art) {
            let color = bag_color(number);
            if plate.0 != color {
                plate.0 = color;
            }
        }
        let Some(art) = art else { continue };
        let Some(mut image) = image else { continue };
        let quad = match part.kind {
            Part::Corner => &art.corner,
            Part::Number => &art.number,
            Part::Fallback => continue,
        };
        // Offsets include the cell border. The reference shifts the selected
        // corner by one pixel while leaving the numeral fixed.
        let focused = selected == Some(part.slot);
        let (left, top) = match part.kind {
            Part::Corner if focused => (14.0, -2.0),
            Part::Corner => (15.0, -1.0),
            _ => (21.0, 1.0),
        };
        if node.left != pt(left) {
            node.left = pt(left);
        }
        if node.top != pt(top) {
            node.top = pt(top);
        }
        if node.width != pt(quad.rect.width()) {
            node.width = pt(quad.rect.width());
        }
        if node.height != pt(quad.rect.height()) {
            node.height = pt(quad.rect.height());
        }
        if image.image != quad.image {
            image.image = quad.image.clone();
        }
        let color = quad.color.with_alpha(BADGE_OPACITY);
        if image.color != color {
            image.color = color;
        }
        if let Some(mut transform) = transform {
            let want = quad.transform();
            if *transform != want {
                *transform = want;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ui_widgets::Button;
    use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};

    fn open_mode() -> InputMode {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        InputMode::Menu(stack)
    }

    fn test_app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<SceneState>()
            .insert_resource(open_mode());
        install(&mut app);
        let cell = app
            .world_mut()
            .spawn((
                EquipCellFrame(EquipmentIndex::Main),
                Button,
                Node {
                    width: pt(32.0),
                    height: pt(32.0),
                    ..default()
                },
            ))
            .id();
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.equipped[0] = Some(16534);
        scene.snapshot.equipped_refs[0] = Some(kuluu_snapshot::EquippedRef {
            container: 8,
            container_index: 1,
        });
        (app, cell)
    }

    fn fake_art(app: &mut App) {
        let mut art = Vec::new();
        for _ in 0..8 {
            let image = app
                .world_mut()
                .resource_mut::<Assets<Image>>()
                .add(Image::default());
            let corner = UiElementQuad {
                image: image.clone(),
                rect: Rect::from_corners(Vec2::ZERO, Vec2::splat(16.0)),
                color: Color::WHITE,
                blend: ffxi_dat::ui_element::UiQuadBlend::SourceAlphaOver,
                rotation: Rot2::radians(-std::f32::consts::FRAC_PI_2),
            };
            let number = UiElementQuad {
                image,
                rect: Rect::from_corners(Vec2::ZERO, Vec2::new(9.0, 11.0)),
                ..corner.clone()
            };
            art.push(BadgeArt { corner, number });
        }
        app.world_mut().resource_mut::<BadgeAssets>().0 = art;
    }

    #[test]
    fn badges_identify_the_equipped_instance_and_reject_unknown_sources() {
        let mut snapshot = kuluu_snapshot::SceneSnapshot::default();
        snapshot.equipped[0] = Some(16534);
        for (bag, expected) in [
            (8, Some(1)),
            (10, Some(2)),
            (16, Some(8)),
            (0, None),
            (7, None),
            (99, None),
        ] {
            snapshot.equipped_refs[0] = Some(kuluu_snapshot::EquippedRef {
                container: bag,
                container_index: 1,
            });
            assert_eq!(wardrobe_number(&snapshot, EquipmentIndex::Main), expected);
        }
        snapshot.equipped_refs[0] = Some(kuluu_snapshot::EquippedRef {
            container: 8,
            container_index: 0,
        });
        assert_eq!(wardrobe_number(&snapshot, EquipmentIndex::Main), None);
        snapshot.equipped_refs[0] = Some(kuluu_snapshot::EquippedRef {
            container: 8,
            container_index: 1,
        });
        snapshot.equipped[0] = None;
        assert_eq!(wardrobe_number(&snapshot, EquipmentIndex::Main), None);
    }

    #[test]
    fn source_swaps_and_focus_changes_preserve_cell_layout_and_cleanup() {
        let (mut app, cell) = test_app();
        fake_art(&mut app);
        app.update();
        let first_image = app.world().resource::<BadgeAssets>().0[0]
            .number
            .image
            .clone();
        let last_image = app.world().resource::<BadgeAssets>().0[7]
            .number
            .image
            .clone();
        let mut parts = app
            .world_mut()
            .query::<(&BadgePart, &Node, Option<&ImageNode>, Has<Button>)>();
        for (part, node, image, button) in parts.iter(app.world()) {
            assert!(!button);
            assert_eq!(node.position_type, PositionType::Absolute);
            if matches!(part.kind, Part::Number) {
                assert_eq!(image.unwrap().image, first_image);
                assert_eq!(node.left, pt(21.0));
            }
        }
        {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                unreachable!()
            };
            stack.equipment_container = 16;
            stack.current_mut().unwrap().cursor = EquipmentIndex::Body as usize;
        }
        app.update();
        for (part, node, image, _) in parts.iter(app.world()) {
            if matches!(part.kind, Part::Corner) {
                assert_eq!(node.left, pt(15.0));
            }
            if matches!(part.kind, Part::Number) {
                assert_eq!(image.unwrap().image, first_image);
            }
        }
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .equipped_refs[0]
            .as_mut()
            .unwrap()
            .container = 16;
        app.update();
        for (part, _, image, _) in parts.iter(app.world()) {
            if matches!(part.kind, Part::Number) {
                assert_eq!(image.unwrap().image, last_image);
            }
        }
        app.insert_resource(InputMode::World);
        app.update();
        assert!(parts
            .iter(app.world())
            .all(|(_, node, _, _)| node.display == Display::None));
        app.insert_resource(open_mode());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .equipped_refs[0] = None;
        app.update();
        assert!(parts
            .iter(app.world())
            .all(|(_, node, _, _)| node.display == Display::None));
        assert_eq!(app.world().get::<Children>(cell).unwrap().len(), 3);
        let cell_node = app.world().get::<Node>(cell).unwrap();
        assert_eq!((cell_node.width, cell_node.height), (pt(32.0), pt(32.0)));
        app.world_mut().despawn(cell);
        app.update();
        assert_eq!(parts.iter(app.world()).count(), 0);
    }

    #[test]
    fn absent_art_has_a_contrasting_fallback_until_sprites_arrive() {
        let (mut app, cell) = test_app();
        app.update();
        let mut parts = app
            .world_mut()
            .query::<(&BadgePart, &Node, Option<&Text>, Has<TextShadow>)>();
        let mut plates = app
            .world_mut()
            .query_filtered::<&BackgroundColor, With<Text>>();
        let plate: Vec<Color> = plates.iter(app.world()).map(|plate| plate.0).collect();
        assert_eq!(plate, vec![bag_color(1)]);
        for (part, node, text, shadow) in parts.iter(app.world()) {
            if matches!(part.kind, Part::Fallback) {
                assert_eq!(node.display, Display::Flex);
                assert_eq!(text.unwrap().as_str(), "1");
                assert!(shadow);
            } else {
                assert_eq!(node.display, Display::None);
            }
        }
        fake_art(&mut app);
        app.update();
        for (part, node, _, _) in parts.iter(app.world()) {
            assert_eq!(
                node.display,
                if matches!(part.kind, Part::Fallback) {
                    Display::None
                } else {
                    Display::Flex
                }
            );
        }
        assert_eq!(app.world().get::<Children>(cell).unwrap().len(), 3);
    }

    #[test]
    fn bag_plates_use_the_measured_colour_of_their_number() {
        assert_eq!(bag_color(1), Color::srgb_u8(32, 32, 126));
        assert_eq!(bag_color(2), Color::srgb_u8(126, 126, 1));
        assert_eq!(bag_color(8), Color::srgb_u8(32, 32, 32));
        let all: std::collections::HashSet<_> = (1..=8)
            .map(|number| format!("{:?}", bag_color(number)))
            .collect();
        assert_eq!(all.len(), 8);
    }

    #[test]
    fn baseline_lettering_loads_no_badge_numeral() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.init_resource::<BadgeAssets>()
            .insert_resource(crate::hud::HudLettering::Owned)
            .init_resource::<UiElementAtlas>()
            .init_resource::<Assets<Image>>()
            .insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))))
            .add_systems(Update, load_art.run_if(crate::hud::client_dat_lettering));
        app.update();
        assert!(app.world().resource::<BadgeAssets>().0.is_empty());
        assert_eq!(app.world().resource::<Assets<Image>>().len(), 0);
    }

    #[test]
    fn installed_dat_badges_preserve_gradient_rotation_and_numeral_bounds() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.init_resource::<BadgeAssets>()
            .init_resource::<UiElementAtlas>()
            .init_resource::<Assets<Image>>()
            .insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))))
            .add_systems(Update, load_art);
        app.update();
        let assets = app.world().resource::<BadgeAssets>();
        assert_eq!(assets.0.len(), 8);
        for art in &assets.0 {
            assert_eq!(art.corner.rect.size(), Vec2::splat(16.0));
            assert_eq!(art.number.rect.size(), Vec2::new(9.0, 11.0));
            assert!((art.corner.rotation.as_radians() + std::f32::consts::FRAC_PI_2).abs() < 1e-6);
            let images = app.world().resource::<Assets<Image>>();
            let pixels = images
                .get(&art.corner.image)
                .unwrap()
                .data
                .as_ref()
                .unwrap();
            assert_eq!(
                pixels.as_chunks::<4>().0.iter().map(|p| p[3]).min(),
                Some(0)
            );
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| p[3])
                    .max()
                    .unwrap()
                    > 240
            );
        }
    }
}
