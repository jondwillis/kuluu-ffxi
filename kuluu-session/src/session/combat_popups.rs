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
//! Job-ability damage (Violent Flourish, stunning or not) shows its number, and a job ability that
//! misses its target (Quickstep, Jump) shows "Miss!"
//! (docs/combat-popup-remaining-types-paired-implement-084c-w506-20261225.json).
//! Additional-effect damage of a weapon (163) or an enspell (229) is a second number over the
//! struck target, and spikes damage (44) a number over the attacker who took it.
//! Other result messages (parry, other job-ability and additional-effect forms) were not observed
//! showing text and stay silent.

use kuluu_snapshot::{
    BattlePacketKind, BattleResultMeta, BattleResultSlot, CombatPopupResult, CombatPopupText,
};

use super::battle_text::{BATTLE2_MAX_RESULTS, BATTLE2_MAX_TARGETS};
use super::BattleBitReader;

// Message numbers of the battle-message table (vendor/server/scripts/enum/msg.lua names).
const MSG_HIT_DMG: u16 = 1;
const MSG_MAGIC_DMG: u16 = 2;
const MSG_HIT_MISS: u16 = 15;
/// "<target>'s spikes deal N points of damage to the attacker."
const MSG_SPIKES_DAMAGE: u16 = 44;
/// "<target> recovers N HP."
const MSG_RECOVER_HP: u16 = 24;
/// "<caster> casts <spell>. <target> recovers N HP."
const MSG_MAGIC_RECOVERS_HP: u16 = 7;
const MSG_HIT_CRIT: u16 = 67;
/// "Additional effect: N points of damage.", a weapon's proc.
const MSG_ADDED_EFFECT_DAMAGE: u16 = 163;
/// "<user> uses <ability>. <target> takes <n> points of damage.", Violent Flourish on a target it
/// does not stun.
const MSG_USES_ABILITY_TAKES_DAMAGE: u16 = 110;
/// "<user> uses <ability>, but misses.", Quickstep's miss.
const MSG_JA_MISS: u16 = 158;
const MSG_DAMAGE: u16 = 185;
/// An enspell's additional damage.
const MSG_ENSPELL_DAMAGE: u16 = 229;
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
/// A job ability that misses the target it names, Jump's miss.
const MSG_USES_JA_MISS: u16 = 324;
const MSG_RANGED_HIT: u16 = 352;
const MSG_RANGED_CRIT: u16 = 353;
const MSG_RANGED_MISS: u16 = 354;
const MSG_RANGED_SQUARELY: u16 = 576;
const MSG_RANGED_PUMMELS: u16 = 577;
/// Violent Flourish that stuns: "<target> takes <n> points of damage." and is stunned.
const MSG_JA_STUN_DAMAGE: u16 = 522;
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
        | MSG_USES_ABILITY_TAKES_DAMAGE
        | MSG_JA_STUN_DAMAGE
        | MSG_RANGED_HIT
        | MSG_RANGED_CRIT
        | MSG_RANGED_SQUARELY
        | MSG_RANGED_PUMMELS => Some(CombatPopupText::Damage(value)),
        MSG_RECOVER_HP
        | MSG_MAGIC_RECOVERS_HP
        | MSG_SKILL_DRAIN_HP
        | MSG_MAGIC_DRAIN_HP
        | MSG_MAGIC_DRAIN_MP => Some(CombatPopupText::Recovery(value)),
        MSG_HIT_MISS | MSG_SKILL_MISS | MSG_RANGED_MISS | MSG_JA_MISS | MSG_USES_JA_MISS => {
            Some(CombatPopupText::Miss)
        }
        _ => None,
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
    for _ in 0..trg_sum.min(BATTLE2_MAX_TARGETS) {
        let target_id = br.read(32)? as u32;
        let result_sum = br.read(4)? as usize;
        for _ in 0..result_sum.min(BATTLE2_MAX_RESULTS) {
            // resolution(3), kind(2), animation(12), info(5), hitDistortion(2), knockback(3).
            for bits in [3, 2, 12, 5, 2, 3] {
                br.read(bits)?;
            }
            let value = br.read(17)? as u32;
            let message = br.read(10)? as u16;
            let _modifier = br.read(31)?;
            let main = main_text(message, value);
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
                let added_effect = main.is_some()
                    && matches!(proc_message, MSG_ADDED_EFFECT_DAMAGE | MSG_ENSPELL_DAMAGE);
                if skillchain || added_effect {
                    results.push(CombatPopupResult {
                        target_id,
                        text: CombatPopupText::Damage(proc_value),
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
                if main.is_some() && spike_message == MSG_SPIKES_DAMAGE {
                    results.push(CombatPopupResult {
                        target_id: actor_id,
                        text: CombatPopupText::Damage(spike_value),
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
