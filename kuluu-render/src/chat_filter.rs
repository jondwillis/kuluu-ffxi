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
//! | 40, other PC | hit by a character outside the party | Attacks by others (B28) |
//! | 40, monster | monster hit on a character outside the party | Damage taken by others (C1) |
//! | 41, other PC | miss by a character outside the party | Missed attacks by others (B29) |
//! | 41, monster | monster miss on a character outside the party | Attacks evaded by others (C0) |
//! | 31, own | the result of the player's own healing spell on the player | Special action effects on/by you (B5) |
//! | 52, own | the player's starts-casting line | Special actions started on/by you (B4) |
//! | 52, other PC | starts-casting by a character outside the party | Special actions started on/by others (C3) |
//! | 65, own | the player's "uses <ability> on" line | Special action effects on/by you (B5) |
//! | 65, other PC | ability use by a character outside the party | Special action effects on/by others (C2) |
//! | 40, NPC | hit between entities unrelated to the player | Attacks by NPCs (B11) |
//! | 41, NPC | miss between entities unrelated to the player | Missed attacks by NPCs (B12) |
//! | 110, NPC | an NPC readies a skill | Special actions started on/by NPCs (B25) |
//! | 112, NPC | the effect line of an NPC skill | Special action effects on/by NPCs (B10) |
//! | 168, 177 | alliance member starts casting; monster readies at one | Special actions started on/by allies (B24) |
//! | 174 | monster skill effect on an alliance member | Special action effects on/by allies (B18) |
//! | 163 | alliance member hit or cast | Attacks by allies (B19) |
//! | 164 | alliance member miss | Missed attacks by allies (B20) |
//! | 181, 186 | monster misses an alliance member | Attacks evaded by allies (B21) |
//! | 185 | monster damage on an alliance member | Damage taken by allies (B22) |
//! | 210 | trust speech | Messages from alter egos (C17) |
//!
//! The mode 40 and 41 rows are the bits in implement-ec11-w6's notes on
//! kuluu-next-fljh (docs/chat-filters-paired-observations-20261202.json
//! case reference_OFF/ON for others). The mode 52 and 65 rows are from
//! docs/config-chat-filters-paired-observations-w78-20261203.json (own and
//! other player's Provoke) and docs/config-chat-filters-foes-w99-20261203.json
//! (starts-casting by another player). Not consumed: party, foes,
//! started and effect rows, lots and synthesis. Those rows have
//! source-derived but unobserved selectors only. The NPC rows are from
//! docs/config-chat-filters-npc-rows-paired-observations-survey-67d9-p74-20261205.json
//! and the allies rows from
//! docs/config-chat-filters-alliance-row43-paired-observations-survey-67d9-p75-20261205.json.

use bevy::prelude::*;
use kuluu_snapshot::{ActorRelation, ChatChannel, ChatLine};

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
            Some([low, high]),
            ChatChannel::GameMessage {
                log_mode: Some(mode),
            },
        ) = (self.words, line.channel)
        else {
            return false;
        };
        match battle_row_bit(mode, line.relation) {
            Some(RowBit::Low(bit)) => low & (1 << bit) != 0,
            Some(RowBit::High(bit)) => high & (1 << bit) != 0,
            None => false,
        }
    }
}

/// A row's bit in the first word (B) or the second word (C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowBit {
    Low(u32),
    High(u32),
}

