use crate::hud::style::pt;
use bevy::picking::Pickable;
use bevy::prelude::*;

use super::{screen_state, slot_to_cell, EquipRole, EquipText, ScreenState};
use kuluu_render_core::equip_slot::EquipmentIndex;
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::ui_element_atlas::{
    UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot, UiElementQuad, UiLayeredAdditiveMaterial,
};

const GROUP: &str = "menu    framesus";

#[derive(Component)]
struct CaptionReady;

#[derive(Component)]
struct CaptionPlane(Option<EquipmentIndex>);

#[derive(Component)]
struct CaptionInk {
    slot: EquipmentIndex,
    normal: Color,
    backdrop: Handle<UiAdditiveMaterial>,
    region: Vec4,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (
            load_captions.run_if(crate::hud::client_dat_lettering),
            update_selection,
        )
            .chain()
            .after(super::update_equipment_screen)
            .after(super::load_grid_cell_art),
    );
    app.add_systems(
        PostUpdate,
        sync_backdrops.after(crate::hud::chrome::sync_additive_body),
    );
}

fn caption_quads(
    role: EquipRole,
    atlas: &mut UiElementAtlas,
    root: &UiElementDatRoot,
    images: &mut Assets<Image>,
) -> Option<Vec<UiElementQuad>> {
    match role {
        EquipRole::CellLabel(slot) => {
            let (row, column) = slot_to_cell(slot);
            let frame = 40 + row * 4 + column;
            atlas.ensure_additive_emission(
                GROUP,
                frame,
                &["menu    menu2fon", "font    font"],
                root,
                images,
            )
        }
        EquipRole::StorageTitle => {
            let mut lettering =
                atlas.ensure_element_texture(GROUP, 185, "font    font", root, images)?;
            lettering.extend(atlas.ensure_element_texture(
                GROUP,
                185,
                "menu    keytop",
                root,
                images,
            )?);
            Some(lettering)
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn load_captions(
    mut commands: Commands,
    atlas: Option<ResMut<UiElementAtlas>>,
    root: Option<Res<UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    materials: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    layers: Option<ResMut<Assets<UiLayeredAdditiveMaterial>>>,
    children: Query<&Children>,
    backgrounds: Query<&MaterialNode<UiAdditiveMaterial>, With<super::EquipCellArt>>,
    labels: Query<(Entity, &EquipText, &ChildOf), Without<CaptionReady>>,
) {
    let (Some(mut atlas), Some(root), Some(mut materials), Some(mut layers)) =
        (atlas, root, materials, layers)
    else {
        return;
    };
    if root.0.is_none() {
        return;
    }
    for (fallback, role, parent) in &labels {
        let slot = match role.0 {
            EquipRole::CellLabel(slot) => Some(slot),
            EquipRole::StorageTitle => None,
            _ => continue,
        };
        let backdrop = if slot.is_some() {
            let Some(handle) = children.get(parent.parent()).ok().and_then(|children| {
                children.iter().find_map(|child| {
                    backgrounds
                        .get(child)
                        .ok()
                        .map(|material| material.0.clone())
                })
            }) else {
                continue;
            };
            let Some(base) = atlas
                .ensure_element("menu    keytops3", 51, &root, &mut images)
                .and_then(|quads| quads.into_iter().next())
            else {
                continue;
            };
            Some((handle, base))
        } else {
            None
        };
        let Some(quads) =
            caption_quads(role.0, &mut atlas, &root, &mut images).filter(|quads| !quads.is_empty())
        else {
            continue;
        };
        let Some(dimensions) = quads
            .iter()
            .map(|quad| images.get(&quad.image).map(Image::size))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        // Cancel the cell's one-pixel border while retaining the authored glyph origins.
        let origin = if slot.is_some() { -1.0 } else { 0.0 };
        let plane = commands
            .spawn((
                CaptionPlane(slot),
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: pt(origin),
                    top: pt(origin),
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                UiTransform::default(),
            ))
            .with_children(|plane| {
                for (quad, size) in quads.into_iter().zip(dimensions) {
                    let mut ink = plane.spawn((
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: pt(quad.rect.min.x),
                            top: pt(quad.rect.min.y),
                            width: pt(quad.rect.width()),
                            height: pt(quad.rect.height()),
                            ..default()
                        },
                        quad.transform(),
                    ));
                    if let (Some(slot), Some((source, base))) = (slot, backdrop.as_ref()) {
                        let material = UiLayeredAdditiveMaterial::for_quad(&quad, base, size);
                        ink.insert((
                            CaptionInk {
                                slot,
                                normal: quad.color,
                                backdrop: source.clone(),
                                region: material.backdrop_region,
                            },
                            MaterialNode(layers.add(material)),
                        ));
                    } else if quad.additive() {
                        ink.insert(MaterialNode(
                            materials.add(UiAdditiveMaterial::for_quad(&quad)),
                        ));
                    } else {
                        ink.insert(ImageNode {
                            color: quad.color,
                            ..ImageNode::new(quad.image)
                        });
                    }
                }
            })
            .id();
        if slot.is_some() {
            commands
                .entity(parent.parent())
                .insert_children(1, &[plane]);
        } else {
            commands.entity(parent.parent()).add_child(plane);
        }
        commands
            .entity(fallback)
            .insert((CaptionReady, Visibility::Hidden));
    }
}

fn update_selection(
    mode: Res<InputMode>,
    mut planes: Query<(&CaptionPlane, &mut UiTransform)>,
    ink: Query<(&CaptionInk, &MaterialNode<UiLayeredAdditiveMaterial>)>,
    materials: Option<ResMut<Assets<UiLayeredAdditiveMaterial>>>,
) {
    let selected = match screen_state(&mode) {
        ScreenState::Closed => return,
        ScreenState::SlotPicker { selected_slot }
        | ScreenState::StoragePicker { selected_slot, .. } => selected_slot,
    };
    for (plane, mut transform) in &mut planes {
        let offset = if plane.0 == Some(selected) { -1.0 } else { 0.0 };
        let want = UiTransform::from_translation(Val2::px(offset, offset));
        if *transform != want {
            *transform = want;
        }
    }
    let Some(mut materials) = materials else {
        return;
    };
    for (ink, handle) in &ink {
        let mut color = ink.normal.to_srgba();
        if ink.slot == selected {
            color.green *= 80.0 / 128.0;
            color.blue *= 32.0 / 128.0;
        }
        let color = Color::Srgba(color);
        if let Some(mut material) = materials.get_mut(handle.0.id()) {
            let want = color.into();
            if material.color != want {
                material.color = want;
            }
            let offset = if ink.slot == selected {
                -1.0 / 32.0
            } else {
                0.0
            };
            let region = ink.region + Vec4::new(offset, offset, 0.0, 0.0);
            if material.backdrop_region != region {
                material.backdrop_region = region;
            }
        }
    }
}

fn sync_backdrops(
    ink: Query<(&CaptionInk, &MaterialNode<UiLayeredAdditiveMaterial>)>,
    sources: Option<Res<Assets<UiAdditiveMaterial>>>,
    layers: Option<ResMut<Assets<UiLayeredAdditiveMaterial>>>,
) {
    let (Some(sources), Some(mut layers)) = (sources, layers) else {
        return;
    };
    for (ink, handle) in &ink {
        let (Some(source), Some(mut layer)) =
            (sources.get(&ink.backdrop), layers.get_mut(&handle.0))
        else {
            continue;
        };
        if layer.body != source.body {
            layer.body = source.body;
        }
        if layer.backdrop_color != source.color {
            layer.backdrop_color = source.color;
        }
        if layer.backdrop != source.texture {
            layer.backdrop = source.texture.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
    use kuluu_render_core::snapshot::SceneState;
    use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

    fn app() -> App {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<UiAdditiveMaterial>>()
            .init_resource::<Assets<UiLayeredAdditiveMaterial>>()
            .init_resource::<UiElementAtlas>()
            .init_resource::<UiElementDatRoot>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<crate::hud::menu::DynamicMenu>()
            .init_resource::<SceneState>()
            // The captions blend over the comparison plates, not the owned cell face.
            .insert_resource(crate::hud::HudCursorArt::ClientDat)
            .insert_resource(InputMode::Menu(stack))
            .add_plugins(super::super::EquipmentUiPlugin::new(Startup));
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        app
    }

    #[test]
    fn late_retail_art_replaces_fallback_without_covering_icons_or_taking_input() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = app();
        app.update();
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&CaptionReady>().iter(world).count(), 0);
        let fallback = world
            .query::<(Entity, &EquipText)>()
            .iter(world)
            .filter(|(_, role)| matches!(role.0, EquipRole::CellLabel(_) | EquipRole::StorageTitle))
            .map(|(entity, _)| entity)
            .collect::<Vec<_>>();
        assert_eq!(fallback.len(), 17);
        for entity in &fallback {
            assert_ne!(world.get::<Visibility>(*entity), Some(&Visibility::Hidden));
        }
        world.resource_mut::<UiElementDatRoot>().0 = Some(std::sync::Arc::new(root));
        app.update();
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&CaptionPlane>().iter(world).count(), 17);
        assert_eq!(world.query::<&CaptionInk>().iter(world).count(), 16);
        for entity in &fallback {
            assert_eq!(world.get::<Visibility>(*entity), Some(&Visibility::Hidden));
        }
        let planes = world
            .query::<(Entity, &CaptionPlane, &ChildOf, &Children)>()
            .iter(world)
            .map(|(entity, role, parent, children)| {
                (entity, role.0, parent.parent(), children.to_vec())
            })
            .collect::<Vec<_>>();
        for (entity, slot, parent, children) in planes {
            assert!(world.get::<bevy::ui_widgets::Button>(entity).is_none());
            assert_eq!(world.get::<Pickable>(entity), Some(&Pickable::IGNORE));
            if let Some(slot) = slot {
                let siblings = world.get::<Children>(parent).unwrap();
                let plane_index = siblings.iter().position(|e| e == entity).unwrap();
                let icon_index = siblings
                    .iter()
                    .position(|e| {
                        world.get::<super::super::EquipIcon>(e).is_some_and(|icon| {
                        matches!(icon.0, super::super::IconSlot::Cell(value) if value == slot)
                    })
                    })
                    .unwrap();
                assert!(plane_index < icon_index);
            }
            for child in children {
                assert_eq!(world.get::<Pickable>(child), Some(&Pickable::IGNORE));
                assert!(world.get::<bevy::ui_widgets::Button>(child).is_none());
                if let Some(slot) = slot {
                    let node = world.get::<Node>(child).unwrap();
                    let (Some(x), Some(y), Some(w), Some(h)) = (
                        crate::hud::style::points_of(node.left),
                        crate::hud::style::points_of(node.top),
                        crate::hud::style::points_of(node.width),
                        crate::hud::style::points_of(node.height),
                    ) else {
                        panic!("pixel glyph bounds")
                    };
                    let right = if matches!(slot, EquipmentIndex::Range | EquipmentIndex::Hands) {
                        33.0
                    } else {
                        32.0
                    };
                    assert!(x >= 0.0 && y >= 0.0 && x + w <= right && y + h <= 32.0);
                }
            }
        }
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&CaptionPlane>()
                .iter(app.world())
                .count(),
            17
        );
    }

    #[test]
    fn caption_selection_and_cleanup_follow_the_equipment_owner() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = app();
        app.world_mut().resource_mut::<UiElementDatRoot>().0 = Some(std::sync::Arc::new(root));
        app.update();
        app.update();
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = EquipmentIndex::Sub as usize;
        }
        app.update();
        let world = app.world_mut();
        for (plane, transform) in world.query::<(&CaptionPlane, &UiTransform)>().iter(world) {
            let offset = if plane.0 == Some(EquipmentIndex::Sub) {
                -1.0
            } else {
                0.0
            };
            assert_eq!(
                *transform,
                UiTransform::from_translation(Val2::px(offset, offset))
            );
        }
        for (ink, handle) in world
            .query::<(&CaptionInk, &MaterialNode<UiLayeredAdditiveMaterial>)>()
            .iter(world)
        {
            let color = world
                .resource::<Assets<UiLayeredAdditiveMaterial>>()
                .get(handle.0.id())
                .unwrap()
                .color;
            if ink.slot == EquipmentIndex::Sub {
                let expected: LinearRgba =
                    Color::srgba(1.0, 80.0 / 128.0, 32.0 / 128.0, 1.0).into();
                assert!(
                    (color.green - expected.green).abs() < 1e-6
                        && (color.blue - expected.blue).abs() < 1e-6
                );
                assert_eq!((color.red, color.alpha), (expected.red, expected.alpha));
            } else {
                assert_eq!(color, ink.normal.into());
            }
        }
        *world.resource_mut::<InputMode>() = InputMode::World;
        app.update();
        let world = app.world_mut();
        let root = world
            .query_filtered::<Entity, With<super::super::EquipScreenRoot>>()
            .single(world)
            .unwrap();
        assert_eq!(world.get::<Node>(root).unwrap().display, Display::None);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        *world.resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&CaptionPlane>().iter(world).count(), 17);
        world.resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::Disconnected;
        app.update();
        assert_eq!(
            app.world().get::<Node>(root).unwrap().display,
            Display::None
        );
        app.world_mut().despawn(root);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&CaptionPlane>().iter(world).count(), 0);
        assert_eq!(world.query::<&CaptionInk>().iter(world).count(), 0);
    }
}
