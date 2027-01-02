//! The lines that the client prints when a row of the Magic or Abilities lists
//! cannot be used. It answers from its own state and sends nothing, and the list
//! stays open. The order and the numbers are in
//! docs/charts/chat-client-side-lines.md#refusals-of-the-magic-and-ability-lists.

use super::*;
use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
use ffxi_proto::decode::animation;
use kuluu_render::input_mode::SubTargetAction;

/// The spell ids that call an alter ego.
const TRUST_SPELLS: std::ops::RangeInclusive<u16> = 0x380..=0x3ff;
/// A weapon skill needs this much TP.
const WEAPON_SKILL_TP: u16 = 1000;
/// The command kinds of sambas, waltzes, jigs and steps, which cost TP.
const DANCE_KINDS: [u8; 4] = [11, 12, 13, 16];
/// The command kinds of the Blood Pacts, which cost MP.
const PACT_KINDS: [u8; 2] = [6, 10];
/// The command kinds of Quick Draw shots, Stratagems and Ready moves, which
/// spend charges.
const CHARGE_KINDS: [u8; 3] = [9, 15, 18];
const SAMBA_KIND: u8 = 11;
const WALTZ_KIND: u8 = 12;
// Status effect ids (server contract: LSB `data/status_effects.yaml`).
const MANAFONT: u16 = 47;
const TRANCE: u16 = 376;
const SABER_DANCE: u16 = 410;
const FAN_DANCE: u16 = 411;

pub(super) fn line(entry: u16) -> CommandFeedbackEmitted {
    CommandFeedbackEmitted(CommandFeedback::game_message(
        MessageResource::Errors,
        entry,
    ))
}

/// The player's state, which both lists test before the row itself.
pub(super) fn by_state(snapshot: &SceneSnapshot) -> Option<u16> {
    let status = snapshot.self_server_status;
    if snapshot.self_mount.is_some() {
        Some(error_message::WHILE_MOUNTED)
    } else if status == animation::HEALING {
        Some(error_message::WHILE_HEALING)
    } else if status == animation::SIT || animation::chair_index(status).is_some() {
        Some(error_message::WHILE_SITTING)
    } else if snapshot.self_in_mog_house() {
        Some(error_message::CANNOT_USE_HERE)
    } else {
        None
    }
}

/// A mount row while the wait after the last mount runs. `now` is on the
/// clock of the recast expiries.
pub(super) fn by_mount_wait(snapshot: &SceneSnapshot, now: u32) -> Option<u16> {
    snapshot
        .ability_recasts
        .iter()
        .any(|&(group, expiry)| {
            group == ffxi_proto::decode::AbilRecast::MOUNT_RECAST_GROUP && expiry > now
        })
        .then_some(error_message::WAIT_BEFORE_MOUNTING)
}

/// The costs and kinds of an ability row that its refusal reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AbilityRefusalRow {
    /// A job ability, a pet command or the group row that opens a list. A row
    /// without a metadata record has no kind and no costs.
    Ability {
        ability: u16,
        kind: Option<u8>,
        /// The command kind that a group row lists.
        members: Option<u8>,
        mp: u16,
        tp: u16,
    },
    WeaponSkill,
    MonsterSkill {
        tp: u16,
    },
    Mount,
    /// A trait, which is refused without being drawn dim.
    Trait,
}

/// Reads the row whose action holds `id` in the list of `category`.
pub(super) fn ability_refusal_row(
    category: AbilityCategory,
    monster: bool,
    id: u16,
    art: &CatalogueArtAccess,
) -> AbilityRefusalRow {
    match category {
        AbilityCategory::Traits => AbilityRefusalRow::Trait,
        AbilityCategory::Mount => AbilityRefusalRow::Mount,
        AbilityCategory::Weapon if monster => AbilityRefusalRow::MonsterSkill {
            tp: monster::skill_tp_cost(art, id),
        },
        AbilityCategory::Weapon => AbilityRefusalRow::WeaponSkill,
        _ => {
            let record = id
                .checked_add(JOB_ORDINAL_BASE)
                .map(CatalogueCommandMetadataId);
            let kinds = record.and_then(|record| art.command_kinds(record));
            let (mp, tp) = record
                .and_then(|record| art.command_costs(record))
                .unwrap_or_default();
            AbilityRefusalRow::Ability {
                ability: id,
                kind: kinds.map(|(kind, _)| kind),
                members: kinds.and_then(|(_, members)| members),
                mp,
                tp,
            }
        }
    }
}

