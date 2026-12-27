//! The 0x028 results the client shows as floating text over their target.
//!
//! The message id alone picks the text: the reference gives each id a display class, and starts
//! its damage, recovery or "Miss!" text for that class
//! (docs/combat-text-routine-static-read-implement-084c-w826-20261227.json). A normal hit, a
//! critical hit and a zero-damage hit take the damage text alike. A dodge, a parry, a shadow and
//! a resisted spell all show "Miss!".
//!
//! Paired trials confirm melee, ranged, spell, weapon-skill, skillchain, job-ability,
//! additional-effect, spikes, Cure and drain results: docs/combat-popup-observations.md and
//! docs/combat-popup-remaining-types-paired-implement-084c-w506-20261225.json. HP or MP a drain
//! takes shows as a blue-white number over the one drained: the monster for Drain and Aspir, the
//! player for a monster's Blood Saber.
//!
//! An additional effect's text is over the struck target, and the text of spikes or a counter
//! over the attacker who took it.

use ffxi_vocab::message_display::MessageDisplayClass;
use kuluu_snapshot::{
    BattlePacketKind, BattleResultMeta, BattleResultSlot, CombatPopupResult, CombatPopupText,
};

use super::BattleBitReader;

/// "Skillchain: <property>. <target> takes <n> points of damage." for each chain property,
/// Light (288) through Cosmic Elucidation (302).
const MSG_SKILLCHAIN: std::ops::RangeInclusive<u16> = 288..=302;

/// The damage messages the reference tints as a recovery: HP, MP or TP that moves between the
/// two sides, such as Drain (227), Aspir (228) and Blood Saber (187).
fn is_transfer(message: u16) -> bool {
    matches!(
        message,
        152 | 161
            | 162
            | 165
            | 167
            | 187
            | 225..=228
            | 274
            | 275
            | 281
            | 366
            | 454
            | 736
            | 746
            | 748..=753
            | 802
            | 803
    )
}

/// The floating text of one result message, or `None` for a message that shows none.
fn popup_text(message: u16, value: u32) -> Option<CombatPopupText> {
    match MessageDisplayClass::of(message) {
        MessageDisplayClass::None => None,
        MessageDisplayClass::Damage if !is_transfer(message) => {
            Some(CombatPopupText::Damage(value))
        }
        MessageDisplayClass::Damage | MessageDisplayClass::Recovery => {
            Some(CombatPopupText::Recovery(value))
        }
        MessageDisplayClass::Miss => Some(CombatPopupText::Miss),
    }
}

/// Every popup-bearing result of one 0x028, in packet order, with the caster and the
/// category. A result's additional-effect and spikes numbers directly follow its own main popup,
/// which the popup plugin relies on to release them with that hit; without a main popup they are
/// left out. Walks the same bit layout as the battle-log decoder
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
    for _ in 0..trg_sum.min(15) {
        let target_id = br.read(32)? as u32;
        let result_sum = br.read(4)? as usize;
        for _ in 0..result_sum.min(8) {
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
                let skillchain = MSG_SKILLCHAIN.contains(&proc_message);
                let text =
                    popup_text(proc_message, proc_value).filter(|_| skillchain || main.is_some());
                if let Some(text) = text {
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
                let text = popup_text(spike_message, spike_value).filter(|_| main.is_some());
                if let Some(text) = text {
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

    #[test]
    fn a_drain_result_is_a_recovery_coloured_popup_on_the_drained_target() {
        for message in [187, 225, 226, 227, 228] {
            assert_eq!(
                popup_text(message, 45),
                Some(CombatPopupText::Recovery(45)),
                "message {message}"
            );
        }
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
    fn a_normal_a_critical_and_a_zero_hit_all_show_a_number() {
        for (message, value) in [(1, 42), (67, 90), (1, 0)] {
            assert_eq!(
                popup_text(message, value),
                Some(CombatPopupText::Damage(value)),
                "message {message}"
            );
        }
    }

    #[test]
    fn a_dodge_a_parry_a_shadow_and_a_resist_show_miss() {
        for message in [30, 31, 32, 70, 75, 85, 283] {
            assert_eq!(
                popup_text(message, 1),
                Some(CombatPopupText::Miss),
                "message {message}"
            );
        }
    }

    #[test]
    fn a_result_that_gives_an_effect_shows_nothing() {
        let mut w = Bits::header(PC, 1, 4);
        w.put(HARE, 32);
        w.put(1, 4);
        w.result(33, 230, None);
        assert!(decode_battle2_popups(&w.bytes).is_none());
    }

    #[test]
    fn an_additional_effect_drain_takes_the_recovery_look() {
        let mut w = Bits::header(PC, 1, 1);
        w.put(HARE, 32);
        w.put(1, 4);
        w.result(42, 1, Some((12, 161)));
        let (_, _, results) = decode_battle2_popups(&w.bytes).expect("popups");
        let texts: Vec<_> = results.iter().map(|r| r.text).collect();
        assert_eq!(
            texts,
            vec![CombatPopupText::Damage(42), CombatPopupText::Recovery(12)]
        );
        assert_eq!(results[1].battle.slot, BattleResultSlot::AdditionalEffect);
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
    fn a_truncated_body_yields_nothing() {
        let mut w = Bits::header(PC, 1, 1);
        w.put(HARE, 32);
        assert!(decode_battle2_popups(&w.bytes).is_none());
    }
}
