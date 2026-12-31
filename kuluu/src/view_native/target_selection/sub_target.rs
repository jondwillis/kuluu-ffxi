//! Sub-target confirm-step start and lifecycle.
//!
//! Menu actions, trade, and slash commands ask this module to open the reference
//! sub-target cursor for an action and optional valid-target filter. The
//! plugin owns the cursor mirror into [`SceneState::sub_target_open`] and closes
//! it when the zone changes, the player disengages, or the game exits.

use bevy::prelude::*;
use kuluu_render::hud::party_menu::PartyRowOrder;
use kuluu_render::{Bindings, InputMode, SceneState};

use super::actor_order::ActorOrder;
use super::input::pick_actor;
use super::model::{NearestPick, TARGET_KEYS};
use super::party_cursor;
use crate::view_native::input::heading_to_forward;
use crate::view_native::text_input::push_system_chat_line;

/// Whether a sub-target cursor reaches feet at `pos`, `dist_sq` from the player. It reaches as
/// far as Tab does, 50 yalms from the camera eye. A typed `<st>` spell kept a mob at 50.2 and
/// dropped it at 50.7; `/target <stnpc>` kept an NPC at 49.75 and dropped it at 50.22
/// (reference observation: docs/paired-measurements-implement-084c-w652-20261226.json).
/// Without a camera eye the player stands in for it.
fn in_cursor_reach(scene: &SceneState, pos: kuluu_snapshot::Vec3, dist_sq: f32) -> bool {
    match scene.camera_eye {
        Some(eye) => {
            kuluu_render::ffxi_to_bevy(pos).distance(eye) < super::model::CYCLE_RANGE_YALMS
        }
        None => {
            dist_sq
                <= kuluu_render::sub_target::SUB_TARGET_RANGE
                    * kuluu_render::sub_target::SUB_TARGET_RANGE
        }
    }
}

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
        .filter(|e| !scene_state.cursor_ignores.passes_over(e, snap))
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
                is_dead: e.is_dead() || matches!(e.status, 2 | 3),
                dist_sq,
                bearing: (bx * cam_rx + by * cam_ry)
                    .atan2(bx * cam_fx + by * cam_fy)
                    .rem_euclid(std::f32::consts::TAU),
                ahead: dx * self_fx + dy * self_fy > 0.0,
                in_range: in_cursor_reach(scene_state, e.pos, dist_sq),
                drawn: true,
            }
        })
        .collect()
}

/// The cursor of a typed or macro line that waits for its pick, carrying the
/// range of the line's command. Only `/attack` has a read range among the held
/// lines.
pub(crate) fn open_held_line_sub_target(
    line: &str,
    narrow: Option<ffxi_vocab::valid_target::TargetFlags>,
    current_target: Option<u32>,
    scene_state: &mut SceneState,
) -> Option<InputMode> {
    let mut mode = open_sub_target_narrowed(
        kuluu_render::input_mode::SubTargetAction::HeldLine,
        narrow,
        current_target,
        scene_state,
        InputMode::World,
    )?;
    let attack = line
        .split_whitespace()
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("/attack"));
    if let InputMode::SubTarget(state) = &mut mode {
        state.pick_range = attack.then_some(kuluu_render::input_mode::ATTACK_COMMAND_RANGE);
    }
    Some(mode)
}

/// Open the reference sub-target confirm step for `action`. Returns None (stay
/// in the current mode) when nothing in range qualifies, echoing the reference's
/// refusal line. A cursor starts on the main target when the action can take it, "Switch
/// Target" included (docs/engaged-attack-subtarget-observations-20261202.json). A spell's or a
/// held line's cursor leaves a hostile main target for the caster when it can take the caster,
/// as [`kuluu_render::sub_target::token_start_target`] states. For Cure in a fight this was
/// observed (docs/engaged-list-stays-paired-survey-b64a-w151-20261228.json); out of a fight
/// and for other spells it is a static reading.
pub(crate) fn open_sub_target(
    action: kuluu_render::input_mode::SubTargetAction,
    current_target: Option<u32>,
    scene_state: &mut SceneState,
    return_to: InputMode,
) -> Option<InputMode> {
    let flags = kuluu_render::sub_target::action_flags(action);
    let Some(candidate) = starting_candidate(action, current_target, scene_state) else {
        push_system_chat_line(scene_state, "Unable to see any qualified targets.".into());
        return None;
    };
    let mut st = kuluu_render::input_mode::SubTargetState::open(action, flags.0, return_to);
    st.candidate = Some(candidate);
    Some(InputMode::SubTarget(st))
}