/// The error line of a row of the Abilities lists that cannot be used. The
/// same answer draws the row dim. `now` is on the clock of the recast expiries.
pub(super) fn by_ability_row(
    snapshot: &SceneSnapshot,
    row: AbilityRefusalRow,
    now: u32,
) -> Option<u16> {
    if row == AbilityRefusalRow::Trait {
        return None;
    }
    by_state(snapshot).or_else(|| match row {
        AbilityRefusalRow::Trait => None,
        AbilityRefusalRow::Mount => by_mount_wait(snapshot, now),
        AbilityRefusalRow::WeaponSkill => (!in_battle(snapshot))
            .then_some(error_message::ONLY_DURING_BATTLE)
            .or_else(|| by_weapon_skill_tp(snapshot)),
        // The monipulator's home refuses its skills as a Mog House does.
        AbilityRefusalRow::MonsterSkill { tp } => (snapshot.zone_id
            == Some(crate::view_native::text_input::monstrosity_edit::FERETORY_ZONE))
        .then_some(error_message::CANNOT_USE_HERE)
        .or_else(|| by_tp(snapshot, tp)),
        AbilityRefusalRow::Ability {
            ability,
            kind,
            members,
            mp,
            tp,
        } => members
            .and_then(|members| by_stance(snapshot, members))
            .or_else(|| by_recast(snapshot, ability, kind, members, now))
            .or_else(|| by_pact_mp(snapshot, kind?, mp))
            .or_else(|| by_dance_tp(snapshot, kind?, tp)),
    })
}

/// Which `rows` of a list of `category` draw dim.
pub(super) fn dim_ability_rows(
    snapshot: &SceneSnapshot,
    rows: &[MenuProviderRow],
    category: AbilityCategory,
    monster: bool,
    art: &CatalogueArtAccess,
    now: u32,
) -> Vec<bool> {
    rows.iter()
        .map(|row| {
            row_ability(row)
                .map(|id| ability_refusal_row(category, monster, id, art))
                .and_then(|row| by_ability_row(snapshot, row, now))
                .is_some()
        })
        .collect()
}

/// An ability that waits for its recast or for a charge. A Blood Pact is not
/// tested. The group rows of the charge lists have a recast of their own that
/// no use starts, so a spent charge refuses the members alone.
fn by_recast(
    snapshot: &SceneSnapshot,
    ability: u16,
    kind: Option<u8>,
    members: Option<u8>,
    now: u32,
) -> Option<u16> {
    let untested = kind.is_some_and(|kind| PACT_KINDS.contains(&kind))
        || members.is_some_and(|members| CHARGE_KINDS.contains(&members));
    (!untested && unavailable_secs(snapshot, ability, now).is_some())
        .then_some(error_message::ABILITY_ON_RECAST)
}

fn in_battle(snapshot: &SceneSnapshot) -> bool {
    crate::view_native::slash_commands::self_in_battle(
        match snapshot.current_goal {
            Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. }) => Some(target_id),
            _ => None,
        },
        snapshot.self_char_id,
        &snapshot.entities,
        snapshot.self_server_status == animation::ATTACK,
    )
}

/// A Blue Magic spell row that is not among the set spells, after its MP test.
/// An unknown selection refuses nothing.
pub(super) fn by_blue_set(snapshot: &SceneSnapshot, id: u16) -> Option<u16> {
    let jobs = snapshot.received_clistatus_jobs?;
    (blue_spell_set(snapshot, id, jobs) == Ok(Some(false)))
        .then_some(error_message::BLUE_SPELL_NOT_SET)
}

/// A group row whose dances the active stance shuts off: waltzes under Saber
/// Dance and sambas under Fan Dance.
pub(super) fn by_stance(snapshot: &SceneSnapshot, member_kind: u8) -> Option<u16> {
    let stance = match member_kind {
        WALTZ_KIND => SABER_DANCE,
        SAMBA_KIND => FAN_DANCE,
        _ => return None,
    };
    snapshot
        .status_icons
        .contains(&stance)
        .then_some(error_message::STANCE_SHUTS_OFF_DANCE)
}

