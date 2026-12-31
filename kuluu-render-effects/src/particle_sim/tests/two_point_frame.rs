use super::*;
use ffxi_dat::particle_gen::attach_mode as mode;
use ffxi_dat::particle_gen::AttachOffsets;

/// Up is negative y in DAT axes, and one yalm forward shows the facing of the actor.
const OFFSETS: AttachOffsets = AttachOffsets {
    source: [1.0, -0.5, 0.0],
    target: [0.0, -2.0, 0.5],
};

fn beam(attach_mode: u8) -> ParticleGeneratorDef {
    let mut d = synthetic_attached_def();
    d.attach_mode = attach_mode;
    d.attach_type = ffxi_dat::particle_gen::AttachType::from_flag(u16::from(attach_mode & 0xF))
        .unwrap_or_default();
    d.attach_eid = SYNTHETIC_CHEST_REFERENCE as u8;
    d.attach_target_reference = SYNTHETIC_CHEST_REFERENCE as u8;
    d.attach_offsets = OFFSETS;
    d
}

/// The chest of an actor moved by `offset` in that actor's own frame.
fn end_point(feet: Vec3, facing: f32, offset: [f32; 3]) -> Vec3 {
    let turn = Quat::from_rotation_y(facing);
    let offset = Vec3::from_array(offset) * WORLD_PARTICLE_VEL_BASIS;
    placed(feet, turn, SYNTHETIC_CHEST_OFFSET) + turn * offset
}

#[test]
fn the_vectors_move_the_end_of_their_own_actor_in_both_directions() {
    let skeleton = synthetic_skeleton();
    let source = end_point(CASTER_WORLD, CASTER_FACING, OFFSETS.source);
    let target = end_point(TARGET_WORLD, TARGET_FACING, OFFSETS.target);
    for (attach_mode, start, end, stretched) in [
        (mode::SOURCE_TO_TARGET, source, target, true),
        (mode::TARGET_TO_SOURCE, target, source, true),
        (mode::SOURCE_TO_TARGET_UNSCALED, source, target, false),
        (mode::TARGET_TO_SOURCE_UNSCALED, target, source, false),
    ] {
        let mut scene = two_posed_actors(&skeleton);
        fire_synthetic_stage(
            &mut scene.app,
            beam(attach_mode),
            scene.caster,
            scene.target,
        );
        let (origin, rotation, position_fit, _) = spawned_frame(&scene.app);
        assert!(
            origin.distance(start) < FRAME_TOLERANCE,
            "mode {attach_mode}: {origin} against {start}"
        );
        assert!(
            (rotation * Vec3::X).distance((end - start).normalize()) < FRAME_TOLERANCE,
            "mode {attach_mode}"
        );
        let length = if stretched { start.distance(end) } else { 1.0 };
        assert!(
            (position_fit.x - length).abs() < FRAME_TOLERANCE,
            "mode {attach_mode}: {position_fit}"
        );
    }
}

#[test]
fn a_one_point_mode_ignores_the_vectors() {
    let skeleton = synthetic_skeleton();
    let frame = |offsets| {
        let mut d = beam(mode::TARGET);
        d.attach_offsets = offsets;
        let mut scene = two_posed_actors(&skeleton);
        fire_synthetic_stage(&mut scene.app, d, scene.caster, scene.target);
        spawned_frame(&scene.app).0
    };
    assert_eq!(frame(OFFSETS), frame(AttachOffsets::default()));
}
