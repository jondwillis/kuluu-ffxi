//! The 0x028 results the client shows as floating text over their target.
//!
//! The battle message number of a result decides its text; the resolution bits, the result kind
//! and the value do not. The reference reads the message's class from one table
//! ([`MessageDisplayClass`]): a dealt number, a recovery number, "Miss!", or nothing. Numbers
//! show zero too. "Miss!" covers every failed result: misses, evasions, parries, shadows, full
//! resists and "no effect". The additional-effect and spikes blocks read the same table with
//! their own message. s2c 0x029 never shows text. The rule and the observed cases that support it
//! are in docs/combat-popup-rule-reference-research-implement-d433-w220-20261227.json.

use ffxi_vocab::battle_message_class::{is_transfer, MessageDisplayClass};
use kuluu_snapshot::{
    BattlePacketKind, BattleResultMeta, BattleResultSlot, CombatPopupResult, CombatPopupText,
};

use super::battle_text::{battle2_results_shown, BATTLE2_MAX_RESULTS, BATTLE2_MAX_TARGETS};
use super::BattleBitReader;

/// Whether an additional-effect message reads "Skillchain: ...": the damage of a chain, or the HP
/// it restores to a target that absorbs it (385 to 398, 769, 770). The client shows those after
/// the chain effect.
pub(super) fn is_skillchain(message: u16) -> bool {
    matches!(message, 223 | 288..=302 | 385..=398 | 732 | 767..=770)
}

/// The text of one result block, or `None` when its message shows nothing.
fn popup_text(message: u16, value: u32) -> Option<CombatPopupText> {
    match MessageDisplayClass::of(message) {
        MessageDisplayClass::None => None,
        MessageDisplayClass::Damage if is_transfer(message) => {
            Some(CombatPopupText::Recovery(value))
        }
        MessageDisplayClass::Damage => Some(CombatPopupText::Damage(value)),
        MessageDisplayClass::Recovery => Some(CombatPopupText::Recovery(value)),
        MessageDisplayClass::Miss => Some(CombatPopupText::Miss),
    }
}

