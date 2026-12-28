//! Section-2 opcode 0x42 births on the zone surface.

use super::*;
use kuluu_render_gfx::dat_mzb::ground_tests::probe_floor;

const TOLERANCE: f32 = 1e-4;
/// The effect file of the mob skill Final Exam.
const FINAL_EXAM_FILE: u32 = 87290;

/// A generator whose frame stands `height` above the floor at 0, with no authored offset.
fn raised(height: f32) -> LiveGenerator {
    let mut d = def(60.0, 1.0, 0);
    d.init_velocity = [0.0; 3];
    d.ground_snap = true;
    let mut g = live(d, f32::MAX);
    g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    g.origin = Vec3::Y * height;
    g.take_ground(Some(&probe_floor(true)));
    g
}

fn born(g: &mut LiveGenerator) -> Vec3 {
    emit(g, 60.0);
    particle_world(g, g.particles.last().unwrap())
}

#[test]
fn an_element_of_a_raised_frame_is_born_on_the_floor_under_it() {
    assert!(born(&mut raised(1.2457)).distance(Vec3::ZERO) < TOLERANCE);
    assert!(born(&mut raised(-0.5)).distance(Vec3::ZERO) < TOLERANCE);
}

#[test]
fn a_floor_out_of_the_trace_leaves_the_element_at_its_frame() {
    for height in [6.5, -1.5] {
        assert_eq!(born(&mut raised(height)), Vec3::Y * height);
    }
}

#[test]
fn an_unmarked_generator_keeps_its_height() {
    let mut g = raised(1.2457);
    g.def.ground_snap = false;
    g.take_ground(Some(&probe_floor(true)));
    assert_eq!(born(&mut g), Vec3::Y * 1.2457);
}

#[test]
fn the_offset_is_turned_into_a_tilted_frame() {
    let mut g = raised(2.0);
    g.frame_rot = Quat::from_rotation_z(0.7);
    assert!(born(&mut g).distance(Vec3::ZERO) < TOLERANCE);
}

#[test]
fn the_position_fit_scales_the_settled_offset() {
    let mut g = raised(2.0);
    g.position_fit = Vec3::splat(0.5);
    assert!((born(&mut g).y - 1.0).abs() < TOLERANCE);
}

#[test]
fn a_linked_element_settles_under_its_parents_birth_position() {
    let mut g = raised(3.0);
    g.def.parent_position_copy = true;
    let mut parent = raised(3.0);
    emit(&mut parent, 60.0);
    parent.particles[0].pos = Vec3::new(1.0, -1.0, 0.0);
    let birth = AnchorState::at_birth(&parent, &parent.particles[0]);
    let births = crate::particle_sim::child_links::emit_at_births(&mut g, &[birth]);
    assert_eq!(births.len(), 1);
    let at = particle_world(&g, &g.particles[0]);
    assert!(at.distance(Vec3::X) < TOLERANCE, "born at {at}");
}

#[test]
fn real_dat_final_exam_marks_its_base_flash_only() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let Some(bytes) = root
        .resolve(FINAL_EXAM_FILE)
        .ok()
        .and_then(|loc| std::fs::read(loc.path_under(&root)).ok())
    else {
        return;
    };
    let defs = crate::scheduler_runtime::parse_action_bytes(&bytes)
        .1
        .particle_defs;
    for name in [b"htz1", b"ppz1", b"ppz2"] {
        assert!(defs[name].ground_snap);
    }
    for name in [b"itp1", b"snc1", b"pp02", b"ghr9", b"aur1"] {
        assert!(!defs[name].ground_snap);
    }
}
