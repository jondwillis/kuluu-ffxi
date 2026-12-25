//! Target selection input mapping, request application, and lifecycle cleanup.

use bevy::prelude::*;
use kuluu_render::audio::{SfxEvent, SystemSfxTable};
use kuluu_render::hud::chat_panel::DismissLogRow;
use kuluu_render::hud::party_frame;
use kuluu_render::hud::party_menu::{drawn_party_rows, PartyRowOrder};
use kuluu_render::{Action, InputMode, LastTalkTarget, LockOn, OperatorCamera, SceneState, Target};
use kuluu_snapshot::ReactorGoal;

use crate::view_native::input::{KeyActionSources, WorldInputClaim};

use super::actor_order::ActorOrder;
use super::model::{
    tab_cycle_step, CycleCamera, CycleDirection, NearestPick, TargetRequest, TARGET_KEYS,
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
    mut dismiss_log: MessageWriter<DismissLogRow>,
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
        if target.id.is_none() {
            dismiss_log.write(DismissLogRow);
        }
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
    view_fov: Option<Res<kuluu_render::ViewFov>>,
    cam_q: Query<(&Camera, &Transform), With<OperatorCamera>>,
    table: Option<Res<SystemSfxTable>>,
    mut sfx: Option<ResMut<Messages<SfxEvent>>>,
    order: Option<Res<PartyRowOrder>>,
    actor_order: Res<ActorOrder>,
) {
    let focal = view_fov
        .as_deref()
        .map_or(kuluu_render::ViewFov::default().focal_length, |fov| {
            fov.focal_length
        });
    for request in requests.read() {
        let before = target.id;
        match request {
            TargetRequest::Clear => target.id = None,
            TargetRequest::Select(id) => target.id = Some(*id),
            TargetRequest::Cycle(direction) => {
                if let Ok((camera, cam_t)) = cam_q.single() {
                    let snapshot = &state.snapshot;
                    let drawn = nearest::drawn_from(camera, cam_t);
                    let next = tab_cycle_step(
                        &snapshot.entities,
                        snapshot.self_char_id,
                        target.id,
                        &CycleCamera::new(cam_t, focal, &drawn),
                        *direction,
                        || {
                            nearest::nearest_in_view(
                                snapshot,
                                &actor_order,
                                nearest::Candidates::Everyone,
                                camera,
                                cam_t,
                            )
                        },
                    );
                    if let Some(next) = next {
                        target.id = Some(next);
                    }
                }
            }
            TargetRequest::Nearest(pick) => {
                let camera = cam_q.single().ok();
                let order = order.as_deref().cloned().unwrap_or_default();
                apply_nearest(
                    *pick,
                    &state.snapshot,
                    &actor_order,
                    &order,
                    &mut target,
                    camera,
                );
            }
            TargetRequest::DpadStep(step) => {
                if let (Ok((camera, cam_t)), Some(self_id)) =
                    (cam_q.single(), state.snapshot.self_char_id)
                {
                    let cam_global = GlobalTransform::from(*cam_t);
                    // Only the screen key is read; the d-pad has its own visibility test.
                    let unfiltered = |_: Vec3| true;
                    let key_camera = CycleCamera::new(cam_t, focal, &unfiltered);
                    let line = super::super::dpad_target::on_screen_targets(
                        &state.snapshot.entities,
                        Some(self_id),
                        |p| camera.world_to_ndc(&cam_global, p),
                        |p| key_camera.key(p),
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
        if let (Some(table), Some(sfx)) = (table.as_deref(), sfx.as_deref_mut()) {
            let cycled = matches!(request, TargetRequest::Cycle(_));
            for se_id in target_cues(table, before, target.id, cycled) {
                sfx.write(SfxEvent::new(se_id));
            }
        }
    }
}

/// The sounds one request's target change asks for. A request that leaves the
/// target alone or drops it is silent. A cycle key adds its own cue after the
/// set or change cue.
fn target_cues(
    table: &SystemSfxTable,
    before: Option<u32>,
    after: Option<u32>,
    cycled: bool,
) -> impl Iterator<Item = u32> {
    let moved = after.is_some() && before != after;
    let set = match before {
        None => table.target_set,
        Some(_) => table.target_change,
    };
    [
        set.filter(|_| moved),
        table.target_cycle.filter(|_| moved && cycled),
    ]
    .into_iter()
    .flatten()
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
    actor_order: &ActorOrder,
    order: &PartyRowOrder,
    target: &mut Target,
    camera: Option<(&Camera, &Transform)>,
) {
    let picked = match pick {
        NearestPick::PartyRow(row) => drawn_party_rows(snapshot, order).get(row).copied(),
        NearestPick::SelfActor => snapshot.self_char_id,
        NearestPick::NearestNpc => camera.and_then(|(camera, cam_t)| {
            nearest::nearest_in_view(
                snapshot,
                actor_order,
                nearest::Candidates::F8,
                camera,
                cam_t,
            )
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
            nearest::nearest_in_view(
                snapshot,
                actor_order,
                nearest::Candidates::Everyone,
                camera,
                cam_t,
            )
        }),
    };
    if let Some(id) = picked {
        target.id = Some(id);
    }
}

/// Drops any open sub-target cursor and the actor order when the game ends.
pub(crate) fn cleanup_target_selection_on_exit(
    mut mode: ResMut<InputMode>,
    mut scene_state: ResMut<SceneState>,
    mut actor_order: ResMut<ActorOrder>,
) {
    actor_order.clear();
    if sub_target::cursor_is_up(&mode) {
        *mode = InputMode::World;
    }
    sub_target::sync_sub_target_open(&mode, &mut scene_state);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cues(before: Option<u32>, after: Option<u32>, cycled: bool) -> Vec<u32> {
        target_cues(&SystemSfxTable::reference_baseline(), before, after, cycled).collect()
    }

    #[test]
    fn first_target_and_change_play_the_reference_lists() {
        assert_eq!(cues(None, Some(1), true), [9, 10]);
        assert_eq!(cues(Some(1), Some(2), true), [10, 10]);
        assert_eq!(cues(None, Some(1), false), [9]);
    }

    #[test]
    fn an_unchanged_or_cleared_target_is_silent() {
        assert!(cues(Some(1), Some(1), true).is_empty());
        assert!(cues(Some(1), None, false).is_empty());
    }
}
