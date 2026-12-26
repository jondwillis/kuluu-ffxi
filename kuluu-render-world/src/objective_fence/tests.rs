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
    assert!(flat.iter().all(|at| at.y.abs() < 1e-3));
    app.insert_resource(MzbCollisionGeometry::from_block(slab_block_at(
        Vec2::new(10.0, -20.0),
        2.0,
    )));
    app.update();
    let stood = pillars(&mut app);
    assert_eq!(stood.len(), PILLAR_COUNT);
    assert!(stood.iter().all(|at| (at.y - 2.0).abs() < 1e-3));
}

/// The centre of `fence` on the render-space ground plane.
const CENTRE: Vec2 = Vec2::new(10.0, -20.0);

/// Puts the camera at `eye`, on the render-space ground plane, looking down
/// along `phi_deg`: the horizontal forward direction in game axes,
/// `atan2(look.z - eye.z, look.x - eye.x)`. Game z is render -z.
fn look(app: &mut App, eye: Vec2, phi_deg: f32) {
    let cameras: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<OperatorCamera>>()
        .iter(app.world())
        .collect();
    for camera in cameras {
        app.world_mut().despawn(camera);
    }
    let (sin, cos) = phi_deg.to_radians().sin_cos();
    app.world_mut().spawn((
        OperatorCamera,
        Transform::from_xyz(eye.x, 5.0, eye.y).looking_to(Vec3::new(cos, -0.3, -sin), Vec3::Y),
    ));
    app.update();
}

/// The game-axes pillar index, 15 degrees each from +x toward +z, of a
/// render-space position on the ring.
fn game_index(at: Vec3) -> usize {
    let offset = Vec2::new(at.x, at.z) - CENTRE;
    let degrees = (-offset.y).atan2(offset.x).to_degrees();
    (degrees / 15.0).round().rem_euclid(PLACE_COUNT as f32) as usize
}

/// The place of the first pillar, having checked that the pillars stand on
/// eight neighbouring places in the order of their index.
fn first_drawn(app: &mut App) -> usize {
    let mut stand: Vec<(usize, usize)> = app
        .world_mut()
        .query::<(&ObjectiveFencePillar, &Transform)>()
        .iter(app.world())
        .map(|(pillar, transform)| (pillar.0, game_index(transform.translation)))
        .collect();
    stand.sort_unstable();
    assert_eq!(stand.len(), 8, "{stand:?}");
    let first = stand[0].1;
    for (index, place) in stand {
        assert_eq!(place, (first + index) % PLACE_COUNT, "pillar {index}");
    }
    first
}

#[test]
fn place_index_counts_from_game_x_toward_game_z() {
    let fence = fence(3.0, true);
    for (index, at) in places(&fence, 0.0, None).into_iter().enumerate() {
        assert_eq!(game_index(at), index, "{at}");
    }
}

/// A turn moves the same eight pillars, so their running effects go with them.
#[test]
fn a_turning_camera_moves_the_pillars_and_spawns_none() {
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    let stood = |app: &mut App| -> Vec<Entity> {
        let mut stood: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<ObjectiveFencePillar>>()
            .iter(app.world())
            .collect();
        stood.sort_unstable();
        stood
    };
    look(&mut app, CENTRE, 1.0);
    let before = (stood(&mut app), first_drawn(&mut app));
    look(&mut app, CENTRE, 91.0);
    let after = (stood(&mut app), first_drawn(&mut app));
    assert_eq!(before.0, after.0);
    assert_ne!(before.1, after.1);
}

/// docs/fence-arc-yaw-sweep-reference-implement-084c-w421-20261225.json,
/// `rule`: eight pillars from a first index set by the camera forward.
#[test]
fn the_camera_forward_chooses_eight_neighbouring_pillars() {
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    for (phi, first) in [
        (-89.0, 16),
        (-91.0, 14),
        (89.0, 3),
        (91.0, 3),
        (-1.0, 21),
        (1.0, 22),
    ] {
        look(&mut app, CENTRE + Vec2::new(4.0, 0.0), phi);
        assert_eq!(first_drawn(&mut app), first, "phi {phi}");
    }
}

/// The same record, `step_table_centre_character`: a reference `look_rot`
/// between two steps and the first drawn pillar's angle there, where
/// `phi = -look_rot * 360 / 256`.
#[test]
fn the_first_pillar_follows_the_observed_step_table() {
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    for (look_rot, angle) in [
        (5.0, 315),
        (16.0, 300),
        (26.0, 285),
        (37.0, 270),
        (48.0, 255),
        (58.0, 240),
        (69.0, 210),
        (79.0, 195),
        (90.0, 180),
        (101.0, 165),
        (111.0, 150),
        (122.0, 135),
        (133.0, 120),
        (144.0, 105),
        (155.0, 90),
        (166.0, 75),
        (176.0, 60),
        (188.0, 45),
        (196.0, 45),
        (208.0, 30),
        (219.0, 15),
        (229.0, 0),
        (240.0, 345),
        (251.0, 330),
    ] {
        look(&mut app, CENTRE, -look_rot * 360.0 / 256.0);
        assert_eq!(first_drawn(&mut app), angle / 15, "look_rot {look_rot}");
    }
}

