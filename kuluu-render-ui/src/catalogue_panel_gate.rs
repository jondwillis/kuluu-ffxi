//! Current-render dependency gating for the complete catalogue surface.

use std::collections::{HashMap, HashSet};

use bevy::asset::AssetId;
use bevy::ecs::{lifecycle::HookContext, world::DeferredWorld};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_phase::{DrawFunctions, ViewSortedRenderPhases};
use bevy::render::render_resource::PipelineCache;
use bevy::render::sync_world::MainEntity;
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewUniformOffset, ViewUniforms};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy::ui::{ComputedUiTargetCamera, UiSystems, VisualBox};
use bevy::ui_render::{DrawUi, ExtractedUiNodes, TransparentUi, UiCameraMap, UiCameraView};

use crate::byte_space_ui::{
    required_quads_ready, ByteSpaceUiAvailable, ByteSpaceUiPreparationSet, ByteSpaceUiQuad,
};

/// Attach to the panel root. Keep the root's visibility under this plugin's ownership.
/// Omission keeps the root Hidden. Do not override that initial visibility.
/// Owned descendants must use Inherited or Hidden visibility; Visible bypasses a hidden ancestor.
/// Presenters must require CataloguePanelGateAvailable before spawning this surface.
/// Remove the request or despawn the root on context loss.
/// Required quads must be descendants with ByteSpaceUiQuad; zero-size quads do not block readiness.
/// Membership is rebuilt every extraction. The caller owns asset qualification and source identity.
#[derive(Component, Clone, Debug)]
#[require(Node, Visibility = Visibility::Hidden)]
#[component(on_add = hide_new_root)]
pub struct CataloguePanelRequest {
    pub required_quads: Vec<Entity>,
}

/// Declares stock ImageNode subtrees required by this panel's atomic publication.
/// Attach beside CataloguePanelRequest. Omission preserves the ByteSpace-only contract.
/// Every declared subtree must contain an image and belong exclusively to this panel.
/// Declare every animation frame, including frames currently Hidden.
/// All frame images must be uploaded; hidden frames need no queued draw.
/// Active images require their current stock draw and compiled pipeline.
/// Sliced images and the transparent sentinel handle are unsupported.
/// The caller retains source and animation ownership.
#[derive(Component, Clone, Debug)]
pub struct CataloguePanelImageDependencies {
    pub subtrees: Vec<Entity>,
}

fn hide_new_root(mut world: DeferredWorld, context: HookContext) {
    // Required defaults do not replace visibility on an existing layout root.
    if let Some(mut visibility) = world.get_mut::<Visibility>(context.entity) {
        *visibility = Visibility::Hidden;
    }
}

pub struct CataloguePanelGatePlugin;

/// The gate registered with RenderApp. This does not report target or asset readiness.
/// Presenters must despawn owned entities if this resource disappears.
#[derive(Resource)]
pub struct CataloguePanelGateAvailable;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CataloguePanelGateSet;

#[derive(Resource, Default)]
struct Panels(Vec<Panel>);

struct Panel {
    camera: Option<Entity>,
    members: HashSet<MainEntity>,
    required: Vec<MainEntity>,
    images: Vec<RequiredImage>,
    valid: bool,
}

struct RequiredImage {
    main: MainEntity,
    image: AssetId<Image>,
    contributes: bool,
}

impl Plugin for CataloguePanelGatePlugin {
    fn build(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render
            .init_resource::<Panels>()
            .configure_sets(
                Render,
                CataloguePanelGateSet
                    .after(ByteSpaceUiPreparationSet)
                    .after(RenderSystems::PhaseSort)
                    // Uniforms prepare without visible draws; stock batching must follow suppression.
                    .after(RenderSystems::PrepareResources)
                    .before(RenderSystems::PrepareBindGroups),
            )
            .add_systems(
                ExtractSchedule,
                extract_panels.after(bevy::ui_render::RenderUiSystems::ExtractCameraViews),
            )
            .add_systems(Render, gate_panels.in_set(CataloguePanelGateSet));
        app.add_systems(
            PostUpdate,
            enable_candidates
                .before(UiSystems::Prepare)
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        );
        app.insert_resource(CataloguePanelGateAvailable);
    }
}