/// The actor that the cursor of `action` starts on, or `None` with nobody to take.
pub(crate) fn starting_candidate(
    action: kuluu_render::input_mode::SubTargetAction,
    current_target: Option<u32>,
    scene_state: &SceneState,
) -> Option<u32> {
    use kuluu_render::sub_target;
    let flags = sub_target::action_flags(action);
    let ents = gather_sub_target_entities(scene_state);
    let current_target = match action {
        kuluu_render::input_mode::SubTargetAction::HeldLine
        | kuluu_render::input_mode::SubTargetAction::Spell(_) => {
            sub_target::token_start_target(flags, current_target, &ents)
        }
        _ => current_target,
    };
    sub_target::initial_candidate(flags, current_target, &ents)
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
        // Only the `<stnpc>` ring is observed to leave undrawn actors out
        // (reference observation: docs/parity-scorecard/targeting.json).
        if filter == crate::view_native::slash_commands::STNPC_FLAGS.0 {
            for entity in &mut entities {
                entity.drawn = !scene_state.undrawn_actors.contains(&entity.id);
            }
        }
    }
    entities
}

/// Publishes [`SceneState::undrawn_actors`] with the draw test of a Tab step.
/// The Mog House exit door counts as drawn, as it does there.
pub(crate) fn publish_undrawn_actors_system(
    camera: Query<(&Camera, &Transform), With<kuluu_render::OperatorCamera>>,
    mut scene_state: ResMut<SceneState>,
) {
    let undrawn: std::collections::HashSet<u32> = camera
        .single()
        .map(|(camera, camera_transform)| {
            let drawn = super::nearest::drawn_from(camera, camera_transform);
            scene_state
                .snapshot
                .entities
                .iter()
                .filter(|e| {
                    e.id != kuluu_snapshot::MH_DOOR_NPC_ID
                        && !drawn(kuluu_render::ffxi_to_bevy(e.pos))
                })
                .map(|e| e.id)
                .collect()
        })
        .unwrap_or_default();
    scene_state.bypass_change_detection().undrawn_actors = undrawn;
}

/// A typed `/ma ... <st>` cursor takes every kind of nearby entity: the
/// reference applied no spell valid-target filter to it.
const TYPED_ST_KINDS: u16 = ffxi_vocab::valid_target::TargetFlags::SELF
    | ffxi_vocab::valid_target::TargetFlags::PLAYER
    | ffxi_vocab::valid_target::TargetFlags::PLAYER_PARTY
    | ffxi_vocab::valid_target::TargetFlags::PLAYER_ALLIANCE
    | ffxi_vocab::valid_target::TargetFlags::NPC
    | ffxi_vocab::valid_target::TargetFlags::ENEMY;

/// Opens on the main target when it is set, in reach and not hostile, else on the caster.
pub(crate) fn open_typed_spell_sub_target(
    action: kuluu_render::input_mode::SubTargetAction,
    narrow: Option<ffxi_vocab::valid_target::TargetFlags>,
    current_target: Option<u32>,
    scene: &mut SceneState,
) -> Option<InputMode> {
    use kuluu_render::sub_target;
    if let Some((narrow, span)) = party_cursor::span_of(narrow) {
        return Some(party_cursor::open(
            action,
            narrow,
            span,
            current_target,
            InputMode::World,
        ));
    }
    let flags = ffxi_vocab::valid_target::TargetFlags(TYPED_ST_KINDS);
    let ents = gather_filtered_sub_targets(scene, narrow.map(|n| n.0));
    let candidate = sub_target::token_start_target(flags, current_target, &ents)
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

/// Tells the lock what the sub-target cursor is on. A sent Switch Target has closed the cursor.
pub fn lock_follows_sub_cursor_system(
    mode: Res<InputMode>,
    lock_on: Option<ResMut<kuluu_render::lock_on::LockOn>>,
) {
    let Some(mut lock_on) = lock_on else {
        return;
    };
    let (open, actor) = match &*mode {
        InputMode::SubTarget(st) if st.pending_switch.is_none() => (true, st.candidate),
        _ => (false, None),
    };
    let mut next = *lock_on;
    next.follow_sub_cursor(open, actor);
    lock_on.set_if_neq(next);
}

/// What a targeting key over a sub-target cursor resolves against, as the same
/// key does for the main target.
pub(crate) struct CursorPickSources<'a> {
    pub order: Option<&'a PartyRowOrder>,
    pub actor_order: Option<&'a ActorOrder>,
    pub camera: Option<(&'a Camera, &'a Transform)>,
}

