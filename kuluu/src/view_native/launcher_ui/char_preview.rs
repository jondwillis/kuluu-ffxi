use bevy::prelude::*;
use bevy::tasks::futures_lite::future;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use kuluu_render::character_shadow::RosterShadow;
use kuluu_render::dat_vos2::spawn_equipped;
use kuluu_render::ffxi_actor_render::{
    inputs_for_pose, load_pc, spawn_loaded_actor, FfxiRenderActor, LoadedActor, PoseState,
};
use kuluu_render::look_resolver::{resolve_equipment_slot, resolve_face};
use kuluu_render::skinned_ffxi_material::{
    FfxiSkinRegistry, FfxiSkinnedMaterial, FfxiSkinnedMaterialCache,
};
use kuluu_session::lobby_client::CharSlot;

use super::CharListData;
use crate::view_native::collision_bvh::ZoneCollisionBvh;
use crate::view_native::launcher_backdrop::roster::{slot_pose, RosterActor};

#[derive(Component)]
pub(super) struct CharPreviewRoot;

#[derive(Component)]
pub(super) struct PendingActor {
    slot: usize,
    task: Task<Result<LoadedActor, String>>,
}

pub(super) fn spawn_preview(
    mut commands: Commands,
    chars: Res<CharListData>,
    install: Res<crate::view_native::DatRootRes>,
) {
    let Some(install) = install.0.as_ref() else {
        return;
    };
    let root = commands
        .spawn((CharPreviewRoot, Transform::default(), Visibility::default()))
        .id();
    for character in &chars.0 {
        let slot = character.roster_index;
        if character.race == 0 || slot >= 16 {
            continue;
        }
        let install = install.clone();
        let race = character.race;
        let equipment = pc_equipment_file_ids(character);
        let body = resolve_equipment_slot(character.body, race);
        let task = AsyncComputeTaskPool::get()
            .spawn(async move { load_pc(&install, race, false, &equipment, body, None, None) });
        commands.spawn((PendingActor { slot, task }, ChildOf(root)));
    }
}

pub(super) fn despawn_preview(mut commands: Commands, roots: Query<Entity, With<CharPreviewRoot>>) {
    for root in &roots {
        commands.entity(root).despawn();
    }
}

pub(super) fn poll_pending_preview(
    mut commands: Commands,
    mut pending: Query<(Entity, &ChildOf, &mut PendingActor)>,
    settings: kuluu_render::GraphicsLevers,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FfxiSkinnedMaterial>>,
    mut material_cache: ResMut<FfxiSkinnedMaterialCache>,
    mut registry: ResMut<FfxiSkinRegistry>,
    mut images: ResMut<Assets<Image>>,
    collision: Res<ZoneCollisionBvh>,
) {
    for (entity, root, mut pending) in &mut pending {
        let Some((position, facing)) = slot_pose(pending.slot, &collision) else {
            continue;
        };
        let Some(result) = future::block_on(future::poll_once(&mut pending.task)) else {
            continue;
        };
        commands.entity(entity).despawn();
        match result {
            Ok(loaded) => {
                let actor = spawn_loaded_actor(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut material_cache,
                    &mut registry,
                    &mut images,
                    &loaded,
                    position,
                    facing,
                    1.0,
                    settings.texture_quality(),
                );
                commands.entity(actor).insert((
                    RosterActor(pending.slot),
                    RosterShadow::for_slot(pending.slot),
                    ChildOf(root.parent()),
                ));
            }
            Err(error) => warn!("Roster slot {} model load failed: {error}", pending.slot),
        }
    }
}

pub(super) fn seat_actors(
    collision: Res<ZoneCollisionBvh>,
    mut actors: Query<(&RosterActor, &mut Transform)>,
) {
    if collision.is_changed() {
        for (actor, mut transform) in &mut actors {
            if let Some((position, _)) = slot_pose(actor.0, &collision) {
                transform.translation = position;
            }
        }
    }
}

pub(super) fn drive_preview_pose(mut q: Query<&mut FfxiRenderActor, With<RosterActor>>) {
    for mut actor in &mut q {
        let want = inputs_for_pose(PoseState::Idle, false);

        if actor.inputs.moving != want.moving
            || actor.inputs.walking != want.walking
            || actor.inputs.forward_vel != want.forward_vel
            || actor.inputs.strafe_vel != want.strafe_vel
            || actor.inputs.dead != want.dead
            || actor.inputs.rest != want.rest
            || actor.inputs.engage_state != want.engage_state
        {
            actor.inputs = want;
        }
    }
}

fn pc_equipment_file_ids(slot: &CharSlot) -> Vec<u32> {
    let race = slot.race;
    let mut equipment: Vec<u32> = Vec::new();
    if let Some(file_id) = resolve_face(slot.face, race) {
        equipment.push(file_id);
    }
    let slot_ids = [
        slot.head,
        slot.body,
        slot.hands,
        slot.legs,
        slot.feet,
        slot.main,
        slot.sub,
        slot.ranged,
    ];
    for slot_id in slot_ids {
        if let Some(file_id) = resolve_equipment_slot(slot_id, race) {
            equipment.push(file_id);
        }
    }
    equipment
}

// A freshly-created character wears no gear, but FFXI still draws the naked
// default body: each clothing slot's model id 0, slot-prefixed (slot_index << 12)
// so resolve_equipment_slot tags it to the per-race base instead of reading the
// prefix as "empty". Head and weapons stay 0 (truly empty) so the chosen hair
// shows and no weapon is held. Mirrors ffxi_actor_render::default_pc_equipment.
const SLOT_PREFIX_SHIFT: u16 = 12;
const NAKED_BODY: u16 = 2 << SLOT_PREFIX_SHIFT;
const NAKED_HANDS: u16 = 3 << SLOT_PREFIX_SHIFT;
const NAKED_LEGS: u16 = 4 << SLOT_PREFIX_SHIFT;
const NAKED_FEET: u16 = 5 << SLOT_PREFIX_SHIFT;

pub(super) fn spawn_preview_pc(
    root: &ffxi_dat::DatRoot,
    commands: &mut Commands,
    parent: Entity,
    race: u8,
    face: u8,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> usize {
    if race == 0 {
        return 0;
    }
    spawn_equipped(
        root,
        commands,
        meshes,
        materials,
        images,
        parent,
        race,
        face,
        0,
        NAKED_BODY,
        NAKED_HANDS,
        NAKED_LEGS,
        NAKED_FEET,
        0,
        0,
        0,
    )
}
