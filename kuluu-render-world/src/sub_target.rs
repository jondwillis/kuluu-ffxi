//! Sub-target confirm step (retail's flashing "on whom?" cursor).
//!
//! Pure candidate-selection logic; the client owns entity gathering, key
//! handling, and firing the action. Semantics captured from retail
//! observation (task #3): choosing a spell/ability/WS/item from a menu does
//! NOT cast immediately — a flashing sub-target cursor appears over an
//! initial candidate, Tab/arrows cycle valid targets, Enter confirms, Esc
//! returns to the menu with cursor preserved.

use ffxi_vocab::valid_target::TargetFlags;
use kuluu_render_ui::input_mode::SubTargetAction;

/// Snapshot of one targetable entity, gathered by the client per frame.
#[derive(Debug, Clone, Copy)]
pub struct SubTargetEntity {
    pub id: u32,
    pub is_self: bool,
    pub is_pc: bool,
    pub is_party: bool,
    pub is_alliance: bool,
    pub is_enemy: bool,
    pub is_npc: bool,
    /// The player's own up pet (the PetSync targid match, s2c
    /// `ffxi_proto::map::ENTITY_UPDATE2`).
    pub is_own_pet: bool,
    pub is_dead: bool,
    /// Squared distance from the player, used for initial pick + cycling order.
    pub dist_sq: f32,
    /// Angle from the camera's forward direction, swept clockwise (towards
    /// the screen's right, then behind, then left) in `[0, TAU)`.
    pub bearing: f32,
    /// In front of the player (positive along the player's heading). The reference
    /// starts an `<stnpc>` or other non-self cursor on the nearest such candidate.
    pub ahead: bool,
    /// Near enough for the open cursor. The owner of the cursor measures it.
    pub in_range: bool,
    /// The camera draws the actor. The owner of the cursor clears it only for
    /// a cursor whose Tab ring leaves undrawn actors out.
    pub drawn: bool,
}

/// Tab cycles only entities ahead of the camera: within this angle of its
/// forward direction on either side. The reference dropped NPCs behind the
/// camera from the `<st>` cycle; the exact cone is unmeasured.
pub const SUB_TARGET_VIEW_HALF_ARC: f32 = std::f32::consts::FRAC_PI_2;

/// Is `bearing` inside the forward cone [`SUB_TARGET_VIEW_HALF_ARC`]?
pub fn bearing_is_ahead(bearing: f32) -> bool {
    bearing <= SUB_TARGET_VIEW_HALF_ARC
        || bearing >= std::f32::consts::TAU - SUB_TARGET_VIEW_HALF_ARC
}

/// Retail cap: sub-target cursor only considers entities within ~50 yalms.
pub const SUB_TARGET_RANGE: f32 = 50.0;

/// Does `flags` permit targeting `e`? Mirrors LSB TARGETTYPE checks
/// (vendor/server/src/map/entities/battle_entity.h semantics).
pub fn entity_valid(flags: TargetFlags, e: &SubTargetEntity) -> bool {
    if !e.in_range {
        return false;
    }
    if e.is_dead {
        // Only PLAYER_DEAD reaches corpses (Raise etc.).
        return e.is_pc && flags.contains(TargetFlags::PLAYER_DEAD);
    }
    if e.is_self {
        return flags.contains(TargetFlags::SELF)
            || flags.contains(TargetFlags::PLAYER)
            || flags.contains(TargetFlags::PLAYER_PARTY)
            || flags.contains(TargetFlags::PLAYER_ALLIANCE);
    }
    if e.is_enemy {
        return flags.contains(TargetFlags::ENEMY);
    }
    if e.is_pc {
        return flags.contains(TargetFlags::PLAYER)
            || (e.is_party && flags.contains(TargetFlags::PLAYER_PARTY))
            || (e.is_alliance && flags.contains(TargetFlags::PLAYER_ALLIANCE));
    }
    if e.is_npc {
        return flags.contains(TargetFlags::NPC);
    }
    if e.is_own_pet {
        // The server redirects a PET-flagged action at the caster's own pet
        // before any battle-ID check (vendor/server/src/map/ai/helpers/
        // targetfind.cpp CTargetFind::getValidTarget TARGET_PET).
        return flags.contains(TargetFlags::PET);
    }
    false
}