/// Every popup-bearing result of one 0x028, in packet order, with the caster and the
/// category. A result's additional-effect number directly follows its own main popup, which the
/// popup plugin relies on to release it with that hit; without a main popup it is left out. A
/// spikes-block number (spikes, counter, retaliation) needs no main popup: the struck actor's
/// routine releases it. Walks the same bit layout as the battle-log decoder
/// (vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack).
/// `None` when no result shows text, so the caller sends nothing.
pub(super) fn decode_battle2_popups(data: &[u8]) -> Option<(u32, u8, Vec<CombatPopupResult>)> {
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32)? as u32;
    let trg_sum = br.read(6)? as usize;
    let _res_sum = br.read(4)?;
    let action_kind = br.read(4)? as u8;
    let _cmd_arg = br.read(32)?;
    let _info = br.read(32)?;

    let mut results = Vec::new();
    for _ in 0..trg_sum.min(BATTLE2_MAX_TARGETS) {
        let target_id = br.read(32)? as u32;
        let result_sum = br.read(4)? as usize;
        for r in 0..result_sum.min(BATTLE2_MAX_RESULTS) {
            let earlier = results.len();
            // resolution(3), kind(2), animation(12), info(5), hitDistortion(2), knockback(3).
            for bits in [3, 2, 12, 5, 2, 3] {
                br.read(bits)?;
            }
            let value = br.read(17)? as u32;
            let message = br.read(10)? as u16;
            let _modifier = br.read(31)?;
            let main = popup_text(message, value);
            if let Some(text) = main {
                results.push(CombatPopupResult {
                    target_id,
                    text,
                    skillchain: false,
                    battle: BattleResultMeta {
                        packet: BattlePacketKind::Action,
                        message_id: message,
                        source_id: actor_id,
                        target_id,
                        slot: BattleResultSlot::Main,
                    },
                });
            }
            if br.read(1)? != 0 {
                let _proc_kind = br.read(6)?;
                let _proc_info = br.read(4)?;
                let proc_value = br.read(17)? as u32;
                let proc_message = br.read(10)? as u16;
                let skillchain = is_skillchain(proc_message);
                let shown =
                    popup_text(proc_message, proc_value).filter(|_| skillchain || main.is_some());
                if let Some(text) = shown {
                    results.push(CombatPopupResult {
                        target_id,
                        text,
                        skillchain,
                        battle: BattleResultMeta {
                            packet: BattlePacketKind::Action,
                            message_id: proc_message,
                            source_id: actor_id,
                            target_id,
                            slot: BattleResultSlot::AdditionalEffect,
                        },
                    });
                }
            }
            if br.read(1)? != 0 {
                let _spike_kind = br.read(6)?;
                let _spike_info = br.read(4)?;
                let spike_value = br.read(14)? as u32;
                let spike_message = br.read(10)? as u16;
                if let Some(text) = popup_text(spike_message, spike_value) {
                    results.push(CombatPopupResult {
                        target_id: actor_id,
                        text,
                        skillchain: false,
                        // The gates read the same source and target as the spikes log line.
                        battle: BattleResultMeta {
                            packet: BattlePacketKind::Action,
                            message_id: spike_message,
                            source_id: actor_id,
                            target_id,
                            slot: BattleResultSlot::Reaction,
                        },
                    });
                }
            }
            if r >= battle2_results_shown(trg_sum) {
                results.truncate(earlier);
            }
        }
    }
    (!results.is_empty()).then_some((actor_id, action_kind, results))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Bits {
        bytes: Vec<u8>,
        pos: usize,
    }

    impl Bits {
        fn header(actor: u64, targets: u64, kind: u64) -> Self {
            let mut bits = Self {
                bytes: Vec::new(),
                pos: 8,
            };
            for (value, width) in [
                (actor, 32),
                (targets, 6),
                (0, 4),
                (kind, 4),
                (0, 32),
                (0, 32),
            ] {
                bits.put(value, width);
            }
            bits
        }

        fn put(&mut self, value: u64, width: usize) {
            for i in 0..width {
                let byte = self.pos / 8;
                if self.bytes.len() <= byte {
                    self.bytes.resize(byte + 1, 0);
                }
                if value >> i & 1 != 0 {
                    self.bytes[byte] |= 1 << (self.pos % 8);
                }
                self.pos += 1;
            }
        }

        fn result(&mut self, value: u64, message: u64, proc: Option<(u64, u64)>) {
            for width in [3, 2, 12, 5, 2, 3] {
                self.put(0, width);
            }
            self.put(value, 17);
            self.put(message, 10);
            self.put(0, 31);
            match proc {
                Some((proc_value, proc_message)) => {
                    self.put(1, 1);
                    self.put(13, 6);
                    self.put(0, 4);
                    self.put(proc_value, 17);
                    self.put(proc_message, 10);
                }
                None => self.put(0, 1),
            }
            self.put(0, 1);
        }
    }

    const PC: u64 = 0x0000_0007;
    const HARE: u64 = 0x0106_403D;

    /// The body of a tapped s2c 0x028, without the four-byte sub-packet header.
    fn tapped(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
            .collect()
    }

    /// The only popup of a tapped packet: its attacker, category, target, text and message.
    fn only_popup(hex: &str) -> (u32, u8, u32, CombatPopupText, u16) {
        let (actor, kind, results) = decode_battle2_popups(&tapped(hex)).expect("popup");
        assert_eq!(results.len(), 1, "{results:?}");
        let result = results[0];
        (
            actor,
            kind,
            result.target_id,
            result.text,
            result.battle.message_id,
        )
    }

    /// The player and the Forest Hare of the tapped packets below.
    const TAPPED_PC: u32 = 13;
    const TAPPED_HARE: u32 = 17_186_877;

    #[test]
    fn job_ability_damage_110_shows_its_number_over_the_target() {
        assert_eq!(
            only_popup("230d00000001f833000000000000400f904140c00c38e314801b000000000000"),
            (
                TAPPED_PC,
                14,
                TAPPED_HARE,
                CombatPopupText::Damage(167),
                110
            )
        );
    }

    #[test]
    fn a_stunning_violent_flourish_522_shows_its_number_over_the_target() {
        assert_eq!(
            only_popup("230d00000001f833000000000000400f904140c00c38a3148082000000000000"),
            (
                TAPPED_PC,
                14,
                TAPPED_HARE,
                CombatPopupText::Damage(165),
                522
            )
        );
    }

    #[test]
    fn a_missed_quickstep_158_shows_miss_over_the_target() {
        assert_eq!(
            only_popup("230d000000017832000000000000400f904140c0070820008027000000000000"),
            (TAPPED_PC, 14, TAPPED_HARE, CombatPopupText::Miss, 158)
        );
    }

    #[test]
    fn a_missed_jump_324_shows_miss_over_the_target() {
        assert_eq!(
            only_popup("230d000000018c10000000000000400f90414064660000000051000000000000"),
            (TAPPED_PC, 3, TAPPED_HARE, CombatPopupText::Miss, 324)
        );
    }

    /// Each popup of a tapped packet as (popup target, value, message, slot).
    fn numbers(hex: &str) -> Vec<(u32, u32, u16, BattleResultSlot)> {
        let (_, _, results) = decode_battle2_popups(&tapped(hex)).expect("popups");
        results
            .iter()
            .map(|r| {
                let CombatPopupText::Damage(value) = r.text else {
                    panic!("{r:?}");
                };
                assert!(!r.skillchain, "{r:?}");
                (r.target_id, value, r.battle.message_id, r.battle.slot)
            })
            .collect()
    }

    #[test]
    fn weapon_additional_effect_163_is_a_second_number_over_the_target() {
        assert_eq!(
            numbers("270d000000014418dd1a0c000000400f904140200000a304400000000080030400180500"),
            vec![
                (TAPPED_HARE, 37, 1, BattleResultSlot::Main),
                (TAPPED_HARE, 1, 163, BattleResultSlot::AdditionalEffect),
            ]
        );
    }

    #[test]
    fn enspell_damage_229_is_a_second_number_over_the_target() {
        assert_eq!(
            numbers("270d000000014418dd1a0c000000400f9041402000008304400000000080016400280700"),
            vec![
                (TAPPED_HARE, 36, 1, BattleResultSlot::Main),
                (TAPPED_HARE, 25, 229, BattleResultSlot::AdditionalEffect),
            ]
        );
    }

    #[test]
    fn spikes_damage_44_is_a_number_over_the_attacker() {
        let body = "273d400601014418dd1a0c0000004003000040200000200040000000000003f000580000";
        assert_eq!(
            numbers(body),
            vec![
                (TAPPED_PC, 1, 1, BattleResultSlot::Main),
                (TAPPED_HARE, 30, 44, BattleResultSlot::Reaction),
            ]
        );
        let (actor, _, results) = decode_battle2_popups(&tapped(body)).expect("popups");
        assert_eq!(actor, TAPPED_HARE);
        assert_eq!(results[1].battle.source_id, TAPPED_HARE);
        assert_eq!(results[1].battle.target_id, TAPPED_PC);
    }

    /// The messages reference trials showed with text, and the sleep results they showed without.
    #[test]
    fn the_class_table_explains_every_observed_case() {
        for damage in [
            1, 2, 44, 67, 110, 163, 185, 229, 252, 264, 288, 300, 317, 352, 353, 522, 576, 577,
        ] {
            let text = popup_text(damage, 45);
            assert_eq!(text, Some(CombatPopupText::Damage(45)), "message {damage}");
        }
        for recovery in [7, 24, 187, 227, 228] {
            let text = popup_text(recovery, 45);
            assert_eq!(
                text,
                Some(CombatPopupText::Recovery(45)),
                "message {recovery}"
            );
        }
        for miss in [15, 158, 188, 324, 354, 655, 656] {
            let text = popup_text(miss, 45);
            assert_eq!(text, Some(CombatPopupText::Miss), "message {miss}");
        }
        for silent in [236, 277] {
            assert_eq!(popup_text(silent, 45), None, "message {silent}");
        }
    }

    #[test]
    fn a_message_beyond_the_table_shows_nothing() {
        assert_eq!(popup_text(1024, 45), None);
    }

    /// An area spell on three monsters: two fall asleep, the third resists completely.
    #[test]
    fn a_completely_resisted_area_spell_shows_miss_over_the_resisting_target_only() {
        let mut w = Bits::header(PC, 3, 4);
        for (target, message) in [(HARE, 236), (HARE + 1, 277), (HARE + 2, 656)] {
            w.put(target, 32);
            w.put(1, 4);
            w.result(0, message, None);
        }
        let (_, kind, results) = decode_battle2_popups(&w.bytes).expect("resist popup");
        assert_eq!(kind, 4);
        assert_eq!(results.len(), 1, "{results:?}");
        assert_eq!(results[0].target_id, HARE as u32 + 2);
        assert_eq!(results[0].text, CombatPopupText::Miss);
    }

    #[test]
    fn a_partial_resist_with_damage_shows_its_number() {
        let mut w = Bits::header(PC, 1, 4);
        w.put(HARE, 32);
        w.put(1, 4);
        w.result(12, 2, None);
        let (_, _, results) = decode_battle2_popups(&w.bytes).expect("damage popup");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].text, CombatPopupText::Damage(12));
    }

    #[test]
    fn a_resist_or_no_effect_message_shows_miss() {
        for message in [75, 85, 156, 189, 283, 284, 323, 355, 408] {
            let text = popup_text(message, 0);
            assert_eq!(text, Some(CombatPopupText::Miss), "message {message}");
        }
    }

    #[test]
    fn a_missed_weapon_skill_shows_miss_over_the_target() {
        let mut w = Bits::header(PC, 1, 3);
        w.put(HARE, 32);
        w.put(1, 4);
        w.result(0, 188, None);
        let (_, kind, results) = decode_battle2_popups(&w.bytes).expect("miss popup");
        assert_eq!(kind, 3);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].target_id, HARE as u32);
        assert_eq!(results[0].text, CombatPopupText::Miss);
    }

    #[test]
    fn an_absorbed_skillchain_is_a_recovery_number_that_waits_for_the_chain_effect() {
        let mut w = Bits::header(PC, 1, 3);
        w.put(HARE, 32);
        w.put(1, 4);
        w.result(591, 185, Some((383, 385)));
        let (_, _, results) = decode_battle2_popups(&w.bytes).expect("popups");
        assert_eq!(results.len(), 2);
        assert_eq!(results[1].text, CombatPopupText::Recovery(383));
        assert!(results[1].skillchain);
    }

    #[test]
    fn an_additional_effect_that_deals_nothing_adds_no_text() {
        let mut w = Bits::header(PC, 1, 1);
        w.put(HARE, 32);
        w.put(1, 4);
        w.result(20, 1, Some((0, 160)));
        let (_, _, results) = decode_battle2_popups(&w.bytes).expect("popups");
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn a_cure_result_is_a_recovery_popup_on_the_healed_target() {
        let mut w = Bits::header(PC, 1, 4);
        w.put(PC, 32);
        w.put(1, 4);
        w.result(54, 7, None);
        let (_, _, results) = decode_battle2_popups(&w.bytes).expect("popups");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].target_id, PC as u32);
        assert_eq!(results[0].text, CombatPopupText::Recovery(54));
        assert_eq!(
            results[0].battle,
            BattleResultMeta {
                packet: BattlePacketKind::Action,
                message_id: 7,
                source_id: PC as u32,
                target_id: PC as u32,
                slot: BattleResultSlot::Main,
            }
        );
    }

    #[test]
    fn a_double_attack_round_keeps_each_swing_in_order() {
        let mut w = Bits::header(PC, 1, 1);
        w.put(HARE, 32);
        w.put(3, 4);
        w.result(42, 1, None);
        w.result(0, 15, None);
        w.result(57, 67, None);
        let (actor, kind, results) = decode_battle2_popups(&w.bytes).expect("popups");
        assert_eq!((actor, kind), (PC as u32, 1));
        let texts: Vec<_> = results.iter().map(|r| r.text).collect();
        assert_eq!(
            texts,
            vec![
                CombatPopupText::Damage(42),
                CombatPopupText::Miss,
                CombatPopupText::Damage(57)
            ]
        );
        assert!(results
            .iter()
            .all(|r| r.target_id == HARE as u32 && !r.skillchain));
        let metas: Vec<_> = results
            .iter()
            .map(|r| {
                assert_eq!(r.battle.packet, BattlePacketKind::Action);
                assert_eq!(r.battle.source_id, PC as u32);
                assert_eq!(r.battle.slot, BattleResultSlot::Main);
                r.battle.message_id
            })
            .collect();
        assert_eq!(metas, vec![1, 15, 67]);
    }

    #[test]
    fn a_closing_weapon_skill_carries_its_chain_damage_separately() {
        let mut w = Bits::header(PC, 1, 3);
        w.put(HARE, 32);
        w.put(1, 4);
        w.result(591, 185, Some((383, 300)));
        let (_, kind, results) = decode_battle2_popups(&w.bytes).expect("popups");
        assert_eq!(kind, 3);
        assert_eq!(
            results,
            vec![
                CombatPopupResult {
                    target_id: HARE as u32,
                    text: CombatPopupText::Damage(591),
                    skillchain: false,
                    battle: BattleResultMeta {
                        packet: BattlePacketKind::Action,
                        message_id: 185,
                        source_id: PC as u32,
                        target_id: HARE as u32,
                        slot: BattleResultSlot::Main,
                    },
                },
                CombatPopupResult {
                    target_id: HARE as u32,
                    text: CombatPopupText::Damage(383),
                    skillchain: true,
                    battle: BattleResultMeta {
                        packet: BattlePacketKind::Action,
                        message_id: 300,
                        source_id: PC as u32,
                        target_id: HARE as u32,
                        slot: BattleResultSlot::AdditionalEffect,
                    },
                },
            ]
        );
    }

    #[test]
    fn a_missed_monster_skill_shows_miss_over_the_target() {
        let mut w = Bits::header(HARE, 1, 11);
        w.put(PC, 32);
        w.put(1, 4);
        w.result(0, 188, None);
        let (actor, kind, results) = decode_battle2_popups(&w.bytes).expect("miss popup");
        assert_eq!((actor, kind), (HARE as u32, 11));
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].target_id, PC as u32);
        assert_eq!(results[0].text, CombatPopupText::Miss);
        assert_eq!(results[0].battle.message_id, 188);
    }

    #[test]
    fn a_monster_skill_that_hits_the_player_numbers_the_player() {
        let mut w = Bits::header(HARE, 1, 11);
        w.put(PC, 32);
        w.put(1, 4);
        w.result(5, 185, None);
        let (actor, _, results) = decode_battle2_popups(&w.bytes).expect("damage popup");
        assert_eq!(actor, HARE as u32);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].target_id, PC as u32);
        assert_eq!(results[0].text, CombatPopupText::Damage(5));
    }

    #[test]
    fn a_parry_and_an_absorbing_shadow_show_miss() {
        let mut w = Bits::header(PC, 1, 1);
        w.put(HARE, 32);
        w.put(2, 4);
        w.result(0, 70, None);
        w.result(1, 31, None);
        let (_, _, results) = decode_battle2_popups(&w.bytes).expect("popups");
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.text == CombatPopupText::Miss));
    }

    #[test]
    fn ranged_hits_misses_and_jump_damage_show_text() {
        let mut w = Bits::header(PC, 1, 2);
        w.put(HARE, 32);
        w.put(3, 4);
        w.result(70, 352, None);
        w.result(0, 354, None);
        w.result(71, 576, None);
        let (_, kind, results) = decode_battle2_popups(&w.bytes).expect("ranged popups");
        assert_eq!(kind, 2);
        let texts: Vec<_> = results.iter().map(|r| r.text).collect();
        assert_eq!(
            texts,
            vec![
                CombatPopupText::Damage(70),
                CombatPopupText::Miss,
                CombatPopupText::Damage(71)
            ]
        );

        let mut w = Bits::header(PC, 1, 3);
        w.put(HARE, 32);
        w.put(1, 4);
        w.result(46, 317, None);
        let (_, _, results) = decode_battle2_popups(&w.bytes).expect("jump popup");
        assert_eq!(results[0].text, CombatPopupText::Damage(46));
    }

    #[test]
    fn a_counter_shows_its_number_over_the_attacker_without_a_main_number() {
        let mut w = Bits::header(HARE, 1, 1);
        w.put(PC, 32);
        w.put(1, 4);
        for width in [3, 2, 12, 5, 2, 3] {
            w.put(0, width);
        }
        w.put(0, 17);
        w.put(0, 10);
        w.put(0, 31);
        w.put(0, 1);
        w.put(1, 1);
        w.put(63, 6);
        w.put(0, 4);
        w.put(24, 14);
        w.put(33, 10);
        let (_, _, results) = decode_battle2_popups(&w.bytes).expect("counter popup");
        assert_eq!(results.len(), 1, "{results:?}");
        assert_eq!(results[0].target_id, HARE as u32);
        assert_eq!(results[0].text, CombatPopupText::Damage(24));
        assert_eq!(results[0].battle.target_id, PC as u32);
        assert_eq!(results[0].battle.slot, BattleResultSlot::Reaction);
    }

    #[test]
    fn several_targets_show_the_first_result_of_each() {
        let mut w = Bits::header(PC, 2, 3);
        w.put(HARE, 32);
        w.put(1, 4);
        w.result(141, 185, None);
        w.put(HARE + 1, 32);
        w.put(2, 4);
        w.result(142, 185, None);
        w.result(143, 185, Some((9, 163)));
        let (_, _, results) = decode_battle2_popups(&w.bytes).expect("popups");
        let shown: Vec<_> = results.iter().map(|r| (r.target_id, r.text)).collect();
        assert_eq!(
            shown,
            [
                (HARE as u32, CombatPopupText::Damage(141)),
                (HARE as u32 + 1, CombatPopupText::Damage(142)),
            ]
        );
    }

    #[test]
    fn a_truncated_body_yields_nothing() {
        let mut w = Bits::header(PC, 1, 1);
        w.put(HARE, 32);
        assert!(decode_battle2_popups(&w.bytes).is_none());
    }
}
