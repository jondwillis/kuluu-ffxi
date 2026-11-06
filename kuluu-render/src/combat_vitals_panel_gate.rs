//! Current-render dependency gating for the complete combat-vitals surface.

use std::collections::{HashMap, HashSet};

use bevy::ecs::{lifecycle::HookContext, world::DeferredWorld};
use bevy::prelude::*;
use bevy::render::render_phase::ViewSortedRenderPhases;
use bevy::render::sync_world::MainEntity;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy::ui::{ComputedUiTargetCamera, UiSystems};
use bevy::ui_render::{TransparentUi, UiCameraMap};

use crate::byte_space_ui::{
    required_quads_ready, ByteSpaceUiAvailable, ByteSpaceUiPreparationSet, ByteSpaceUiQuad,
};

/// Attach to the panel root. Keep the root's visibility under this plugin's ownership.
/// Omission keeps the root Hidden. Do not override that initial visibility.
/// Owned descendants must use Inherited or Hidden visibility; Visible bypasses a hidden ancestor.
/// Presenters must require CombatVitalsPanelGateAvailable before spawning this surface.
/// Replace source_revision when prepared assets change. Remove the request or despawn the root on context loss.
/// Required quads must be descendants with ByteSpaceUiQuad; zero-size quads do not block readiness.
/// Instance and revision describe publisher provenance; the gate rebuilds membership every extraction and does not validate source bytes.
#[derive(Component, Clone, Debug)]
#[require(Node, Visibility = Visibility::Hidden)]
#[component(on_add = hide_new_root)]
pub struct CombatVitalsPanelRequest {
    pub instance: u64,
    pub source_revision: u64,
    pub required_quads: Vec<Entity>,
}

fn hide_new_root(mut world: DeferredWorld, context: HookContext) {
    // Required defaults do not replace visibility on an existing layout root.
    if let Some(mut visibility) = world.get_mut::<Visibility>(context.entity) {
        *visibility = Visibility::Hidden;
    }
}

pub struct CombatVitalsPanelGatePlugin;

/// The gate registered with RenderApp. This does not report target or asset readiness.
/// Presenters must despawn owned entities if this resource disappears.
#[derive(Resource)]
pub struct CombatVitalsPanelGateAvailable;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CombatVitalsPanelGateSet;

#[derive(Resource, Default)]
struct Panels(Vec<Panel>);

struct Panel {
    camera: Option<Entity>,
    members: HashSet<MainEntity>,
    required: Vec<MainEntity>,
    valid: bool,
}

impl Plugin for CombatVitalsPanelGatePlugin {
    fn build(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render
            .init_resource::<Panels>()
            .configure_sets(
                Render,
                CombatVitalsPanelGateSet
                    .after(ByteSpaceUiPreparationSet)
                    .after(RenderSystems::PhaseSort)
                    .before(RenderSystems::Prepare),
            )
            .add_systems(
                ExtractSchedule,
                extract_panels.after(bevy::ui_render::RenderUiSystems::ExtractCameraViews),
            )
            .add_systems(Render, gate_panels.in_set(CombatVitalsPanelGateSet));
        app.add_systems(
            PostUpdate,
            enable_candidates
                .before(UiSystems::Prepare)
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        );
        app.insert_resource(CombatVitalsPanelGateAvailable);
    }
}

fn enable_candidates(
    available: Option<Res<ByteSpaceUiAvailable>>,
    mut roots: Query<(Entity, Has<CombatVitalsPanelRequest>, &mut Visibility)>,
    mut removed: RemovedComponents<CombatVitalsPanelRequest>,
) {
    let enabled = available.is_some_and(|a| a.core_2d || a.core_3d);
    let removed: HashSet<_> = removed.read().collect();
    for (entity, requested, mut visibility) in &mut roots {
        if requested {
            *visibility = if enabled {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        } else if removed.contains(&entity) {
            *visibility = Visibility::Hidden;
        }
    }
}

fn extract_panels(
    mut panels: ResMut<Panels>,
    roots: Extract<Query<(Entity, &CombatVitalsPanelRequest, &ComputedUiTargetCamera)>>,
    children: Extract<Query<&Children>>,
    nodes: Extract<
        Query<(
            &ComputedNode,
            &ComputedUiTargetCamera,
            Option<&ByteSpaceUiQuad>,
        )>,
    >,
    cameras: Extract<Query<(Has<Camera2d>, Has<Camera3d>)>>,
    available: Extract<Option<Res<ByteSpaceUiAvailable>>>,
    map: Extract<UiCameraMap>,
) {
    panels.0.clear();
    let mut mapper = map.get_mapper();
    for (root, request, target) in &roots {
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
            if let Ok((_, camera, _)) = nodes.get(member.id()) {
                valid &= camera.get() == target.get();
            }
        }
        let mut required = Vec::new();
        let mut seen = HashSet::new();
        for entity in &request.required_quads {
            let member = MainEntity::from(*entity);
            if !members.contains(&member) || !seen.insert(member) {
                valid = false;
                continue;
            }
            match nodes.get(*entity) {
                Ok((node, camera, Some(_))) if camera.get() == target.get() => {
                    if node.size.cmpgt(Vec2::ZERO).all() {
                        required.push(member);
                    }
                }
                _ => valid = false,
            }
        }
        panels.0.push(Panel {
            camera: mapper.map(target),
            members,
            required,
            valid,
        });
    }
    reject_overlaps(&mut panels.0);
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
                || !panel
                    .camera
                    .is_some_and(|camera| required_quads_ready(world, camera, &panel.required))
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
                    app.add_plugins(CombatVitalsPanelGatePlugin);
                }
                assert_eq!(
                    app.world()
                        .contains_resource::<CombatVitalsPanelGateAvailable>(),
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
            .spawn(CombatVitalsPanelRequest {
                instance: 1,
                source_revision: 1,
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

    fn panel(members: &[Entity]) -> Panel {
        Panel {
            camera: None,
            members: members.iter().copied().map(MainEntity::from).collect(),
            required: vec![],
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
                app.add_plugins(CombatVitalsPanelGatePlugin);
            }
            let root = app
                .world_mut()
                .spawn(CombatVitalsPanelRequest {
                    instance: 1,
                    source_revision: 1,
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
                .insert(CombatVitalsPanelRequest {
                    instance: 2,
                    source_revision: 3,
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
        app.add_systems(Update, enable_candidates);
        let root = app
            .world_mut()
            .spawn(CombatVitalsPanelRequest {
                instance: 7,
                source_revision: 11,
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
            .remove::<CombatVitalsPanelRequest>();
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
