//! Caption assets identify reusable geometry, not the reference's runtime frame objects.

use std::sync::Arc;

use bevy::picking::Pickable;
use bevy::prelude::*;
use ffxi_dat::DatRoot;

use crate::hud::chrome::OwnAdditiveBody;
use crate::ui_element_atlas::{
    UiAdditiveMaterial, UiAlphaMaterial, UiElementAtlas, UiElementDatRoot, UiElementQuad,
};

use super::{
    owned_projection, ContainerLabel, ContainerRow, DynamicMenu, InputMode, OptionLabel,
    ViewHousePresentationSet,
};

const GROUP: &str = "menu    windowps";
const SELECTORS: [(&str, usize, Option<usize>); 15] = [
    ("Mog Safe", 65, None),
    ("Mog Safe 2", 769, Some(770)),
    ("Storage", 505, None),
    ("Mog Locker", 45, None),
    ("Mog Satchel", 614, Some(615)),
    ("Mog Sack", 627, None),
    ("Mog Case", 664, None),
    ("Mog Wardrobe", 672, None),
    ("Mog Wardrobe 2", 798, None),
    ("Mog Wardrobe 3", 800, None),
    ("Mog Wardrobe 4", 802, None),
    ("Mog Wardrobe 5", 816, None),
    ("Mog Wardrobe 6", 818, None),
    ("Mog Wardrobe 7", 820, None),
    ("Mog Wardrobe 8", 822, None),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CaptionKey {
    frame: usize,
    selected: bool,
    dim: bool,
    epoch: u64,
}

#[derive(Component)]
struct CaptionArt {
    owner: Entity,
    key: CaptionKey,
}

#[derive(Component)]
struct CaptionButtonShadow;

#[derive(Resource, Default)]
struct CaptionSource {
    root: Option<Arc<DatRoot>>,
    epoch: u64,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct CaptionPresentationSet;

pub(super) fn install(app: &mut App) {
    app.init_resource::<CaptionSource>().add_systems(
        Update,
        update_captions
            .in_set(CaptionPresentationSet)
            .after(ViewHousePresentationSet),
    );
}

fn frame_for(label: &str, enabled: bool) -> Option<usize> {
    let (_, normal, dim) = SELECTORS.iter().find(|(name, _, _)| *name == label)?;
    if enabled {
        Some(*normal)
    } else {
        *dim
    }
}

fn tint(argb: u32) -> Color {
    let channel = |shift: u32| (((argb >> shift) & 255) as f32 * 2.0 / 255.0).min(1.0);
    Color::srgba(channel(16), channel(8), channel(0), 1.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartRole {
    Bar,
    Shadow,
    Foreground,
}

fn glyph_layout(frame: usize) -> Option<(usize, bool)> {
    match frame {
        65 | 505 | 627 | 664 => Some((7, false)),
        769 | 770 => Some((7, true)),
        45 => Some((9, false)),
        614 | 615 => Some((10, false)),
        672 => Some((11, false)),
        798 | 800 | 802 | 816 | 818 | 820 | 822 => Some((11, true)),
        144 => Some((4, false)),
        145 | 825 => Some((6, false)),
        _ => None,
    }
}

fn part_role(part: usize, glyphs: usize, digit: bool) -> PartRole {
    if part < 2 {
        PartRole::Bar
    } else if part < 2 + glyphs || (digit && part == 2 + 2 * glyphs) {
        PartRole::Shadow
    } else {
        PartRole::Foreground
    }
}

fn part_color(role: PartRole, key: CaptionKey) -> Color {
    let argb = if role == PartRole::Bar {
        match (key.dim, key.selected) {
            (false, false) => 0xa961_6180,
            (false, true) => 0xa961_3c20,
            (true, false) => 0x6161_6180,
            (true, true) => 0x6161_3c20,
        }
    } else if role == PartRole::Shadow {
        if key.selected {
            0x3180_5020
        } else {
            0x3180_8080
        }
    } else {
        match (key.dim, key.selected) {
            (false, false) => 0xc080_8080,
            (false, true) => 0xc080_5020,
            (true, false) => 0xc041_4180,
            (true, true) => 0xc041_2820,
        }
    };
    tint(argb)
}

fn normalize(mut quads: Vec<UiElementQuad>, key: CaptionKey) -> Option<Vec<UiElementQuad>> {
    let (glyphs, digit) = glyph_layout(key.frame)?;
    if quads.len() != 2 + 2 * glyphs + usize::from(digit) * 2
        || quads.iter().any(|quad| quad.color.alpha() != 1.0)
    {
        return None;
    }
    let origin = quads[..2]
        .iter()
        .map(|q| q.rect.min)
        .fold(Vec2::splat(f32::INFINITY), Vec2::min);
    let end = quads[..2]
        .iter()
        .map(|q| q.rect.max)
        .fold(Vec2::splat(f32::NEG_INFINITY), Vec2::max);
    if !origin.is_finite() || (end.x - origin.x - 88.0).abs() > 0.01 {
        return None;
    }
    for (part, quad) in quads.iter_mut().enumerate() {
        quad.rect.min -= origin;
        quad.rect.max -= origin;
        // The atlas already baked the matching DXT vertex alpha into these caption images.
        // Recorded selected states change RGB; applying their alpha again would darken the same texels twice.
        let alpha = quad.color.alpha();
        quad.color = part_color(part_role(part, glyphs, digit), key);
        quad.color.set_alpha(alpha);
    }
    Some(quads)
}

pub(super) fn same_source(a: Option<&Arc<DatRoot>>, b: Option<&Arc<DatRoot>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

const SHADOW_REGIONS: [[u16; 4]; 2] = [[16, 0, 48, 16], [0, 16, 40, 16]];
const SHADOW_VERTEX_ALPHA: f32 = 169.0 / 255.0;

fn shadow_geometry(images: [Handle<Image>; 2]) -> Vec<UiElementQuad> {
    images
        .into_iter()
        .zip([2.0, 50.0])
        .zip(SHADOW_REGIONS)
        .map(|((image, x), [_, _, width, height])| UiElementQuad {
            image,
            rect: Rect::new(x, 2.0, x + f32::from(width), 2.0 + f32::from(height)),
            color: tint(0xa901_0101),
            additive: false,
            rotation: Rot2::IDENTITY,
        })
        .collect()
}

fn load_shadow(
    atlas: &mut UiElementAtlas,
    root: &UiElementDatRoot,
    images: &mut Assets<Image>,
) -> Option<Vec<UiElementQuad>> {
    let mut handles = Vec::new();
    for region in SHADOW_REGIONS {
        handles.push(atlas.ensure_texture_region(
            "menu    buttonto",
            region,
            SHADOW_VERTEX_ALPHA,
            root,
            images,
        )?);
    }
    Some(shadow_geometry(handles.try_into().ok()?))
}

#[allow(clippy::too_many_arguments)]
fn update_captions(
    mut commands: Commands,
    root: Option<Res<UiElementDatRoot>>,
    mut provider: Option<ResMut<UiElementAtlas>>,
    mut materials: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    mut alpha_materials: Option<ResMut<Assets<UiAlphaMaterial>>>,
    mut images: ResMut<Assets<Image>>,
    mut source: ResMut<CaptionSource>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    containers: Query<(Entity, &ContainerRow), Without<ContainerLabel>>,
    options: Query<(Entity, &OptionLabel)>,
    mut labels: Query<(&ContainerLabel, &mut Node), (Without<OptionLabel>, Without<ContainerRow>)>,
    mut option_colors: Query<&mut TextColor, With<OptionLabel>>,
    drawn: Query<(Entity, &CaptionArt)>,
) {
    let current = root.as_ref().and_then(|root| root.0.as_ref());
    let changed = !same_source(source.root.as_ref(), current);
    if changed {
        source.root = current.cloned();
        source.epoch = source
            .epoch
            .checked_add(1)
            .expect("caption source epoch exhausted");
    }
    let available =
        current.is_some() && provider.is_some() && materials.is_some() && alpha_materials.is_some();
    let projection = owned_projection(mode.as_deref(), dynamic.as_deref());
    let mut requests = Vec::new();
    for (owner, row) in &containers {
        let key = projection.and_then(|(projection, cursor)| {
            let entry = projection.rows.get(row.slot)?;
            Some(CaptionKey {
                frame: frame_for(&entry.label, entry.enabled)?,
                selected: cursor == row.slot,
                dim: !entry.enabled,
                epoch: source.epoch,
            })
        });
        requests.push((owner, key, Vec2::new(11.5, 0.0), Some(row.slot)));
    }
    for (owner, label) in &options {
        if let Some(frame) = match label.0 {
            2 => Some(144),
            3 => Some(145),
            4 => Some(825),
            _ => None,
        } {
            let key = projection.map(|_| CaptionKey {
                frame,
                selected: false,
                dim: false,
                epoch: source.epoch,
            });
            requests.push((owner, key, Vec2::ZERO, None));
        }
    }
    for (owner, requested, offset, container_slot) in requests {
        let old: Vec<_> = drawn.iter().filter(|(_, art)| art.owner == owner).collect();
        let retained = available
            && !changed
            && requested.is_some_and(|key| old.len() == 1 && old[0].1.key == key);
        if !retained {
            for (entity, _) in old {
                commands.entity(entity).despawn();
            }
        }
        let art = if available && !retained {
            requested.and_then(|key| {
                let root = root.as_ref()?;
                let atlas = provider.as_deref_mut()?;
                let quads = atlas
                    .ensure_element(GROUP, key.frame, root, &mut images)
                    .and_then(|q| normalize(q, key))?;
                Some((quads, load_shadow(atlas, root, &mut images)?))
            })
        } else {
            None
        };
        let ready = retained || art.is_some();
        if let Some(slot) = container_slot {
            for (label, mut node) in &mut labels {
                if label.0 == slot {
                    node.display = if ready { Display::None } else { Display::Flex };
                }
            }
        } else if let Ok(mut color) = option_colors.get_mut(owner) {
            color.0 = if ready {
                Color::NONE
            } else {
                super::theme::TEXT
            };
        }
        if let (Some((quads, shadows)), Some(key), Some(materials), Some(alpha_materials)) = (
            art,
            requested,
            materials.as_deref_mut(),
            alpha_materials.as_deref_mut(),
        ) {
            commands.entity(owner).with_children(|parent| {
                parent
                    .spawn((
                        CaptionArt { owner, key },
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(offset.x),
                            top: Val::Px(offset.y),
                            width: Val::Px(88.0),
                            height: Val::Px(16.0),
                            ..default()
                        },
                    ))
                    .with_children(|parts| {
                        for quad in shadows {
                            let node = Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(quad.rect.min.x),
                                top: Val::Px(quad.rect.min.y),
                                width: Val::Px(quad.rect.width()),
                                height: Val::Px(quad.rect.height()),
                                ..default()
                            };
                            parts.spawn((
                                CaptionButtonShadow,
                                node,
                                MaterialNode(alpha_materials.add(UiAlphaMaterial::for_quad(&quad))),
                                Pickable::IGNORE,
                            ));
                        }
                        for (part, quad) in quads.into_iter().enumerate() {
                            let node = Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(quad.rect.min.x),
                                top: Val::Px(quad.rect.min.y),
                                width: Val::Px(quad.rect.width()),
                                height: Val::Px(quad.rect.height()),
                                ..default()
                            };
                            if part < 2 {
                                let material = materials.add(UiAdditiveMaterial {
                                    body: Vec4::new(0.0, 0.0, 0.0, 1.0),
                                    ..UiAdditiveMaterial::for_quad(&quad)
                                });
                                parts.spawn((
                                    node,
                                    quad.transform(),
                                    MaterialNode(material),
                                    OwnAdditiveBody,
                                    Pickable::IGNORE,
                                ));
                            } else {
                                parts.spawn((
                                    node,
                                    quad.transform(),
                                    ImageNode {
                                        color: quad.color,
                                        ..ImageNode::new(quad.image)
                                    },
                                    Pickable::IGNORE,
                                ));
                            }
                        }
                    });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(frame: usize) -> CaptionKey {
        CaptionKey {
            frame,
            selected: false,
            dim: false,
            epoch: 1,
        }
    }

    #[test]
    fn mappings_keep_unobserved_dim_states_on_text_fallback() {
        assert_eq!(SELECTORS.len(), 15);
        for (label, normal, dim) in SELECTORS {
            assert_eq!(frame_for(label, true), Some(normal));
            assert_eq!(frame_for(label, false), dim);
        }
        assert_eq!(frame_for("Mog Safe 2", false), Some(770));
        assert_eq!(frame_for("Mog Satchel", false), Some(615));
        assert!(frame_for("Mog Safe", false).is_none());
        assert!(frame_for("Unknown storage", true).is_none());
    }

    #[test]
    fn complete_assets_preserve_bar_and_both_glyph_layers() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = UiElementDatRoot(Some(Arc::new(root)));
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let frames = SELECTORS
            .into_iter()
            .map(|(_, frame, _)| frame)
            .chain([770, 615, 144, 145, 825]);
        for frame in frames {
            let raw = atlas
                .ensure_element(GROUP, frame, &root, &mut images)
                .expect("mapped caption asset");
            let count = raw.len();
            let expected = raw.iter().map(|q| q.rect).collect::<Vec<_>>();
            let original_images = raw
                .iter()
                .map(|q| (q.image.clone(), images.get(&q.image).unwrap().data.clone()))
                .collect::<Vec<_>>();
            let quads = normalize(raw, key(frame)).expect("complete caption geometry");
            assert_eq!(quads.len(), count);
            assert_eq!(quads[0].rect.min, Vec2::ZERO);
            assert_eq!(quads[1].rect.max.x, 88.0);
            let origin = expected[..2]
                .iter()
                .map(|rect| rect.min)
                .fold(Vec2::splat(f32::INFINITY), Vec2::min);
            for (quad, rect) in quads.iter().zip(&expected) {
                assert_eq!(quad.rect.size(), rect.size());
                assert_eq!(quad.rect.min, rect.min - origin);
                assert_eq!(quad.rect.max, rect.max - origin);
            }
            let (glyphs, digit) = glyph_layout(frame).unwrap();
            let pairs = (0..glyphs)
                .map(|i| (2 + i, 2 + glyphs + i))
                .chain(digit.then_some((2 + 2 * glyphs, 3 + 2 * glyphs)));
            for (shadow, foreground) in pairs {
                assert_eq!(
                    part_role(shadow, glyphs, digit),
                    PartRole::Shadow,
                    "frame{frame}/part{shadow}"
                );
                assert_eq!(
                    part_role(foreground, glyphs, digit),
                    PartRole::Foreground,
                    "frame{frame}/part{foreground}"
                );
                let source_offset = expected[shadow].min - expected[foreground].min;
                // The Wardrobe base word authors its second 'r' shadow one pixel right, rather than two.
                let wardrobe_r = matches!(frame, 672 | 798 | 800 | 802 | 816 | 818 | 820 | 822)
                    && shadow == 9
                    && foreground == 20;
                let recorded_offset = if wardrobe_r {
                    Vec2::new(1.0, 2.0)
                } else {
                    Vec2::splat(2.0)
                };
                assert_eq!(
                    source_offset, recorded_offset,
                    "source frame{frame}/shadow{shadow}/foreground{foreground}"
                );
                assert_eq!(
                    quads[shadow].rect.min - quads[foreground].rect.min,
                    source_offset,
                    "preserved frame{frame}/shadow{shadow}/foreground{foreground}"
                );
            }
            assert!(quads.iter().all(|quad| quad.color.alpha() == 1.0));
            for (image, data) in original_images {
                assert_eq!(images.get(&image).unwrap().data, data);
            }
        }
    }

    #[test]
    fn provider_loss_removes_authored_subtree_and_restores_only_fallback() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<CaptionSource>()
            .add_systems(Update, update_captions);
        let owner = app
            .world_mut()
            .spawn((
                ContainerRow {
                    slot: 0,
                    selection: None,
                },
                Node::default(),
            ))
            .id();
        let label = app
            .world_mut()
            .spawn((
                ContainerLabel(0),
                Node {
                    display: Display::None,
                    ..default()
                },
            ))
            .id();
        let art = app
            .world_mut()
            .spawn((
                CaptionArt {
                    owner,
                    key: key(65),
                },
                ChildOf(owner),
            ))
            .id();
        app.update();
        assert!(app.world().get_entity(art).is_err());
        assert_eq!(
            app.world().get::<Node>(label).unwrap().display,
            Display::Flex
        );
        app.update();
        let world = app.world_mut();
        let mut drawn = world.query::<&CaptionArt>();
        assert_eq!(drawn.iter(world).count(), 0);
    }

    #[test]
    fn retained_caption_has_one_owner_and_restores_text_after_source_loss() {
        use crate::hud::menu_navigation::{
            MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId, MenuProviderRow,
            MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface, MenuVerticalPolicy,
        };
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = Arc::new(root);
        let mut providers = MenuProviders::default();
        let owner_id = MenuProviderId("caption-owner-test");
        providers.register(MenuRoute::ViewHouse, owner_id).unwrap();
        providers
            .publish_presented(
                MenuRoute::ViewHouse,
                owner_id,
                MenuPageId::ROOT,
                MenuPageContent {
                    title: "View House".into(),
                    rows: vec![MenuProviderRow {
                        id: MenuRowId(1),
                        label: "Mog Safe".into(),
                        help: String::new(),
                        enabled: true,
                        action: MenuRowAction::ReadOnly,
                    }],
                    vertical: MenuVerticalPolicy::Clamp,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        retain_root_backdrop: false,
                        counter: None,
                    },
                },
            )
            .unwrap();
        let dynamic = DynamicMenu {
            provider: providers
                .projection(MenuRoute::ViewHouse, MenuPageId::ROOT)
                .cloned(),
            ..default()
        };
        let mut stack = crate::input_mode::MenuStack::root();
        stack.push(crate::input_mode::MenuKind::Provided {
            route: MenuRoute::ViewHouse,
            page: MenuPageId::ROOT,
        });
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Assets<UiAdditiveMaterial>>()
            .init_resource::<Assets<UiAlphaMaterial>>()
            .init_resource::<UiElementAtlas>()
            .insert_resource(UiElementDatRoot(Some(root.clone())))
            .insert_resource(CaptionSource {
                root: Some(root),
                epoch: 1,
            })
            .insert_resource(dynamic)
            .insert_resource(InputMode::Menu(stack))
            .add_systems(Update, update_captions);
        let owner = app
            .world_mut()
            .spawn((
                ContainerRow {
                    slot: 0,
                    selection: None,
                },
                Node::default(),
            ))
            .id();
        let label = app
            .world_mut()
            .spawn((
                ContainerLabel(0),
                Node {
                    overflow: Overflow::clip(),
                    ..default()
                },
            ))
            .id();
        for _ in 0..2 {
            app.update();
        }
        let world = app.world_mut();
        let mut drawn = world.query::<&CaptionArt>();
        assert_eq!(drawn.iter(world).count(), 1);
        assert_eq!(world.get::<Node>(label).unwrap().display, Display::None);
        let mut shadows = world.query::<&CaptionButtonShadow>();
        assert_eq!(shadows.iter(world).count(), 2);
        world.remove_resource::<Assets<UiAlphaMaterial>>();
        app.update();
        let world = app.world_mut();
        let mut drawn = world.query::<&CaptionArt>();
        assert_eq!(drawn.iter(world).count(), 0);
        assert_eq!(world.get::<Node>(label).unwrap().display, Display::Flex);
        assert_eq!(
            world.get::<Node>(owner).unwrap().overflow,
            Overflow::visible()
        );
        assert_eq!(world.get::<Node>(label).unwrap().overflow, Overflow::clip());
        world.init_resource::<Assets<UiAlphaMaterial>>();
        app.update();
        let world = app.world_mut();
        let mut drawn = world.query::<&CaptionArt>();
        assert_eq!(drawn.iter(world).count(), 1);
        let mut shadows = world.query::<&CaptionButtonShadow>();
        assert_eq!(shadows.iter(world).count(), 2);
        world.resource_mut::<UiElementDatRoot>().0 = None;
        app.update();
        let world = app.world_mut();
        let mut drawn = world.query::<&CaptionArt>();
        assert_eq!(drawn.iter(world).count(), 0);
        assert_eq!(world.get::<Node>(label).unwrap().display, Display::Flex);
    }

    #[test]
    fn separate_shadow_keeps_nominal_geometry_across_face_height_and_color_states() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = UiElementDatRoot(Some(Arc::new(root)));
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        for (frame, dim) in [(65, false), (615, true), (770, true)] {
            for selected in [false, true] {
                let state = CaptionKey {
                    dim,
                    selected,
                    ..key(frame)
                };
                let face = atlas
                    .ensure_element(GROUP, frame, &root, &mut images)
                    .unwrap();
                let face = normalize(face, state).unwrap();
                assert!([15.0, 16.0].contains(&face[0].rect.height()));
                let shadow = load_shadow(&mut atlas, &root, &mut images).unwrap();
                assert_eq!(shadow.len(), 2);
                assert_eq!(shadow[0].rect, Rect::new(2.0, 2.0, 50.0, 18.0));
                assert_eq!(shadow[1].rect, Rect::new(50.0, 2.0, 90.0, 18.0));
                assert!(shadow
                    .iter()
                    .all(|quad| quad.color == tint(0xa901_0101) && !quad.additive));
                assert_eq!(SHADOW_VERTEX_ALPHA, 169.0 / 255.0);
            }
        }
    }

    #[test]
    fn selected_and_disabled_parts_use_recorded_roles_without_repositioning() {
        let normal = key(770);
        let dim = CaptionKey {
            dim: true,
            ..normal
        };
        let selected = CaptionKey {
            selected: true,
            ..dim
        };
        assert_eq!(part_color(PartRole::Bar, normal), tint(0xa961_6180));
        assert_eq!(part_color(PartRole::Bar, dim), tint(0x6161_6180));
        assert_eq!(part_color(PartRole::Bar, selected), tint(0x6161_3c20));
        assert_eq!(part_color(PartRole::Shadow, selected), tint(0x3180_5020));
        assert_eq!(
            part_color(PartRole::Foreground, selected),
            tint(0xc041_2820)
        );
    }
}
