//! The lights of an element in an attach frame, on the propeller of the airship docked in zone 232
//! (docs/attached-element-light-frame-static-read-implement-2d89-w271-20261230.json).

use super::*;
use crate::particle_sim::attach_light::turned;
use ffxi_dat::particle_gen::attach_mode;

/// Where the ship stands, in FFXI axes. The reference census gave this frame a quarter turn.
const BERTH: Vec3 = Vec3::new(20.0, -2.0, 44.0);
const FRAME_YAW: f32 = -std::f32::consts::FRAC_PI_2;
/// 9:25 on the Vana'diel clock.
const HOUR: f32 = 9.42;
/// Two normals of blade mesh `side` near the tip of the blade that points at the camera: the edge
/// the reference draws bright, and the underside of the other edge, which it draws dark.
const BRIGHT_EDGE: Vec3 = Vec3::new(0.439, 0.0, -0.898);
const DARK_EDGE: Vec3 = Vec3::new(0.324, 0.713, 0.622);
const AMBIENT: f32 = 0.25;
const SUN: f32 = 0.4;
const MOON: f32 = 0.1;
const MATERIAL: f32 = 0.5;

/// The camera of the arrival shot, fitted to the reference picture.
fn shot_camera() -> Quat {
    Quat::from_rotation_y(0.198) * Quat::from_rotation_x(0.137)
}

fn clock() -> CelestialClock {
    let sun = kuluu_render_gfx::sun_moon::sun_direction(HOUR);
    CelestialClock {
        element_light: ElementLight {
            ambient: Vec3::splat(AMBIENT),
            lights: [(sun, Vec3::splat(SUN)), (-sun, Vec3::splat(MOON))],
        },
        ..Default::default()
    }
}

fn blade() -> LiveGenerator {
    let mut g = celestial(ParticleGeneratorDef {
        lit: true,
        attach_mode: attach_mode::SOURCE_REFERENCE_MATRIX,
        ..Default::default()
    });
    // World-fixed, not a screen billboard.
    g.orientation = Some(Quat::IDENTITY);
    g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    g.origin = BERTH * WORLD_PARTICLE_VEL_BASIS;
    g.frame_rot = Quat::from_rotation_y(FRAME_YAW);
    g.cam_view = shot_camera();
    g.template = SpriteTemplate {
        positions: vec![Vec3::ZERO; 3],
        uvs: vec![[0.0, 0.0]; 3],
        indices: vec![0, 1, 2],
        colors: vec![Vec4::splat(MATERIAL); 3],
        normals: vec![BRIGHT_EDGE, DARK_EDGE, DARK_EDGE],
        parts: Vec::new(),
    };
    g
}

/// The lit red channel of the bright and the dark edge.
fn edges(g: &LiveGenerator) -> (f32, f32) {
    use bevy::mesh::VertexAttributeValues::Float32x4;
    let mut mesh = empty_mesh();
    rebuild_mesh(g, view(g.cam_view), &clock(), &mut mesh);
    let Some(Float32x4(colours)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
        panic!("rebuilt mesh has f32x4 colours");
    };
    (colours[0][0], colours[1][0])
}

#[test]
fn both_lights_reach_a_ships_blade_from_the_side_of_the_viewer() {
    let g = blade();
    let light = turned(&g, &g.particles[0], &clock().element_light)
        .expect("an element in an attach frame turns its lights");
    let expected = [
        Vec3::new(-0.9123, -0.0247, 0.4087),
        Vec3::new(-0.9065, -0.0583, 0.4182),
    ];
    for ((toward, _), expected) in light.lights.into_iter().zip(expected) {
        let seen = shot_camera().inverse() * toward;
        assert!(seen.distance(expected) < 2e-3, "{seen:?} vs {expected:?}");
    }
    assert_eq!(light.ambient, Vec3::splat(AMBIENT));
    assert_eq!(light.lights.map(|l| l.1.x), [SUN, MOON]);
}

#[test]
fn a_ships_blade_is_bright_on_the_edge_the_reference_lights() {
    let (bright, dark) = edges(&blade());
    let full = MATERIAL * (AMBIENT + 0.98 * (SUN + MOON));
    assert!((bright - full).abs() < 5e-3, "bright edge {bright}");
    assert!((dark - MATERIAL * AMBIENT).abs() < 1e-4, "dark edge {dark}");
}

#[test]
fn an_unattached_element_keeps_the_landscape_directions() {
    let mut g = blade();
    g.def.attach_mode = attach_mode::UNATTACHED;
    assert!(turned(&g, &g.particles[0], &clock().element_light).is_none());
    let (bright, _) = edges(&g);
    let moonlit = MATERIAL * (AMBIENT + 0.56 * MOON);
    assert!((bright - moonlit).abs() < 5e-3, "bright edge {bright}");
}

#[test]
fn an_exempt_door_piece_keeps_the_landscape_directions() {
    let mut g = blade();
    let turns = |g: &LiveGenerator| turned(g, &g.particles[0], &clock().element_light).is_some();
    g.def_directory = *b"rot0";
    g.auto_owner = Some((Entity::PLACEHOLDER, *b"0b11"));
    assert!(!turns(&g));
    g.auto_owner = Some((Entity::PLACEHOLDER, *b"cll1"));
    assert!(turns(&g));
}

/// An actor-local generator holds the same frame in its owner's transform.
#[test]
fn an_actor_local_frame_gives_the_same_lights() {
    let world = blade();
    let mut local = blade();
    local.actor_local = true;
    local.vel_basis = Vec3::ONE;
    local.origin = Vec3::ZERO;
    local.frame_rot = Quat::IDENTITY;
    local.entity_world = GlobalTransform::from(Transform {
        translation: world.origin,
        rotation: world.frame_rot * kuluu_render_core::coords::ffxi_to_bevy_basis(),
        ..default()
    });
    let lights = |g: &LiveGenerator| {
        turned(g, &g.particles[0], &clock().element_light)
            .expect("both generators have an attach frame")
            .lights
    };
    for (a, b) in lights(&world).into_iter().zip(lights(&local)) {
        assert!(a.0.distance(b.0) < 1e-4, "{:?} vs {:?}", a.0, b.0);
    }
}

#[test]
fn a_camera_turn_relights_an_attached_element() {
    let mut g = blade();
    let clock = clock();
    let before = mesh_key(&g, view(Quat::IDENTITY), &clock);
    g.cam_view = Quat::from_rotation_y(1.0) * g.cam_view;
    // The same mesh view on both sides, so only the lights can change the key.
    assert!(needs_rebuild(
        &before,
        &mesh_key(&g, view(Quat::IDENTITY), &clock)
    ));
}
