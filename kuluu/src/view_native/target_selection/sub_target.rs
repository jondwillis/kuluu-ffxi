//! Sub-target confirm-step start and lifecycle.
//!
//! Menu actions, trade, and slash commands ask this module to open the reference
//! sub-target cursor for an action and optional valid-target filter. The
//! plugin owns the cursor mirror into [`SceneState::sub_target_open`] and closes
//! it when the zone changes, the player disengages, or the game exits.

use bevy::prelude::*;
use kuluu_render::{InputMode, SceneState};

use crate::view_native::input::heading_to_forward;
use crate::view_native::text_input::push_system_chat_line;

/// Per-frame snapshot of targetable entities for sub-target candidate
/// selection (kuluu-render::sub_target owns the pure logic). Entities the main
/// Tab cycle cannot take are left out, such as a nameless untargetable prop;
/// the caster and corpses stay for the actions that reach them.
pub(crate) fn gather_sub_target_entities(
    scene_state: &SceneState,
) -> Vec<kuluu_render::sub_target::SubTargetEntity> {
    use kuluu_snapshot::EntityKind;
    let snap = &scene_state.snapshot;
    let self_id = snap.self_char_id;
    let self_pet = snap.self_pet_targid;
    let self_pos = snap.self_pos.pos;
    let (cam_fx, cam_fy) = heading_to_forward(scene_state.camera_forward_heading);
    let (cam_rx, cam_ry) = heading_to_forward(scene_state.camera_forward_heading.wrapping_add(64));
    // A pet joins the enemy set only when its allegiance differs from ours:
    // the server's TARGET_ENEMY check is the allegiance inequality
    // (vendor/server/src/map/entities/battle_entity.cpp
    // CBattleEntity::ValidTarget) and a pet inherits its master's allegiance
    // (vendor/server/src/map/utils/petutils.cpp). The 0x00A self sync can OR
    // in a display belligerence bit (vendor/server/src/map/packets/
    // char_status.cpp), so compare the low three bits.
    let self_allegiance = self_id
        .and_then(|id| snap.entities.iter().find(|e| e.id == id))
        .map(|e| e.char_flags.allegiance & 7);
    let self_party = snap
        .party
        .iter()
        .find(|m| Some(m.id) == self_id)
        .map_or(0, |m| m.party_no);
    let (self_fx, self_fy) = heading_to_forward(snap.self_pos.heading);
    // The reference sweeps candidates by their screen position, which is a bearing
    // from the camera eye. The eye sits `camera_standoff` behind the player.
    let eye_x = self_pos.x - cam_fx * scene_state.camera_standoff;
    let eye_y = self_pos.y - cam_fy * scene_state.camera_standoff;
    snap.entities
        .iter()
        .filter(|e| Some(e.id) == self_id || e.is_targetable() || e.is_dead())
        .map(|e| {
            let dx = e.pos.x - self_pos.x;
            let dy = e.pos.y - self_pos.y;
            let dz = e.pos.z - self_pos.z;
            let (bx, by) = (e.pos.x - eye_x, e.pos.y - eye_y);
            let dist_sq = dx * dx + dy * dy + dz * dz;
            let member = snap.party.iter().find(|m| m.id == e.id);
            let is_party = member.is_some_and(|m| m.party_no == self_party);
            kuluu_render::sub_target::SubTargetEntity {
                id: e.id,
                is_self: Some(e.id) == self_id,
                is_pc: matches!(e.kind, EntityKind::Pc),
                is_party,
                is_alliance: member.is_some(),
                is_enemy: matches!(e.kind, EntityKind::Mob)
                    || (matches!(e.kind, EntityKind::Pet)
                        && self_allegiance.is_some_and(|a| e.char_flags.allegiance & 7 != a)),
                is_npc: matches!(e.kind, EntityKind::Npc),
                is_own_pet: self_pet.is_some_and(|t| e.act_index == t),
                // A mob killed by the server keeps its last hp percent; its
                // status byte (2 or 3) marks it dead.
                is_dead: e.hp_pct == Some(0) || matches!(e.status, 2 | 3),
                dist_sq,
                bearing: (bx * cam_rx + by * cam_ry)
                    .atan2(bx * cam_fx + by * cam_fy)
                    .rem_euclid(std::f32::consts::TAU),
                ahead: dx * self_fx + dy * self_fy > 0.0,
                in_range: dist_sq
                    <= kuluu_render::sub_target::SUB_TARGET_RANGE
                        * kuluu_render::sub_target::SUB_TARGET_RANGE,
            }
        })
        .collect()
}