/// Moves an open cursor to the actor a targeting key (F1 to F12) names, and
/// returns whether `key_code` is such a key. The prompt's valid-target flags
/// narrow the actors before a nearest search, and the player needs the self
/// flag; with no such actor the cursor stays. In the reference both rules are in
/// the key dispatcher (`FFXiMain.dll` 30261102_0 VA 0x10159DC0) and its search
/// (VA 0x10083F20), whose first F8 pass uses a fixed mask instead; that pass is
/// not copied. The `<stpt>` and `<stal>` row cursor ignores these keys.
pub(crate) fn target_key_over_cursor(
    state: &mut kuluu_render::input_mode::SubTargetState,
    key_code: KeyCode,
    bindings: &Bindings,
    scene_state: &SceneState,
    sources: &CursorPickSources,
) -> bool {
    use ffxi_vocab::valid_target::TargetFlags;
    use kuluu_render::sub_target;

    if state.party.is_some() {
        return false;
    }
    let Some(pick) = TARGET_KEYS
        .into_iter()
        .find(|action| bindings.matches_keycode(*action, key_code))
        .and_then(NearestPick::from_action)
    else {
        return false;
    };
    let flags = TargetFlags(state.flags);
    let entities = gather_filtered_sub_targets(scene_state, state.candidate_filter);
    let takes = |id: u32| {
        entities.iter().any(|e| {
            e.id == id
                && sub_target::entity_valid(flags, e)
                && (!e.is_self || flags.contains(TargetFlags::SELF))
        })
    };
    let order = sources.order.cloned().unwrap_or_default();
    let no_arrivals = ActorOrder::default();
    let actor_order = sources.actor_order.unwrap_or(&no_arrivals);
    let picked = pick_actor(
        pick,
        scene_state,
        actor_order,
        &order,
        sources.camera,
        takes,
    );
    if let Some(id) = picked {
        state.candidate = Some(id);
        state.pending_switch = None;
        state.pending_since = None;
    }
    true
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
    if let Some((narrow, span)) = party_cursor::span_of(Some(narrow)) {
        return Some(party_cursor::open(
            action,
            narrow,
            span,
            current_target,
            return_to,
        ));
    }
    use kuluu_render::sub_target;
    let flags = sub_target::action_flags(action);
    let ents = gather_filtered_sub_targets(scene_state, Some(narrow.0));
    let current_target = match action {
        kuluu_render::input_mode::SubTargetAction::HeldLine => {
            sub_target::token_start_target(flags, current_target, &ents)
        }
        _ => current_target,
    };
    let Some(candidate) = sub_target::initial_candidate(flags, current_target, &ents) else {
        push_system_chat_line(scene_state, "Unable to see any qualified targets.".into());
        return None;
    };
    let mut st = kuluu_render::input_mode::SubTargetState::open(action, flags.0, return_to);
    st.candidate = Some(candidate);
    st.candidate_filter = Some(narrow.0);
    Some(InputMode::SubTarget(st))
}

#[cfg(test)]
mod lock_follow_tests {
    use kuluu_render::input_mode::{SubTargetAction, SubTargetState};
    use kuluu_render::lock_on::LockOn;

    use super::*;

    const LOCKED: u32 = 7;
    const OTHER: u32 = 8;

    fn cursor_on(app: &mut App, actor: u32) {
        let mut st = SubTargetState::open(SubTargetAction::PickSub, 0, InputMode::World);
        st.candidate = Some(actor);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::SubTarget(st);
        app.update();
    }

    fn held(app: &App) -> Option<u32> {
        app.world().resource::<LockOn>().held_target()
    }

    fn released_app() -> App {
        let mut app = App::new();
        app.insert_resource(InputMode::World)
            .init_resource::<LockOn>()
            .add_systems(Update, lock_follows_sub_cursor_system);
        app.world_mut()
            .resource_mut::<LockOn>()
            .toggle(Some(LOCKED));
        cursor_on(&mut app, OTHER);
        assert_eq!(held(&app), None);
        app
    }

    #[test]
    fn cancel_restores_the_lock() {
        let mut app = released_app();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(held(&app), Some(LOCKED));
    }

    #[test]
    fn confirm_restores_the_lock_while_the_switch_waits_for_the_server() {
        let mut app = released_app();
        if let InputMode::SubTarget(st) = &mut *app.world_mut().resource_mut::<InputMode>() {
            st.pending_switch = Some(OTHER);
        }
        app.update();
        assert_eq!(held(&app), Some(LOCKED));
    }
}