fn enable_candidates(
    available: Option<Res<ByteSpaceUiAvailable>>,
    gate: Option<Res<CataloguePanelGateAvailable>>,
    mut requested: Query<&mut Visibility, With<CataloguePanelRequest>>,
    mut released: Query<&mut Visibility, Without<CataloguePanelRequest>>,
    mut removed: RemovedComponents<CataloguePanelRequest>,
) {
    let enabled = gate.is_some() && available.is_some_and(|a| a.core_2d || a.core_3d);
    let wanted = if enabled {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut requested {
        visibility.set_if_neq(wanted);
    }
    for root in removed.read() {
        if let Ok(mut visibility) = released.get_mut(root) {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

fn extract_panels(
    mut panels: ResMut<Panels>,
    roots: Extract<
        Query<(
            Entity,
            &CataloguePanelRequest,
            &ComputedUiTargetCamera,
            Option<&CataloguePanelImageDependencies>,
        )>,
    >,
    children: Extract<Query<&Children>>,
    nodes: Extract<
        Query<(
            &ComputedNode,
            &ComputedUiTargetCamera,
            Option<&ByteSpaceUiQuad>,
            Option<&ImageNode>,
            Option<&InheritedVisibility>,
        )>,
    >,
    cameras: Extract<Query<(Has<Camera2d>, Has<Camera3d>)>>,
    available: Extract<Option<Res<ByteSpaceUiAvailable>>>,
    map: Extract<UiCameraMap>,
) {
    panels.0.clear();
    let mut mapper = map.get_mapper();
    for (root, request, target, image_dependencies) in &roots {
        let mut members = HashSet::new();
        let mut pending = vec![root];
        while let Some(entity) = pending.pop() {
            if !members.insert(MainEntity::from(entity)) {
                continue;
            }
            if let Ok(children) = children.get(entity) {
                pending.extend(children.iter());
            }
        }
        let mut valid = target.get().is_some_and(|camera| {
            cameras.get(camera).is_ok_and(|(is_2d, is_3d)| {
                available.as_ref().is_some_and(|a| {
                    (is_2d && !is_3d && a.core_2d) || (is_3d && !is_2d && a.core_3d)
                })
            })
        });
        for member in &members {
            if let Ok((_, camera, _, _, _)) = nodes.get(member.id()) {
                valid &= camera.get() == target.get();
            }
        }
        let required = required_members(&members, &request.required_quads, |entity| {
            let (node, camera, Some(_), _, _) = nodes.get(entity).ok()? else {
                return None;
            };
            Some((
                camera.get() == target.get(),
                node.size.cmpgt(Vec2::ZERO).all(),
            ))
        });
        valid &= required.is_some();
        let mut required_images = Vec::new();
        if let Some(dependencies) = image_dependencies {
            let subtrees = image_subtrees(&members, &dependencies.subtrees, |entity| {
                children
                    .get(entity)
                    .map_or_else(|_| Vec::new(), |c| c.iter().collect())
            });
            if let Some(subtrees) = subtrees {
                for subtree in subtrees {
                    let mut count = 0;
                    for member in subtree {
                        if let Ok((node, camera, _, Some(image), Some(visibility))) =
                            nodes.get(member.id())
                        {
                            count += 1;
                            valid &= camera.get() == target.get()
                                && !image.image_mode.uses_slices()
                                && image.image.id() != bevy::image::TRANSPARENT_IMAGE_HANDLE.id();
                            let visual_box = match image.visual_box {
                                VisualBox::ContentBox => node.content_box(),
                                VisualBox::PaddingBox => node.padding_box(),
                                VisualBox::BorderBox => node.border_box(),
                            };
                            required_images.push(RequiredImage {
                                main: member,
                                image: image.image.id(),
                                contributes: visibility.get()
                                    && visual_box.size().cmpgt(Vec2::ZERO).all()
                                    && !image.color.is_fully_transparent(),
                            });
                        }
                    }
                    valid &= count > 0;
                }
            } else {
                valid = false;
            }
        }
        panels.0.push(Panel {
            camera: mapper.map(target),
            members,
            required: required.unwrap_or_default(),
            images: required_images,
            valid,
        });
    }
    reject_overlaps(&mut panels.0);
}

fn image_subtrees(
    members: &HashSet<MainEntity>,
    roots: &[Entity],
    mut children: impl FnMut(Entity) -> Vec<Entity>,
) -> Option<Vec<Vec<MainEntity>>> {
    if roots.is_empty() {
        return None;
    }
    let mut seen = HashSet::new();
    let mut subtrees = Vec::new();
    for root in roots {
        let mut subtree = Vec::new();
        let mut pending = vec![*root];
        while let Some(entity) = pending.pop() {
            let main = MainEntity::from(entity);
            if !members.contains(&main) || !seen.insert(main) {
                return None;
            }
            subtree.push(main);
            pending.extend(children(entity));
        }
        subtrees.push(subtree);
    }
    Some(subtrees)
}

fn required_images_ready(world: &World, camera: Entity, required: &[RequiredImage]) -> bool {
    if required.is_empty() {
        return true;
    }
    let Some(images) = world.get_resource::<RenderAssets<GpuImage>>() else {
        return false;
    };
    if required
        .iter()
        .any(|image| images.get(image.image).is_none())
    {
        return false;
    }
    if !required.iter().any(|image| image.contributes) {
        return true;
    }
    let (Some(ui), Some(uniforms), Some(extracted), Some(phases), Some(cache), Some(draws)) = (
        world.get::<UiCameraView>(camera),
        world.get_resource::<ViewUniforms>(),
        world.get_resource::<ExtractedUiNodes>(),
        world.get_resource::<ViewSortedRenderPhases<TransparentUi>>(),
        world.get_resource::<PipelineCache>(),
        world.get_resource::<DrawFunctions<TransparentUi>>(),
    ) else {
        return false;
    };
    if uniforms.uniforms.binding().is_none() || world.get::<ViewUniformOffset>(ui.0).is_none() {
        return false;
    }
    let Some(view) = world.get::<ExtractedView>(ui.0) else {
        return false;
    };
    let Some(phase) = phases.get(&view.retained_view_entity) else {
        return false;
    };
    let Some(draw_ui) = draws.read().get_id::<DrawUi>() else {
        return false;
    };
    required
        .iter()
        .filter(|image| image.contributes)
        .all(|image| {
            let Some((target, nodes)) = extracted.uinodes.get(&image.main) else {
                return false;
            };
            if *target != camera {
                return false;
            }
            let matching: Vec<_> = nodes
                .iter()
                .filter(|(_, node)| node.image == image.image)
                .collect();
            !matching.is_empty()
                && matching.into_iter().all(|(entity, _)| {
                    phase.items.get(&(*entity, image.main)).is_some_and(|item| {
                        item.draw_function == draw_ui
                            && cache.get_render_pipeline(item.pipeline).is_some()
                    })
                })
        })
}

fn required_members(
    members: &HashSet<MainEntity>,
    requested: &[Entity],
    mut lookup: impl FnMut(Entity) -> Option<(bool, bool)>,
) -> Option<Vec<MainEntity>> {
    let mut required = Vec::new();
    let mut seen = HashSet::new();
    for entity in requested {
        let member = MainEntity::from(*entity);
        if !members.contains(&member) || !seen.insert(member) {
            return None;
        }
        let (same_camera, positive_area) = lookup(*entity)?;
        if !same_camera {
            return None;
        }
        if positive_area {
            required.push(member);
        }
    }
    Some(required)
}

fn reject_overlaps(panels: &mut [Panel]) {
    let mut owners = HashMap::new();
    let mut conflicts = HashSet::new();
    for (index, panel) in panels.iter().enumerate() {
        for member in &panel.members {
            if let Some(previous) = owners.insert(*member, index) {
                conflicts.insert(previous);
                conflicts.insert(index);
            }
        }
    }
    for index in conflicts {
        panels[index].valid = false;
    }
}

fn gate_panels(world: &mut World) {
    let panels = &world.resource::<Panels>().0;
    let blocked: HashSet<_> = panels
        .iter()
        .filter(|panel| {
            !panel.valid
                || !panel.camera.is_some_and(|camera| {
                    required_quads_ready(world, camera, &panel.required)
                        && required_images_ready(world, camera, &panel.images)
                })
        })
        .flat_map(|panel| panel.members.iter().copied())
        .collect();
    let Some(mut phases) = world.get_resource_mut::<ViewSortedRenderPhases<TransparentUi>>() else {
        return;
    };
    for phase in phases.values_mut() {
        phase.items.retain(|(_, main), _| !blocked.contains(main));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_requires_both_selected_gate_and_render_app() {
        for has_render in [false, true] {
            for selected in [false, true] {
                let mut app = App::new();
                if has_render {
                    app.insert_sub_app(RenderApp, bevy::app::SubApp::new());
                }
                if selected {
                    app.add_plugins(CataloguePanelGatePlugin);
                }
                assert_eq!(
                    app.world()
                        .contains_resource::<CataloguePanelGateAvailable>(),
                    has_render && selected,
                );
                if has_render && selected {
                    assert!(app.sub_app(RenderApp).world().contains_resource::<Panels>());
                }
            }
        }
    }

    #[test]
    fn inherited_children_follow_hidden_request_root_but_visible_children_override_it() {
        use bevy::camera::visibility::{InheritedVisibility, VisibilityPlugin};
        use bevy::mesh::skinning::SkinnedMeshInverseBindposes;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, VisibilityPlugin));
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<SkinnedMeshInverseBindposes>>();
        let root = app
            .world_mut()
            .spawn(CataloguePanelRequest {
                required_quads: vec![],
            })
            .id();
        let inherited = app.world_mut().spawn((Node::default(), ChildOf(root))).id();
        let hidden = app
            .world_mut()
            .spawn((Node::default(), Visibility::Hidden, ChildOf(root)))
            .id();
        let overriding = app
            .world_mut()
            .spawn((Node::default(), Visibility::Visible, ChildOf(root)))
            .id();
        assert_eq!(
            app.world().get::<Visibility>(inherited),
            Some(&Visibility::Inherited)
        );
        app.update();
        let visible = |app: &App, entity| {
            app.world()
                .get::<InheritedVisibility>(entity)
                .unwrap()
                .get()
        };
        assert!(!visible(&app, inherited));
        assert!(!visible(&app, hidden));
        assert!(visible(&app, overriding));
        *app.world_mut().get_mut::<Visibility>(root).unwrap() = Visibility::Inherited;
        app.update();
        assert!(visible(&app, inherited));
        assert!(!visible(&app, hidden));
        assert!(visible(&app, overriding));
    }

    #[test]
    fn required_quad_membership_rejects_foreign_duplicates_missing_nodes_and_cross_camera() {
        let mut world = World::new();
        let a = world.spawn_empty().id();
        let b = world.spawn_empty().id();
        let foreign = world.spawn_empty().id();
        let members = [MainEntity::from(a), MainEntity::from(b)]
            .into_iter()
            .collect();
        assert_eq!(
            required_members(&members, &[a, b], |entity| Some((true, entity == a))),
            Some(vec![MainEntity::from(a)])
        );
        assert!(required_members(&members, &[foreign], |_| Some((true, true))).is_none());
        assert!(required_members(&members, &[a, a], |_| Some((true, true))).is_none());
        assert!(required_members(&members, &[a], |_| None).is_none());
        assert!(required_members(&members, &[a], |_| Some((false, false))).is_none());
        assert_eq!(required_members(&members, &[], |_| None), Some(vec![]));
    }
    #[test]
    fn image_subtrees_reject_empty_foreign_duplicate_and_overlapping_declarations() {
        let mut world = World::new();
        let a = world.spawn_empty().id();
        let b = world.spawn_empty().id();
        let c = world.spawn_empty().id();
        let foreign = world.spawn_empty().id();
        let members = [a, b, c].into_iter().map(MainEntity::from).collect();
        let children = |entity| if entity == a { vec![b] } else { vec![] };
        assert!(image_subtrees(&members, &[], children).is_none());
        assert!(image_subtrees(&members, &[foreign], children).is_none());
        assert!(image_subtrees(&members, &[a, a], children).is_none());
        assert!(image_subtrees(&members, &[a, b], children).is_none());
        assert_eq!(
            image_subtrees(&members, &[a, c], children),
            Some(vec![
                vec![MainEntity::from(a), MainEntity::from(b)],
                vec![MainEntity::from(c)]
            ])
        );
        assert!(image_subtrees(&members, &[a], |_| vec![foreign]).is_none());
    }

    #[test]
    fn undeclared_images_preserve_the_byte_space_only_readiness_contract() {
        let mut world = World::new();
        let camera = world.spawn_empty().id();
        assert!(required_images_ready(&world, camera, &[]));
        let image = RequiredImage {
            main: MainEntity::from(camera),
            image: AssetId::default(),
            contributes: false,
        };
        assert!(!required_images_ready(&world, camera, &[image]));
    }

    #[test]
    fn runner_and_gate_loss_hide_only_requested_surface_on_the_next_update() {
        let mut app = App::new();
        app.insert_resource(CataloguePanelGateAvailable)
            .add_systems(Update, enable_candidates);
        let root = app
            .world_mut()
            .spawn(CataloguePanelRequest {
                required_quads: vec![],
            })
            .id();
        let unrelated = app.world_mut().spawn(Visibility::Visible).id();
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(root),
            Some(&Visibility::Hidden)
        );
        app.insert_resource(ByteSpaceUiAvailable {
            core_2d: true,
            core_3d: false,
        });
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(root),
            Some(&Visibility::Inherited)
        );
        app.world_mut()
            .remove_resource::<CataloguePanelGateAvailable>();
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(root),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world().get::<Visibility>(unrelated),
            Some(&Visibility::Visible)
        );
    }

    #[test]
    fn an_idle_frame_marks_no_visibility_changed() {
        #[derive(Resource, Default)]
        struct Marked(usize);
        let mut app = App::new();
        app.insert_resource(CataloguePanelGateAvailable)
            .insert_resource(ByteSpaceUiAvailable {
                core_2d: true,
                core_3d: false,
            })
            .init_resource::<Marked>()
            .add_systems(
                Update,
                (
                    enable_candidates,
                    |changed: Query<(), Changed<Visibility>>, mut marked: ResMut<Marked>| {
                        marked.0 = changed.iter().count();
                    },
                )
                    .chain(),
            );
        app.world_mut().spawn(CataloguePanelRequest {
            required_quads: vec![],
        });
        app.world_mut().spawn(Visibility::Visible);
        app.update();
        assert_eq!(app.world().resource::<Marked>().0, 2);
        app.update();
        assert_eq!(app.world().resource::<Marked>().0, 0);
    }

    fn panel(members: &[Entity]) -> Panel {
        Panel {
            camera: None,
            members: members.iter().copied().map(MainEntity::from).collect(),
            required: vec![],
            images: vec![],
            valid: true,
        }
    }

    #[test]
    fn overlapping_panels_fail_closed_without_affecting_independent_membership() {
        let mut world = World::new();
        let a = world.spawn_empty().id();
        let b = world.spawn_empty().id();
        let c = world.spawn_empty().id();
        let mut panels = vec![panel(&[a, b]), panel(&[b]), panel(&[c])];
        reject_overlaps(&mut panels);
        assert!(!panels[0].valid);
        assert!(!panels[1].valid);
        assert!(panels[2].valid);
    }

    #[test]
    fn omission_and_missing_render_app_keep_only_owned_root_hidden() {
        for selected in [false, true] {
            let mut app = App::new();
            if selected {
                app.add_plugins(CataloguePanelGatePlugin);
            }
            let root = app
                .world_mut()
                .spawn(CataloguePanelRequest {
                    required_quads: vec![],
                })
                .id();
            let unrelated = app.world_mut().spawn(Visibility::Visible).id();
            let existing = app
                .world_mut()
                .spawn((Node::default(), Visibility::Visible))
                .id();
            app.world_mut()
                .entity_mut(existing)
                .insert(CataloguePanelRequest {
                    required_quads: vec![],
                });
            app.update();
            assert_eq!(
                app.world().get::<Visibility>(root),
                Some(&Visibility::Hidden)
            );
            assert_eq!(
                app.world().get::<Visibility>(unrelated),
                Some(&Visibility::Visible)
            );
            assert_eq!(
                app.world().get::<Visibility>(existing),
                Some(&Visibility::Hidden)
            );
        }
    }

    #[test]
    fn request_removal_hides_surviving_root_without_changing_unrelated_visibility() {
        let mut app = App::new();
        app.insert_resource(ByteSpaceUiAvailable {
            core_2d: true,
            core_3d: false,
        });
        app.insert_resource(CataloguePanelGateAvailable)
            .add_systems(Update, enable_candidates);
        let root = app
            .world_mut()
            .spawn(CataloguePanelRequest {
                required_quads: vec![],
            })
            .id();
        let unrelated = app.world_mut().spawn(Visibility::Visible).id();
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(root),
            Some(&Visibility::Inherited)
        );
        app.world_mut()
            .entity_mut(root)
            .remove::<CataloguePanelRequest>();
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(root),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world().get::<Visibility>(unrelated),
            Some(&Visibility::Visible)
        );
    }
}
