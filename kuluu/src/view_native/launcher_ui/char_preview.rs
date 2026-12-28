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

use super::{CharListData, LauncherState};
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
    existing: Query<(), With<CharPreviewRoot>>,
    chars: Res<CharListData>,
    install: Res<crate::view_native::DatRootRes>,
) {
    // A screen over the roster returns to a preview that stayed in place.
    if !existing.is_empty() {
        return;
    }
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

/// Whether the transition now running enters `state`. `NextState` is already
/// taken when `OnExit` systems run, so the transition message is the source.
pub(in crate::view_native::launcher_ui) fn entering(
    transitions: &mut MessageReader<StateTransitionEvent<LauncherState>>,
    state: LauncherState,
) -> bool {
    transitions
        .read()
        .last()
        .is_some_and(|event| event.entered == Some(state))
}

/// Whether `state` is drawn over the character list, which stays behind it:
/// the delete prompt, the File Slot picker, its confirm and its result notice.
pub(in crate::view_native::launcher_ui) fn over_roster(state: &LauncherState) -> bool {
    matches!(
        state,
        LauncherState::CharDeleteConfirm
            | LauncherState::SettingsSlots
            | LauncherState::SettingsConfirm
            | LauncherState::SettingsNotice
    )
}

/// Whether the transition now running opens a screen over the character list.
pub(in crate::view_native::launcher_ui) fn entering_over_roster(
    transitions: &mut MessageReader<StateTransitionEvent<LauncherState>>,
) -> bool {
    transitions
        .read()
        .last()
        .and_then(|event| event.entered.as_ref())
        .is_some_and(over_roster)
}

/// Whether the transition now running returns to the character list or stays
/// over it.
pub(in crate::view_native::launcher_ui) fn keeping_roster(
    transitions: &mut MessageReader<StateTransitionEvent<LauncherState>>,
) -> bool {
    transitions
        .read()
        .last()
        .and_then(|event| event.entered.as_ref())
        .is_some_and(|state| *state == LauncherState::CharList || over_roster(state))
}

/// The roster and the screens drawn over it share one scene.
pub(in crate::view_native::launcher_ui) fn roster_scene_shown(
    state: Option<Res<State<LauncherState>>>,
    deleting: Option<Res<super::char_list::DeleteReturn>>,
) -> bool {
    state.is_some_and(|s| {
        *s.get() == LauncherState::CharList
            || over_roster(s.get())
            || (*s.get() == LauncherState::LobbyNotice && deleting.is_some())
    })
}

/// Leaves the models and camera subject in place behind a screen over the
/// roster.
pub(super) fn despawn_preview_unless_prompting(
    mut transitions: MessageReader<StateTransitionEvent<LauncherState>>,
    commands: Commands,
    roots: Query<Entity, With<CharPreviewRoot>>,
) {
    if entering_over_roster(&mut transitions) {
        return;
    }
    despawn_preview(commands, roots);
}

/// Removes the preview such a screen left in place, unless it returns to the
/// roster or opens another over it.
pub(super) fn despawn_preview_after_prompt(
    mut transitions: MessageReader<StateTransitionEvent<LauncherState>>,
    commands: Commands,
    roots: Query<Entity, With<CharPreviewRoot>>,
) {
    if keeping_roster(&mut transitions) {
        return;
    }
    despawn_preview(commands, roots);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn preview_app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<LauncherState>();
        app.add_systems(
            OnExit(LauncherState::CharList),
            despawn_preview_unless_prompting,
        );
        for state in [
            LauncherState::CharDeleteConfirm,
            LauncherState::SettingsSlots,
            LauncherState::SettingsConfirm,
            LauncherState::SettingsNotice,
        ] {
            app.add_systems(OnExit(state), despawn_preview_after_prompt);
        }
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::CharList);
        app.update();
        app.world_mut().spawn(CharPreviewRoot);
        app
    }

    fn goto(app: &mut App, state: LauncherState) {
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(state);
        app.update();
    }

    fn roots(app: &mut App) -> usize {
        app.world_mut()
            .query_filtered::<(), With<CharPreviewRoot>>()
            .iter(app.world())
            .count()
    }

    #[test]
    fn preview_stays_through_the_delete_prompt_and_returns_with_it() {
        let mut app = preview_app();
        goto(&mut app, LauncherState::CharDeleteConfirm);
        assert_eq!(roots(&mut app), 1);
        goto(&mut app, LauncherState::CharList);
        assert_eq!(roots(&mut app), 1);
    }

    #[test]
    fn preview_goes_when_the_prompt_leaves_the_roster() {
        let mut app = preview_app();
        goto(&mut app, LauncherState::CharDeleteConfirm);
        goto(&mut app, LauncherState::CharDeleteInFlight);
        assert_eq!(roots(&mut app), 0);
    }

    /// The File Slot picker and its confirm stand over the character list, so
    /// its models stay (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json).
    #[test]
    fn preview_stays_through_the_file_slot_picker_and_confirm() {
        let mut app = preview_app();
        for state in [
            LauncherState::SettingsSlots,
            LauncherState::SettingsConfirm,
            LauncherState::SettingsSlots,
            LauncherState::CharList,
        ] {
            goto(&mut app, state.clone());
            assert_eq!(roots(&mut app), 1, "{state:?}");
        }
    }

    /// The reference keeps the list behind the result notice
    /// (docs/lobby-reference-frames-implement-084c-w414-20261225.json).
    #[test]
    fn preview_stays_behind_a_settings_report_and_returns_with_it() {
        let mut app = preview_app();
        for state in [
            LauncherState::SettingsConfirm,
            LauncherState::SettingsNotice,
            LauncherState::CharList,
        ] {
            goto(&mut app, state.clone());
            assert_eq!(roots(&mut app), 1, "{state:?}");
        }
    }

    #[test]
    fn preview_goes_when_the_roster_leaves_for_another_screen() {
        let mut app = preview_app();
        goto(&mut app, LauncherState::TitleMenu);
        assert_eq!(roots(&mut app), 0);
    }
}