/// Open the reference sub-target confirm step for `action`. Returns None (stay
/// in the current mode) when nothing in range qualifies, echoing the reference's
/// refusal line. "Switch Target" picks a *different* mob: parking the cursor
/// on the main target would make the first confirm a no-op, so the picker
/// starts on the nearest valid candidate other than it.
pub(crate) fn open_sub_target(
    action: kuluu_render::input_mode::SubTargetAction,
    current_target: Option<u32>,
    scene_state: &mut SceneState,
    return_to: InputMode,
) -> Option<InputMode> {
    use kuluu_render::input_mode::SubTargetAction;
    use kuluu_render::sub_target;
    let flags = sub_target::action_flags(action);
    let ents = gather_sub_target_entities(scene_state);
    let parked = if matches!(action, SubTargetAction::PickSub) {
        None
    } else {
        current_target
    };
    let candidate = if matches!(action, SubTargetAction::PickSub) {
        sub_target::initial_candidate(flags, None, &ents)
            .filter(|id| Some(*id) != current_target)
            .or_else(|| {
                ents.iter()
                    .filter(|e| e.id != current_target.unwrap_or(0))
                    .filter(|e| sub_target::entity_valid(flags, e))
                    .min_by(|a, b| a.dist_sq.total_cmp(&b.dist_sq))
                    .map(|e| e.id)
            })
    } else {
        sub_target::initial_candidate(flags, parked, &ents)
    };
    let Some(candidate) = candidate else {
        push_system_chat_line(scene_state, "Unable to see any qualified targets.".into());
        return None;
    };
    let mut st = kuluu_render::input_mode::SubTargetState::open(action, flags.0, return_to);
    st.candidate = Some(candidate);
    Some(InputMode::SubTarget(st))
}

pub(crate) fn gather_filtered_sub_targets(
    scene_state: &SceneState,
    filter: Option<u16>,
) -> Vec<kuluu_render::sub_target::SubTargetEntity> {
    let mut entities = gather_sub_target_entities(scene_state);
    if let Some(filter) = filter {
        entities.retain(|entity| {
            let mut membership = *entity;
            membership.is_dead = false;
            kuluu_render::sub_target::entity_valid(
                ffxi_vocab::valid_target::TargetFlags(filter),
                &membership,
            )
        });
    }
    entities
}

/// The candidates of an open cursor. A typed `<st>` cursor reaches as far as
/// Tab does, 50 yalms from the camera eye: the reference kept a mob at 50.2 and
/// dropped it at 50.7 (kuluu-next-f6s0.37.15). The other cursors measure from
/// the player.
pub(crate) fn cursor_candidates(
    scene: &SceneState,
    filter: Option<u16>,
    typed_spell: bool,
) -> Vec<kuluu_render::sub_target::SubTargetEntity> {
    let mut entities = gather_filtered_sub_targets(scene, filter);
    let Some(eye) = scene.camera_eye.filter(|_| typed_spell) else {
        return entities;
    };
    for candidate in &mut entities {
        let feet = scene
            .snapshot
            .entities
            .iter()
            .find(|e| e.id == candidate.id)
            .map(|e| kuluu_render::ffxi_to_bevy(e.pos));
        candidate.in_range =
            feet.is_some_and(|feet| feet.distance(eye) < super::model::CYCLE_RANGE_YALMS);
    }
    entities
}

/// A typed `/ma ... <st>` cursor takes every kind of nearby entity: the
/// reference applied no spell valid-target filter to it.
const TYPED_ST_KINDS: u16 = ffxi_vocab::valid_target::TargetFlags::SELF
    | ffxi_vocab::valid_target::TargetFlags::PLAYER
    | ffxi_vocab::valid_target::TargetFlags::PLAYER_PARTY
    | ffxi_vocab::valid_target::TargetFlags::PLAYER_ALLIANCE
    | ffxi_vocab::valid_target::TargetFlags::NPC
    | ffxi_vocab::valid_target::TargetFlags::ENEMY;

