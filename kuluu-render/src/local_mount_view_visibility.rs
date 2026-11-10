use std::any::TypeId;

use bevy::camera::visibility::{VisibilitySystems, VisibleEntities};
use bevy::prelude::*;

use crate::camera::{CameraMode, FirstPersonEntry, OperatorCamera};
use crate::components::WorldEntity;
use crate::entity_table::EntityTable;
use crate::ffxi_actor_render::FfxiActorMeshChild;
use crate::scene::mount_actor_rider;

/// Excludes local mount meshes from the settled first-person operator view.
/// Global visibility and shadow admission remain under their existing owners.
/// Missing `EntityTable`, `CameraMode`, `FirstPersonEntry`, or `CutsceneMode` leaves admission unchanged.
/// Meshes using `NoCpuCulling` are outside this CPU visibility contract.
pub struct LocalMountViewVisibilityPlugin;

/// Orders local mount admission after Bevy camera visibility classification.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LocalMountViewVisibilitySet {
    Admission,
}

impl Plugin for LocalMountViewVisibilityPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            PostUpdate,
            LocalMountViewVisibilitySet::Admission.after(VisibilitySystems::CheckVisibility),
        )
        .add_systems(
            PostUpdate,
            filter_local_mount_view.in_set(LocalMountViewVisibilitySet::Admission),
        );
    }
}

fn filter_local_mount_view(
    table: Option<Res<EntityTable>>,
    mode: Option<Res<CameraMode>>,
    entry: Option<Res<FirstPersonEntry>>,
    cutscene: Option<Res<crate::cutscene::CutsceneMode>>,
    mut views: Query<&mut VisibleEntities, With<OperatorCamera>>,
    actor_parts: Query<(), With<FfxiActorMeshChild>>,
    parents: Query<&ChildOf>,
    owners: Query<&WorldEntity>,
) {
    if !matches!(mode.as_deref(), Some(CameraMode::FirstPerson))
        || !matches!(entry.as_deref(), Some(FirstPersonEntry::Done))
        || cutscene.as_deref().is_none_or(|mode| mode.camera_locked)
    {
        return;
    }
    let Some(self_id) = table.as_deref().and_then(EntityTable::self_id) else {
        return;
    };
    for mut view in &mut views {
        view.get_mut(TypeId::of::<Mesh3d>()).retain(|mesh| {
            !actor_parts.contains(*mesh)
                || parents
                    .iter_ancestors(*mesh)
                    .find_map(|ancestor| owners.get(ancestor).ok())
                    .is_none_or(|owner| mount_actor_rider(owner.id) != Some(self_id))
        });
    }
}

#[cfg(test)]
mod tests {
    use std::any::TypeId;

    use bevy::camera::primitives::Frustum;
    use bevy::camera::visibility::{
        NoCpuCulling, VisibilityPlugin, VisibleEntities, VisibleMeshEntities,
    };
    use bevy::prelude::*;

    use crate::camera::{CameraMode, FirstPersonEntry, OperatorCamera};
    use crate::components::{IsSelf, WorldEntity};
    use crate::entity_table::EntityTable;
    use crate::ffxi_actor_render::FfxiActorMeshChild;
    use crate::scene::{mount_actor_id, EntityMaterials, EntityMesh, TrackedEntities};
    use crate::snapshot::SceneState;

    const LOCAL: u32 = 7;
    const REMOTE: u32 = 17;

    struct Fixture {
        app: App,
        operator: Entity,
        other_camera: Entity,
        light_list: Entity,
        local_mount: Entity,
        remote_mount: Entity,
        local_mesh: Entity,
        remote_mesh: Entity,
    }

