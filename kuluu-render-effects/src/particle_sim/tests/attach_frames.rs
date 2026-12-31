use super::*;
use ffxi_dat::particle_gen::attach_mode as mode;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::{Target, TrackedEntities};
use std::f32::consts::FRAC_PI_2;

const CHEST: u8 = SYNTHETIC_CHEST_REFERENCE as u8;
const OWN_ID: u32 = 1;
const LOOKED_AT_ID: u32 = 2;

fn at_the_chest(attach_mode: u8) -> ParticleGeneratorDef {
    let mut d = synthetic_attached_def();
    d.attach_mode = attach_mode;
    d.attach_type = ffxi_dat::particle_gen::AttachType::from_flag(u16::from(attach_mode & 0xF))
        .unwrap_or_default();
    d.attach_eid = CHEST;
    d.attach_target_reference = CHEST;
    d
}

/// The place and the turn of the frame of `def` with the chest reference tilted by `tilt` about X.
fn frame(def: ParticleGeneratorDef, tilt: f32) -> (Vec3, Quat, Vec3) {
    let mut skeleton = synthetic_skeleton();
    skeleton.references[SYNTHETIC_CHEST_REFERENCE].rotation = [tilt, 0.0, 0.0];
    let mut scene = two_posed_actors(&skeleton);
    fire_synthetic_stage(&mut scene.app, def, scene.caster, scene.target);
    let (origin, rotation, position_fit, _) = spawned_frame(&scene.app);
    (origin, rotation, position_fit)
}

fn chest(world: Vec3, facing: f32) -> Vec3 {
    placed(world, Quat::from_rotation_y(facing), SYNTHETIC_CHEST_OFFSET)
}

#[test]
fn a_bearing_mode_turns_x_to_the_z_axis_of_the_reference_without_its_tilt() {
    for (attach_mode, world, facing) in [
        (mode::SOURCE_REFERENCE_BEARING, CASTER_WORLD, CASTER_FACING),
        (mode::TARGET_REFERENCE_BEARING, TARGET_WORLD, TARGET_FACING),
    ] {
        for tilt in [0.0, 0.4] {
            let (origin, rotation, fit) = frame(at_the_chest(attach_mode), tilt);
            let turn = Quat::from_rotation_y(facing + FRAC_PI_2);
            assert!(
                origin.distance(chest(world, facing)) < FRAME_TOLERANCE,
                "mode {attach_mode} tilt {tilt}: {origin}"
            );
            assert!(
                same_rotation(rotation, turn),
                "mode {attach_mode} tilt {tilt}: {rotation} against {turn}"
            );
            assert_eq!(fit, Vec3::ONE);
        }
    }
}

#[test]
fn mode_16_stretches_between_two_points_of_the_caster() {
    let mut d = at_the_chest(mode::SOURCE_TO_SOURCE);
    d.attach_target_reference = SYNTHETIC_LEFT_HAND_ALIAS;
    let (origin, rotation, fit) = frame(d, 0.0);
    let start = chest(CASTER_WORLD, CASTER_FACING);
    let hand = placed(
        CASTER_WORLD,
        Quat::from_rotation_y(CASTER_FACING),
        SYNTHETIC_LEFT_HAND_OFFSET,
    );
    assert!(origin.distance(start) < FRAME_TOLERANCE, "{origin}");
    let end = origin + rotation * (Vec3::X * fit.x);
    assert!(end.distance(hand) < FRAME_TOLERANCE, "{end} against {hand}");
}

#[test]
fn mode_19_stands_unturned_under_the_nameplate_of_the_target() {
    const DROP: f32 = 0.18;
    let (origin, rotation, _) = frame(at_the_chest(mode::TARGET_NAMEPLATE), 0.0);
    let nameplate = placed(TARGET_WORLD, Quat::IDENTITY, SYNTHETIC_NAMEPLATE_OFFSET);
    assert!(
        origin.distance(nameplate - Vec3::Y * DROP) < FRAME_TOLERANCE,
        "{origin} against {nameplate}"
    );
    assert_eq!(rotation, Quat::IDENTITY);
}

/// The X axis of a mode 26 frame on the caster, whose routine has no other target.
fn look_direction(caster_looks: impl FnOnce(&mut App)) -> Vec3 {
    let skeleton = synthetic_skeleton();
    let mut scene = two_posed_actors(&skeleton);
    let app = &mut scene.app;
    app.init_resource::<SceneState>()
        .init_resource::<Target>()
        .init_resource::<TrackedEntities>();
    for (id, entity) in [(OWN_ID, scene.caster), (LOOKED_AT_ID, scene.target)] {
        app.world_mut().entity_mut(entity).insert(WorldEntity {
            id,
            act_index: id as u16,
            kind: kuluu_snapshot::EntityKind::Pc,
        });
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(id, entity);
    }
    caster_looks(app);
    fire_synthetic_stage(
        app,
        at_the_chest(mode::SOURCE_TO_LOOK_TARGET_UNSCALED),
        scene.caster,
        scene.caster,
    );
    let (origin, rotation, fit, _) = spawned_frame(app);
    let start = chest(CASTER_WORLD, CASTER_FACING);
    assert!(origin.distance(start) < FRAME_TOLERANCE, "{origin}");
    assert_eq!(fit, Vec3::ONE);
    rotation * Vec3::X
}

fn entity(id: u32, face_target: u16) -> kuluu_snapshot::Entity {
    kuluu_snapshot::Entity {
        id,
        pos: Default::default(),
        heading: 0,
        act_index: id as u16,
        kind: kuluu_snapshot::EntityKind::Npc,
        name: None,
        hp_pct: None,
        bt_target_id: 0,
        name_vis: None,
        face_target,
        position_update: None,
        claim_id: 0,
        speed: 0,
        speed_base: 0,
        look: None,
        animation: 0,
        animationsub: 0,
        mount: None,
        status: 0,
        char_flags: Default::default(),
        monstrosity: false,
        monster_name: None,
        costume: None,
    }
}

#[test]
fn mode_26_points_at_the_actor_that_the_caster_looks_at() {
    let toward =
        (chest(TARGET_WORLD, TARGET_FACING) - chest(CASTER_WORLD, CASTER_FACING)).normalize();
    let own = look_direction(|app| {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(OWN_ID);
        app.world_mut().resource_mut::<Target>().id = Some(LOOKED_AT_ID);
    });
    assert!(own.distance(toward) < FRAME_TOLERANCE, "{own}");
    let other = look_direction(|app| {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .extend([entity(OWN_ID, LOOKED_AT_ID as u16), entity(LOOKED_AT_ID, 0)]);
    });
    assert!(other.distance(toward) < FRAME_TOLERANCE, "{other}");
    assert_eq!(look_direction(|_| ()), Vec3::X);
}