/// Opens on the main target when it is set and in reach, else on the caster.
pub(crate) fn open_typed_spell_sub_target(
    action: kuluu_render::input_mode::SubTargetAction,
    narrow: Option<ffxi_vocab::valid_target::TargetFlags>,
    current_target: Option<u32>,
    scene: &mut SceneState,
) -> Option<InputMode> {
    use kuluu_render::sub_target;
    let flags = ffxi_vocab::valid_target::TargetFlags(TYPED_ST_KINDS);
    let ents = cursor_candidates(scene, narrow.map(|n| n.0), true);
    let candidate = current_target
        .filter(|id| {
            ents.iter()
                .any(|e| e.id == *id && sub_target::entity_valid(flags, e))
        })
        .or_else(|| {
            ents.iter()
                .find(|e| e.is_self && sub_target::entity_valid(flags, e))
                .map(|e| e.id)
        })
        .or_else(|| sub_target::initial_candidate(flags, None, &ents));
    let Some(candidate) = candidate else {
        scene.push_local_toast(kuluu_snapshot::ChatLine {
            channel: kuluu_snapshot::ChatChannel::GameMessage {
                log_mode: Some(crate::view_native::command_surface::ERROR_MESSAGE_CHAT_MODE),
            },
            text: "You must specify a valid target.".into(),
            ..Default::default()
        });
        return None;
    };
    let mut st = kuluu_render::input_mode::SubTargetState::open(action, flags.0, InputMode::World);
    st.candidate = Some(candidate);
    st.candidate_filter = narrow.map(|n| n.0);
    st.typed_spell = true;
    Some(InputMode::SubTarget(st))
}

/// Mirrors the cursor into [`SceneState::sub_target_open`]. A chat line open over
/// the cursor keeps it set, so `/attack` and `/lockon` typed there refuse.
pub(crate) fn sub_target_open_system(
    mut mode: ResMut<InputMode>,
    mut scene_state: ResMut<SceneState>,
    mut seen: Local<(u64, bool)>,
) {
    let snap = &scene_state.snapshot;
    let engaged = snap.self_server_status == ffxi_proto::decode::animation::ATTACK;
    let ended = cursor_ended(*seen, (snap.zone_generation, engaged));
    *seen = (snap.zone_generation, engaged);
    let dead = kuluu_render::hud::death_prompt::is_dead(&scene_state);
    if (ended || dead) && cursor_is_up(&mode) {
        *mode = InputMode::World;
    }
    sync_sub_target_open(&mode, &mut scene_state);
}

/// A zone change or a disengage ends an open sub-target cursor.
pub(crate) fn cursor_ended(before: (u64, bool), now: (u64, bool)) -> bool {
    before.0 != now.0 || (before.1 && !now.1)
}

pub(crate) fn cursor_is_up(mode: &InputMode) -> bool {
    match mode {
        InputMode::SubTarget(_) => true,
        InputMode::Chat(buffer) => buffer.under_sub_target.is_some(),
        _ => false,
    }
}

pub(crate) fn sync_sub_target_open(mode: &InputMode, scene_state: &mut SceneState) {
    let cursor_up = cursor_is_up(mode);
    if scene_state.sub_target_open != cursor_up {
        scene_state.sub_target_open = cursor_up;
    }
}

pub(crate) fn open_sub_target_narrowed(
    action: kuluu_render::input_mode::SubTargetAction,
    narrow: Option<ffxi_vocab::valid_target::TargetFlags>,
    current_target: Option<u32>,
    scene_state: &mut SceneState,
    return_to: InputMode,
) -> Option<InputMode> {
    let Some(narrow) = narrow else {
        return open_sub_target(action, current_target, scene_state, return_to);
    };
    use kuluu_render::sub_target;
    let flags = sub_target::action_flags(action);
    let ents = gather_filtered_sub_targets(scene_state, Some(narrow.0));
    let Some(candidate) = sub_target::initial_candidate(flags, current_target, &ents) else {
        push_system_chat_line(scene_state, "Unable to see any qualified targets.".into());
        return None;
    };
    let mut st = kuluu_render::input_mode::SubTargetState::open(action, flags.0, return_to);
    st.candidate = Some(candidate);
    st.candidate_filter = Some(narrow.0);
    Some(InputMode::SubTarget(st))
}
