use crate::hud::style::pt;
use bevy::picking::Pickable;
use bevy::prelude::*;

use super::{EquipCellArt, EquipCellFrame};
use crate::hud::HudCursorArt;
use kuluu_render_core::equip_slot::EquipmentIndex;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::ui_element_atlas::{
    UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot, UiElementQuad, UiLayeredAdditiveMaterial,
};

mod owned;

const GROUP: &str = "anc     anc_equi";

/// The comparison reticle's layered material, kept in step with the cell backdrop.
#[derive(Component)]
struct Reticle(Handle<UiLayeredAdditiveMaterial>);

/// The overlay root that follows the focused cell, with the provider that drew it.
#[derive(Component)]
struct ReticleRoot(HudCursorArt);

#[derive(Component)]
struct ArrowFrame(usize);

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (
            retire_reticle,
            draw_owned_reticle,
            load_reticle,
            update_reticle,
        )
            .chain()
            .after(super::update_equipment_screen)
            .after(super::load_grid_cell_art),
    );
    app.add_systems(
        PostUpdate,
        sync_backdrop.after(crate::hud::chrome::sync_additive_body),
    );
}

fn focused_slot(mode: &InputMode) -> Option<EquipmentIndex> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let level = stack.current()?;
    (level.kind == MenuKind::Equipment)
        .then(|| EquipmentIndex::from_index(level.cursor as u8))
        .flatten()
}

fn frame_at(seconds: f64) -> usize {
    (seconds / f64::from(crate::hud::list_view::POINTER_FRAME_SECS)) as usize
        % crate::hud::list_view::POINTER_FRAMES
}

fn quad_node(quad: &UiElementQuad) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: pt(quad.rect.min.x),
        top: pt(quad.rect.min.y),
        width: pt(quad.rect.width()),
        height: pt(quad.rect.height()),
        ..default()
    }
}