/// The same record, `rule.view_angle`: the forward direction alone, not the
/// direction from the eye to the centre.
#[test]
fn an_off_centre_eye_does_not_change_the_drawn_pillars() {
    let mut app = app();
    set(&mut app, Some(fence(6.0, true)));
    for eye in [
        Vec2::ZERO,
        Vec2::new(-1.0, 4.0),
        Vec2::new(7.0, 0.0),
        Vec2::new(0.0, -20.0),
    ] {
        look(&mut app, CENTRE + eye, -45.0 - 1.0);
        assert_eq!(first_drawn(&mut app), 18, "eye {eye}");
    }
}

/// At exactly +90 and -90 degrees the reference is unobserved. Both take the
/// `cos(phi) <= 0` branch, the plain reading of the record's `rule`.
#[test]
fn a_forward_along_game_z_takes_the_earlier_start() {
    assert_eq!(first_pillar_place(Vec2::new(0.0, 1.0)), 3);
    assert_eq!(first_pillar_place(Vec2::new(0.0, -1.0)), 15);
}

#[test]
fn a_faint_curtain_hangs_only_between_drawn_neighbours() {
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    look(&mut app, CENTRE + Vec2::new(0.0, 8.0), 91.0);
    let curtains = app
        .world_mut()
        .query_filtered::<&Visibility, (With<Mesh3d>, Without<ObjectiveFencePillar>)>()
        .iter(app.world())
        .filter(|visibility| **visibility != Visibility::Hidden)
        .count();
    assert_eq!(curtains, 7);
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

/// The texture of `M`'s material, as rows of texels from the top.
fn texture_rows<M: Component>(app: &mut App) -> Vec<Vec<[u8; 4]>> {
    let material = app
        .world_mut()
        .query_filtered::<&MeshMaterial3d<StandardMaterial>, With<M>>()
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
        .expect("the curtain is a texture");
    let image = app
        .world()
        .resource::<Assets<Image>>()
        .get(&texture)
        .unwrap();
    let width = image.width() as usize;
    image
        .data
        .as_ref()
        .unwrap()
        .chunks_exact(width * 4)
        .map(|row| row.as_chunks::<4>().0.to_vec())
        .collect()
}

/// The w439 check record, `curtain`: the reference frames show no curtain
/// edge.
#[test]
fn the_curtain_is_barely_visible_and_has_no_top_edge() {
    let mut app = app();
    set(&mut app, Some(fence(6.0, true)));
    let rows = texture_rows::<ObjectiveFenceCurtain>(&mut app);
    assert!(rows[0].iter().all(|texel| texel[3] == 0));
    assert!(rows.iter().flatten().all(|texel| texel[3] <= 16));
    assert!(rows.last().unwrap().iter().all(|texel| texel[3] > 0));
}

/// docs/fence-pillar-model-effects-static-20261225.md: each pillar runs the
/// `efon` routine of its colour's model.
#[test]
fn every_pillar_runs_its_model_start_routine() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let root = std::sync::Arc::new(root);
    for blue in [false, true] {
        let routine = pillar_routine(&root, blue).expect("the model ships efon");
        assert_eq!(routine.name, PILLAR_START_ROUTINE);
        // The meshes author vertex byte 0x80. The doubled scale reads it as 1.0,
        // and the wide core of a saturated pillar hides the pulse.
        let raw = 128.0 / ffxi_dat::d3m::RAW_VERTEX_COLOR_DIVISOR;
        let assets = routine.assets.as_ref().expect("the routine keeps its file");
        for mesh in [b"glg3", b"glg4"] {
            let mesh = &assets.d3ms[mesh];
            assert!(!mesh.vertices.is_empty());
            for vertex in &mesh.vertices {
                assert!(
                    vertex.color.iter().all(|c| (c - raw).abs() < 1e-6),
                    "{:?}",
                    vertex.color
                );
            }
        }
    }
    let mut app = app();
    app.insert_resource(SharedDatRoot(Some(root)));
    set(&mut app, Some(fence(3.0, true)));
    let running = app
        .world_mut()
        .query_filtered::<&ActiveSchedulers, With<ObjectiveFencePillar>>()
        .iter(app.world())
        .count();
    assert_eq!(running, PILLAR_COUNT);
}

/// docs/fence-arc-yaw-sweep-reference-implement-084c-w421-20261225.json,
/// `contradictions`: at a view angle of exactly 0 the reference shows the set
/// for an angle just below 0.
#[test]
fn a_forward_along_game_x_takes_the_set_below_the_step() {
    assert_eq!(first_pillar_place(Vec2::new(1.0, 0.0)), 21);
    assert_eq!(first_pillar_place(Vec2::new(1.0, -0.0)), 21);
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    look(&mut app, CENTRE, 0.0);
    assert_eq!(first_drawn(&mut app), 21);
}
