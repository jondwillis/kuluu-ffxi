//! Elements that keep the generator frame they were emitted in
//! (kuluu-next-dwfc.4.22: Cure's kr10 bubbles).

use super::*;

const CURE_FILE: u32 = 2801;
const BUBBLES: [u8; 4] = *b"kr10";
const AXIS_BAND: std::ops::RangeInclusive<f32> = 0.25..=0.65;

fn cure_bubbles() -> Option<ParticleGeneratorDef> {
    let root = ffxi_dat::archive::open_test_install()?;
    let bytes = std::fs::read(root.resolve(CURE_FILE).ok()?.path_under(&root)).ok()?;
    let assets = crate::scheduler_runtime::parse_action_bytes(&bytes).1;
    assets
        .particle_defs_by_dir
        .iter()
        .find(|((_, name), _)| *name == BUBBLES)
        .map(|(_, def)| *def)
}

fn framed(def: ParticleGeneratorDef) -> LiveGenerator {
    let mut g = live(def, 0.0);
    g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    g.setup_position = Vec3::from_array(g.def.base_position);
    g
}

fn heading(yaw: f32) -> Quat {
    Quat::from_rotation_y(yaw)
}

#[test]
fn real_dat_cure_bubbles_carry_the_birth_frame_flag() {
    let Some(def) = cure_bubbles() else {
        return;
    };
    assert!(def.birth_frame);
}

#[test]
fn a_captured_element_survives_a_turn_and_a_move_of_the_generator() {
    let def = ParticleGeneratorDef {
        birth_frame: true,
        init_velocity: [0.0, 0.0, 0.0],
        base_position: [1.0, 0.0, 0.0],
        ..Default::default()
    };
    let mut g = framed(def);
    g.origin = Vec3::new(10.0, 0.0, 0.0);
    g.frame_rot = heading(0.5);
    emit(&mut g, 30.0);
    let before = track_position(&g, &g.particles[0], 0.0);
    g.origin = Vec3::new(20.0, 0.0, 5.0);
    g.frame_rot = heading(-1.5);
    emit(&mut g, 30.0);
    let (old, new) = (&g.particles[0], &g.particles[1]);
    assert!(track_position(&g, old, 0.0).distance(before) < 1e-5);
    let moved = track_position(&g, new, 0.0);
    assert!(moved.distance(before) > 5.0);
    assert!(moved.distance(Vec3::new(20.0, 0.0, 5.0) + heading(-1.5) * Vec3::X) < 1e-4);
}

// Every sun glow and moon halo in the zone weather sets carries the birth-frame flag
// (Selbina, Attohwa Chasm, Bibiki Bay). The sky moves on, so the element follows the live
// celestial origin and keeps only its birth rotation (kuluu-next-fk50.146).
#[test]
fn a_celestial_element_follows_the_live_origin_with_its_birth_rotation() {
    let def = ParticleGeneratorDef {
        birth_frame: true,
        attach_type: ffxi_dat::particle_gen::AttachType::Sun,
        init_velocity: [0.0, 0.0, 0.0],
        base_position: [1.0, 0.0, 0.0],
        ..Default::default()
    };
    let mut g = framed(def);
    g.origin = Vec3::new(0.0, 1000.0, 0.0);
    g.frame_rot = heading(0.5);
    emit(&mut g, 30.0);
    g.origin = Vec3::new(200.0, 980.0, 0.0);
    g.frame_rot = heading(-1.5);
    let at = track_position(&g, &g.particles[0], 0.0);
    assert!(
        at.distance(g.origin + heading(0.5) * Vec3::X) < 1e-3,
        "{at}"
    );
}

