//! Target selection input mapping, request application, and lifecycle cleanup.

use bevy::prelude::*;
use kuluu_render::hud::party_frame;
use kuluu_render::{Action, InputMode, LastTalkTarget, LockOn, OperatorCamera, SceneState, Target};
use kuluu_snapshot::{EntityKind, ReactorGoal};

use crate::view_native::input::{KeyActionSources, WorldInputClaim};

use super::model::{
    tab_cycle_next, tab_cycle_previous, CycleDirection, NearestPick, TabCycleStack, TabCycleView,
    TargetRequest, TAB_CYCLE_IDLE_RESET_SECS, TARGET_KEYS,
};
use super::{nearest, sub_target};

/// Maps world targeting keys to [`TargetRequest`] messages.
///
/// Runs after the general world input handler so chat, menu, and modal claims
/// suppress targeting exactly as they do for the rest of world input.
pub(crate) fn map_target_input_system(
    input_src: KeyActionSources,
    mode: Res<InputMode>,
    state: Res<SceneState>,
    target: Res<Target>,
    lock_on: Res<LockOn>,
    cutscene: Res<kuluu_render::cutscene::CutsceneMode>,
    world_claim: Res<WorldInputClaim>,
    mut last_talk: Option<ResMut<LastTalkTarget>>,
    mut requests: MessageWriter<TargetRequest>,
) {
    if !matches!(*mode, InputMode::World)
        || world_claim.claimed_this_frame()
        || cutscene.holds_player()
    {
        return;
    }
    let keys = &input_src.keys;
    let bindings = &input_src.bindings;
    let just =
        |action: Action| bindings.just_pressed(action, keys) || input_src.pad.just_pressed(action);
    let engaged = matches!(
        state.snapshot.current_goal,
        Some(ReactorGoal::Engaged { .. })
    );
    let target_pinned = kuluu_render::suppresses_retarget(engaged, &lock_on);

    if !target_pinned && just(Action::ClearTarget) {
        requests.write(TargetRequest::Clear);
    }

    let tab = just(Action::CycleTarget);
    let tab_back = bindings.just_pressed_with_shift(Action::CycleTarget, keys);
    let mut enter_acquire = just(Action::ConfirmAction)
        && target.id.is_none()
        && !kuluu_render::hud::death_prompt::is_dead(&state);
    // After a talk released the target, confirm selects that NPC again.
    if enter_acquire && !target_pinned {
        let reselect = last_talk
            .as_deref_mut()
            .and_then(|last| last.take_reselect(&state.snapshot.entities));
        if let Some(npc) = reselect {
            requests.write(TargetRequest::Select(npc));
            enter_acquire = false;
        }
    }
    if (tab || tab_back) && !target_pinned {
        requests.write(TargetRequest::Cycle(if tab_back {
            CycleDirection::Backward
        } else {
            CycleDirection::Forward
        }));
    }
    if let (Some(step), false) = (input_src.pad.target_step(), target_pinned) {
        requests.write(TargetRequest::DpadStep(step));
    }

    let nearest_request = TARGET_KEYS
        .into_iter()
        .find(|action| bindings.just_pressed(*action, keys))
        .and_then(NearestPick::from_action);
    if let Some(pick) = nearest_request {
        if !target_pinned {
            requests.write(TargetRequest::Nearest(pick));
        }
    } else if enter_acquire && !target_pinned {
        requests.write(TargetRequest::Nearest(NearestPick::Enter));
    }
}

/// Applies queued targeting requests to the current-target resource.
///
/// This is the single writer for target changes. It leaves the sub-target start
/// to [`apply_sub_target_start_system`].
pub(crate) fn apply_target_request_system(
    mut requests: MessageReader<TargetRequest>,
    mut target: ResMut<Target>,
    state: Res<SceneState>,
    mut tab_stack: ResMut<TabCycleStack>,
    cam_q: Query<(&Camera, &Transform), With<OperatorCamera>>,
) {
    for request in requests.read() {
        match request {
            TargetRequest::Clear => target.id = None,
            TargetRequest::Select(id) => target.id = Some(*id),
            TargetRequest::Cycle(direction) => {
                if let Ok((camera, cam_t)) = cam_q.single() {
                    let cam_global = GlobalTransform::from(*cam_t);
                    let snapshot = &state.snapshot;
                    let party_ids: Vec<u32> = snapshot.party.iter().map(|p| p.id).collect();
                    let owner = snapshot.self_char_id.unwrap_or(0);
                    let owned_pet_ids: Vec<u32> = snapshot
                        .entities
                        .iter()
                        .filter(|e| matches!(e.kind, EntityKind::Pet) && e.claim_id == owner)
                        .map(|e| e.id)
                        .collect();
                    let project = |world_pos| camera.world_to_ndc(&cam_global, world_pos);
                    let next = match direction {
                        CycleDirection::Forward => tab_cycle_next(
                            &mut tab_stack,
                            &snapshot.entities,
                            snapshot.self_pos.pos,
                            target.id,
                            snapshot.self_char_id,
                            &party_ids,
                            &owned_pet_ids,
                            project,
                        ),
                        CycleDirection::Backward => tab_cycle_previous(
                            &mut tab_stack,
                            TabCycleView {
                                entities: &snapshot.entities,
                                from: snapshot.self_pos.pos,
                                current: target.id,
                                self_id: snapshot.self_char_id,
                                party_ids: &party_ids,
                                owned_pet_ids: &owned_pet_ids,
                            },
                            project,
                        ),
                    };
                    if let Some(next) = next {
                        target.id = Some(next);
                    }
                }
            }
            TargetRequest::Nearest(pick) => {
                let camera = cam_q.single().ok();
                apply_nearest(*pick, &state.snapshot, &mut target, camera);
            }
            TargetRequest::DpadStep(step) => {
                if let (Ok((camera, cam_t)), Some(self_id)) =
                    (cam_q.single(), state.snapshot.self_char_id)
                {
                    let cam_global = GlobalTransform::from(*cam_t);
                    let line = super::super::dpad_target::on_screen_targets(
                        &state.snapshot.entities,
                        Some(self_id),
                        |p| camera.world_to_ndc(&cam_global, p),
                    );
                    if let Some(next) = super::super::dpad_target::dpad_target_step(
                        &line, self_id, target.id, *step,
                    ) {
                        target.id = Some(next);
                    }
                }
            }
            // The sub-target start waits for [`apply_sub_target_start_system`],
            // which runs after the text input that requests it.
            TargetRequest::SubTargetStart { .. } => {}
        }
    }
}