    fn rider(id: u32) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: id as u16,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: Some(kuluu_snapshot::Mount::Chocobo {
                colour: Default::default(),
            }),
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
        }
    }

    fn mesh(app: &mut App, mount: Entity) -> Entity {
        let root = app
            .world_mut()
            .spawn((Transform::default(), Visibility::Inherited, ChildOf(mount)))
            .id();
        app.world_mut()
            .spawn((
                FfxiActorMeshChild,
                Mesh3d(Handle::default()),
                Transform::default(),
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id()
    }

    fn fixture() -> Fixture {
        fixture_with_policy(true)
    }

    fn fixture_with_policy(enabled: bool) -> Fixture {
        fixture_with_identity(enabled, LOCAL)
    }

    fn fixture_with_identity(enabled: bool, local_id: u32) -> Fixture {
        let mut app = App::new();
        app.add_plugins((
            bevy::app::TaskPoolPlugin::default(),
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            TransformPlugin,
            VisibilityPlugin,
        ))
        .init_resource::<SceneState>()
        .init_resource::<EntityTable>()
        .init_resource::<TrackedEntities>()
        .init_resource::<crate::combat_stance::EntityPrediction>()
        .init_resource::<crate::combat_stance::EntityMotion>()
        .init_resource::<crate::combat_stance::AnimationBlends>()
        .init_resource::<crate::dat_mzb::LastAutoLoadedZone>()
        .init_resource::<crate::dat_mzb::LoadMzbInFlight>()
        .insert_resource(EntityMesh {
            default: Handle::default(),
            pc: Handle::default(),
            mob: Handle::default(),
            pet: Handle::default(),
        })
        .insert_resource(EntityMaterials {
            pc: Handle::default(),
            self_pc: Handle::default(),
            npc: Handle::default(),
            mob: Handle::default(),
            pet: Handle::default(),
            other: Handle::default(),
            aggro: Handle::default(),
            mob_claimed_self: Handle::default(),
            mob_claimed_other: Handle::default(),
            invis_orb: Handle::default(),
        })
        .insert_resource(CameraMode::FirstPerson)
        .insert_resource(FirstPersonEntry::Done)
        .init_resource::<crate::cutscene::CutsceneMode>()
        .add_systems(Update, crate::scene::sync_entities_system);
        if enabled {
            app.add_plugins(super::LocalMountViewVisibilityPlugin);
        }
        app.world_mut()
            .resource_mut::<EntityTable>()
            .set_self_id(Some(local_id));
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(local_id);
            scene.snapshot.self_mount = rider(local_id).mount;
            scene.snapshot.entities = vec![rider(local_id), rider(REMOTE)];
            scene.dirty = true;
        }
        let operator = app
            .world_mut()
            .spawn((
                OperatorCamera,
                Camera::default(),
                Frustum::default(),
                Transform::default(),
            ))
            .id();
        let other_camera = app
            .world_mut()
            .spawn((Camera::default(), Frustum::default(), Transform::default()))
            .id();
        app.update();
        let tracked = app.world().resource::<TrackedEntities>();
        assert!(app
            .world()
            .get::<IsSelf>(tracked.by_id[&local_id])
            .is_some());
        let local_mount = tracked.by_id[&mount_actor_id(local_id)];
        let remote_mount = tracked.by_id[&mount_actor_id(REMOTE)];
        assert!(app.world().get::<IsSelf>(local_mount).is_none());
        assert_eq!(
            app.world().get::<WorldEntity>(local_mount).unwrap().id,
            mount_actor_id(local_id)
        );
        let local_mesh = mesh(&mut app, local_mount);
        let remote_mesh = mesh(&mut app, remote_mount);
        let light_list = app
            .world_mut()
            .spawn(VisibleMeshEntities {
                entities: vec![local_mesh, remote_mesh],
            })
            .id();
        app.update();
        Fixture {
            app,
            operator,
            other_camera,
            light_list,
            local_mount,
            remote_mount,
            local_mesh,
            remote_mesh,
        }
    }

    fn visible(f: &Fixture, camera: Entity) -> &[Entity] {
        f.app
            .world()
            .get::<VisibleEntities>(camera)
            .unwrap()
            .get(TypeId::of::<Mesh3d>())
    }

    #[test]
    fn settled_local_mount_is_excluded_from_operator_only() {
        let f = fixture();
        assert!(
            visible(&f, f.operator).contains(&f.remote_mesh),
            "nonempty remote admission"
        );
        assert!(
            visible(&f, f.other_camera).contains(&f.local_mesh),
            "real culling admits the local mount to another camera"
        );
        assert!(f
            .app
            .world()
            .get::<InheritedVisibility>(f.local_mesh)
            .unwrap()
            .get());
        assert!(f
            .app
            .world()
            .get::<ViewVisibility>(f.local_mesh)
            .unwrap()
            .get());
        assert!(f.app.world().get::<NoCpuCulling>(f.local_mesh).is_none());
        assert_eq!(
            f.app
                .world()
                .get::<VisibleMeshEntities>(f.light_list)
                .unwrap()
                .entities,
            vec![f.local_mesh, f.remote_mesh]
        );
        assert!(
            !visible(&f, f.operator).contains(&f.local_mesh),
            "settled first-person operator must exclude the local mount mesh"
        );
    }

    #[test]
    fn explicit_zero_identity_uses_the_same_mount_relation() {
        let f = fixture_with_identity(true, 0);
        assert_eq!(f.app.world().resource::<EntityTable>().self_id(), Some(0));
        assert!(f.app.world().resource::<EntityTable>().is_self(0));
        assert!(!visible(&f, f.operator).contains(&f.local_mesh));
        assert!(visible(&f, f.operator).contains(&f.remote_mesh));
        assert!(visible(&f, f.other_camera).contains(&f.local_mesh));
    }

    #[test]
    fn ordered_consumers_read_final_operator_admission() {
        #[derive(Resource)]
        struct View(Entity);
        #[derive(Resource, Default)]
        struct Observed(Vec<Entity>);
        let mut f = fixture();
        f.app
            .insert_resource(View(f.operator))
            .init_resource::<Observed>()
            .add_systems(
                PostUpdate,
                (|view: Res<View>,
                  lists: Query<&VisibleEntities>,
                  mut observed: ResMut<Observed>| {
                    observed.0 = lists
                        .get(view.0)
                        .unwrap()
                        .get(TypeId::of::<Mesh3d>())
                        .to_vec();
                })
                .after(super::LocalMountViewVisibilitySet::Admission),
            );
        *f.app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
        f.app.update();
        assert!(f
            .app
            .world()
            .resource::<Observed>()
            .0
            .contains(&f.local_mesh));
        *f.app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        f.app.update();
        assert!(!f
            .app
            .world()
            .resource::<Observed>()
            .0
            .contains(&f.local_mesh));
        assert!(f
            .app
            .world()
            .resource::<Observed>()
            .0
            .contains(&f.remote_mesh));
    }

    #[test]
    fn pending_and_easing_views_keep_mount_admission_until_settled() {
        let mut f = fixture();
        for entry in [
            FirstPersonEntry::Pending,
            FirstPersonEntry::Easing {
                eye: Vec3::ZERO,
                look: Vec3::X,
                gap: 1.0,
            },
        ] {
            *f.app.world_mut().resource_mut::<FirstPersonEntry>() = entry;
            f.app.update();
            assert!(visible(&f, f.operator).contains(&f.local_mesh));
        }
        *f.app.world_mut().resource_mut::<FirstPersonEntry>() = FirstPersonEntry::Done;
        f.app.update();
        assert!(!visible(&f, f.operator).contains(&f.local_mesh));
        *f.app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
        f.app.update();
        assert!(visible(&f, f.operator).contains(&f.local_mesh));
        assert!(visible(&f, f.operator).contains(&f.remote_mesh));
    }

    #[test]
    fn suppression_keeps_global_extraction_eligible_without_another_active_camera() {
        let mut f = fixture();
        f.app
            .world_mut()
            .get_mut::<Camera>(f.other_camera)
            .unwrap()
            .is_active = false;
        f.app.update();
        assert!(!visible(&f, f.operator).contains(&f.local_mesh));
        assert!(f
            .app
            .world()
            .get::<InheritedVisibility>(f.local_mesh)
            .unwrap()
            .get());
        assert!(f
            .app
            .world()
            .get::<ViewVisibility>(f.local_mesh)
            .unwrap()
            .get());
        assert!(f
            .app
            .world()
            .get::<VisibleMeshEntities>(f.light_list)
            .unwrap()
            .entities
            .contains(&f.local_mesh));
    }

    #[test]
    fn current_identity_replaces_admission_without_cached_suppression() {
        let mut f = fixture();
        assert!(!visible(&f, f.operator).contains(&f.local_mesh));
        f.app
            .world_mut()
            .resource_mut::<EntityTable>()
            .set_self_id(Some(REMOTE));
        f.app.update();
        let old_rider = f.app.world().resource::<TrackedEntities>().by_id[&LOCAL];
        assert!(
            f.app.world().get::<IsSelf>(old_rider).is_some(),
            "old tags cannot define current identity"
        );
        assert!(visible(&f, f.operator).contains(&f.local_mesh));
        assert!(!visible(&f, f.operator).contains(&f.remote_mesh));
        f.app
            .world_mut()
            .resource_mut::<EntityTable>()
            .set_self_id(None);
        f.app.update();
        assert!(visible(&f, f.operator).contains(&f.local_mesh));
        assert!(visible(&f, f.operator).contains(&f.remote_mesh));
    }

    #[test]
    fn late_parts_and_remounts_use_current_scene_hierarchy() {
        let mut f = fixture();
        let late_mesh = mesh(&mut f.app, f.local_mount);
        f.app.update();
        assert!(!visible(&f, f.operator).contains(&late_mesh));
        assert!(visible(&f, f.other_camera).contains(&late_mesh));
        f.app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_mount = None;
        f.app.update();
        assert!(f.app.world().get_entity(f.local_mount).is_err());
        assert!(f.app.world().get_entity(late_mesh).is_err());
        assert!(f.app.world().get_entity(f.local_mesh).is_err());
        assert!(visible(&f, f.operator).contains(&f.remote_mesh));
        f.app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_mount = rider(LOCAL).mount;
        f.app.update();
        let replacement = f.app.world().resource::<TrackedEntities>().by_id[&mount_actor_id(LOCAL)];
        assert_ne!(replacement, f.local_mount);
        let new_mesh = mesh(&mut f.app, replacement);
        f.app.update();
        assert!(!visible(&f, f.operator).contains(&new_mesh));
        assert!(visible(&f, f.other_camera).contains(&new_mesh));
        assert!(visible(&f, f.operator).contains(&f.remote_mesh));
    }

    #[test]
    fn other_visibility_owners_and_mesh_classes_are_preserved() {
        let mut f = fixture();
        let unrelated = f
            .app
            .world_mut()
            .spawn((
                Mesh3d(Handle::default()),
                Transform::default(),
                Visibility::Inherited,
            ))
            .id();
        let two_d = f
            .app
            .world_mut()
            .spawn((
                FfxiActorMeshChild,
                Mesh2d(Handle::default()),
                Transform::default(),
                Visibility::Inherited,
                ChildOf(f.local_mount),
            ))
            .id();
        f.app
            .world_mut()
            .entity_mut(f.remote_mount)
            .insert(Visibility::Hidden);
        f.app.update();
        assert!(visible(&f, f.operator).contains(&unrelated));
        assert!(!visible(&f, f.operator).contains(&f.remote_mesh));
        assert!(f
            .app
            .world()
            .get::<VisibleEntities>(f.operator)
            .unwrap()
            .get(TypeId::of::<Mesh2d>())
            .contains(&two_d));
        let list = visible(&f, f.operator);
        assert!(
            list.windows(2).all(|pair| pair[0] <= pair[1]),
            "retain must preserve Bevy's sorted list"
        );
        *f.app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
        f.app.update();
        assert!(visible(&f, f.operator).contains(&f.local_mesh));
        assert!(!visible(&f, f.operator).contains(&f.remote_mesh));
        assert_eq!(
            f.app.world().get::<Visibility>(f.remote_mount),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            f.app.world().get::<Visibility>(f.local_mount),
            Some(&Visibility::Inherited)
        );
        assert_eq!(
            f.app
                .world()
                .get::<VisibleMeshEntities>(f.light_list)
                .unwrap()
                .entities,
            vec![f.local_mesh, f.remote_mesh]
        );
    }

    #[test]
    fn omission_keeps_all_existing_camera_admission() {
        let f = fixture_with_policy(false);
        assert!(visible(&f, f.operator).contains(&f.local_mesh));
        assert!(visible(&f, f.operator).contains(&f.remote_mesh));
        assert!(visible(&f, f.other_camera).contains(&f.local_mesh));
    }

    #[test]
    fn absent_providers_disable_only_this_filter() {
        for missing in 0..4 {
            let mut app = App::new();
            app.add_plugins(super::LocalMountViewVisibilityPlugin);
            if missing != 0 {
                app.init_resource::<EntityTable>();
                app.world_mut()
                    .resource_mut::<EntityTable>()
                    .set_self_id(Some(LOCAL));
            }
            if missing != 1 {
                app.insert_resource(CameraMode::FirstPerson);
            }
            if missing != 2 {
                app.insert_resource(FirstPersonEntry::Done);
            }
            if missing != 3 {
                app.init_resource::<crate::cutscene::CutsceneMode>();
            }
            let owner = app
                .world_mut()
                .spawn(WorldEntity {
                    id: mount_actor_id(LOCAL),
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                })
                .id();
            let item = app
                .world_mut()
                .spawn((FfxiActorMeshChild, ChildOf(owner)))
                .id();
            let mut list = VisibleEntities::default();
            list.push(item, TypeId::of::<Mesh3d>());
            let camera = app.world_mut().spawn((OperatorCamera, list)).id();
            app.update();
            assert_eq!(
                app.world()
                    .get::<VisibleEntities>(camera)
                    .unwrap()
                    .get(TypeId::of::<Mesh3d>()),
                &[item]
            );
            assert_eq!(app.world().contains_resource::<EntityTable>(), missing != 0);
            assert_eq!(app.world().contains_resource::<CameraMode>(), missing != 1);
            assert_eq!(
                app.world().contains_resource::<FirstPersonEntry>(),
                missing != 2
            );
            assert_eq!(
                app.world()
                    .contains_resource::<crate::cutscene::CutsceneMode>(),
                missing != 3
            );
        }
    }

    #[test]
    fn locked_event_camera_admits_mount_then_first_person_resumes_culling() {
        use bevy::ecs::system::RunSystemOnce;
        let mut f = fixture();
        f.app
            .init_resource::<Time>()
            .init_resource::<crate::camera::ChaseCamera>()
            .init_resource::<crate::camera::CameraStepSmoothing>();
        f.app
            .world_mut()
            .resource_mut::<crate::cutscene::CutsceneMode>()
            .camera_locked = true;
        *f.app.world_mut().resource_mut::<FirstPersonEntry>() = FirstPersonEntry::Pending;
        f.app
            .world_mut()
            .run_system_once(crate::camera::firstperson_camera_system)
            .unwrap();
        assert_eq!(
            *f.app.world().resource::<FirstPersonEntry>(),
            FirstPersonEntry::Done,
            "the event-camera owner marks entry done without giving first person the view"
        );
        f.app.update();
        assert!(visible(&f, f.operator).contains(&f.local_mesh));
        assert!(visible(&f, f.operator).contains(&f.remote_mesh));
        f.app
            .world_mut()
            .resource_mut::<crate::cutscene::CutsceneMode>()
            .camera_locked = false;
        f.app
            .world_mut()
            .run_system_once(crate::camera::firstperson_camera_system)
            .unwrap();
        f.app.update();
        assert!(!visible(&f, f.operator).contains(&f.local_mesh));
        assert!(visible(&f, f.other_camera).contains(&f.local_mesh));
        assert!(f
            .app
            .world()
            .get::<InheritedVisibility>(f.local_mesh)
            .unwrap()
            .get());
    }

    #[derive(Resource)]
    struct EmptySource;

    impl crate::source::SceneSource for EmptySource {
        fn poll_snapshot(&mut self) -> Option<Box<kuluu_snapshot::SceneSnapshot>> {
            None
        }
        fn drain_deltas(&mut self) -> Vec<kuluu_snapshot::SceneDelta> {
            Vec::new()
        }
        fn drain_events(&mut self) -> Vec<kuluu_snapshot::ViewerEvent> {
            Vec::new()
        }
    }

    #[test]
    fn viewer_group_exposes_optional_mount_view_owner() {
        let group = crate::ViewerPlugins::<EmptySource>::default().build();
        assert!(group.enabled::<super::LocalMountViewVisibilityPlugin>());
        let group = group.disable::<super::LocalMountViewVisibilityPlugin>();
        assert!(!group.enabled::<super::LocalMountViewVisibilityPlugin>());
        assert!(group.enabled::<crate::ViewerCorePlugin<EmptySource>>());
        assert!(group.enabled::<crate::zone_point_lights::ZonePointLightsPlugin>());
    }

    #[test]
    #[should_panic(expected = "already added")]
    fn duplicate_view_owner_is_rejected() {
        let mut app = App::new();
        app.add_plugins(super::LocalMountViewVisibilityPlugin);
        app.add_plugins(super::LocalMountViewVisibilityPlugin);
    }
}