#[allow(clippy::too_many_arguments)]
fn load_reticle(
    mut commands: Commands,
    selection: Option<Res<HudCursorArt>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    root: Option<Res<UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    layers: Option<ResMut<Assets<UiLayeredAdditiveMaterial>>>,
    reticles: Query<(), With<ReticleRoot>>,
    cells: Query<Entity, With<EquipCellFrame>>,
) {
    if !reticles.is_empty() || selection.is_none_or(|s| *s != HudCursorArt::ClientDat) {
        return;
    }
    let (Some(mut atlas), Some(root), Some(mut layers), Some(parent)) =
        (atlas, root, layers, cells.iter().next())
    else {
        return;
    };
    if root.0.is_none() {
        return;
    }
    let Some(border) = atlas
        .ensure_additive_emission(GROUP, 0, &["menu    gauge"], &root, &mut images)
        .and_then(|mut quads| quads.pop())
    else {
        return;
    };
    let Some(base) = atlas
        .ensure_element("menu    keytops3", 51, &root, &mut images)
        .and_then(|mut quads| quads.pop())
    else {
        return;
    };
    let Some(arrows) = (0..crate::hud::list_view::POINTER_FRAMES)
        .map(|frame| atlas.ensure_element_texture(GROUP, frame, "anc     anc", &root, &mut images))
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    if arrows.iter().any(Vec::is_empty) {
        return;
    }
    let Some(image) = images.get(&border.image) else {
        return;
    };
    let material = layers.add(UiLayeredAdditiveMaterial::for_quad(
        &border,
        &base,
        image.size(),
    ));
    commands
        .spawn((
            Reticle(material.clone()),
            ReticleRoot(HudCursorArt::ClientDat),
            Pickable::IGNORE,
            GlobalZIndex(crate::hud::item_ui::WINDOW_Z + 1),
            Visibility::Hidden,
            // Cell content excludes its border; DAT coordinates include that pixel.
            Node {
                position_type: PositionType::Absolute,
                left: pt(-1.0),
                top: pt(-1.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            ChildOf(parent),
        ))
        .with_children(|reticle| {
            reticle.spawn((
                Pickable::IGNORE,
                quad_node(&border),
                border.transform(),
                MaterialNode(material),
            ));
            for (frame, quads) in arrows.into_iter().enumerate() {
                for quad in quads {
                    reticle.spawn((
                        ArrowFrame(frame),
                        Pickable::IGNORE,
                        quad_node(&quad),
                        quad.transform(),
                        ImageNode {
                            color: quad.color,
                            ..ImageNode::new(quad.image)
                        },
                    ));
                }
            }
        });
}

fn update_reticle(
    mut commands: Commands,
    mode: Res<InputMode>,
    time: Res<Time>,
    cells: Query<(Entity, &EquipCellFrame)>,
    mut reticles: Query<(Entity, &ChildOf, &mut Visibility), With<ReticleRoot>>,
    mut arrows: Query<(&ArrowFrame, &mut Node)>,
) {
    let selected = focused_slot(&mode)
        .and_then(|slot| cells.iter().find(|(_, cell)| cell.0 == slot))
        .map(|(entity, _)| entity);
    for (entity, parent, mut visibility) in &mut reticles {
        let want = if let Some(selected) = selected {
            if parent.parent() != selected {
                commands.entity(selected).add_child(entity);
            }
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    // Global time preserves phase while focus moves or temporarily hides the reticle.
    let frame = frame_at(time.elapsed_secs_f64());
    for (arrow, mut node) in &mut arrows {
        let display = if arrow.0 == frame {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

/// Removes a reticle drawn by a provider that is no longer selected.
fn retire_reticle(
    mut commands: Commands,
    selection: Option<Res<HudCursorArt>>,
    reticles: Query<(Entity, &ReticleRoot)>,
) {
    let selection = selection.as_deref().copied().unwrap_or_default();
    for (entity, root) in &reticles {
        if root.0 != selection {
            commands.entity(entity).despawn();
        }
    }
}

/// Draws the owned reticle: a glowing frame with corner brackets and the
/// shared animated pointer at the arrow's place. It needs no installed art.
fn draw_owned_reticle(
    mut commands: Commands,
    selection: Option<Res<HudCursorArt>>,
    reticles: Query<&ReticleRoot>,
    cells: Query<Entity, With<EquipCellFrame>>,
) {
    let Some(parent) = cells.iter().next() else {
        return;
    };
    let owned = selection.as_deref().copied().unwrap_or_default() == HudCursorArt::Owned;
    if !owned || reticles.iter().any(|root| root.0 == HudCursorArt::Owned) {
        return;
    }
    commands
        .spawn((
            ReticleRoot(HudCursorArt::Owned),
            Pickable::IGNORE,
            GlobalZIndex(crate::hud::item_ui::WINDOW_Z + 1),
            Visibility::Hidden,
            owned::root_node(),
            ChildOf(parent),
        ))
        .with_children(owned::spawn);
}

fn sync_backdrop(
    reticles: Query<(&Reticle, &ChildOf)>,
    children: Query<&Children>,
    backgrounds: Query<&MaterialNode<UiAdditiveMaterial>, With<EquipCellArt>>,
    sources: Option<Res<Assets<UiAdditiveMaterial>>>,
    layers: Option<ResMut<Assets<UiLayeredAdditiveMaterial>>>,
) {
    let (Some(sources), Some(mut layers)) = (sources, layers) else {
        return;
    };
    for (reticle, parent) in &reticles {
        let source = children.get(parent.parent()).ok().and_then(|children| {
            children.iter().find_map(|child| {
                backgrounds
                    .get(child)
                    .ok()
                    .and_then(|node| sources.get(&node.0))
            })
        });
        let (Some(source), Some(mut layer)) = (source, layers.get_mut(&reticle.0)) else {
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
    use kuluu_render_ui::input_mode::MenuStack;

    #[test]
    fn focus_includes_pending_destination_but_excludes_item_header_and_modal() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.current_mut().unwrap().cursor = EquipmentIndex::Hands as usize;
        assert_eq!(
            focused_slot(&InputMode::Menu(stack.clone())),
            Some(EquipmentIndex::Hands)
        );
        stack.equipment_pending_item = Some(kuluu_render_ui::input_mode::EquipmentItemChoice {
            reference: kuluu_snapshot::EquippedRef {
                container: 0,
                container_index: 4,
            },
            item_no: 12576,
        });
        assert_eq!(
            focused_slot(&InputMode::Menu(stack.clone())),
            Some(EquipmentIndex::Hands)
        );
        stack.push(MenuKind::EquipInventory);
        assert_eq!(focused_slot(&InputMode::Menu(stack.clone())), None);
        stack.push(MenuKind::EquipmentStorage);
        assert_eq!(focused_slot(&InputMode::Menu(stack)), None);
        assert_eq!(focused_slot(&InputMode::World), None);
    }

    #[test]
    fn phase_uses_continuous_shared_fifteen_hertz_clock() {
        let step = f64::from(crate::hud::list_view::POINTER_FRAME_SECS);
        for tick in 0..120 {
            assert_eq!(frame_at((tick as f64 + 0.25) * step / 2.0), tick / 2 % 6);
        }
        assert_eq!(frame_at(60.0 * step + step / 4.0), 0);
    }

    #[test]
    fn original_art_and_lifecycle_keep_one_noninteractive_overlay() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<UiAdditiveMaterial>>()
            .init_resource::<Assets<UiLayeredAdditiveMaterial>>()
            .init_resource::<UiElementAtlas>()
            .init_resource::<UiElementDatRoot>()
            .insert_resource(HudCursorArt::ClientDat)
            .insert_resource(InputMode::Menu(stack));
        install(&mut app);
        let first = app
            .world_mut()
            .spawn(EquipCellFrame(EquipmentIndex::Main))
            .id();
        let second = app
            .world_mut()
            .spawn(EquipCellFrame(EquipmentIndex::Hands))
            .id();
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&Reticle>()
                .iter(app.world())
                .count(),
            0
        );
        app.world_mut().resource_mut::<UiElementDatRoot>().0 = Some(std::sync::Arc::new(root));
        app.update();
        app.update();
        let world = app.world_mut();
        let reticle = world
            .query_filtered::<Entity, With<Reticle>>()
            .single(world)
            .unwrap();
        assert_eq!(world.get::<ChildOf>(reticle).unwrap().parent(), first);
        assert_eq!(
            world.get::<Visibility>(reticle),
            Some(&Visibility::Inherited)
        );
        assert_eq!(
            world.get::<GlobalZIndex>(reticle).unwrap().0,
            crate::hud::item_ui::WINDOW_Z + 1
        );
        assert_eq!(world.get::<Pickable>(reticle), Some(&Pickable::IGNORE));
        let children = world.get::<Children>(reticle).unwrap().to_vec();
        assert_eq!(children.len(), 7);
        let border = world.get::<Node>(children[0]).unwrap();
        assert_eq!(
            (border.left, border.top, border.width, border.height),
            (pt(-1.0), pt(-1.0), pt(34.0), pt(34.0))
        );
        for child in children {
            assert_eq!(world.get::<Pickable>(child), Some(&Pickable::IGNORE));
            assert!(world.get::<bevy::ui_widgets::Button>(child).is_none());
            if world.get::<ArrowFrame>(child).is_some() {
                let node = world.get::<Node>(child).unwrap();
                let (Val::Rem(got), Val::Rem(want)) = (node.width, pt(242.0_f32.sqrt())) else {
                    panic!("reticle arrow width is not a scalable length");
                };
                assert!((got - want).abs() < 1e-5);
                let (Val::Rem(got), Val::Rem(want)) = (node.height, pt(98.0_f32.sqrt())) else {
                    panic!("reticle arrow height is not a scalable length");
                };
                assert!((got - want).abs() < 1e-5);
                assert!(
                    world
                        .get::<UiTransform>(child)
                        .unwrap()
                        .rotation
                        .angle_to(Rot2::radians(-3.0 * std::f32::consts::FRAC_PI_4))
                        .abs()
                        < 0.001
                );
            }
        }
        if let InputMode::Menu(stack) = &mut *world.resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = EquipmentIndex::Hands as usize;
        }
        app.update();
        assert_eq!(
            app.world().get::<ChildOf>(reticle).unwrap().parent(),
            second
        );
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.push(MenuKind::EquipmentStorage);
        }
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(reticle),
            Some(&Visibility::Hidden)
        );
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(reticle),
            Some(&Visibility::Hidden)
        );
        app.world_mut().despawn(second);
        assert!(app.world().get::<Reticle>(reticle).is_none());
        app.update();
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&Reticle>()
                .iter(app.world())
                .count(),
            1
        );
        app.world_mut().despawn(first);
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&Reticle>()
                .iter(app.world())
                .count(),
            0
        );
    }

    #[test]
    fn owned_reticle_tracks_focus_without_install_art_and_yields_on_swap() {
        let mut app = App::new();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<HudCursorArt>()
            .insert_resource(InputMode::Menu(stack));
        install(&mut app);
        let first = app
            .world_mut()
            .spawn(EquipCellFrame(EquipmentIndex::Main))
            .id();
        let second = app
            .world_mut()
            .spawn(EquipCellFrame(EquipmentIndex::Hands))
            .id();
        app.update();
        app.update();
        let roots = |app: &mut App| {
            let world = app.world_mut();
            world
                .query::<(Entity, &ReticleRoot, &ChildOf, &Visibility)>()
                .iter(world)
                .map(|(entity, root, parent, visibility)| {
                    (entity, root.0, parent.parent(), *visibility)
                })
                .collect::<Vec<_>>()
        };
        let owned = roots(&mut app);
        assert_eq!(owned.len(), 1);
        let (reticle, provider, parent, visibility) = owned[0];
        assert_eq!(provider, HudCursorArt::Owned);
        assert_eq!(parent, first);
        assert_eq!(visibility, Visibility::Inherited);
        assert!(app.world().get::<Reticle>(reticle).is_none());
        assert!(app.world().get::<Children>(reticle).unwrap().len() > 1);
        let frame = app.world().get::<Children>(reticle).unwrap()[0];
        assert_eq!(
            app.world().get::<BorderColor>(frame),
            Some(&BorderColor::all(
                crate::hud::style::theme::EQUIP_CURSOR.with_alpha(0.55)
            )),
            "the focus edge is the plate's orange"
        );

        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = EquipmentIndex::Hands as usize;
        }
        app.update();
        assert_eq!(roots(&mut app)[0].2, second);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(roots(&mut app)[0].3, Visibility::Hidden);

        *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::ClientDat;
        app.update();
        app.update();
        assert!(
            roots(&mut app).is_empty(),
            "the owned reticle is torn down and the comparison one waits for the UI DAT"
        );
        *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::Owned;
        app.update();
        assert_eq!(roots(&mut app).len(), 1);
    }
}
