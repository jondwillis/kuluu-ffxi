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
const WEAPON_SKILL_TP: u32 = 1000;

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
    let own = snapshot
        .self_vitals_ready
        .then(|| {
            snapshot
                .party
                .iter()
                .find(|member| Some(member.id) == snapshot.self_char_id)
        })
        .flatten()?;
    (own.tp < WEAPON_SKILL_TP).then_some(error_message::NOT_ENOUGH_TP)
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