/// The bit of the row that governs a battle log mode and actor relation.
const fn battle_row_bit(log_mode: u8, relation: Option<ActorRelation>) -> Option<RowBit> {
    Some(match (log_mode, relation) {
        (20, _) => RowBit::Low(6),
        (21, _) => RowBit::Low(7),
        (29, _) => RowBit::Low(8),
        (28, _) => RowBit::Low(9),
        (25, _) => RowBit::Low(14),
        (26, _) => RowBit::Low(15),
        (33, _) => RowBit::Low(16),
        (32, _) => RowBit::Low(17),
        (40, Some(ActorRelation::OtherPc)) => RowBit::Low(28),
        (40, Some(ActorRelation::MonsterOnOther)) => RowBit::High(1),
        (41, Some(ActorRelation::OtherPc)) => RowBit::Low(29),
        (41, Some(ActorRelation::MonsterOnOther)) => RowBit::High(0),
        (31, None) => RowBit::Low(5),
        (52, None) => RowBit::Low(4),
        (110, Some(ActorRelation::Npc)) => RowBit::Low(25),
        (112, Some(ActorRelation::Npc)) => RowBit::Low(10),
        (40, Some(ActorRelation::Npc)) => RowBit::Low(11),
        (41, Some(ActorRelation::Npc)) => RowBit::Low(12),
        (168 | 177, _) => RowBit::Low(24),
        (174, _) => RowBit::Low(18),
        (163, _) => RowBit::Low(19),
        (164, _) => RowBit::Low(20),
        (181 | 186, _) => RowBit::Low(21),
        (185, _) => RowBit::Low(22),
        (52, Some(ActorRelation::OtherPc)) => RowBit::High(3),
        (65, None) => RowBit::Low(5),
        (65, Some(ActorRelation::OtherPc)) => RowBit::High(2),
        (210, _) => RowBit::High(17),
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

    fn related(log_mode: u8, relation: ActorRelation) -> ChatLine {
        ChatLine {
            relation: Some(relation),
            ..line(Some(log_mode))
        }
    }

    fn words(low: u32, high: u32) -> ChatFilterPolicy {
        ChatFilterPolicy {
            words: Some([low, high]),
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
    fn row_52_alone_hides_trust_speech() {
        let speech = line(Some(210));
        assert!(words(0, 1 << 17).hides(&speech));
        assert!(!words(!0, !(1 << 17)).hides(&speech));
        assert!(!words(0, 1 << 17).hides(&line(Some(20))));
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

    #[test]
    fn each_others_row_hides_only_its_mode_and_relation() {
        use ActorRelation::{MonsterOnOther as Mob, OtherPc as Pc};
        // (mode, relation, first word, second word) of rows 38, 41, 39 and 40.
        let rows = [
            (40, Pc, 1 << 28, 0),
            (40, Mob, 0, 1 << 1),
            (41, Pc, 1 << 29, 0),
            (41, Mob, 0, 1 << 0),
        ];
        for (mode, relation, low, high) in rows {
            let hit = related(mode, relation);
            assert!(words(low, high).hides(&hit), "mode {mode} {relation:?}");
            assert!(
                !words(!low, !high).hides(&hit),
                "mode {mode} {relation:?} OFF"
            );
            for (other_mode, other_relation, ..) in rows {
                if (other_mode, other_relation) != (mode, relation) {
                    let other = related(other_mode, other_relation);
                    assert!(!words(low, high).hides(&other), "{mode} hides {other_mode}");
                }
            }
        }
    }

    #[test]
    fn modes_40_and_41_without_a_relation_are_admitted() {
        assert!(!words(u32::MAX, u32::MAX).hides(&line(Some(40))));
        assert!(!words(u32::MAX, u32::MAX).hides(&line(Some(41))));
    }

    #[test]
    fn the_special_action_rows_split_the_players_lines_from_another_characters() {
        use ActorRelation::OtherPc;
        // (mode, relation, first word, second word) of rows 12, 13, 36 and 37.
        let rows = [
            (52, None, 1 << 4, 0),
            (65, None, 1 << 5, 0),
            (52, Some(OtherPc), 0, 1 << 3),
            (65, Some(OtherPc), 0, 1 << 2),
        ];
        let at = |mode, relation: Option<ActorRelation>| ChatLine {
            relation,
            ..line(Some(mode))
        };
        for (mode, relation, low, high) in rows {
            let hit = at(mode, relation);
            assert!(words(low, high).hides(&hit), "mode {mode} {relation:?}");
            assert!(
                !words(!low, !high).hides(&hit),
                "mode {mode} {relation:?} OFF"
            );
            for (other_mode, other_relation, ..) in rows {
                if (other_mode, other_relation) != (mode, relation) {
                    let other = at(other_mode, other_relation);
                    assert!(!words(low, high).hides(&other), "{mode} hides {other_mode}");
                }
            }
        }
    }

    #[test]
    fn row_13_alone_hides_the_result_of_the_players_own_healing_spell() {
        let result = line(Some(31));
        assert!(policy(1 << 5).hides(&result));
        assert!(!policy(!(1 << 5)).hides(&result));
        assert!(
            !policy(1 << 4).hides(&result),
            "row 12 hides only the start line"
        );
    }

    #[test]
    fn each_npc_row_hides_only_npc_lines_of_its_mode() {
        use ActorRelation::{MonsterOnOther, Npc, OtherPc};
        // (mode, first word) of rows 44, 45, 42 and 43.
        let rows = [(40, 1 << 11), (41, 1 << 12), (110, 1 << 25), (112, 1 << 10)];
        for (mode, bit) in rows {
            assert!(words(bit, 0).hides(&related(mode, Npc)), "mode {mode}");
            assert!(
                !words(!bit, !0).hides(&related(mode, Npc)),
                "mode {mode} OFF"
            );
            for (other, _) in rows {
                if other != mode {
                    assert!(
                        !words(bit, 0).hides(&related(other, Npc)),
                        "{mode} hides {other}"
                    );
                }
            }
        }
        // Rows 36-39 and 41 ON leave the NPC lines of the shared modes visible.
        let others_rows = (1 << 28) | (1 << 29);
        assert!(!words(others_rows, 0b11).hides(&related(40, Npc)));
        assert!(!words(others_rows, 0b11).hides(&related(41, Npc)));
        // Rows 42-45 leave the others' lines of those modes visible.
        let npc_rows = (1 << 11) | (1 << 12) | (1 << 25) | (1 << 10);
        for relation in [OtherPc, MonsterOnOther] {
            assert!(!words(npc_rows, 0).hides(&related(40, relation)));
            assert!(!words(npc_rows, 0).hides(&related(41, relation)));
        }
        assert!(!words(npc_rows, 0).hides(&line(Some(110))), "own readies");
    }

    #[test]
    fn each_allies_row_hides_only_its_observed_modes() {
        // (row bit, modes the row hides) of rows 24-29.
        let rows: [(u32, &[u8]); 6] = [
            (24, &[168, 177]),
            (18, &[174]),
            (19, &[163]),
            (20, &[164]),
            (21, &[181, 186]),
            (22, &[185]),
        ];
        for (bit, modes) in rows {
            for &mode in modes {
                assert!(words(1 << bit, 0).hides(&line(Some(mode))), "mode {mode}");
                assert!(
                    !words(!(1 << bit), !0).hides(&line(Some(mode))),
                    "{mode} OFF"
                );
            }
            for (other, others) in rows {
                if other != bit {
                    for &mode in others {
                        assert!(
                            !words(1 << bit, 0).hides(&line(Some(mode))),
                            "{bit} hides {mode}"
                        );
                    }
                }
            }
        }
        let party_modes = [25, 26, 33, 32, 51, 105, 107, 109];
        let allies_on = (0b11111 << 18) | (1 << 24);
        for mode in party_modes {
            assert!(!words(allies_on, 0).hides(&line(Some(mode))), "{mode}");
        }
    }
}