/// Opens the sub-target cursor for queued [`TargetRequest::SubTargetStart`]
/// requests from menus, trade, and slash commands.
pub(crate) fn apply_sub_target_start_system(
    mut requests: MessageReader<TargetRequest>,
    target: Res<Target>,
    mut state: ResMut<SceneState>,
    mut mode: ResMut<InputMode>,
) {
    for request in requests.read() {
        let TargetRequest::SubTargetStart {
            action,
            filter,
            return_to,
        } = request
        else {
            continue;
        };
        let next = if let Some(filter) = filter {
            sub_target::open_sub_target_narrowed(
                *action,
                Some(ffxi_vocab::valid_target::TargetFlags(*filter)),
                target.id,
                &mut state,
                return_to.as_ref().clone(),
            )
        } else {
            sub_target::open_sub_target(*action, target.id, &mut state, return_to.as_ref().clone())
        };
        if let Some(next) = next {
            *mode = next;
        }
    }
}

/// Resolves a nearest pick against the published roster and camera. A request
/// with no match leaves the current target unchanged.
fn apply_nearest(
    pick: NearestPick,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    target: &mut Target,
    camera: Option<(&Camera, &Transform)>,
) {
    let picked = match pick {
        NearestPick::PartyRow(row) => {
            party_frame::own_party_row_member(&snapshot.party, snapshot.self_char_id, row)
        }
        NearestPick::SelfActor => snapshot.self_char_id,
        NearestPick::NearestNpc => camera.and_then(|(camera, cam_t)| {
            nearest::nearest_in_view(snapshot, nearest::Candidates::F8, camera, cam_t)
        }),
        NearestPick::NearestPartyMember => camera.and_then(|(camera, cam_t)| {
            let self_id = snapshot.self_char_id?;
            let party_ids: Vec<u32> =
                party_frame::own_party_rows(&snapshot.party, snapshot.self_char_id)
                    .into_iter()
                    .filter(|&id| id != self_id)
                    .collect();
            nearest::nearest_party_member_in_view(snapshot, &party_ids, camera, cam_t)
        }),
        NearestPick::AlliedPartyLeader(window) => {
            party_frame::allied_party_leader(&snapshot.party, snapshot.self_char_id, window)
        }
        NearestPick::Enter => camera.and_then(|(camera, cam_t)| {
            nearest::nearest_in_view(snapshot, nearest::Candidates::Everyone, camera, cam_t)
        }),
    };
    if let Some(id) = picked {
        target.id = Some(id);
    }
}

/// Clears the Tab cycle cursor when it idles out, the zone changes, or another
/// owner moves the target.
pub(crate) fn tab_cycle_invalidate_system(
    target: Res<Target>,
    state: Res<SceneState>,
    time: Res<Time>,
    mut stack: ResMut<TabCycleStack>,
    mut zone_generation: Local<Option<u64>>,
) {
    stack.idle_secs += time.delta_secs();
    if stack.idle_secs > TAB_CYCLE_IDLE_RESET_SECS {
        stack.clear();
    }
    let generation = state.snapshot.zone_generation;
    if zone_generation.is_some_and(|previous| previous != generation) {
        stack.reset();
    }
    *zone_generation = Some(generation);
    if target.is_changed() && target.id != stack.last_emitted {
        stack.clear();
        stack.last_emitted = target.id;
    }
}

/// Drops the cycle cursor and any open sub-target cursor when the game ends.
pub(crate) fn cleanup_target_selection_on_exit(
    mut stack: ResMut<TabCycleStack>,
    mut mode: ResMut<InputMode>,
    mut scene_state: ResMut<SceneState>,
) {
    stack.reset();
    if sub_target::cursor_is_up(&mode) {
        *mode = InputMode::World;
    }
    sub_target::sync_sub_target_open(&mode, &mut scene_state);
}
