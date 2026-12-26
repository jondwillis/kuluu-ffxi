//! Client-side engage pre-checks. A claim held by another player is refused
//! locally, as the server would refuse it. Range is not checked: the reference
//! sends the attack at any distance and prints the server's reply
//! (docs/attack-range-reference-observations-20261221.json).
//! vendor/server/src/map/ai/controllers/player_controller.cpp
//! `CPlayerController::Engage`, entities/charentity.cpp `IsMobOwner`.

use bevy::prelude::Message;
use kuluu_snapshot::{Entity, PartyMember, Vec3};

use crate::view_native::command_surface::{basic_message, CommandFeedback, MessageResource};

/// The Attack key went down in world input. The owner of the engaged command
/// menu answers it.
#[derive(Message, Debug, Clone, Copy)]
pub struct AttackKeyPressed;

/// The Check key went down in world input.
#[derive(Message, Debug, Clone, Copy)]
pub struct CheckKeyPressed;

/// A command key that answers as its typed line does.
#[derive(Message, Debug, Clone, Copy)]
pub struct CommandKeyPressed(pub &'static str);

/// The server's engage range: Engage takes the target only while
/// `distance < 30`. Auto-target picks inside it; an attack is not gated on it.
pub const ENGAGE_RANGE: f32 = 30.0;

/// The server's engage-range test: `distance < 30`.
pub fn in_engage_range(target_pos: Vec3, self_pos: Vec3) -> bool {
    let dx = target_pos.x - self_pos.x;
    let dy = target_pos.y - self_pos.y;
    let dz = target_pos.z - self_pos.z;
    (dx * dx + dy * dy + dz * dz).sqrt() < ENGAGE_RANGE
}

/// The plain line for an attack on a target another player has claimed.
pub const CLAIMED_LINE: &str = "Cannot attack. Your target is already claimed.";

/// The install's battle message for a claimed target, as feedback for an
/// attack command.
pub fn claimed_feedback() -> CommandFeedback {
    CommandFeedback::game_message(MessageResource::Basic, basic_message::ALREADY_CLAIMED)
}

/// The chat mode of the cannot-attack line in the reference.
const CANNOT_ATTACK_CHAT_MODE: u8 = 141;

/// The refusal for an attack on a target that cannot be attacked. An NPC is
/// targetable but not attackable; the reference prints the basic message
/// "You cannot attack that target." in mode 141
/// (docs/key-assignment-paired-observations-survey-67d9-p18-20261205.json).
pub fn cannot_attack_feedback(target: &Entity) -> Option<CommandFeedback> {
    matches!(target.kind, kuluu_snapshot::EntityKind::Npc).then(|| {
        CommandFeedback::GameMessageInMode {
            log_mode: CANNOT_ATTACK_CHAT_MODE,
            resource: MessageResource::Basic,
            index: basic_message::CANNOT_ATTACK_TARGET,
            target_name: None,
        }
    })
}

/// The server's IsMobOwner rule mirrored locally: unclaimed, self, or an
/// owner in our party/alliance is ours to attack; anything else is claimed.
/// The claim id only rides CHAR_NPC (mobs), so PCs/NPCs pass by construction.
pub fn claimed_by_other(target: &Entity, self_char_id: Option<u32>, party: &[PartyMember]) -> bool {
    target.claim_id != 0
        && self_char_id.is_none_or(|self_id| target.claim_id != self_id)
        && !party.iter().any(|m| m.id == target.claim_id)
}

/// The claim is held by self or the party/alliance: ours to fight over.
pub fn claimed_by_party(target: &Entity, self_char_id: Option<u32>, party: &[PartyMember]) -> bool {
    target.claim_id != 0 && !claimed_by_other(target, self_char_id, party)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mob(id: u32, x: f32, y: f32, z: f32, claim_id: u32) -> Entity {
        Entity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Mob,
            name: Some(format!("Mob {id}")),
            pos: Vec3 { x, y, z },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: kuluu_snapshot::CharFlags::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    fn member(id: u32, party_no: u8) -> PartyMember {
        PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    const SELF: u32 = 0x0100_0001;
    const OTHER: u32 = 0x0100_0002;
    const PARTY: u32 = 0x0100_0003;
    const ALLIANCE: u32 = 0x0100_0004;
    const HERE: Vec3 = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    #[test]
    fn engage_range_ends_at_thirty_yalms() {
        assert!(in_engage_range(mob(1, 29.9, 0.0, 0.0, 0).pos, HERE));
        for (x, z) in [(30.0, 0.0), (35.0, 0.0), (0.0, -30.0), (20.0, 22.4)] {
            assert!(!in_engage_range(mob(1, x, 0.0, z, 0).pos, HERE), "{x}/{z}");
        }
    }

    #[test]
    fn claimed_by_a_stranger_is_foreign() {
        let t = mob(1, 10.0, 0.0, 0.0, OTHER);
        assert!(claimed_by_other(&t, Some(SELF), &[]));
    }

    #[test]
    fn claimed_by_self_or_party_or_alliance_passes() {
        for (claim, party) in [
            (SELF, vec![]),
            (PARTY, vec![member(PARTY, 0)]),
            (ALLIANCE, vec![member(PARTY, 0), member(ALLIANCE, 1)]),
        ] {
            let t = mob(1, 10.0, 0.0, 0.0, claim);
            assert!(
                !claimed_by_other(&t, Some(SELF), &party),
                "claim {claim:#x}"
            );
        }
    }

    #[test]
    fn unknown_self_id_treats_any_claim_as_foreign() {
        let t = mob(1, 10.0, 0.0, 0.0, OTHER);
        assert!(claimed_by_other(&t, None, &[]));
    }
}