/// A Blood Pact row whose MP cost is not held. Manafont waives the cost.
pub(super) fn by_pact_mp(snapshot: &SceneSnapshot, kind: u8, cost: u16) -> Option<u16> {
    let short = PACT_KINDS.contains(&kind)
        && !snapshot.status_icons.contains(&MANAFONT)
        && self_mp(snapshot).is_some_and(|mp| mp < u32::from(cost));
    short.then_some(error_message::NOT_ENOUGH_MP)
}

/// A dance row whose TP cost is not held. Trance waives the cost.
pub(super) fn by_dance_tp(snapshot: &SceneSnapshot, kind: u8, cost: u16) -> Option<u16> {
    (DANCE_KINDS.contains(&kind) && !snapshot.status_icons.contains(&TRANCE))
        .then(|| by_tp(snapshot, cost))
        .flatten()
}

/// A row whose TP cost is not held. Unknown TP refuses nothing.
fn by_tp(snapshot: &SceneSnapshot, cost: u16) -> Option<u16> {
    (self_tp(snapshot)? < u32::from(cost)).then_some(error_message::NOT_ENOUGH_TP)
}

/// A spell row, before its MP test. `job_refuses` is the job and level rule.
pub(super) fn by_spell(snapshot: &SceneSnapshot, id: u16, job_refuses: bool) -> Option<u16> {
    by_state(snapshot).or_else(|| {
        if spell_next(snapshot, id).is_some_and(|seconds| seconds > 0) {
            Some(if TRUST_SPELLS.contains(&id) {
                error_message::TRUST_NOT_NOW
            } else {
                error_message::SPELL_ON_RECAST
            })
        } else {
            job_refuses.then_some(error_message::WRONG_JOB_OR_LEVEL)
        }
    })
}

/// A weapon skill row below the TP that every weapon skill needs. Unknown TP
/// refuses nothing.
pub(super) fn by_weapon_skill_tp(snapshot: &SceneSnapshot) -> Option<u16> {
    by_tp(snapshot, WEAPON_SKILL_TP)
}

fn self_tp(snapshot: &SceneSnapshot) -> Option<u32> {
    let own = snapshot
        .self_vitals_ready
        .then(|| {
            snapshot
                .party
                .iter()
                .find(|member| Some(member.id) == snapshot.self_char_id)
        })
        .flatten()?;
    Some(own.tp)
}

