//! The Config > Chat Filters admission of battle lines into the chat log.
//!
//! The reference drops a battle line before it prints when the row for the
//! line's category is ON (docs/chat-filter-option-words.md). Lines already in
//! the log stay. [`ChatFilterPolicy`] is that contract: the host publishes
//! the filter words the server holds, and [`SceneState`](crate::snapshot::SceneState)
//! asks it once for each session line as the line arrives. With no policy
//! resource, or no words, every line is admitted.
//!
//! The category comes from the log mode the session derives from the actor
//! relation (`kuluu-session` `battle_log_mode`). Observed hides, stored in
//! docs/chat-filter-retry-paired-observations-20261201.json case
//! A_battle_categories, docs/chat-filters-damage-matrix-paired-observations-20261202.json
//! B-party-rows and docs/weapon-skill-damage-battle-filters-paired-observations-20261202.json
//! B-party-evade-row22, and the survey-485f-w36 trial on kuluu-next-fljh:
//!
//! | Log mode | Line | Row |
//! | --- | --- | --- |
//! | 20 | own hit | Attacks by you (B6) |
//! | 21 | own miss | Missed attacks by you (B7) |
//! | 29 | miss on you | Attacks you evade (B8) |
//! | 28 | hit on you | Damage you take (B9) |
//! | 25 | party member hit | Attacks by party (B14) |
//! | 26 | party member miss | Missed attacks by party (B15) |
//! | 33 | miss on a party member | Attacks evaded by party (B16) |
//! | 32 | hit on a party member | Damage taken by party (B17) |
//!
//! Not consumed: started and effect rows, allies, foes, others, NPCs, lots and
//! synthesis. Those rows have source-derived but unobserved selectors only.

use bevy::prelude::*;
use kuluu_snapshot::{ChatChannel, ChatLine};

/// The filter words as the server holds them: `[chatfilters_1, chatfilters_2]`.
/// Absent while no character is in the world.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ChatFilterPolicy {
    pub words: Option<[u32; 2]>,
}

impl ChatFilterPolicy {
    /// True when `line` is a battle line whose row is ON.
    pub fn hides(&self, line: &ChatLine) -> bool {
        let (
            Some([low, _]),
            ChatChannel::GameMessage {
                log_mode: Some(mode),
            },
        ) = (self.words, line.channel)
        else {
            return false;
        };
        battle_row_bit(mode).is_some_and(|bit| low & (1 << bit) != 0)
    }
}

/// The `chatfilters_1` bit of the row that governs a battle log mode.
const fn battle_row_bit(log_mode: u8) -> Option<u32> {
    Some(match log_mode {
        20 => 6,
        21 => 7,
        29 => 8,
        28 => 9,
        25 => 14,
        26 => 15,
        33 => 16,
        32 => 17,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(log_mode: Option<u8>) -> ChatLine {
        ChatLine {
            channel: ChatChannel::GameMessage { log_mode },
            ..Default::default()
        }
    }

    fn policy(low: u32) -> ChatFilterPolicy {
        ChatFilterPolicy {
            words: Some([low, 0]),
        }
    }

    #[test]
    fn the_own_rows_hide_only_their_own_modes() {
        let rows_on = policy(0b111 << 6);
        for mode in [20, 21, 29] {
            assert!(rows_on.hides(&line(Some(mode))), "mode {mode}");
        }
        assert!(!rows_on.hides(&line(Some(28))), "damage you take stays");
        assert!(!rows_on.hides(&line(Some(32))), "party lines stay");
        assert!(!rows_on.hides(&line(None)));
        assert!(!rows_on.hides(&ChatLine::default()));
    }

    #[test]
    fn the_party_rows_map_to_their_observed_modes() {
        for (mode, bit) in [(25, 14), (26, 15), (33, 16), (32, 17), (28, 9)] {
            assert!(policy(1 << bit).hides(&line(Some(mode))), "mode {mode}");
            assert!(!policy(!(1 << bit)).hides(&line(Some(mode))), "mode {mode}");
        }
    }

    #[test]
    fn no_words_admit_every_line() {
        assert!(!ChatFilterPolicy::default().hides(&line(Some(20))));
    }

    #[test]
    fn only_the_first_word_governs_battle_rows() {
        let high_only = ChatFilterPolicy {
            words: Some([0, u32::MAX]),
        };
        assert!(!high_only.hides(&line(Some(20))));
    }
}
