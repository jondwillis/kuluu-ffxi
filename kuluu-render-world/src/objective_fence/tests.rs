use bevy::prelude::*;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_gfx::dat_mzb::ground_tests::slab_block_at;
use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;
use kuluu_snapshot::ObjectiveFenceView;

use super::*;

fn fence(radius: f32, blue: bool) -> ObjectiveFenceView {
    ObjectiveFenceView {
        x: 10.0,
        z: 20.0,
        radius,
        render_distance: 50.0,
        blue,
    }
}

fn app() -> App {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<SceneState>()
        .add_plugins(ObjectiveFencePlugin);
    app
}

fn set(app: &mut App, view: Option<ObjectiveFenceView>) {
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .objective
        .fence = view;
    app.update();
}

fn fences(app: &mut App) -> Vec<Entity> {
    app.world_mut()
        .query_filtered::<Entity, With<ObjectiveFenceRing>>()
        .iter(app.world())
        .collect()
}

fn pillars(app: &mut App) -> Vec<Vec3> {
    app.world_mut()
        .query_filtered::<&Transform, With<ObjectiveFencePillar>>()
        .iter(app.world())
        .map(|transform| transform.translation)
        .collect()
}

/// The server's two horizontal axes are render-space x and negated z, as for
/// every wire position.
fn assert_on_circle(pillars: &[Vec3], radius: f32) {
    assert_eq!(pillars.len(), PILLAR_COUNT);
    for at in pillars {
        let flat = Vec2::new(at.x - 10.0, at.z + 20.0);
        assert!((flat.length() - radius).abs() < 1e-3, "{at}");
    }
}

#[test]
fn a_fence_spawns_one_ring_of_pillars() {
    let mut app = app();
    app.update();
    assert!(fences(&mut app).is_empty());
    set(&mut app, Some(fence(8.0, false)));
    app.update();
    assert_eq!(fences(&mut app).len(), 1);
    assert_on_circle(&pillars(&mut app), 8.0);
}

#[test]
fn a_new_fence_replaces_the_ring() {
    let mut app = app();
    set(&mut app, Some(fence(8.0, false)));
    let first = fences(&mut app);
    set(&mut app, Some(fence(3.0, true)));
    let second = fences(&mut app);
    assert_eq!(second.len(), 1);
    assert_ne!(first, second);
    assert_on_circle(&pillars(&mut app), 3.0);
}

#[test]
fn clearing_the_fence_despawns_the_ring_and_its_pillars() {
    let mut app = app();
    set(&mut app, Some(fence(8.0, true)));
    set(&mut app, None);
    assert!(fences(&mut app).is_empty());
    assert!(pillars(&mut app).is_empty());
}

#[test]
fn the_pillars_stand_on_the_floor_once_it_loads() {
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    let flat = pillars(&mut app);
    assert!(flat
        .iter()
        .all(|at| (at.y - PILLAR_HEIGHT * 0.5).abs() < 1e-3));
    app.insert_resource(MzbCollisionGeometry::from_block(slab_block_at(
        Vec2::new(10.0, -20.0),
        2.0,
    )));
    app.update();
    let stood = pillars(&mut app);
    assert_eq!(stood.len(), PILLAR_COUNT);
    assert!(stood
        .iter()
        .all(|at| (at.y - 2.0 - PILLAR_HEIGHT * 0.5).abs() < 1e-3));
}
