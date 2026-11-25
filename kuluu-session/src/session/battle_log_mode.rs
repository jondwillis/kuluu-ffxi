//! The reference chat-log mode of a battle line.
//!
//! The battle message table carries no log mode. The reference derives one
//! from who acts on whom, and Config > Font Colors and Log use it to colour
//! and route the line (docs/config-page-observations.md, "Message
//! classes"). Observed: damage to the player is mode 28 and a miss on the
//! player 29; the player's own hit on another is 20 and the player's own
//! miss 21; the player's HP recovery is 31. Lines between third parties and
//! recovery of others were not observed and stay unclassified.

use crate::state::{ChatChannel, ChatLine};

/// "<caster> hits <target> for N points of damage."
const MSG_HIT: u16 = 1;
/// "<caster> misses <target>."
const MSG_MISS: u16 = 15;
/// "<target> recovers N HP."
const MSG_RECOVER_HP: u16 = 24;
/// "<caster> scores a critical hit!" and the damage line under it.
const MSG_CRITICAL_HIT: u16 = 67;
const MSG_TIME_LEFT: u16 = 202;

/// The mode of `/check` and `/checkparam` result lines, observed in the
/// reference log whoever the target is.
const CHECK_LOG_MODE: u8 = 191;

/// The mode of a line for `message_num` between `caster` and `target`, as the
/// player `self_id` sees it.
pub(super) fn battle_log_mode(
    message_num: u16,
    caster: u32,
    target: u32,
    self_id: u32,
) -> Option<u8> {
    if super::is_check_message(message_num) {
        return Some(CHECK_LOG_MODE);
    }
    if self_id == 0 {
        return None;
    }
    let on_self = target == self_id;
    if message_num == MSG_TIME_LEFT && caster == self_id && on_self {
        return Some(209);
    }
    let by_self = caster == self_id && !on_self;
    Some(match (message_num, on_self, by_self) {
        (MSG_HIT | MSG_CRITICAL_HIT, true, _) => 28,
        (MSG_MISS, true, _) => 29,
        (MSG_RECOVER_HP, true, _) => 31,
        (MSG_HIT | MSG_CRITICAL_HIT, _, true) => 20,
        (MSG_MISS, _, true) => 21,
        _ => return None,
    })
}

/// Moves the battle lines of one message onto its log mode. Lines on another
/// channel, such as a refusal on the system channel, keep it.
pub(super) fn classify(
    lines: &mut [ChatLine],
    message_num: u16,
    caster: u32,
    target: u32,
    self_id: u32,
) {
    let Some(log_mode) = battle_log_mode(message_num, caster, target, self_id) else {
        return;
    };
    for line in lines {
        if line.channel == ChatChannel::Battle {
            line.channel = ChatChannel::GameMessage {
                log_mode: Some(log_mode),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: u32 = 7;
    const MOB: u32 = 0x0100_4001;
    const ALLY: u32 = 9;

    #[test]
    fn the_player_as_target_and_as_actor_take_the_observed_modes() {
        let mode = |message, caster, target| battle_log_mode(message, caster, target, ME);
        assert_eq!(mode(MSG_HIT, MOB, ME), Some(28));
        assert_eq!(mode(MSG_CRITICAL_HIT, MOB, ME), Some(28));
        assert_eq!(mode(MSG_MISS, MOB, ME), Some(29));
        assert_eq!(mode(MSG_RECOVER_HP, ME, ME), Some(31));
        assert_eq!(mode(MSG_HIT, ME, MOB), Some(20));
        assert_eq!(mode(MSG_MISS, ME, MOB), Some(21));
        assert_eq!(mode(MSG_TIME_LEFT, ME, ME), Some(209));
    }

    #[test]
    fn unobserved_cases_stay_unclassified() {
        let mode = |message, caster, target| battle_log_mode(message, caster, target, ME);
        assert_eq!(mode(MSG_HIT, ALLY, MOB), None, "third parties");
        assert_eq!(mode(MSG_RECOVER_HP, ME, ALLY), None, "recovery of others");
        assert_eq!(mode(6, ME, MOB), None, "another message");
        assert_eq!(
            battle_log_mode(MSG_HIT, MOB, 0, 0),
            None,
            "no player id yet"
        );
    }

    #[test]
    fn only_battle_lines_move_to_the_mode() {
        let line = |channel| ChatLine {
            channel,
            sender: String::new(),
            text: String::new(),
            server_ts: 0,
            spans: Vec::new(),
        };
        let mut lines = [line(ChatChannel::Battle), line(ChatChannel::System)];
        classify(&mut lines, MSG_HIT, MOB, ME, ME);
        assert_eq!(
            lines[0].channel,
            ChatChannel::GameMessage { log_mode: Some(28) }
        );
        assert_eq!(lines[1].channel, ChatChannel::System);
        let mut other = [line(ChatChannel::Battle)];
        classify(&mut other, MSG_HIT, ALLY, MOB, ME);
        assert_eq!(other[0].channel, ChatChannel::Battle);
    }
}