#[test]
fn the_header_flag_lets_the_kept_frame_follow_by_the_follow_word() {
    let moved = AttachFrame {
        translation: Vec3::new(20.0, 0.0, 5.0),
        ..AttachFrame::at(Vec3::ZERO)
    };
    let origin = |elements_follow: bool, follow_position: bool, blend: f32| {
        let mut g = framed(ParticleGeneratorDef {
            birth_frame: true,
            elements_follow,
            ..Default::default()
        });
        emit(&mut g, 30.0);
        let follow = ffxi_dat::particle_gen::AssociationFollow {
            follow_position,
            follow_facing: false,
            factor: ffxi_dat::particle_gen::ASSOCIATION_FOLLOW_RATE_SNAP,
        };
        element_follow::apply(&mut g, follow, &moved, blend);
        g.particles[0].birth.unwrap().origin
    };
    assert_eq!(origin(false, true, 1.0), Vec3::ZERO);
    assert_eq!(origin(true, false, 1.0), Vec3::ZERO);
    assert_eq!(origin(true, true, 1.0), moved.translation);
    assert_eq!(origin(true, true, 0.5), moved.translation * 0.5);
}

#[test]
fn an_element_without_the_flag_follows_the_live_frame() {
    let def = ParticleGeneratorDef {
        base_position: [1.0, 0.0, 0.0],
        ..Default::default()
    };
    let mut g = framed(def);
    g.frame_rot = heading(0.5);
    emit(&mut g, 30.0);
    g.frame_rot = heading(-1.5);
    let at = track_position(&g, &g.particles[0], 0.0);
    assert!(at.distance(heading(-1.5) * Vec3::X) < 1e-4);
}

#[test]
fn real_dat_cure_bubbles_ring_the_body_axis_in_five_directions() {
    let Some(def) = cure_bubbles() else {
        return;
    };
    let mut azimuths = Vec::new();
    for yaw in [0.0, -1.78] {
        let mut g = framed(def);
        g.origin = Vec3::new(3.0, 0.0, -2.0);
        g.frame_rot = heading(yaw);
        for _ in 0..10 {
            emit(&mut g, def.max_life_frames);
        }
        let mut centroid = Vec3::ZERO;
        for p in &g.particles {
            let offset = track_position(&g, p, 0.0) - g.origin;
            let radius = offset.xz().length();
            assert!(AXIS_BAND.contains(&radius), "radius {radius}");
            centroid += offset / g.particles.len() as f32;
            let local = g.frame_rot.inverse() * offset;
            azimuths.push((local.z.atan2(local.x).to_degrees() * 0.5).round() as i32);
        }
        assert!(centroid.xz().length() < 0.1, "centroid {centroid:?}");
    }
    azimuths.sort_unstable();
    azimuths.dedup();
    assert!(azimuths.len() <= 6, "azimuth spread {azimuths:?}");
}

#[test]
fn moving_a_generator_by_its_mesh_leaves_born_elements_where_they_were() {
    let shift = Vec3::new(3.0, 0.0, -2.0);
    for birth_frame in [true, false] {
        let mut g = framed(ParticleGeneratorDef {
            birth_frame,
            ..Default::default()
        });
        let mesh = g.entity;
        g.origin = Vec3::new(10.0, 0.0, 0.0);
        emit(&mut g, 90.0);
        let born = track_position(&g, &g.particles[0], 0.0);
        let mut sim = ParticleSimulator::default();
        sim.generators.push(g);
        sim.set_origin_drawn_by(mesh, Vec3::new(10.0, 0.0, 0.0) + shift);
        let g = &sim.generators[0];
        assert_eq!(g.origin, Vec3::new(10.0, 0.0, 0.0) + shift);
        let now = track_position(g, &g.particles[0], 0.0);
        let want = if birth_frame { born } else { born + shift };
        assert!(
            now.distance(want) < 1e-4,
            "birth_frame {birth_frame}: {now}"
        );
    }
}

#[test]
fn dampening_a_generator_by_its_mesh_ends_it_and_its_elements() {
    let mut g = framed(ParticleGeneratorDef::default());
    let mesh = g.entity;
    emit(&mut g, 90.0);
    let mut sim = ParticleSimulator::default();
    sim.generators.push(g);
    sim.dampen_generator_drawn_by(mesh);
    assert!(sim.generators[0].stopped);
    assert!(sim.generators[0].particles.is_empty());
}