/// Initial cursor position, matching retail order of preference:
/// 1. the currently locked/selected target, if still valid for this action;
/// 2. self, if SELF is a valid type (cures default to self);
/// 3. nearest valid entity in front of the player (the reference skips actors
///    behind the player; observed in
///    docs/st-cursor-start-and-tab-order-paired-observations-implement-08ef-w11-20261219.json).
pub fn initial_candidate(
    flags: TargetFlags,
    current_target: Option<u32>,
    entities: &[SubTargetEntity],
) -> Option<u32> {
    if let Some(cur) = current_target {
        if entities
            .iter()
            .any(|e| e.id == cur && entity_valid(flags, e))
        {
            return Some(cur);
        }
    }
    if flags.contains(TargetFlags::SELF) {
        if let Some(me) = entities.iter().find(|e| e.is_self) {
            if entity_valid(flags, me) {
                return Some(me.id);
            }
        }
    }
    entities
        .iter()
        .filter(|e| e.ahead && entity_valid(flags, e))
        .min_by(|a, b| a.dist_sq.total_cmp(&b.dist_sq))
        .map(|e| e.id)
}

/// The main target a typed token's cursor starts from. When it is hostile and
/// the token takes the caster, the reference starts on the caster instead (a
/// static reading that no chart records yet). A token such as `<stnpc>` leaves
/// the caster out, so the hostile target keeps the cursor.
pub fn token_start_target(
    flags: TargetFlags,
    current_target: Option<u32>,
    entities: &[SubTargetEntity],
) -> Option<u32> {
    let hostile = entities
        .iter()
        .any(|e| Some(e.id) == current_target && e.is_enemy && entity_valid(flags, e));
    let caster = entities
        .iter()
        .find(|e| e.is_self && entity_valid(flags, e));
    match caster {
        Some(caster) if hostile => Some(caster.id),
        _ => current_target,
    }
}

/// Next/previous candidate (Tab / Shift-Tab, arrow keys). The order sweeps the
/// camera's view clockwise from straight ahead, so the first Tab picks the
/// candidate nearest the screen centre line on the right and the cycle then
/// goes round to the left; Shift-Tab runs it backwards. Only candidates ahead
/// of the camera take part while any exist, and an undrawn one takes no part.
/// Wraps around; returns `from` unchanged if it is the only valid entity.
pub fn cycle_candidate(
    flags: TargetFlags,
    from: Option<u32>,
    entities: &[SubTargetEntity],
    reverse: bool,
) -> Option<u32> {
    let mut valid: Vec<&SubTargetEntity> = entities
        .iter()
        .filter(|e| entity_valid(flags, e) && (e.drawn || Some(e.id) == from))
        .collect();
    if valid.iter().any(|e| bearing_is_ahead(e.bearing)) {
        valid.retain(|e| bearing_is_ahead(e.bearing) || Some(e.id) == from);
    }
    if valid.is_empty() {
        return None;
    }
    valid.sort_by(|a, b| {
        a.bearing
            .total_cmp(&b.bearing)
            .then(a.dist_sq.total_cmp(&b.dist_sq))
            .then(a.id.cmp(&b.id))
    });
    let cur_idx = from.and_then(|id| valid.iter().position(|e| e.id == id));
    let n = valid.len();
    let next = match cur_idx {
        Some(i) if reverse => (i + n - 1) % n,
        Some(i) => (i + 1) % n,
        None if reverse => n - 1,
        None => 0,
    };
    Some(valid[next].id)
}

/// Where an entity stands left to right on screen: the signed bearing from the
/// camera axis (left negative), then a tie order. Level with the caster, an NPC or
/// mob sits left of the caster and another player right of it (reference, Tab and
/// B/M with the other player and a mob both on the screen centre line; unmeasured
/// beyond that one pair).
fn screen_slot(e: &SubTargetEntity) -> (f32, u8) {
    let bearing = if e.bearing > std::f32::consts::PI {
        e.bearing - std::f32::consts::TAU
    } else {
        e.bearing
    };
    let class = if e.is_self {
        1
    } else if e.is_pc {
        2
    } else {
        0
    };
    (bearing, class)
}