/// A row whose target cursor finds nobody to start on.
pub(super) fn by_target(
    scene: &SceneState,
    action: kuluu_render::hud::menu::DynamicMenuAction,
    target: Option<u32>,
) -> Option<u16> {
    let action = sub_target_action_for(action)?;
    let entry = match action {
        SubTargetAction::Spell(_) => error_message::NO_SPELL_TARGET,
        SubTargetAction::Ability(_)
        | SubTargetAction::WeaponSkill(_)
        | SubTargetAction::MonsterSkill(_) => error_message::NO_ABILITY_TARGET,
        _ => return None,
    };
    crate::view_native::target_selection::sub_target::starting_candidate(action, target, scene)
        .is_none()
        .then_some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_of_the_player_comes_before_the_row() {
        let with = |status| SceneSnapshot {
            self_server_status: status,
            ..Default::default()
        };
        for (status, entry) in [
            (0, None),
            (animation::HEALING, Some(error_message::WHILE_HEALING)),
            (animation::SIT, Some(error_message::WHILE_SITTING)),
            (
                animation::SITCHAIR_FIRST,
                Some(error_message::WHILE_SITTING),
            ),
        ] {
            assert_eq!(by_state(&with(status)), entry, "{status}");
        }
        assert_eq!(
            by_spell(&with(animation::HEALING), 1, true),
            Some(error_message::WHILE_HEALING)
        );
        assert_eq!(
            by_spell(&with(0), 1, true),
            Some(error_message::WRONG_JOB_OR_LEVEL)
        );
        assert_eq!(by_spell(&with(0), 1, false), None);
    }

    #[test]
    fn a_mount_waits_while_its_recast_runs() {
        let group = ffxi_proto::decode::AbilRecast::MOUNT_RECAST_GROUP;
        let snapshot = SceneSnapshot {
            ability_recasts: vec![(group, 100)],
            ..Default::default()
        };
        assert_eq!(
            by_mount_wait(&snapshot, 40),
            Some(error_message::WAIT_BEFORE_MOUNTING)
        );
        assert_eq!(by_mount_wait(&snapshot, 100), None);
        assert_eq!(by_mount_wait(&SceneSnapshot::default(), 40), None);
    }

    #[test]
    fn a_stance_shuts_off_its_dance_group() {
        let with = |status| SceneSnapshot {
            status_icons: vec![status],
            ..Default::default()
        };
        let refused = Some(error_message::STANCE_SHUTS_OFF_DANCE);
        assert_eq!(by_stance(&with(SABER_DANCE), WALTZ_KIND), refused);
        assert_eq!(by_stance(&with(FAN_DANCE), SAMBA_KIND), refused);
        assert_eq!(by_stance(&with(SABER_DANCE), SAMBA_KIND), None);
        assert_eq!(by_stance(&with(FAN_DANCE), 13), None);
    }

    fn ability(ability: u16, kind: u8, members: Option<u8>, mp: u16, tp: u16) -> AbilityRefusalRow {
        AbilityRefusalRow::Ability {
            ability,
            kind: Some(kind),
            members,
            mp,
            tp,
        }
    }

    #[test]
    fn a_recast_refuses_an_ability_but_not_a_pact() {
        const PROVOKE: u16 = 35;
        let group = ffxi_vocab::recast::ability_recast_id(PROVOKE).unwrap();
        let mut snapshot = with_vitals(500, 3000, vec![]);
        snapshot.ability_recasts = vec![(group, 100)];
        let plain = ability(PROVOKE, 1, None, 0, 0);
        assert_eq!(
            by_ability_row(&snapshot, plain, 40),
            Some(error_message::ABILITY_ON_RECAST)
        );
        assert_eq!(by_ability_row(&snapshot, plain, 100), None);
        // A group with a recast of its own is refused, a charge group is not.
        let rolls = ability(PROVOKE, 1, Some(8), 0, 0);
        assert!(by_ability_row(&snapshot, rolls, 40).is_some());
        for members in CHARGE_KINDS {
            let charges = ability(PROVOKE, 1, Some(members), 0, 0);
            assert_eq!(by_ability_row(&snapshot, charges, 40), None, "{members}");
        }
        for kind in PACT_KINDS {
            let pact = ability(PROVOKE, kind, None, 100, 0);
            assert_eq!(by_ability_row(&snapshot, pact, 40), None, "{kind}");
        }
    }

    #[test]
    fn the_state_and_the_stance_refuse_an_ability_before_its_recast_and_costs() {
        const PROVOKE: u16 = 35;
        let group = ffxi_vocab::recast::ability_recast_id(PROVOKE).unwrap();
        let mut snapshot = with_vitals(0, 0, vec![SABER_DANCE]);
        snapshot.ability_recasts = vec![(group, 100)];
        let waltzes = ability(PROVOKE, 1, Some(WALTZ_KIND), 0, 0);
        assert_eq!(
            by_ability_row(&snapshot, waltzes, 40),
            Some(error_message::STANCE_SHUTS_OFF_DANCE)
        );
        let waltz = ability(PROVOKE, WALTZ_KIND, None, 0, 200);
        assert_eq!(
            by_ability_row(&snapshot, waltz, 40),
            Some(error_message::ABILITY_ON_RECAST)
        );
        assert_eq!(
            by_ability_row(&snapshot, waltz, 100),
            Some(error_message::NOT_ENOUGH_TP)
        );
        snapshot.self_server_status = animation::HEALING;
        for row in [
            waltz,
            waltzes,
            AbilityRefusalRow::Mount,
            AbilityRefusalRow::WeaponSkill,
            AbilityRefusalRow::MonsterSkill { tp: 500 },
        ] {
            assert_eq!(
                by_ability_row(&snapshot, row, 40),
                Some(error_message::WHILE_HEALING),
                "{row:?}"
            );
        }
        assert_eq!(
            by_ability_row(&snapshot, AbilityRefusalRow::Trait, 40),
            None
        );
    }

    #[test]
    fn a_weapon_skill_needs_battle_before_tp() {
        let row = AbilityRefusalRow::WeaponSkill;
        let mut snapshot = with_vitals(0, 999, vec![]);
        assert_eq!(
            by_ability_row(&snapshot, row, 0),
            Some(error_message::ONLY_DURING_BATTLE)
        );
        snapshot.self_server_status = animation::ATTACK;
        assert_eq!(
            by_ability_row(&snapshot, row, 0),
            Some(error_message::NOT_ENOUGH_TP)
        );
        let mut ready = with_vitals(0, 1000, vec![]);
        ready.self_server_status = animation::ATTACK;
        assert_eq!(by_ability_row(&ready, row, 0), None);
    }

    /// Trance does not waive the cost of a monster skill.
    #[test]
    fn a_monster_skill_needs_the_tp_of_its_own_record() {
        let refused = Some(error_message::NOT_ENOUGH_TP);
        for (held, cost, expected) in [
            (799, 800, refused),
            (800, 800, None),
            (1000, 1500, refused),
            (0, 0, None),
        ] {
            let snapshot = with_vitals(0, held, vec![TRANCE]);
            let row = AbilityRefusalRow::MonsterSkill { tp: cost };
            assert_eq!(by_ability_row(&snapshot, row, 0), expected, "{held}/{cost}");
        }
        let mut home = with_vitals(0, 3000, vec![]);
        home.zone_id = Some(crate::view_native::text_input::monstrosity_edit::FERETORY_ZONE);
        assert_eq!(
            by_ability_row(&home, AbilityRefusalRow::MonsterSkill { tp: 0 }, 0),
            Some(error_message::CANNOT_USE_HERE)
        );
    }

    fn with_vitals(mp: u32, tp: u32, status_icons: Vec<u16>) -> SceneSnapshot {
        SceneSnapshot {
            self_char_id: Some(7),
            self_vitals_ready: true,
            status_icons,
            party: vec![kuluu_snapshot::PartyMember {
                id: 7,
                act_index: 0,
                name: None,
                hp: 1,
                mp,
                tp,
                hp_pct: 100,
                mp_pct: 100,
                zone_no: 231,
                main_job: 19,
                main_job_lv: 75,
                sub_job: 0,
                sub_job_lv: 0,
                is_party_leader: false,
                is_alliance_leader: false,
                party_no: 0,
                is_level_sync: false,
                in_mog_house: false,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn a_blood_pact_needs_its_mp_unless_manafont() {
        let refused = Some(error_message::NOT_ENOUGH_MP);
        assert_eq!(by_pact_mp(&with_vitals(10, 0, vec![]), 6, 11), refused);
        assert_eq!(by_pact_mp(&with_vitals(11, 0, vec![]), 10, 11), None);
        assert_eq!(by_pact_mp(&with_vitals(0, 0, vec![MANAFONT]), 6, 11), None);
        assert_eq!(by_pact_mp(&with_vitals(0, 0, vec![]), 1, 11), None);
    }

    #[test]
    fn a_dance_needs_its_tp_unless_trance() {
        let refused = Some(error_message::NOT_ENOUGH_TP);
        assert_eq!(by_dance_tp(&with_vitals(0, 99, vec![]), 11, 100), refused);
        assert_eq!(by_dance_tp(&with_vitals(0, 100, vec![]), 12, 100), None);
        assert_eq!(by_dance_tp(&with_vitals(0, 0, vec![TRANCE]), 13, 100), None);
        assert_eq!(by_dance_tp(&with_vitals(0, 0, vec![]), 1, 100), None);
        assert_eq!(by_dance_tp(&SceneSnapshot::default(), 11, 100), None);
    }

    #[test]
    fn an_unknown_blue_magic_selection_refuses_nothing() {
        assert_eq!(by_blue_set(&SceneSnapshot::default(), 513), None);
    }

    #[test]
    fn unknown_tp_refuses_no_weapon_skill() {
        assert_eq!(by_weapon_skill_tp(&SceneSnapshot::default()), None);
    }

    #[test]
    fn a_weapon_skill_with_nobody_in_view_names_the_ability_target() {
        use kuluu_render::hud::menu::DynamicMenuAction;
        assert_eq!(
            by_target(
                &SceneState::default(),
                DynamicMenuAction::Weaponskill { skill_id: 1 },
                None
            ),
            Some(error_message::NO_ABILITY_TARGET)
        );
    }
}
