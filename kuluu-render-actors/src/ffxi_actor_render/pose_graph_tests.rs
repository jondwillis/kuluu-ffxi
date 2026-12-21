use super::*;
use {crate::actor_pose::ActorPosePlugin, kuluu_render_gfx::skinned_ffxi_material::MAX_JOINTS};

fn rig(parent: Option<usize>) -> Skeleton {
    Skeleton {
        id: DatId::from_str("test"),
        joints: vec![ffxi_dat::skel::Joint {
            parent,
            rotation: Quat::IDENTITY.to_array(),
            translation: [1.0; 3],
        }],
        references: Vec::new(),
        bounding_boxes: Vec::new(),
        look_at_limits: Vec::new(),
    }
}

#[derive(Resource, Default)]
struct MeshCountAtCulling(usize);

fn count_at_culling(meshes: Query<&Mesh3d>, mut count: ResMut<MeshCountAtCulling>) {
    count.0 = meshes.iter().count();
}

fn app() -> App {
    let mut app = App::new();
    app.init_resource::<MeshCountAtCulling>()
        .add_systems(
            PostUpdate,
            count_at_culling.in_set(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
        )
        .init_resource::<Time>()
        .init_resource::<FfxiSkinRegistry>()
        .add_plugins(ActorPosePlugin::default())
        .add_systems(Update, tick_ffxi_render_actors);
    app
}

fn actor(app: &mut App, invalid: bool) -> Entity {
    let slot = app
        .world_mut()
        .resource_mut::<FfxiSkinRegistry>()
        .alloc_skin();
    let mut actor = render_actor_for_test(rig(invalid.then_some(0)), Vec::new());
    actor.skin_slot = slot;
    app.world_mut().spawn((actor, Visibility::Hidden)).id()
}

fn repair(app: &mut App, root: Entity) {
    app.world_mut()
        .get_mut::<FfxiRenderActor>(root)
        .unwrap()
        .skeleton = Arc::new(rig(None));
}

fn mesh(app: &mut App) -> Handle<Mesh> {
    app.world_mut()
        .get_resource_or_init::<Assets<Mesh>>()
        .add(Mesh::from(Cuboid::default()))
}

#[test]
fn invalid_pose_suppresses_mesh_and_restores_only_its_handle_on_recovery() {
    let mut app = app();
    let root = actor(&mut app, true);
    let original = mesh(&mut app);
    let child = app
        .world_mut()
        .spawn((Mesh3d(original.clone()), ChildOf(root), Visibility::Hidden))
        .id();
    app.world_mut()
        .resource_mut::<FfxiSkinRegistry>()
        .skin_mut(0)
        .joints
        .matrices
        .fill(Mat4::from_translation(Vec3::ONE));
    app.update();
    assert!(app.world().get::<Mesh3d>(child).is_none());
    assert_eq!(app.world().resource::<MeshCountAtCulling>().0, 0);
    assert!(app
        .world()
        .get::<FfxiRenderActor>(root)
        .unwrap()
        .world_pose()
        .is_empty());
    assert_eq!(
        app.world()
            .resource::<FfxiSkinRegistry>()
            .skin(0)
            .joints
            .matrices,
        [Mat4::IDENTITY; MAX_JOINTS]
    );
    repair(&mut app, root);
    app.update();
    assert_eq!(app.world().get::<Mesh3d>(child).unwrap().0, original);
    assert_eq!(app.world().resource::<MeshCountAtCulling>().0, 1);
    assert_eq!(
        *app.world().get::<Visibility>(child).unwrap(),
        Visibility::Hidden
    );
    assert_eq!(
        *app.world().get::<Visibility>(root).unwrap(),
        Visibility::Hidden
    );
}

#[test]
fn invalid_pose_handles_root_mesh_new_handles_and_model_disposal() {
    let mut app = app();
    let root = actor(&mut app, true);
    let original = mesh(&mut app);
    app.world_mut().entity_mut(root).insert(Mesh3d(original));
    app.update();
    assert!(app.world().get::<Mesh3d>(root).is_none());
    let replacement = mesh(&mut app);
    app.world_mut()
        .entity_mut(root)
        .insert(Mesh3d(replacement.clone()));
    repair(&mut app, root);
    app.update();
    assert_eq!(app.world().get::<Mesh3d>(root).unwrap().0, replacement);
    app.world_mut()
        .get_mut::<FfxiRenderActor>(root)
        .unwrap()
        .skeleton = Arc::new(rig(Some(0)));
    app.update();
    assert!(app.world().get::<Mesh3d>(root).is_none());
    app.world_mut().despawn(root);
    let next = actor(&mut app, false);
    app.update();
    assert_ne!(next, root);
    assert!(app.world().get::<Mesh3d>(next).is_none());
}

#[test]
fn invalid_outer_actor_cannot_suppress_nested_actor_or_restore_reparented_stash() {
    let mut app = app();
    let outer = actor(&mut app, true);
    let inner = actor(&mut app, false);
    app.world_mut().entity_mut(inner).insert(ChildOf(outer));
    let retained = mesh(&mut app);
    let outer_mesh = app
        .world_mut()
        .spawn((Mesh3d(retained), ChildOf(outer)))
        .id();
    let inner_handle = mesh(&mut app);
    let inner_mesh = app
        .world_mut()
        .spawn((Mesh3d(inner_handle.clone()), ChildOf(inner)))
        .id();
    app.update();
    assert!(app.world().get::<Mesh3d>(outer_mesh).is_none());
    assert_eq!(
        app.world().get::<Mesh3d>(inner_mesh).unwrap().0,
        inner_handle
    );
    app.world_mut()
        .entity_mut(outer_mesh)
        .insert(ChildOf(inner));
    app.update();
    assert!(
        app.world().get::<Mesh3d>(outer_mesh).is_none(),
        "old actor stash crossed the ownership boundary"
    );
    let new_handle = mesh(&mut app);
    app.world_mut()
        .entity_mut(outer_mesh)
        .insert(Mesh3d(new_handle.clone()));
    repair(&mut app, outer);
    app.update();
    assert_eq!(app.world().get::<Mesh3d>(outer_mesh).unwrap().0, new_handle);
}

#[test]
fn uninitialized_and_empty_rigs_do_not_suppress_mesh_publication() {
    let mut app = app();
    let root = app.world_mut().spawn(render_actor_stub(1)).id();
    let handle = mesh(&mut app);
    app.world_mut()
        .entity_mut(root)
        .insert(Mesh3d(handle.clone()));
    app.update();
    assert_eq!(app.world().get::<Mesh3d>(root).unwrap().0, handle);
}

#[test]
fn invalid_bind_preparation_suppresses_before_first_motion_tick() {
    let loaded = empty_loaded_actor(rig(Some(0)), None);
    let parts = prepare_actor_parts(&loaded, Vec::new(), 0.0, 1.0);
    assert_eq!(parts.bind_joints.matrices, [Mat4::IDENTITY; MAX_JOINTS]);
    let mut app = App::new();
    app.add_plugins(ActorPosePlugin::default());
    let actor = make_render_actor(&loaded, 0, Vec::new(), 0, 0.0, 1.0);
    assert!(actor.pose_graph_error().is_some());
    let handle = mesh(&mut app);
    let root = app.world_mut().spawn((actor, Mesh3d(handle))).id();
    app.update();
    assert!(app.world().get::<Mesh3d>(root).is_none());
}

#[test]
fn valid_outer_actor_keeps_its_mesh_when_nested_actor_is_invalid() {
    let mut app = app();
    let inner = actor(&mut app, true);
    let outer = actor(&mut app, false);
    app.world_mut().entity_mut(inner).insert(ChildOf(outer));
    let outer_handle = mesh(&mut app);
    let inner_handle = mesh(&mut app);
    app.world_mut()
        .entity_mut(outer)
        .insert(Mesh3d(outer_handle.clone()));
    app.world_mut()
        .entity_mut(inner)
        .insert(Mesh3d(inner_handle));
    app.update();
    assert_eq!(app.world().get::<Mesh3d>(outer).unwrap().0, outer_handle);
    assert!(app.world().get::<Mesh3d>(inner).is_none());
    app.update();
    assert_eq!(app.world().get::<Mesh3d>(outer).unwrap().0, outer_handle);
}

#[test]
fn replacement_mesh_arriving_during_invalidity_recovers_as_the_current_handle() {
    let mut app = app();
    let root = actor(&mut app, true);
    let original = mesh(&mut app);
    let child = app
        .world_mut()
        .spawn((Mesh3d(original), ChildOf(root)))
        .id();
    app.update();
    assert!(app.world().get::<Mesh3d>(child).is_none());
    let replacement = mesh(&mut app);
    app.world_mut()
        .entity_mut(child)
        .insert(Mesh3d(replacement.clone()));
    app.update();
    assert!(app.world().get::<Mesh3d>(child).is_none());
    assert_eq!(app.world().resource::<MeshCountAtCulling>().0, 0);
    repair(&mut app, root);
    app.update();
    assert_eq!(app.world().get::<Mesh3d>(child).unwrap().0, replacement);
    assert_eq!(app.world().resource::<MeshCountAtCulling>().0, 1);
}

#[test]
fn invalid_pose_guard_bounds_cyclic_ecs_links_and_orphaned_retained_ownership() {
    // Keep transform and visibility propagation absent: this fixture checks only the guard's bounded traversal.
    let mut app = app();
    let root = actor(&mut app, true);
    let handle = mesh(&mut app);
    let child = app.world_mut().spawn((Mesh3d(handle), ChildOf(root))).id();
    app.world_mut().entity_mut(root).insert(ChildOf(child));
    app.update();
    assert!(app.world().get::<Mesh3d>(child).is_none());
    app.world_mut().entity_mut(root).remove::<ChildOf>();
    let detached = app.world_mut().spawn(ChildOf(child)).id();
    app.world_mut().entity_mut(child).insert(ChildOf(detached));
    app.update();
    assert!(app.world().get::<Mesh3d>(child).is_none());
    app.world_mut().entity_mut(child).insert(ChildOf(root));
    repair(&mut app, root);
    app.update();
    assert!(
        app.world().get::<Mesh3d>(child).is_none(),
        "cyclic detached ownership retained an old mesh handle"
    );
}