fn slot_cmp(a: (f32, u8), b: (f32, u8)) -> std::cmp::Ordering {
    a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
}

/// The actors a typed `<st>` cursor can reach, left to right on screen, and the
/// caster's own slot among them. The caster is not in the list: it is where the
/// cursor starts and where a walk off either end returns to.
fn screen_line(
    flags: TargetFlags,
    entities: &[SubTargetEntity],
) -> (Vec<&SubTargetEntity>, Option<&SubTargetEntity>) {
    let caster = entities.iter().find(|e| e.is_self);
    let mut line: Vec<&SubTargetEntity> = entities
        .iter()
        .filter(|e| !e.is_self && entity_valid(flags, e) && screen_reach(e.bearing))
        .collect();
    line.sort_by(|a, b| {
        slot_cmp(screen_slot(a), screen_slot(b))
            .then(a.dist_sq.total_cmp(&b.dist_sq))
            .then(a.id.cmp(&b.id))
    });
    (line, caster)
}

/// Is a bearing on the screen line? The reference kept a party member 6 yalms to the
/// caster's left but dropped one 7 yalms left, while on the right it kept one 15 yalms
/// out. In Kuluu's camera, 4 yalms behind the caster, that is a cut between 56 and
/// 60 degrees on the left. The right limit is the quarter turn behind which an actor
/// is off the camera plane (docs/st-cursor-ring-and-bm-paired-observations-implement-08ef-w16-20261219.json).
fn screen_reach(bearing: f32) -> bool {
    if bearing <= std::f32::consts::FRAC_PI_2 {
        return true;
    }
    std::f32::consts::TAU - bearing <= SCREEN_RING_LEFT_ARC
}

/// Left limit of the screen line, in radians from the camera axis.
pub const SCREEN_RING_LEFT_ARC: f32 = 1.0;

/// The typed `<st>` Tab ring. The reference walked the actors left to right on
/// screen and wrapped from the right end to the left, leaving the caster out:
/// the first Tab goes to the first actor right of the caster, Shift-Tab to the
/// first one left of it.
pub fn cycle_screen_ring(
    flags: TargetFlags,
    from: Option<u32>,
    entities: &[SubTargetEntity],
    reverse: bool,
) -> Option<u32> {
    let (line, caster) = screen_line(flags, entities);
    if line.is_empty() {
        return None;
    }
    let n = line.len();
    if let Some(i) = from.and_then(|id| line.iter().position(|e| e.id == id)) {
        let next = if reverse {
            (i + n - 1) % n
        } else {
            (i + 1) % n
        };
        return Some(line[next].id);
    }
    let at = caster.map_or((0.0, 1), screen_slot);
    let right_of = |e: &&SubTargetEntity| slot_cmp(screen_slot(e), at).is_gt();
    let pick = if reverse {
        line.iter().rposition(|e| !right_of(e)).unwrap_or(n - 1)
    } else {
        line.iter().position(right_of).unwrap_or(0)
    };
    Some(line[pick].id)
}

/// One bound Target Cursor Left or Right press on a typed `<st>` cursor. The
/// reference steps along the same left-to-right line as Tab without wrapping: a press
/// past either end goes to the caster, and from the caster the first actor on that
/// side is the next one. With nobody on that side the cursor stays on the caster.
pub fn step_screen_side(
    flags: TargetFlags,
    from: Option<u32>,
    entities: &[SubTargetEntity],
    left: bool,
) -> Option<u32> {
    let (line, caster) = screen_line(flags, entities);
    let home = caster.map(|c| c.id);
    if let Some(i) = from.and_then(|id| line.iter().position(|e| e.id == id)) {
        let step = if left { i.checked_sub(1) } else { Some(i + 1) };
        return Some(step.and_then(|j| line.get(j)).map_or(home?, |e| e.id));
    }
    let at = caster.map_or((0.0, 1), screen_slot);
    let side = if left {
        line.iter()
            .rev()
            .find(|e| slot_cmp(screen_slot(e), at).is_lt())
    } else {
        line.iter().find(|e| slot_cmp(screen_slot(e), at).is_gt())
    };
    side.map(|e| e.id).or(home)
}

