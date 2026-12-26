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
    (degrees / 15.0).round().rem_euclid(PILLAR_COUNT as f32) as usize
}

/// The first index of the drawn run, having checked that the drawn pillars
/// are exactly eight neighbours.
fn first_drawn(app: &mut App) -> usize {
    let drawn: Vec<usize> = app
        .world_mut()
        .query_filtered::<(&Transform, &Visibility), With<ObjectiveFencePillar>>()
        .iter(app.world())
        .filter(|(_, visibility)| **visibility != Visibility::Hidden)
        .map(|(transform, _)| game_index(transform.translation))
        .collect();
    assert_eq!(drawn.len(), 8, "{drawn:?}");
    let firsts: Vec<usize> = drawn
        .iter()
        .copied()
        .filter(|index| !drawn.contains(&((index + PILLAR_COUNT - 1) % PILLAR_COUNT)))
        .collect();
    assert_eq!(firsts.len(), 1, "{drawn:?}");
    firsts[0]
}

#[test]
fn pillar_index_counts_from_game_x_toward_game_z() {
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    let placed: Vec<(usize, Vec3)> = app
        .world_mut()
        .query::<(&ObjectiveFencePillar, &Transform)>()
        .iter(app.world())
        .map(|(pillar, transform)| (pillar.0, transform.translation))
        .collect();
    assert_eq!(placed.len(), PILLAR_COUNT);
    for (index, at) in placed {
        assert_eq!(game_index(at), index, "{at}");
    }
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
    assert_eq!(first_drawn_pillar(Vec2::new(0.0, 1.0)), 3);
    assert_eq!(first_drawn_pillar(Vec2::new(0.0, -1.0)), 15);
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
        .expect("the profile is a texture");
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

/// One channel of `texel` blended over `ground`, in linear light as the
/// renderer blends it, back in sRGB.
fn over_ground(texel: [u8; 4], channel: usize, ground: u8) -> f32 {
    let linear = |value: u8| Color::srgb_u8(value, value, value).to_linear().red;
    let alpha = texel[3] as f32 / 255.0;
    let blended = linear(texel[channel]) * alpha + linear(ground) * (1.0 - alpha);
    Color::linear_rgb(blended, blended, blended).to_srgba().red * 255.0
}

fn over_dark_ground(texel: [u8; 4], channel: usize) -> f32 {
    over_ground(texel, channel, 30)
}

/// The width in yalms of the columns of `row` that `inside` accepts.
fn width_yalms(row: &[[u8; 4]], inside: impl Fn([u8; 4]) -> bool) -> f32 {
    row.iter().filter(|texel| inside(**texel)).count() as f32 / row.len() as f32 * PILLAR_WIDTH
}

/// docs/fence-halo-width-reference-implement-084c-w493-20261225.json: over four cases the
/// reference half-brightness width is 0.17 to 0.20 yalm and its core 1 to 2.5 px at 60 to
/// 93 px per yalm. docs/fence-halo-width-kuluu-reading-implement-084c-w502-20261225.json:
/// the earlier 0.7 yalm pillar read 0.82 of that width and 0.80 of the 20% glow.
#[test]
fn a_pillar_is_a_hairline_core_in_a_narrow_bright_band_and_a_wide_glow() {
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    let rows = texture_rows::<ObjectiveFencePillar>(&mut app);
    let foot = rows.last().unwrap();
    let core = width_yalms(foot, |texel| over_dark_ground(texel, 1) >= 190.0);
    let half = width_yalms(foot, |texel| over_dark_ground(texel, 2) >= 160.0);
    let glow = width_yalms(foot, |texel| texel[3] > 25);
    assert!((0.005..=0.03).contains(&core), "core {core}");
    assert!((0.14..=0.19).contains(&half), "half brightness {half}");
    assert!((0.64..=0.78).contains(&glow), "glow {glow}");
    assert_eq!(foot[0][3], 0);
    assert_eq!(foot[foot.len() - 1][3], 0);
    assert_eq!(foot[foot.len() / 2], [203, 255, 255, 255]);
}

/// The same record, `glow_colour_r10_rgb_6px_from_centre`: on bright ground the
/// reference halo there reads (67, 65, 155), darker than the ground in red and
/// green. At radius 10 that point is about a sixth of the way to the glow's edge.
#[test]
fn the_halo_darkens_bright_ground() {
    let mut app = app();
    set(&mut app, Some(fence(10.0, true)));
    let rows = texture_rows::<ObjectiveFencePillar>(&mut app);
    let foot = rows.last().unwrap();
    let ground = [116, 112, 121];
    let halo = foot[foot.len() / 2 + foot.len() / 12];
    let [r, g, b] = std::array::from_fn(|channel| over_ground(halo, channel, ground[channel]));
    assert!(r < 90.0 && g < 90.0 && b > 135.0, "{r} {g} {b}");
}

/// Scene fog lifted the pillars' dark halo toward the fog colour, where the
/// reference's stays dark at radius 10.
#[test]
fn scene_fog_leaves_the_fence_alone() {
    let mut app = app();
    set(&mut app, Some(fence(10.0, true)));
    let handles: Vec<Handle<StandardMaterial>> = app
        .world_mut()
        .query::<&MeshMaterial3d<StandardMaterial>>()
        .iter(app.world())
        .map(|material| material.0.clone())
        .collect();
    assert!(!handles.is_empty());
    let materials = app.world().resource::<Assets<StandardMaterial>>();
    for handle in handles {
        assert!(!materials.get(&handle).unwrap().fog_enabled);
    }
}

/// The w439 check record, `verdict`: the reference pillar tips taper, as in
/// artifacts/implement-084c-w412/14-fence-bright-r10-yaw0.png.
#[test]
fn a_pillar_tip_narrows_and_fades_out() {
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    let rows = texture_rows::<ObjectiveFencePillar>(&mut app);
    assert!(rows.len() > 16, "{}", rows.len());
    assert!(rows[0].iter().all(|texel| texel[3] == 0));
    let middle = rows[0].len() / 2;
    let tip = &rows[rows.len() / 16];
    let foot = rows.last().unwrap();
    assert!((1..255).contains(&tip[middle][3]), "{:?}", tip[middle]);
    let lit = |row: &[[u8; 4]]| width_yalms(row, |texel| texel[3] > 25);
    assert!(lit(tip) < lit(foot));
    assert_eq!(rows[rows.len() / 2], *foot);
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

/// docs/fence-arc-yaw-sweep-reference-implement-084c-w421-20261225.json,
/// `contradictions`: at a view angle of exactly 0 the reference shows the set
/// for an angle just below 0.
#[test]
fn a_forward_along_game_x_takes_the_set_below_the_step() {
    assert_eq!(first_drawn_pillar(Vec2::new(1.0, 0.0)), 21);
    assert_eq!(first_drawn_pillar(Vec2::new(1.0, -0.0)), 21);
    let mut app = app();
    set(&mut app, Some(fence(3.0, true)));
    look(&mut app, CENTRE, 0.0);
    assert_eq!(first_drawn(&mut app), 21);
}
