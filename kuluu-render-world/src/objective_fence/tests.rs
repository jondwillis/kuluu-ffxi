use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::OperatorCamera;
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
        .init_resource::<Assets<Image>>()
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

/// The centre of `fence` on the render-space ground plane.
const CENTRE: Vec2 = Vec2::new(10.0, -20.0);

fn look_from(app: &mut App, eye: Vec2) {
    let cameras: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<OperatorCamera>>()
        .iter(app.world())
        .collect();
    for camera in cameras {
        app.world_mut().despawn(camera);
    }
    app.world_mut().spawn((
        OperatorCamera,
        Transform::from_xyz(eye.x, 5.0, eye.y)
            .looking_at(Vec3::new(CENTRE.x, 1.0, CENTRE.y), Vec3::Y),
    ));
    app.update();
}

/// Each drawn pillar's offset from the centre.
fn drawn(app: &mut App) -> Vec<Vec2> {
    app.world_mut()
        .query_filtered::<(&Transform, &Visibility), With<ObjectiveFencePillar>>()
        .iter(app.world())
        .filter(|(_, visibility)| **visibility != Visibility::Hidden)
        .map(|(transform, _)| Vec2::new(transform.translation.x, transform.translation.z) - CENTRE)
        .collect()
}

/// Degrees from the far direction, positive toward screen left.
fn bearing(eye: Vec2, offset: Vec2) -> f32 {
    let far = CENTRE - eye;
    offset
        .dot(Vec2::new(far.y, -far.x))
        .atan2(offset.dot(far))
        .to_degrees()
}

#[test]
fn the_near_half_of_the_ring_draws_no_pillar() {
    let mut app = app();
    set(&mut app, Some(fence(6.0, true)));
    for distance in [1.0, 4.0, 6.0, 20.0] {
        for step in 0..32 {
            let turn = step as f32 / 32.0 * std::f32::consts::TAU;
            let eye = CENTRE + Vec2::from_angle(turn) * distance;
            look_from(&mut app, eye);
            let drawn = drawn(&mut app);
            assert!(!drawn.is_empty());
            for offset in drawn {
                assert!(offset.dot(CENTRE - eye) > 0.0, "{eye} {offset}");
            }
        }
    }
}

#[test]
fn the_far_arc_ends_within_the_observed_angles() {
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    // One degree off the pillar grid, as the reference views were.
    for degrees in [1.0_f32, 91.0, 181.0, 271.0] {
        let eye = CENTRE - Vec2::from_angle(degrees.to_radians()) * 4.0;
        look_from(&mut app, eye);
        let bearings: Vec<f32> = drawn(&mut app)
            .into_iter()
            .map(|offset| bearing(eye, offset))
            .collect();
        let left = bearings.iter().copied().fold(f32::MIN, f32::max);
        let right = -bearings.iter().copied().fold(f32::MAX, f32::min);
        assert!((60.0..=80.0).contains(&left), "{degrees}: left {left}");
        assert!((40.0..=60.0).contains(&right), "{degrees}: right {right}");
        assert_eq!(bearings.len(), 9, "{degrees}");
    }
}

#[test]
fn a_faint_curtain_hangs_only_between_drawn_neighbours() {
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    look_from(&mut app, CENTRE + Vec2::new(0.0, 8.0));
    let curtains = app
        .world_mut()
        .query_filtered::<&Visibility, (With<Mesh3d>, Without<ObjectiveFencePillar>)>()
        .iter(app.world())
        .filter(|visibility| **visibility != Visibility::Hidden)
        .count();
    assert_eq!(curtains, drawn(&mut app).len() - 1);
}

#[test]
fn the_fence_blends_over_the_scene_and_never_adds_light() {
    let mut app = app();
    for blue in [false, true] {
        set(&mut app, Some(fence(3.0, blue)));
        let handles: Vec<Handle<StandardMaterial>> = app
            .world_mut()
            .query::<&MeshMaterial3d<StandardMaterial>>()
            .iter(app.world())
            .map(|material| material.0.clone())
            .collect();
        assert!(!handles.is_empty());
        let materials = app.world().resource::<Assets<StandardMaterial>>();
        for handle in handles {
            assert_eq!(materials.get(&handle).unwrap().alpha_mode, AlphaMode::Blend);
        }
    }
}

#[test]
fn a_pillar_is_a_thin_core_in_a_soft_glow_six_to_seven_times_as_wide() {
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    let material = app
        .world_mut()
        .query_filtered::<&MeshMaterial3d<StandardMaterial>, With<ObjectiveFencePillar>>()
        .iter(app.world())
        .next()
        .unwrap()
        .0
        .clone();
    let materials = app.world().resource::<Assets<StandardMaterial>>();
    let texture = materials
        .get(&material)
        .unwrap()
        .base_color_texture
        .clone()
        .expect("the pillar profile is a texture");
    let images = app.world().resource::<Assets<Image>>();
    let data = images.get(&texture).unwrap().data.clone().unwrap();
    let texels: Vec<&[u8]> = data.chunks_exact(4).collect();
    let core = texels.iter().filter(|texel| texel[1] > 200).count() as f32;
    let glow = texels.iter().filter(|texel| texel[3] > 25).count() as f32;
    assert!((5.5..=7.5).contains(&(glow / core)), "{glow} over {core}");
    assert_eq!(texels[0][3], 0);
    assert_eq!(texels[texels.len() - 1][3], 0);
    assert_eq!(texels[texels.len() / 2], [176, 236, 255, 255]);
}