/// TARGETTYPE bitmask for the pending action. Weapon skills are always
/// enemy-targeted (LSB has no WS valid-target table); items fall back to
/// SELF when unknown, matching retail's default for usable items.
pub fn action_flags(action: SubTargetAction) -> TargetFlags {
    match action {
        SubTargetAction::Spell(id) => {
            ffxi_vocab::valid_target::spell(id).unwrap_or(TargetFlags(TargetFlags::SELF))
        }
        SubTargetAction::Ability(id) => {
            ffxi_vocab::valid_target::ability(id).unwrap_or(TargetFlags(TargetFlags::SELF))
        }
        SubTargetAction::WeaponSkill(_)
        | SubTargetAction::MonsterSkill(_)
        | SubTargetAction::Ranged => TargetFlags(TargetFlags::ENEMY),
        SubTargetAction::Item { .. } => TargetFlags(TargetFlags::SELF),
        // "Switch Target" re-engages, and the server's engage only accepts an
        // ENEMY-valid target (vendor/server/src/map/ai/controllers/
        // player_controller.cpp CPlayerController::Engage), so the picker
        // filters to mobs and enemy pets; range/claim rejections still land
        // on confirm.
        SubTargetAction::PickSub | SubTargetAction::TypedAttack => TargetFlags(TargetFlags::ENEMY),
        // Read statically, not observed: the engaged Check row asks for an
        // enemy only (`FFXiMain.dll` 30261102_0 VA 0x1012CC80).
        SubTargetAction::Check => TargetFlags(TargetFlags::ENEMY),
        // The 2026-11-11 root Trade survey picked the nearby player Surveynat,
        // so the picker offers both players and NPCs.
        SubTargetAction::Trade { .. } => TargetFlags(TargetFlags::NPC | TargetFlags::PLAYER),
        // `/check <st>` offered self, NPCs and monsters (kuluu-next-1yjl.30).
        SubTargetAction::HeldLine => TargetFlags(
            TargetFlags::SELF
                | TargetFlags::PLAYER_PARTY
                | TargetFlags::PLAYER_ALLIANCE
                | TargetFlags::PLAYER
                | TargetFlags::NPC
                | TargetFlags::ENEMY,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ent(id: u32, dist: f32) -> SubTargetEntity {
        SubTargetEntity {
            id,
            is_self: false,
            is_pc: false,
            is_party: false,
            is_alliance: false,
            is_enemy: false,
            is_npc: false,
            is_own_pet: false,
            is_dead: false,
            dist_sq: dist * dist,
            bearing: 0.0,
            ahead: true,
            in_range: dist <= SUB_TARGET_RANGE,
            drawn: true,
        }
    }

    fn at(id: u32, dist: f32, degrees: f32) -> SubTargetEntity {
        SubTargetEntity {
            bearing: degrees.to_radians(),
            ahead: true,
            is_npc: true,
            ..ent(id, dist)
        }
    }

    fn me() -> SubTargetEntity {
        SubTargetEntity {
            id: 1,
            is_self: true,
            is_pc: true,
            is_party: true,
            is_alliance: true,
            ..ent(1, 0.0)
        }
    }

    fn mob(id: u32, dist: f32) -> SubTargetEntity {
        SubTargetEntity {
            is_enemy: true,
            ..ent(id, dist)
        }
    }

    #[test]
    fn a_self_only_mask_seeds_on_self_past_a_targeted_mob() {
        // A SELF-only action (Boost, Mighty Strikes) prompts with the cursor
        // seeded on the player even while a mob is the current target
        // (record: "Menu actions always confirm through the sub-target
        // cursor").
        let flags = TargetFlags(TargetFlags::SELF);
        let ents = [me(), mob(7, 5.0)];
        assert_eq!(initial_candidate(flags, Some(7), &ents), Some(1));
    }

    #[test]
    fn a_token_cursor_leaves_a_hostile_target_for_the_caster() {
        let flags = action_flags(SubTargetAction::HeldLine);
        let friend = SubTargetEntity {
            is_pc: true,
            ..ent(9, 4.0)
        };
        let ents = [me(), mob(10, 5.0), friend];
        assert_eq!(token_start_target(flags, Some(10), &ents), Some(1));
        assert_eq!(token_start_target(flags, Some(9), &ents), Some(9));
        assert_eq!(token_start_target(flags, None, &ents), None);
        // `<stnpc>` has no caster among its candidates.
        assert_eq!(token_start_target(flags, Some(10), &ents[1..]), Some(10));
    }

    #[test]
    fn cure_defaults_to_self_without_target() {
        let flags = TargetFlags(TargetFlags::SELF | TargetFlags::PLAYER_PARTY);
        let ents = [me(), mob(10, 5.0)];
        assert_eq!(initial_candidate(flags, None, &ents), Some(1));
    }

    #[test]
    fn enemy_action_keeps_current_target() {
        let flags = TargetFlags(TargetFlags::ENEMY);
        let ents = [me(), mob(10, 20.0), mob(11, 5.0)];
        assert_eq!(initial_candidate(flags, Some(10), &ents), Some(10));
    }

    #[test]
    fn enemy_action_falls_back_to_nearest_mob() {
        let flags = TargetFlags(TargetFlags::ENEMY);
        let ents = [me(), mob(10, 20.0), mob(11, 5.0)];
        assert_eq!(initial_candidate(flags, None, &ents), Some(11));
        // Self is never a candidate for enemy-only actions.
        assert!(!entity_valid(flags, &me()));
    }

    #[test]
    fn out_of_range_mob_is_invalid() {
        let flags = TargetFlags(TargetFlags::ENEMY);
        assert!(!entity_valid(flags, &mob(10, 51.0)));
        assert!(entity_valid(flags, &mob(10, 49.0)));
    }

    #[test]
    fn dead_pc_only_valid_for_raise_like_flags() {
        let corpse = SubTargetEntity {
            is_pc: true,
            is_dead: true,
            ..ent(7, 3.0)
        };
        assert!(entity_valid(TargetFlags(TargetFlags::PLAYER_DEAD), &corpse));
        assert!(!entity_valid(
            TargetFlags(TargetFlags::PLAYER_PARTY),
            &corpse
        ));
    }

    #[test]
    fn cycle_wraps_in_distance_order_at_equal_bearing() {
        let flags = TargetFlags(TargetFlags::ENEMY);
        let ents = [me(), mob(10, 20.0), mob(11, 5.0), mob(12, 30.0)];
        // order: 11, 10, 12
        assert_eq!(cycle_candidate(flags, Some(11), &ents, false), Some(10));
        assert_eq!(cycle_candidate(flags, Some(12), &ents, false), Some(11));
        assert_eq!(cycle_candidate(flags, Some(11), &ents, true), Some(12));
        assert_eq!(cycle_candidate(flags, None, &ents, false), Some(11));
    }

    #[test]
    fn cycle_sweeps_the_view_clockwise_from_straight_ahead() {
        // The reference's order: nearest the centre line on the right first,
        // then round to the left, whatever the distances.
        let flags = TargetFlags(TargetFlags::NPC);
        let ents = [at(10, 9.0, 320.0), at(11, 25.8, 10.0), at(12, 13.0, 45.0)];
        assert_eq!(cycle_candidate(flags, None, &ents, false), Some(11));
        assert_eq!(cycle_candidate(flags, Some(11), &ents, false), Some(12));
        assert_eq!(cycle_candidate(flags, Some(12), &ents, false), Some(10));
        assert_eq!(cycle_candidate(flags, Some(10), &ents, false), Some(11));
    }

    #[test]
    fn shift_tab_runs_the_cycle_backwards_from_the_last_candidate() {
        let flags = TargetFlags(TargetFlags::NPC);
        let ents = [at(10, 9.0, 320.0), at(11, 25.8, 10.0), at(12, 13.0, 45.0)];
        assert_eq!(cycle_candidate(flags, None, &ents, true), Some(10));
        assert_eq!(cycle_candidate(flags, Some(10), &ents, true), Some(12));
        assert_eq!(cycle_candidate(flags, Some(11), &ents, true), Some(10));
    }

    #[test]
    fn candidates_behind_the_camera_leave_the_cycle_while_others_remain() {
        let flags = TargetFlags(TargetFlags::NPC);
        let ents = [at(10, 5.0, 170.0), at(11, 20.0, 30.0), at(12, 7.0, 200.0)];
        assert_eq!(cycle_candidate(flags, None, &ents, false), Some(11));
        assert_eq!(cycle_candidate(flags, Some(11), &ents, false), Some(11));
        // With nothing ahead the cycle keeps every candidate.
        let behind = [at(10, 5.0, 170.0), at(12, 7.0, 200.0)];
        assert_eq!(cycle_candidate(flags, None, &behind, false), Some(10));
        assert_eq!(cycle_candidate(flags, Some(10), &behind, false), Some(12));
    }

    /// The reference's `<stnpc>` ring held only actors in the view.
    #[test]
    fn an_undrawn_actor_leaves_the_cycle_unless_the_cursor_is_on_it() {
        let flags = TargetFlags(TargetFlags::NPC);
        let hidden = SubTargetEntity {
            drawn: false,
            ..at(11, 25.8, 10.0)
        };
        let ents = [at(10, 9.0, 320.0), hidden, at(12, 13.0, 45.0)];
        assert_eq!(cycle_candidate(flags, None, &ents, false), Some(12));
        assert_eq!(cycle_candidate(flags, Some(12), &ents, false), Some(10));
        assert_eq!(cycle_candidate(flags, Some(10), &ents, false), Some(12));
        assert_eq!(cycle_candidate(flags, Some(11), &ents, false), Some(12));
    }

    #[test]
    fn cycle_with_no_valid_entities_is_none() {
        let flags = TargetFlags(TargetFlags::ENEMY);
        let ents = [me()];
        assert_eq!(cycle_candidate(flags, None, &ents, false), None);
    }

    #[test]
    fn switch_target_is_enemy_only() {
        let flags = action_flags(SubTargetAction::PickSub);
        let pc = SubTargetEntity {
            is_pc: true,
            is_party: true,
            ..ent(7, 3.0)
        };
        let npc = SubTargetEntity {
            is_npc: true,
            ..ent(8, 3.0)
        };
        assert!(entity_valid(flags, &mob(10, 5.0)));
        assert!(!entity_valid(flags, &me()));
        assert!(!entity_valid(flags, &pc));
        assert!(!entity_valid(flags, &npc));
    }

    #[test]
    fn own_pet_is_valid_only_for_pet_flagged_actions() {
        let pet = SubTargetEntity {
            is_own_pet: true,
            ..ent(9, 3.0)
        };
        assert!(
            entity_valid(
                ffxi_vocab::valid_target::ability(72).expect("Sic present"),
                &pet
            ),
            "Sic (72) carries the PET bit"
        );
        assert!(
            !entity_valid(
                ffxi_vocab::valid_target::ability(35).expect("Provoke present"),
                &pet
            ),
            "Provoke (35) does not carry the PET bit"
        );
        assert!(
            !entity_valid(action_flags(SubTargetAction::PickSub), &pet),
            "Switch Target is ENEMY-only: the own pet is not a re-engage target"
        );
    }

    #[test]
    fn ws_is_enemy_only_and_unknown_item_self_only() {
        assert!(action_flags(SubTargetAction::WeaponSkill(1)).can_target_enemy());
        assert!(action_flags(SubTargetAction::Item {
            container: 0,
            index: 0,
            item_no: 4096
        })
        .is_self_only());
    }

    #[test]
    fn the_start_skips_actors_behind_the_player() {
        let behind = SubTargetEntity {
            ahead: false,
            ..mob(2, 1.0)
        };
        let ents = [behind, mob(3, 13.4), mob(4, 15.0)];
        let flags = TargetFlags(TargetFlags::ENEMY);
        assert_eq!(initial_candidate(flags, None, &ents), Some(3));
        assert_eq!(initial_candidate(flags, None, &ents[..1]), None);
    }

    fn actor(id: u32, bearing_deg: f32) -> SubTargetEntity {
        SubTargetEntity {
            bearing: bearing_deg.rem_euclid(360.0).to_radians(),
            ahead: true,
            is_npc: true,
            ..ent(id, 10.0)
        }
    }

    /// Caster dead ahead, a mob 10 degrees left and one 10 right, a party member 30 left.
    fn line_up() -> [SubTargetEntity; 4] {
        [
            SubTargetEntity {
                bearing: 0.0,
                ..me()
            },
            SubTargetEntity {
                is_npc: false,
                is_pc: true,
                is_party: true,
                ..actor(2, -30.0)
            },
            actor(3, -10.0),
            actor(4, 10.0),
        ]
    }

    #[test]
    fn tab_walks_the_screen_line_from_the_caster_and_wraps() {
        let flags = TargetFlags(TargetFlags::SELF | TargetFlags::PLAYER_PARTY | TargetFlags::NPC);
        let ents = line_up();
        let tab = |from, rev| cycle_screen_ring(flags, from, &ents, rev);
        // From the caster: first actor right of it, then wrap to the far left.
        assert_eq!(tab(Some(1), false), Some(4));
        assert_eq!(tab(Some(4), false), Some(2));
        assert_eq!(tab(Some(2), false), Some(3));
        assert_eq!(tab(Some(3), false), Some(4));
        // Shift-Tab from the caster: first actor left of it.
        assert_eq!(tab(Some(1), true), Some(3));
        assert_eq!(tab(Some(3), true), Some(2));
        assert_eq!(tab(Some(2), true), Some(4));
    }

    #[test]
    fn side_keys_step_along_the_line_and_fall_to_the_caster_at_the_ends() {
        let flags = TargetFlags(TargetFlags::SELF | TargetFlags::PLAYER_PARTY | TargetFlags::NPC);
        let ents = line_up();
        let go = |from, left| step_screen_side(flags, from, &ents, left);
        assert_eq!(go(Some(1), true), Some(3));
        assert_eq!(go(Some(3), true), Some(2));
        assert_eq!(go(Some(2), true), Some(1));
        assert_eq!(go(Some(1), false), Some(4));
        assert_eq!(go(Some(4), false), Some(1));
        // From a non-caster, the opposite key retraces.
        assert_eq!(go(Some(3), false), Some(4));
        assert_eq!(go(Some(4), true), Some(3));
    }

    #[test]
    fn side_keys_stay_on_the_caster_with_nobody_on_that_side() {
        let flags = TargetFlags(TargetFlags::SELF | TargetFlags::NPC);
        let ents = [
            SubTargetEntity {
                bearing: 0.0,
                ..me()
            },
            actor(3, -10.0),
        ];
        assert_eq!(step_screen_side(flags, Some(1), &ents, false), Some(1));
    }

    #[test]
    fn a_mob_level_with_the_caster_is_left_of_it_and_a_player_right() {
        let flags = TargetFlags(TargetFlags::SELF | TargetFlags::PLAYER_PARTY | TargetFlags::NPC);
        let ents = [
            SubTargetEntity {
                bearing: 0.0,
                ..me()
            },
            actor(3, 0.0),
            SubTargetEntity {
                is_npc: false,
                is_pc: true,
                is_party: true,
                ..actor(2, 0.0)
            },
        ];
        assert_eq!(step_screen_side(flags, Some(1), &ents, true), Some(3));
        assert_eq!(step_screen_side(flags, Some(1), &ents, false), Some(2));
    }

    #[test]
    fn an_actor_far_off_the_left_edge_leaves_the_line() {
        let flags = TargetFlags(TargetFlags::SELF | TargetFlags::PLAYER_PARTY | TargetFlags::NPC);
        let ents = [
            SubTargetEntity {
                bearing: 0.0,
                ..me()
            },
            actor(3, -70.0),
            actor(4, 70.0),
        ];
        assert_eq!(cycle_screen_ring(flags, Some(1), &ents, false), Some(4));
        assert_eq!(cycle_screen_ring(flags, Some(4), &ents, false), Some(4));
    }
}
