//! The 0x028 results the client shows as floating text over their target.
//!
//! Observed on the pinned reference (game 30261102_0, baseline profile): a melee hit, a
//! critical hit, weapon-skill damage, spell damage, a ranged hit and Jump's damage show their
//! number, including zero; a melee or ranged miss, and a monster skill that misses a player,
//! show "Miss!"; a closed skillchain shows its damage as a second number. A Cure that restores
//! HP shows its amount as a blue-white number over the one healed (survey-67d9-p13: the player
//! and another character outside the party).
//! HP or MP a drain takes shows as a blue-white number over the one drained: the monster for
//! Drain and Aspir, the player for a monster's Blood Saber.
//! Magic-burst damage shows a number in the earlier survey captures. docs/combat-popup-observations.md lists the trials.
//! Ranged critical and "pummels" hits share the observed ranged hit's family and show too.
//! Other result messages (parry, other job-ability forms, additional-effect damage) were not
//! observed showing text and stay silent.

use kuluu_snapshot::{
    BattlePacketKind, BattleResultMeta, BattleResultSlot, CombatPopupResult, CombatPopupText,
};

use super::BattleBitReader;

// Message numbers of the battle-message table (vendor/server/scripts/enum/msg.lua names).
const MSG_HIT_DMG: u16 = 1;
const MSG_MAGIC_DMG: u16 = 2;
const MSG_HIT_MISS: u16 = 15;
/// "<target> recovers N HP."
const MSG_RECOVER_HP: u16 = 24;
/// "<caster> casts <spell>. <target> recovers N HP."
const MSG_MAGIC_RECOVERS_HP: u16 = 7;
const MSG_HIT_CRIT: u16 = 67;
const MSG_DAMAGE: u16 = 185;
/// "<user> uses <skill>, but misses <target>."
const MSG_SKILL_MISS: u16 = 188;
/// "<user> uses <skill>. <n> HP drained from <target>."
const MSG_SKILL_DRAIN_HP: u16 = 187;
/// "<caster> casts <spell>. <n> HP drained from <target>."
const MSG_MAGIC_DRAIN_HP: u16 = 227;
/// "<caster> casts <spell>. <n> MP drained from <target>."
const MSG_MAGIC_DRAIN_MP: u16 = 228;
const MSG_MAGIC_BURST_DAMAGE: u16 = 252;
const MSG_DAMAGE_SECONDARY: u16 = 264;
/// "<user> uses <ability>. <target> takes <n> points of damage.", Jump's result.
const MSG_USES_JA_TAKE_DAMAGE: u16 = 317;
const MSG_RANGED_HIT: u16 = 352;
const MSG_RANGED_CRIT: u16 = 353;
const MSG_RANGED_MISS: u16 = 354;
const MSG_RANGED_SQUARELY: u16 = 576;
const MSG_RANGED_PUMMELS: u16 = 577;
/// "Skillchain: <property>. <target> takes <n> points of damage." for each chain property,
/// Light (288) through Cosmic Elucidation (302).
const MSG_SKILLCHAIN: std::ops::RangeInclusive<u16> = 288..=302;

fn main_text(message: u16, value: u32) -> Option<CombatPopupText> {
    match message {
        MSG_HIT_DMG
        | MSG_MAGIC_DMG
        | MSG_HIT_CRIT
        | MSG_DAMAGE
        | MSG_MAGIC_BURST_DAMAGE
        | MSG_DAMAGE_SECONDARY
        | MSG_USES_JA_TAKE_DAMAGE
        | MSG_RANGED_HIT
        | MSG_RANGED_CRIT
        | MSG_RANGED_SQUARELY
        | MSG_RANGED_PUMMELS => Some(CombatPopupText::Damage(value)),
        MSG_RECOVER_HP
        | MSG_MAGIC_RECOVERS_HP
        | MSG_SKILL_DRAIN_HP
        | MSG_MAGIC_DRAIN_HP
        | MSG_MAGIC_DRAIN_MP => Some(CombatPopupText::Recovery(value)),
        MSG_HIT_MISS | MSG_SKILL_MISS | MSG_RANGED_MISS => Some(CombatPopupText::Miss),
        _ => None,
    }
}

/// Every popup-bearing result of one 0x028, in packet order, with the caster and the
/// category. Walks the same bit layout as the battle-log decoder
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
            if let Some(text) = main_text(message, value) {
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
                if MSG_SKILLCHAIN.contains(&proc_message) {
                    results.push(CombatPopupResult {
                        target_id,
                        text: CombatPopupText::Damage(proc_value),
                        skillchain: true,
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
                for bits in [6, 4, 14, 10] {
                    br.read(bits)?;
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

    #[test]
    fn a_drain_result_is_a_recovery_coloured_popup_on_the_drained_target() {
        for message in [MSG_SKILL_DRAIN_HP, MSG_MAGIC_DRAIN_HP, MSG_MAGIC_DRAIN_MP] {
            assert_eq!(
                main_text(message, 45),
                Some(CombatPopupText::Recovery(45)),
                "message {message}"
            );
        }
        for unobserved in [225, 226] {
            assert_eq!(main_text(unobserved, 45), None, "message {unobserved}");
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
    fn parries_show_nothing() {
        let mut w = Bits::header(PC, 1, 4);
        w.put(HARE, 32);
        w.put(1, 4);
        w.result(0, 70, None);
        assert!(decode_battle2_popups(&w.bytes).is_none());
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
