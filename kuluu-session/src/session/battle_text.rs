//! Battle, system and check message decoding and text composition.

use super::*;

/// The target id and message number of a 0x029 or 0x02D body.
pub(super) fn battle_message_number(data: &[u8]) -> Option<(u32, u16)> {
    let target = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?);
    let message = u16::from_le_bytes(data.get(20..22)?.try_into().ok()?);
    (data.len() >= 24).then_some((target, message))
}

/// The target id of a 0x029 or 0x02D body.
pub(super) fn battle_message_target(data: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(4..8)?.try_into().ok()?))
}

pub(super) fn battle_message_audio_event(data: &[u8], is_029: bool) -> Option<AgentEvent> {
    if data.len() < 24 {
        return None;
    }
    let cas_id = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let (data1, data2) = if is_029 {
        (
            u32::from_le_bytes(data[8..12].try_into().unwrap()),
            u32::from_le_bytes(data[12..16].try_into().unwrap()),
        )
    } else {
        (
            u32::from_le_bytes(data[12..16].try_into().unwrap()),
            u32::from_le_bytes(data[16..20].try_into().unwrap()),
        )
    };
    let message_num = u16::from_le_bytes(data[20..22].try_into().unwrap());
    match message_num {
        level_up_hold::LEVEL_UP_MESSAGE => Some(AgentEvent::LevelUp { player_id: cas_id }),
        53 => Some(AgentEvent::SkillLevelUp {
            skill_id: data1 as u16,
            level: data2,
        }),
        _ => None,
    }
}

// vendor/server/src/map/enums/msg_basic.h MsgBasic: the answers
// vendor/server/src/map/ai/controllers/player_controller.cpp
// CPlayerController::Engage and entities/char_entity.cpp
// CCharEntity::applyTargetRestrictions give a 0x01A Attack in place of the
// 0x058 accept. pub(crate) so the reactor tests name them.
pub(crate) const MSG_BASIC_ALREADY_CLAIMED: u16 = 12;
pub(crate) const MSG_BASIC_TOO_FAR_AWAY: u16 = 78;
pub(crate) const MSG_BASIC_WAIT_LONGER: u16 = 94;
pub(crate) const MSG_BASIC_CANNOT_ON_THAT_TARGET: u16 = 155;
pub(crate) const MSG_BASIC_CANNOT_ATTACK_TARGET: u16 = 446;
pub(super) const ENGAGE_REFUSAL_IDS: [u16; 5] = [
    MSG_BASIC_ALREADY_CLAIMED,
    MSG_BASIC_TOO_FAR_AWAY,
    MSG_BASIC_WAIT_LONGER,
    MSG_BASIC_CANNOT_ON_THAT_TARGET,
    MSG_BASIC_CANNOT_ATTACK_TARGET,
];

/// A 0x029 from CPlayerController::Engage carries cas = self; the refusal
/// events of other casters are theirs, not ours.
pub(super) fn emit_engage_refusal_event(data: &[u8], self_char_id: u32, event_tx: &EventSender) {
    if data.len() < 24 {
        return;
    }
    let cas_id = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let message_num = u16::from_le_bytes(data[20..22].try_into().unwrap());
    if cas_id == self_char_id && ENGAGE_REFUSAL_IDS.contains(&message_num) {
        let _ = event_tx.send(AgentEvent::EngageRefused { message_num });
    }
}

// vendor/server/src/map/enums/msg_basic.h MsgBasic — the ids whose client text reports a
// refused action (the engage refusals "Unable to see <target>." / "<target> is out of
// range.", plus the spell/item/pet refusal family). The Battle tab is display-hidden by
// default, so a refused action whose only feedback parks there reads as nothing happened;
// these route to the main log instead.
pub(super) const BATTLE_REJECTION_IDS: &[u16] = &[
    4, 5, 12, 16, 18, 22, 34, 35, 36, 39, 40, 47, 49, 56, 62, 71, 76, 78, 87, 88, 89, 92, 94, 155,
    190, 191, 192, 199, 210, 215, 216, 217, 218, 235, 307, 313, 315, 316, 328, 337, 339, 347, 356,
    428, 429, 445, 446, 512, 574, 575, 660, 661, 662, 665, 666, 700, 717, 742, 745, 773,
];

pub(super) fn battle_line_channel(message_num: u16) -> ChatChannel {
    if BATTLE_REJECTION_IDS.contains(&message_num) {
        ChatChannel::System
    } else {
        ChatChannel::Battle
    }
}

/// The lines of one battle message packet, each on the log mode the player
/// `self_id` sees it under.
pub(super) fn decode_battle_message(
    data: &[u8],
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    is_029: bool,
    mes_basic: Option<&MesBasicTables>,
    self_id: u32,
    party: &PartyRoster,
) -> Vec<ChatLine> {
    let mut lines = decode_battle_message_lines(data, name_cache, kind_cache, is_029, mes_basic);
    if data.len() >= 24 {
        let cas_id = u32::from_le_bytes(data[0..4].try_into().unwrap());
        let tar_id = u32::from_le_bytes(data[4..8].try_into().unwrap());
        let message_num = u16::from_le_bytes(data[20..22].try_into().unwrap());
        let meta = kuluu_snapshot::BattleResultMeta {
            packet: if is_029 {
                kuluu_snapshot::BattlePacketKind::Message
            } else {
                kuluu_snapshot::BattlePacketKind::Message2
            },
            message_id: message_num,
            source_id: cas_id,
            target_id: tar_id,
            slot: kuluu_snapshot::BattleResultSlot::Main,
        };
        for line in &mut lines {
            line.battle = Some(meta);
        }
        tracing::debug!(
            target: "kuluu_session::battle_message",
            message_num,
            cas_id,
            tar_id,
            is_029,
            lines = lines.len(),
        );
        if lines.is_empty() && message_num != MSG_TRUST_PARTY {
            record_unrendered_battle_message(message_num);
        }
        battle_log_mode::classify(
            &mut lines,
            message_num,
            cas_id,
            tar_id,
            self_id,
            party,
            battle_log_mode::ActorKinds {
                caster: entity_kind(cas_id, kind_cache),
                target: entity_kind(tar_id, kind_cache),
            },
        );
        if message_num == battle_log_mode::MSG_EXP_CHAIN {
            battle_log_mode::join_own_damage_entry(&mut lines, message_num);
        }
    }
    lines
}

/// Battle messages that produced no log line, counted for diagnostics. The
/// baseline log prints nothing for them rather than an invented line.
pub(super) static UNRENDERED_BATTLE_MESSAGES: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// How many battle messages this process received but could not render.
pub fn unrendered_battle_message_count() -> u64 {
    UNRENDERED_BATTLE_MESSAGES.load(std::sync::atomic::Ordering::Relaxed)
}

pub(super) fn record_unrendered_battle_message(message_num: u16) {
    let total = UNRENDERED_BATTLE_MESSAGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    tracing::warn!(
        target: "kuluu_session::battle_message",
        message_num,
        total,
        "battle message has no text in the install table or fallback; nothing logged"
    );
}

pub(super) fn decode_battle_message_lines(
    data: &[u8],
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    is_029: bool,
    mes_basic: Option<&MesBasicTables>,
) -> Vec<ChatLine> {
    if data.len() < 24 {
        return Vec::new();
    }
    let cas_id = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let tar_id = u32::from_le_bytes(data[4..8].try_into().unwrap());
    let (data1, data2) = if is_029 {
        (
            u32::from_le_bytes(data[8..12].try_into().unwrap()),
            u32::from_le_bytes(data[12..16].try_into().unwrap()),
        )
    } else {
        (
            u32::from_le_bytes(data[12..16].try_into().unwrap()),
            u32::from_le_bytes(data[16..20].try_into().unwrap()),
        )
    };
    let message_num = u16::from_le_bytes(data[20..22].try_into().unwrap());

    let cas_name = name_for_id(cas_id, name_cache);
    let tar_name = name_for_id(tar_id, name_cache);
    let cas_articleless = battle_name_is_articleless(cas_id, &cas_name, kind_cache);
    let tar_articleless = battle_name_is_articleless(tar_id, &tar_name, kind_cache);
    let cas_female = is_female(cas_id, kind_cache);
    let tar_female = is_female(tar_id, kind_cache);
    let cas_plural = is_plural(cas_id, kind_cache);
    let tar_plural = is_plural(tar_id, kind_cache);
    let sender = if subject_is_tar(message_num) {
        tar_name.clone()
    } else {
        cas_name.clone()
    };
    let mut numbers = [0i64; sysmes::PARAM_SLOTS];
    numbers[MES_PARAM_ACTION_ID] = data1 as i64;
    numbers[MES_PARAM_MAIN_VALUE] = data2 as i64;
    if is_check_message(message_num) {
        if let Some(lines) = compose_mes_basic(
            mes_basic,
            message_num,
            BattleNames {
                cas: &cas_name,
                tar: &tar_name,
                cas_articleless,
                tar_articleless,
                cas_female,
                tar_female,
                cas_plural,
                tar_plural,
            },
            numbers,
            &cas_name,
        ) {
            return lines;
        }
    }
    if let Some(text) = synth_check_line(message_num, data1, data2, &cas_name, &tar_name) {
        return vec![ChatLine {
            spans: Vec::new(),
            channel: battle_line_channel(message_num),
            sender: cas_name,
            text,
            server_ts: 0,
            relation: None,
            result: None,
            battle: None,
        }];
    }

    if message_num == MSG_TRUST_PARTY {
        return trust_party_lines(mes_basic, &cas_name, data1);
    }

    // Both message packets carry their two data words in the parameter slots the
    // entry addresses as 0 and 1
    // (vendor/server/src/map/packets/s2c/0x029_battle_message.h
    // GP_SERV_COMMAND_BATTLE_MESSAGE Data,
    // vendor/server/src/map/packets/s2c/0x02d_battle_message2.h
    // GP_SERV_COMMAND_BATTLE_MESSAGE2 Data).
    if let Some(lines) = compose_mes_basic(
        mes_basic,
        message_num,
        BattleNames {
            cas: &cas_name,
            tar: &tar_name,
            cas_articleless,
            tar_articleless,
            cas_female,
            tar_female,
            cas_plural,
            tar_plural,
        },
        numbers,
        &sender,
    ) {
        return lines;
    }
    // An entry the install table has but the composer cannot render fails the
    // reference expander, so the line is dropped rather than replaced by the
    // scraped wording (for example a menu name its caller did not supply).
    if mes_basic.is_some_and(|t| t.has_entry(message_num as usize)) {
        return Vec::new();
    }

    let Some(raw) = fallback_template(message_num) else {
        return Vec::new();
    };
    let text = substitute_battle_placeholders(
        &raw,
        BattleNames {
            cas: &cas_name,
            tar: &tar_name,
            cas_articleless,
            tar_articleless,
            cas_female,
            tar_female,
            cas_plural,
            tar_plural,
        },
        data1,
        data2,
        message_num,
        None,
    );
    vec![ChatLine {
        spans: Vec::new(),
        channel: battle_line_channel(message_num),
        sender,
        text,
        server_ts: 0,
        relation: None,
        result: None,
        battle: None,
    }]
}

#[derive(Clone)]
pub(super) struct BattleBitReader<'a> {
    data: &'a [u8],
    pub(super) pos: usize,
}

impl<'a> BattleBitReader<'a> {
    pub(super) fn new(data: &'a [u8], start_bit: usize) -> Self {
        Self {
            data,
            pos: start_bit,
        }
    }

    pub(super) fn read(&mut self, bits: u32) -> Option<u64> {
        debug_assert!(bits <= 32);
        if bits == 0 {
            return Some(0);
        }
        let byte_offset = self.pos / 8;
        let bit_in_byte = self.pos % 8;
        let total_bits = bits as usize + bit_in_byte;
        // Bound reads to covered bytes so complete terminal fields do not require packet padding.
        let span = total_bits.div_ceil(8);
        if byte_offset.checked_add(span)? > self.data.len() {
            return None;
        }
        let mut bytes = [0u8; 8];
        bytes[..span].copy_from_slice(&self.data[byte_offset..byte_offset + span]);
        let value = u64::from_le_bytes(bytes);
        let mask = if bits == 64 {
            u64::MAX
        } else {
            (1u64 << bits) - 1
        };
        self.pos += bits as usize;
        Some((value >> bit_in_byte) & mask)
    }
}

// vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack — header packs actorId(32),
// trg_sum(6), res_sum(4), cmd_no(4), cmd_arg(32), info(32), then per target actorId(32) +
// resultCount(4). Only the first target is read: walking the rest requires re-walking the
// variable-length result blocks, and XIM likewise attaches to `context.primaryTargetId`
// (ParticleGeneratorAttachment.kt updateAssociatedPosition sourceActor).
#[derive(Debug, Clone, Copy)]
pub struct Battle2Header {
    pub actor_id: u32,
    /// None preserves a truncated header distinction; zero is a complete received value.
    pub info: Option<u32>,
    pub action_id: u32,
    pub action_kind: u8,
    pub primary_target_id: Option<u32>,
    /// Complete first-result value; absence preserves missing or truncated input.
    pub first_value: Option<u32>,
    pub first_resolution: Option<u8>,

    // 0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack — the first result block's resolution(3), kind(2, skipped), and
    // animation(12). Decoded only for `CATEGORY_BASIC_ATTACK`: there `animation` is the swing
    // slot (attack.h AttackAnimation) and these are the only per-swing data — which arm swung and whether
    // it landed. For any other category `animation` is a skill/anim id whose low values would
    // decode as a fabricated swing, so this stays `None`. A target-less or truncated body
    // carries no result at all.
    pub first_result: Option<ffxi_proto::melee::MeleeResult>,

    // The same 12 `animation` bits, uninterpreted. For every non-attack category this is the
    // index the caster's effect DAT is keyed by — LSB fills it from the spell's/ability's/
    // weapon skill's own animation column (charentity.cpp CCharEntity::OnAbility, 1602; magic_state.cpp), which
    // is what the client resolves against its file table rather than the action id.
    pub animation: Option<u16>,

    /// The first result block's outcome bits, read for every category (unlike `first_result`,
    /// which is gated to basic attacks). Absent when no result block was read.
    pub first_outcome: Option<ffxi_proto::melee::ResultOutcome>,
}

// KULUU_COMBAT_LOG=1 - ground-truth trace of BATTLE2 packets: re-reads the header bits
// independently (same order as vendor/server/src/map/packets/s2c/0x028_battle2.cpp) so "the
// packet carries no result block" is distinguishable from
// "our parser dropped it". Read-only; no behaviour change.
pub(super) fn combat_log_enabled() -> bool {
    static ONCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    env_flag(&ONCE, "KULUU_COMBAT_LOG")
}

pub(super) fn battle2_debug_dump(data: &[u8]) {
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32).map(|v| v as u32);
    let trg_sum = br.read(6);
    let _res_sum = br.read(4);
    let kind = br.read(4);
    let action_id = br.read(32).map(|v| v as u32);
    let _info = br.read(32);
    let target = br.read(32).map(|v| v as u32);
    let nres = br.read(4);
    let first = matches!(nres, Some(n) if n > 0).then(|| {
        (
            br.read(3),  // resolution
            br.read(2),  // kind
            br.read(12), // animation
            br.read(5),  // info
            br.read(2),  // hitDistortion
            br.read(3),  // knockback
                         // vendor/server/src/map/packets/s2c/0x028_battle2.cpp
        )
    });
    tracing::debug!(
        target: "combat",
        "COMBAT_B2 len={} actor={:?} trg_sum={:?} kind={:?} actid={:?} target={:?} nres={:?} first=(res,kind,anim,info,dist,kb)={:?}",
        data.len(),
        actor_id,
        trg_sum,
        kind,
        action_id,
        target,
        nres,
        first
    );
}

pub fn decode_battle2_header(data: &[u8]) -> Option<Battle2Header> {
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32)? as u32;
    let trg_sum = br.read(6)?;
    let _res_sum = br.read(4)?;
    let action_kind = br.read(4)? as u8;
    let action_id = br.read(32)? as u32;
    let info = br.read(32).map(|value| value as u32);
    // LSB rounds the packet to a 4-byte size (basic.h setSize), so a target carrying no results can
    // end the body before these trailing reads. Degrade to "no target" rather than dropping the
    // whole action — the sibling decode_battle2_action tolerates the same short payload.
    let primary_target_id = br.read(32).filter(|_| trg_sum > 0).map(|id| id as u32);
    // vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack -
    // resolution(3), kind(2), animation(12), info(5), hitDistortion(2), knockback(3) in LSB write
    // order.
    let first = primary_target_id
        .and_then(|_| br.read(4))
        .filter(|count| *count > 0)
        .and_then(|_| {
            let resolution = br.read(3)? as u8;
            let _kind = br.read(2)?;
            let animation = br.read(12)? as u16;
            let info = br.read(5)? as u8;
            let hit_distortion = br.read(2)? as u8;
            let knockback = br.read(3)? as u8;
            let outcome =
                ffxi_proto::melee::ResultOutcome::from_wire(info, hit_distortion, knockback);
            Some((resolution, animation, outcome))
        });
    let first_value = first.and_then(|_| br.read(17)).map(|value| value as u32);
    let first_result = first
        .filter(|_| action_kind == ffxi_proto::melee::CATEGORY_BASIC_ATTACK)
        .and_then(|(resolution, animation, outcome)| {
            ffxi_proto::melee::MeleeResult::from_wire(
                resolution,
                animation,
                outcome.info,
                outcome.hit_distortion,
                outcome.knockback,
            )
        });
    Some(Battle2Header {
        actor_id,
        info,
        action_id,
        action_kind,
        primary_target_id,
        first_result,
        first_value,
        first_resolution: first.map(|(resolution, _, _)| resolution),
        animation: first.map(|(_, animation, _)| animation),
        first_outcome: first.map(|(_, _, outcome)| outcome),
    })
}

/// The finishes whose effect routine the pinned reference runs for each entry of the action
/// (FFXiMain.dll 30261102_0, category table VA 0x1009E6E4).
const EFFECT_FINISHES: [u8; 8] = {
    use ffxi_proto::melee::*;
    [
        CATEGORY_SKILL_FINISH,
        CATEGORY_MAGIC_FINISH,
        CATEGORY_ITEM_FINISH,
        CATEGORY_ABILITY_FINISH,
        CATEGORY_MOB_SKILL_FINISH,
        CATEGORY_PET_SKILL_FINISH,
        CATEGORY_DANCE_FINISH,
        CATEGORY_RUN_FINISH,
    ]
};

/// The entries of an s2c 0x028 in packet order, or `None` for an action with one. An action on
/// several targets has one entry per target, with its first result. An effect finish on one target
/// has one entry per result. The packet's 6-bit target count is the only cap on targets. A target
/// whose results are cut off is left out with the ones after it.
pub(super) fn decode_battle2_targets(
    data: &[u8],
) -> Option<(u32, Vec<kuluu_snapshot::ActionTargetResult>)> {
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32)? as u32;
    let target_count = br.read(6)?;
    let _res_sum = br.read(4)?;
    let category = br.read(4)? as u8;
    let _cmd_arg = br.read(32)?;
    let _info = br.read(32)?;
    let kept = if target_count == 1 && EFFECT_FINISHES.contains(&category) {
        BATTLE2_MAX_RESULTS
    } else {
        1
    };
    let mut target = || {
        let empty = kuluu_snapshot::ActionTargetResult {
            target_id: br.read(32)? as u32,
            ..Default::default()
        };
        let results = br.read(4)? as usize;
        let mut entries = vec![empty; results.clamp(1, kept)];
        for index in 0..results {
            if let Some(entry) = entries.get_mut(index) {
                let mut result = br.clone();
                entry.resolution = result.read(3)? as u8;
                let _kind = result.read(2)?;
                let _animation = result.read(12)?;
                entry.info = result.read(5)? as u8;
                entry.hit_distortion = result.read(2)? as u8;
                let _knockback = result.read(3)?;
                entry.value = result.read(17)? as u32;
            }
            skip_battle2_result(&mut br)?;
        }
        Some(entries)
    };
    let entries: Vec<_> = (0..target_count)
        .map_while(|_| target())
        .flatten()
        .collect();
    (entries.len() > 1).then_some((actor_id, entries))
}

/// The most targets a 0x028 names in its 6-bit count. The pinned reference reads them all (VA
/// 0x1018E0B4).
pub(super) const BATTLE2_MAX_TARGETS: usize = 63;
/// The results per target that the 0x028 walks read, at most.
pub(super) const BATTLE2_MAX_RESULTS: usize = 8;

/// The results of each target that show, in an action with `target_count` targets. With several
/// targets the pinned reference makes one entry per target from its first result and drops the
/// rest (docs/action-result-loop-implement-d433-w218-20261227.json, "Entries").
pub(super) const fn battle2_results_shown(target_count: usize) -> usize {
    if target_count > 1 {
        1
    } else {
        BATTLE2_MAX_RESULTS
    }
}
// Field widths of one result block, its optional proc block and its optional
// react block, in write order
// (vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack).
const BATTLE2_RESULT_BITS: [u32; 8] = [3, 2, 12, 5, 5, 17, 10, 31];
const BATTLE2_PROC_BITS: [u32; 4] = [6, 4, 17, 10];
const BATTLE2_REACT_BITS: [u32; 4] = [6, 4, 14, 10];

fn skip_battle2_result(br: &mut BattleBitReader<'_>) -> Option<()> {
    for bits in BATTLE2_RESULT_BITS {
        br.read(bits)?;
    }
    for optional in [BATTLE2_PROC_BITS, BATTLE2_REACT_BITS] {
        if br.read(1)? != 0 {
            for bits in optional {
                br.read(bits)?;
            }
        }
    }
    Some(())
}

/// The actor id and every target id of a 0x028 body. A truncated body gives
/// the targets read before the cut.
pub(super) fn battle2_actor_and_targets(data: &[u8]) -> Option<(u32, Vec<u32>)> {
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32)? as u32;
    let trg_sum = br.read(6)? as usize;
    let mut targets = Vec::new();
    // res_sum(4), cmd_no(4), cmd_arg(32), info(32).
    for bits in [4, 4, 32, 32] {
        if br.read(bits).is_none() {
            return Some((actor_id, targets));
        }
    }
    for _ in 0..trg_sum.min(BATTLE2_MAX_TARGETS) {
        let Some(target_id) = br.read(32) else {
            break;
        };
        targets.push(target_id as u32);
        let Some(result_sum) = br.read(4) else {
            break;
        };
        for _ in 0..(result_sum as usize).min(BATTLE2_MAX_RESULTS) {
            if skip_battle2_result(&mut br).is_none() {
                return Some((actor_id, targets));
            }
        }
    }
    Some((actor_id, targets))
}

pub(super) fn decode_battle2_action(
    data: &[u8],
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    mes_basic: Option<&MesBasicTables>,
    self_id: u32,
    party: &PartyRoster,
) -> Vec<ChatLine> {
    let mut out: Vec<ChatLine> = Vec::new();

    let mut br = BattleBitReader::new(data, 8);

    let actor_id = match br.read(32) {
        Some(v) => v as u32,
        None => return out,
    };
    let trg_sum = br.read(6).unwrap_or(0) as usize;
    let _res_sum = br.read(4);

    let cmd_no = br.read(4).unwrap_or(0) as u8;
    let cmd_arg = match br.read(32) {
        Some(v) => v as u32,
        None => return out,
    };
    let _info = br.read(32);

    let cas_name = name_for_id(actor_id, name_cache);
    let cas_articleless = battle_name_is_articleless(actor_id, &cas_name, kind_cache);
    // A start packet's line prints on arrival, so only a finish is tagged for the viewer's hold.
    let action = (!is_start_category(cmd_no)).then(next_battle_action);
    let mut result_index: u8 = 0;

    for _t in 0..trg_sum.min(BATTLE2_MAX_TARGETS) {
        let Some(target_id) = br.read(32) else {
            return out;
        };
        let result_sum = br.read(4).unwrap_or(0) as usize;
        let tar_name = name_for_id(target_id as u32, name_cache);
        let tar_articleless = battle_name_is_articleless(target_id as u32, &tar_name, kind_cache);
        let cas_female = is_female(actor_id, kind_cache);
        let tar_female = is_female(target_id as u32, kind_cache);
        let cas_plural = is_plural(actor_id, kind_cache);
        let tar_plural = is_plural(target_id as u32, kind_cache);

        for r in 0..result_sum.min(BATTLE2_MAX_RESULTS) {
            let _miss = br.read(3);
            let _kind = br.read(2);
            let _sub_kind = br.read(12);
            let _info = br.read(5);
            let _scale = br.read(5);
            let value = br.read(17).unwrap_or(0) as u32;
            let message_num = br.read(10).unwrap_or(0) as u16;
            let result_words = br.read(31).unwrap_or(0) as u32;

            let has_proc = br.read(1).unwrap_or(0) != 0;
            let mut proc_message: u16 = 0;
            let mut proc_value: u32 = 0;
            if has_proc {
                let _proc_kind = br.read(6);
                let _proc_info = br.read(4);
                proc_value = br.read(17).unwrap_or(0) as u32;
                proc_message = br.read(10).unwrap_or(0) as u16;
            }

            let has_react = br.read(1).unwrap_or(0) != 0;
            let mut react_message: u16 = 0;
            let mut react_value: u32 = 0;
            if has_react {
                let _react_kind = br.read(6);
                let _react_info = br.read(4);
                react_value = br.read(14).unwrap_or(0) as u32;
                react_message = br.read(10).unwrap_or(0) as u16;
            }
            if r >= battle2_results_shown(trg_sum) {
                continue;
            }

            // One parameter array per result, so an entry reads whichever
            // block's value it names — the additional-effect and spikes lines
            // address slots of their own.
            // ffxi-dat/src/sysmes.rs
            let mut numbers = [0i64; sysmes::PARAM_SLOTS];
            numbers[MES_PARAM_ACTION_ID] = cmd_arg as i64;
            numbers[MES_PARAM_MAIN_VALUE] = value as i64;
            numbers[MES_PARAM_ADDITIONAL_EFFECT_VALUE] = proc_value as i64;
            numbers[MES_PARAM_SPIKES_VALUE] = react_value as i64;
            numbers[sysmes::RESULT_WORD_PARAM] = result_words as i64;

            for (slot, num, amount) in [
                (kuluu_snapshot::BattleResultSlot::Main, message_num, value),
                (
                    kuluu_snapshot::BattleResultSlot::AdditionalEffect,
                    proc_message,
                    proc_value,
                ),
                (
                    kuluu_snapshot::BattleResultSlot::Reaction,
                    react_message,
                    react_value,
                ),
            ] {
                if num == 0 {
                    continue;
                }
                let mut lines = build_battle2_line(
                    mes_basic,
                    num,
                    BattleNames {
                        cas: &cas_name,
                        tar: &tar_name,
                        cas_articleless,
                        tar_articleless,
                        cas_female,
                        tar_female,
                        cas_plural,
                        tar_plural,
                    },
                    amount,
                    cmd_arg,
                    cmd_no,
                    numbers,
                );
                tracing::debug!(
                    target: "kuluu_session::battle_message",
                    message_num = num,
                    cas_id = actor_id,
                    tar_id = target_id,
                    category = cmd_no,
                    lines = lines.len(),
                    caster_kind = ?entity_kind(actor_id, kind_cache),
                    target_kind = ?entity_kind(target_id as u32, kind_cache),
                );
                battle_log_mode::classify(
                    &mut lines,
                    num,
                    actor_id,
                    target_id as u32,
                    self_id,
                    party,
                    battle_log_mode::ActorKinds {
                        caster: entity_kind(actor_id, kind_cache),
                        target: entity_kind(target_id as u32, kind_cache),
                    },
                );
                battle_log_mode::join_own_damage_entry(&mut lines, num);
                let meta = crate::state::BattleResultMeta {
                    packet: kuluu_snapshot::BattlePacketKind::Action,
                    message_id: num,
                    source_id: actor_id,
                    target_id: target_id as u32,
                    slot,
                };
                for line in &mut lines {
                    line.battle = Some(meta);
                }
                if let Some(action) = action {
                    let tag = crate::state::BattleResultTag {
                        actor_id,
                        target_id: target_id as u32,
                        action,
                        action_kind: cmd_no,
                        index: result_index,
                    };
                    for line in &mut lines {
                        line.result = Some(tag);
                    }
                }
                out.extend(lines);
            }
            result_index = result_index.saturating_add(1);
        }
    }

    out
}

/// A new number for each tagged 0x028, so the viewer tells two packets of one actor apart.
fn next_battle_action() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub(super) fn is_start_category(cmd_no: u8) -> bool {
    matches!(cmd_no, 7 | 8 | 9 | 10 | 12)
}

/// Walks every target and result of a 0x028 (the same bit layout
/// `decode_battle2_action` reads, vendor/server/src/map/packets/s2c/0x028_battle2.cpp
/// GP_SERV_COMMAND_BATTLE2::pack) and collects the targets whose result landed
/// with a knockback level. A miss carries no shove (research/xim
/// EffectRoutineInstance.kt handleKnockBackRoutine, `context.missed()`), and
/// LSB zeroes the level on an evade anyway (entities/battle_entity.cpp).
/// `None` when nothing knocked back, so the caller sends nothing.
pub(super) fn decode_battle2_knockbacks(
    data: &[u8],
) -> Option<(u32, Vec<crate::state::KnockbackHit>)> {
    use ffxi_proto::melee::ActionResolution;
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32)? as u32;
    let trg_sum = br.read(6)? as usize;
    let _res_sum = br.read(4)?;
    let _cmd_no = br.read(4)?;
    let _cmd_arg = br.read(32)?;
    let _info = br.read(32)?;

    let mut hits = Vec::new();
    for _t in 0..trg_sum.min(BATTLE2_MAX_TARGETS) {
        let target_id = br.read(32)? as u32;
        let result_sum = br.read(4)? as usize;
        for r in 0..result_sum.min(BATTLE2_MAX_RESULTS) {
            let resolution = br.read(3)? as u8;
            let _kind = br.read(2)?;
            let _animation = br.read(12)?;
            let _info = br.read(5)?;
            let _hit_distortion = br.read(2)?;
            let level = br.read(3)? as u8;
            let _param = br.read(17)?;
            let _message = br.read(10)?;
            let _modifier = br.read(31)?;
            if br.read(1)? != 0 {
                let _proc_kind = br.read(6)?;
                let _proc_info = br.read(4)?;
                let _proc_param = br.read(17)?;
                let _proc_message = br.read(10)?;
            }
            if br.read(1)? != 0 {
                let _react_kind = br.read(6)?;
                let _react_info = br.read(4)?;
                let _react_value = br.read(14)?;
                let _react_message = br.read(10)?;
            }
            let landed = !matches!(
                ActionResolution::from_wire(resolution),
                Some(ActionResolution::Miss) | None
            );
            if r < battle2_results_shown(trg_sum) && landed && level > 0 {
                hits.push(crate::state::KnockbackHit { target_id, level });
            }
        }
    }
    (!hits.is_empty()).then_some((actor_id, hits))
}

/// The results after the first on the primary target of a basic-attack 0x028, in packet order. LSB
/// sends one 0x028 for each attack round, and each swing of the round is one result
/// (vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack). `None` for
/// another category, or when the round has one result.
pub(super) fn decode_battle2_follow_up_swings(
    data: &[u8],
) -> Option<(u32, u32, Vec<kuluu_snapshot::FollowUpSwing>)> {
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32)? as u32;
    let trg_sum = br.read(6)?;
    let _res_sum = br.read(4)?;
    let cmd_no = br.read(4)? as u8;
    let _cmd_arg = br.read(32)?;
    let _info = br.read(32)?;
    if trg_sum == 0 || cmd_no != ffxi_proto::melee::CATEGORY_BASIC_ATTACK {
        return None;
    }
    let target_id = br.read(32)? as u32;
    let result_sum = br.read(4)? as usize;
    let mut swings = Vec::new();
    for index in 0..result_sum.min(BATTLE2_MAX_RESULTS) {
        let resolution = br.read(3)? as u8;
        let _kind = br.read(2)?;
        let animation = br.read(12)? as u16;
        let info = br.read(5)? as u8;
        let hit_distortion = br.read(2)? as u8;
        let knockback = br.read(3)? as u8;
        let value = br.read(17)? as u32;
        let _message = br.read(10)?;
        let _modifier = br.read(31)?;
        if br.read(1)? != 0 {
            for bits in [6, 4, 17, 10] {
                br.read(bits)?;
            }
        }
        if br.read(1)? != 0 {
            for bits in [6, 4, 14, 10] {
                br.read(bits)?;
            }
        }
        if index > 0 {
            swings.push(kuluu_snapshot::FollowUpSwing {
                result: (resolution, animation),
                outcome: (info, hit_distortion, knockback),
                value,
            });
        }
    }
    (!swings.is_empty()).then_some((actor_id, target_id, swings))
}

/// The add-effect and spikes kinds of each result on the primary target of a basic-attack or
/// ranged-finish 0x028, in packet order (vendor/server/src/map/packets/s2c/0x028_battle2.cpp
/// GP_SERV_COMMAND_BATTLE2::pack). `None` for another category, or when no result has either.
pub(super) fn decode_battle2_result_reactions(
    data: &[u8],
) -> Option<(u32, Vec<kuluu_snapshot::ResultReaction>)> {
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32)? as u32;
    let trg_sum = br.read(6)?;
    let _res_sum = br.read(4)?;
    let cmd_no = br.read(4)? as u8;
    let _cmd_arg = br.read(32)?;
    let _info = br.read(32)?;
    let carries_reactions = matches!(
        cmd_no,
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK | ffxi_proto::melee::CATEGORY_RANGED_FINISH
    );
    if trg_sum == 0 || !carries_reactions {
        return None;
    }
    let _target_id = br.read(32)?;
    let result_sum = br.read(4)? as usize;
    let mut swings = Vec::new();
    for _ in 0..result_sum.min(BATTLE2_MAX_RESULTS) {
        // resolution(3), kind(2), animation(12), info(5), hitDistortion(2), knockback(3),
        // value(17), message(10), modifier(31).
        for bits in [3, 2, 12, 5, 2, 3, 17, 10, 31] {
            br.read(bits)?;
        }
        let mut reaction = kuluu_snapshot::ResultReaction::default();
        if br.read(1)? != 0 {
            reaction.add_effect_kind = br.read(6)? as u8;
            for bits in [4, 17, 10] {
                br.read(bits)?;
            }
        }
        if br.read(1)? != 0 {
            reaction.spikes_kind = br.read(6)? as u8;
            for bits in [4, 14, 10] {
                br.read(bits)?;
            }
        }
        swings.push(reaction);
    }
    swings
        .iter()
        .any(|r| *r != kuluu_snapshot::ResultReaction::default())
        .then_some((actor_id, swings))
}

/// The add-effect kind of the first target's first result of a 0x028 (the same bit layout
/// `decode_battle2_action` reads), the only result the client's additional-effect stage reads.
/// `None` when that result carries no add-effect block or its kind is zero, so the caller sends
/// nothing.
pub(super) fn decode_battle2_additional_effect(
    data: &[u8],
) -> Option<crate::state::AdditionalEffect> {
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32)? as u32;
    let trg_sum = br.read(6)?;
    let _res_sum = br.read(4)?;
    let _cmd_no = br.read(4)?;
    let _cmd_arg = br.read(32)?;
    let _info = br.read(32)?;
    if trg_sum == 0 {
        return None;
    }
    let target_id = br.read(32)? as u32;
    if br.read(4)? == 0 {
        return None;
    }
    // resolution(3), kind(2), animation(12), info(5), hitDistortion(2), knockback(3),
    // value(17), message(10), modifier(31).
    for bits in [3, 2, 12, 5, 2, 3, 17, 10, 31] {
        br.read(bits)?;
    }
    if br.read(1)? == 0 {
        return None;
    }
    let kind = br.read(6)? as u8;
    (kind != 0).then_some(crate::state::AdditionalEffect {
        actor_id,
        target_id,
        kind,
    })
}

/// The caster and target names that battle text substitutes, with the flags
/// that drop the leading article for each.
#[derive(Clone, Copy)]
pub(super) struct BattleNames<'a> {
    pub(super) cas: &'a str,
    pub(super) tar: &'a str,
    pub(super) cas_articleless: bool,
    pub(super) tar_articleless: bool,
    pub(super) cas_female: bool,
    pub(super) tar_female: bool,
    pub(super) cas_plural: bool,
    pub(super) tar_plural: bool,
}

pub(super) fn build_battle2_line(
    mes_basic: Option<&MesBasicTables>,
    message_num: u16,
    names: BattleNames<'_>,
    amount: u32,
    action_id: u32,
    category: u8,
    numbers: [i64; sysmes::PARAM_SLOTS],
) -> Vec<ChatLine> {
    let BattleNames {
        cas: cas_name,
        tar: tar_name,
        cas_articleless,
        tar_articleless,
        cas_female,
        tar_female,
        cas_plural,
        tar_plural,
    } = names;
    let sender = if subject_is_tar(message_num) {
        tar_name
    } else {
        cas_name
    };
    if let Some(lines) = compose_mes_basic(
        mes_basic,
        message_num,
        BattleNames {
            cas: cas_name,
            tar: tar_name,
            cas_articleless,
            tar_articleless,
            cas_female,
            tar_female,
            cas_plural,
            tar_plural,
        },
        numbers,
        sender,
    ) {
        return lines;
    }
    // An entry the install table has but the composer cannot render fails the
    // reference expander, so the line is dropped rather than replaced by the
    // scraped wording (for example a menu name its caller did not supply).
    if mes_basic.is_some_and(|t| t.has_entry(message_num as usize)) {
        return Vec::new();
    }

    let Some(raw) = fallback_template(message_num) else {
        return Vec::new();
    };
    let resource_id = if is_start_category(category) {
        amount
    } else {
        action_id
    };
    let text = substitute_battle_placeholders(
        &raw,
        BattleNames {
            cas: cas_name,
            tar: tar_name,
            cas_articleless,
            tar_articleless,
            cas_female,
            tar_female,
            cas_plural,
            tar_plural,
        },
        amount,
        0,
        message_num,
        Some(resource_id),
    );
    vec![ChatLine {
        spans: Vec::new(),
        channel: battle_line_channel(message_num),
        sender: sender.to_string(),
        text,
        server_ts: 0,
        relation: None,
        result: None,
        battle: None,
    }]
}

/// Message-parameter slots a battle packet fills. The entry addresses them by
/// index, so which one carries the action id and which the result's value is
/// what makes `<entity> readies <skill>` (id in the value slot, action id zero)
/// and `<entity> uses <skill>. ...` (id in the action slot) read from the same
/// grammar.
pub(super) const MES_PARAM_ACTION_ID: usize = 0;
pub(super) const MES_PARAM_MAIN_VALUE: usize = 1;
pub(super) const MES_PARAM_ADDITIONAL_EFFECT_VALUE: usize = 2;
pub(super) const MES_PARAM_SPIKES_VALUE: usize = 3;

/// The battle message whose basic-message text is only the placeholder "Special
/// lookup for various trust party messages."; the line comes from the trust
/// speech table (`ffxi_dat::trust_message`), and `data1` is the entry index.
pub(super) const MSG_TRUST_PARTY: u16 = 711;
/// "<category> attribute increased to N." (Trust Ascension spend).
const MSG_ALTER_EGO_ATTRIBUTE_INCREASED: u16 = 828;
/// "Your <category> modification has risen to level <n>."
const MSG_JOB_POINT_CATEGORY_INCREASED: u16 = 720;

/// Chat-log mode of a trust's line: cyan in the reference
/// ("(Shantotto) It's far too late ...").
pub(super) const TRUST_SPEECH_LOG_MODE: u8 = 210;

/// The line a trust speaks, printed with the party-style "(Name) " prefix. An
/// unresolved speaker or slot logs once per message and prints nothing, so the
/// placeholder text never reaches the chat log.
pub(super) fn trust_party_lines(
    mes_basic: Option<&MesBasicTables>,
    speaker: &str,
    index: u32,
) -> Vec<ChatLine> {
    let line = mes_basic
        .and_then(|t| t.trust_speech.as_ref())
        .and_then(|table| table.line(index));
    let Some(line) = line else {
        tracing::info!(speaker, index, "trust party message has no speech line");
        return Vec::new();
    };
    vec![ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::GameMessage {
            log_mode: Some(TRUST_SPEECH_LOG_MODE),
        },
        sender: speaker.to_string(),
        text: format!("({speaker}) {line}"),
        server_ts: 0,
        relation: None,
        result: None,
        battle: None,
    }]
}

/// The install's own wording for a battle message, or `None` when there is no
/// readable table or the entry needs a control code the composer cannot render.
pub(super) fn compose_mes_basic(
    mes_basic: Option<&MesBasicTables>,
    message_num: u16,
    names: BattleNames<'_>,
    numbers: [i64; sysmes::PARAM_SLOTS],
    sender: &str,
) -> Option<Vec<ChatLine>> {
    let BattleNames {
        cas: cas_name,
        tar: tar_name,
        cas_articleless,
        tar_articleless,
        cas_female,
        tar_female,
        cas_plural,
        tar_plural,
    } = names;
    let tables = mes_basic?;
    let table = &tables.dat;
    let index = message_num as usize;
    let refs = table.resource_refs(index);
    let resolved: Vec<Option<String>> = refs
        .iter()
        .map(|r| mes_basic_resource_name(tables, r.kind, numbers[r.slot] as u32))
        .collect();
    let item_slots = table.item_refs(index);
    let item_names: Vec<String> = item_slots
        .iter()
        .map(|&slot| {
            let item_id = numbers.get(slot).copied().unwrap_or(0) as u16;
            tables.item_lookups.note(item_id);
            tables.item_log_name(item_id)
        })
        .collect();
    let mut params = sysmes::SysMesParams {
        b_numbers: numbers,
        caster_name: Some(cas_name),
        caster_article: !cas_articleless,
        target_name: Some(tar_name),
        target_article: !tar_articleless,
        caster_female: cas_female,
        target_female: tar_female,
        caster_plural: cas_plural,
        target_plural: tar_plural,
        result_words: tables.result_words.as_ref(),
        ..Default::default()
    };
    for (r, name) in refs.iter().zip(&resolved) {
        params.names[r.slot] = name.as_deref();
    }
    let merit_label = matches!(message_num, 380 | 381)
        .then(|| merit_name_known(numbers[0] as u32))
        .flatten();
    params.merit_names[0] = merit_label.as_deref();
    // The server sends 720 only in answer to a spend from the Job Points page.
    if message_num == MSG_JOB_POINT_CATEGORY_INCREASED {
        params.job_point_names[0] = tables
            .job_points
            .category_by_id(u16::try_from(numbers[0]).unwrap_or(0))
            .map(|category| category.name);
    }
    if message_num == MSG_ALTER_EGO_ATTRIBUTE_INCREASED {
        params.category_names[0] = tables.alter_ego_category_name(numbers[0] as u32);
    }
    for (&slot, name) in item_slots.iter().zip(&item_names) {
        if let Some(param) = params.items.get_mut(slot) {
            *param = Some(name);
        }
    }
    let line = table.message(index, &params)?;
    Some(
        line.lines
            .iter()
            .map(|spans| ChatLine {
                spans: spans
                    .iter()
                    .map(|s| ChatSpan {
                        text: s.text.clone(),
                        kind: match s.kind {
                            sysmes::SpanKind::Text => ChatSpanKind::Text,
                            sysmes::SpanKind::Item => ChatSpanKind::Item,
                            sysmes::SpanKind::KeyItem => ChatSpanKind::KeyItem,
                            sysmes::SpanKind::Objective => ChatSpanKind::Objective,
                        },
                    })
                    .collect(),
                channel: ChatChannel::Battle,
                sender: sender.to_string(),
                text: spans.iter().map(|s| s.text.as_str()).collect(),
                server_ts: 0,
                relation: None,
                result: None,
                battle: None,
            })
            .collect(),
    )
}

/// The name a basic message prints for a resource id. `None` when the reference
/// prints no line for the id.
pub(super) fn mes_basic_resource_name(
    tables: &MesBasicTables,
    kind: sysmes::MesBasicResource,
    id: u32,
) -> Option<String> {
    Some(match kind {
        sysmes::MesBasicResource::KeyItem => return tables.key_item_name(id, false),
        sysmes::MesBasicResource::KeyItemArticled => return tables.key_item_name(id, true),
        sysmes::MesBasicResource::AugmentText => {
            let row = tables.augment_text.format(u16::try_from(id).ok()?)?;
            row.to_string()
        }
        sysmes::MesBasicResource::CombatSkill => tables
            .combat_skill_name(id)
            .or_else(|| ffxi_vocab::skill_names::lookup(id as u8).map(str::to_string))
            .unwrap_or_else(|| format!("skill #{id}")),
        sysmes::MesBasicResource::Spell => tables.spell_log_name(id as u16),
        // Monster TP moves read the install's monster table ("Sandblast",
        // "Ka-thwack") and weapon skills its command names ("Tachi: Kagero");
        // unread installs keep the built-in names.
        sysmes::MesBasicResource::WeaponSkill => tables
            .mob_skill_name(id)
            .or_else(|| tables.weapon_skill_name(id))
            .or_else(|| ffxi_vocab::tp_move_names::lookup(id as u16).map(str::to_string))
            .unwrap_or_else(|| format!("skill #{id}")),
        sysmes::MesBasicResource::JobAbility => tables.ability_log_name(id as u16),
        // The install's noun keeps the table's own case ("stun", "Protect").
        // The built-in names are capitalized menu forms and stay a fallback.
        sysmes::MesBasicResource::StatusEffect => tables
            .status_noun(id as u16)
            .or_else(|| ffxi_vocab::status_names::lookup(id as u16).map(str::to_string))
            .unwrap_or_else(|| format!("status #{id}")),
        sysmes::MesBasicResource::RoeObjective => tables
            .roe_objective_name(id as u16)
            .unwrap_or_else(|| format!("objective #{id}")),
        // The install's adjective form ("paralyzed"). Without the install table
        // the noun is the closest wording left.
        sysmes::MesBasicResource::StatusAdjective => tables
            .status_adjective(id as u16)
            .or_else(|| ffxi_vocab::status_names::lookup(id as u16).map(str::to_string))
            .unwrap_or_else(|| format!("status #{id}")),
    })
}

/// Battle messages and the item names used by inline tags. Cache failed
/// opens to avoid retrying on each battle line.
/// Unverified lead: confirm whether the reference chat log uses the item
/// DAT form ("hatchling shield") instead of the scraped display name.
pub(crate) struct MesBasicTables {
    dat: MesBasicDat,
    items: Option<ffxi_dat::item_dat::ItemTable>,
    trust_speech: Option<ffxi_dat::trust_message::TrustMessageTable>,
    /// The install's spell names by spell id, which keep the punctuation the
    /// built-in table drops ("Utsusemi: Ichi"). `None` when the install's
    /// spell catalog could not be read.
    spell_names: Option<std::collections::HashMap<u16, String>>,
    /// The install's job ability names by ability id, which keep the
    /// apostrophe the built-in table drops ("Corsair's Roll").
    ability_names: Option<std::collections::HashMap<u16, String>>,
    /// The install's weapon skill names by skill id, which keep the colon the
    /// built-in table drops ("Tachi: Kagero").
    weapon_skill_names: Option<std::collections::HashMap<u16, String>>,
    /// The install's status-effect name table, which holds the noun and
    /// adjective forms that battle lines print.
    status_names: Option<sysmes::StatusNameDat>,
    /// The install's combat-skill name table: the lower-case skill names the
    /// skill-up lines print, then the `/check` difficulty phrases.
    skill_names: Option<sysmes::SkillNameDat>,
    /// The install's monster TP move names, for action ids from 256.
    mob_skill_names: Option<sysmes::MobSkillNameDat>,
    /// The install's alter ego category names, for basic message 828.
    alter_ego_categories: Option<sysmes::AlterEgoCategoryDat>,
    result_words: Option<sysmes::ResultWordDat>,
    /// The install's job point category names, for basic message 720.
    job_points: ffxi_dat::job_points::JobPointTable,
    /// The install's Records of Eminence objective names, for inline kind 0x41.
    roe_objectives: ffxi_dat::roe_objective::RoeObjectiveTable,
    /// The install's key item names, for basic messages 706, 758 and 759.
    key_items: ffxi_dat::KeyItemTextTable,
    /// The install's synthesis condition texts, for basic message 782.
    augment_text: ffxi_dat::augment_text::AugmentText,
    /// Items a composed line named since the last take.
    pub(super) item_lookups: ffxi_dat::autotranslate_names::ItemLookups,
}

impl MesBasicTables {
    /// Whether the install's basic-message table has an entry at `index`.
    pub(super) fn has_entry(&self, index: usize) -> bool {
        self.dat.has_entry(index)
    }
}

/// The install's spell names by spell id, read from the spell catalog.
pub(crate) fn install_spell_names(
    root: &ffxi_dat::DatRoot,
) -> Option<std::collections::HashMap<u16, String>> {
    use ffxi_dat::spell_catalog::{OriginalSpellCatalog, SpellId, SPELL_TEXT_SLOT_COUNT};
    let catalog = OriginalSpellCatalog::open(root)
        .map_err(|e| tracing::warn!(error = %e, "no install spell names; battle lines use the built-in names"))
        .ok()?;
    Some(
        (1..SPELL_TEXT_SLOT_COUNT as u16)
            .filter_map(|id| {
                let entry = catalog.entry(SpellId(id)).ok()?;
                (!entry.name.is_empty()).then(|| (id, entry.name.to_owned()))
            })
            .collect(),
    )
}

/// Job ability ordinals in the install's command name table: ability id plus
/// this base, below [`INSTALL_ABILITY_RANGE_END`].
const INSTALL_ABILITY_ORDINAL_BASE: u16 = 512;
const INSTALL_ABILITY_RANGE_END: u16 = 1024;

/// The install's job ability names by ability id, read from the command name
/// table. A nameless slot holds "." or nothing and reads as empty text.
pub(super) fn install_ability_names(
    root: &ffxi_dat::DatRoot,
) -> Option<std::collections::HashMap<u16, String>> {
    use ffxi_dat::command_text::{CommandOrdinal, OriginalCommandTextTable};
    let text = OriginalCommandTextTable::open(root)
        .map_err(|e| tracing::warn!(error = %e, "no install ability names; battle lines use the built-in names"))
        .ok()?;
    Some(
        (INSTALL_ABILITY_ORDINAL_BASE..INSTALL_ABILITY_RANGE_END)
            .filter_map(|ordinal| {
                let name = text.entry(CommandOrdinal(ordinal))?.name;
                let name = if name == "." { "" } else { name };
                Some((ordinal - INSTALL_ABILITY_ORDINAL_BASE, name.to_owned()))
            })
            .collect(),
    )
}

/// The install's weapon skill names by skill id, read from the command name
/// table.
pub(super) fn install_weapon_skill_names(
    root: &ffxi_dat::DatRoot,
) -> Option<std::collections::HashMap<u16, String>> {
    use ffxi_dat::command_text::OriginalCommandTextTable;
    let text = OriginalCommandTextTable::open(root)
        .map_err(|e| tracing::warn!(error = %e, "no install weapon skill names; battle lines use the built-in names"))
        .ok()?;
    Some(
        text.weapon_skill_names()
            .map(|(id, name)| (id, name.to_owned()))
            .collect(),
    )
}

pub(super) fn spell_display_name(
    install: Option<&std::collections::HashMap<u16, String>>,
    spell_id: u16,
) -> String {
    install
        .and_then(|names| names.get(&spell_id).cloned())
        .or_else(|| ffxi_vocab::spell_names::lookup(spell_id).map(str::to_string))
        .unwrap_or_else(|| format!("spell #{spell_id}"))
}

impl MesBasicTables {
    pub(crate) fn open(root: &ffxi_dat::DatRoot) -> Option<Self> {
        Some(Self {
            dat: MesBasicDat::open(root)?,
            items: Some(ffxi_dat::item_dat::ItemTable::open_from_root(root)),
            trust_speech: ffxi_dat::trust_message::TrustMessageTable::open(root),
            spell_names: install_spell_names(root),
            ability_names: install_ability_names(root),
            weapon_skill_names: install_weapon_skill_names(root),
            status_names: sysmes::StatusNameDat::open(root),
            skill_names: sysmes::SkillNameDat::open(root),
            job_points: ffxi_dat::job_points::JobPointTable::open(root),
            mob_skill_names: sysmes::MobSkillNameDat::open(root),
            alter_ego_categories: sysmes::AlterEgoCategoryDat::open(root),
            result_words: sysmes::ResultWordDat::open(root),
            roe_objectives: ffxi_dat::roe_objective::RoeObjectiveTable::open_from_root(root),
            key_items: ffxi_dat::KeyItemTextTable::open_from_root(root),
            augment_text: ffxi_dat::augment_text::AugmentText::open(root),
            item_lookups: Default::default(),
        })
    }

    #[cfg(test)]
    pub(crate) fn from_dat(dat: MesBasicDat) -> Self {
        Self {
            dat,
            items: None,
            trust_speech: None,
            spell_names: None,
            ability_names: None,
            weapon_skill_names: None,
            status_names: None,
            skill_names: None,
            mob_skill_names: None,
            alter_ego_categories: None,
            result_words: None,
            job_points: Default::default(),
            item_lookups: Default::default(),
            roe_objectives: Default::default(),
            key_items: Default::default(),
            augment_text: Default::default(),
        }
    }

    /// A key item's in-text name, after its article when `articled` is set. Id 0
    /// prints nothing. The id's low 16 bits select the row.
    fn key_item_name(&self, id: u32, articled: bool) -> Option<String> {
        if id == 0 {
            return Some(String::new());
        }
        let row = self.key_items.get(id as u16)?;
        if !articled {
            return Some(row.name.clone());
        }
        Some(format!("{} {}", row.article()?, row.name))
    }

    /// A Records of Eminence objective's name from the install table.
    pub(super) fn roe_objective_name(&self, id: u16) -> Option<String> {
        self.roe_objectives.get(id).map(|o| o.name.clone())
    }

    fn alter_ego_category_name(&self, id: u32) -> Option<&str> {
        self.alter_ego_categories.as_ref()?.name(id)
    }

    /// A monster TP move's name from the install table.
    pub(super) fn mob_skill_name(&self, id: u32) -> Option<String> {
        self.mob_skill_names.as_ref()?.name(id)
    }

    /// A weapon skill's name from the install table. A monster's skills below
    /// 256 share this id space.
    pub(super) fn weapon_skill_name(&self, id: u32) -> Option<String> {
        let id = u16::try_from(id).ok()?;
        self.weapon_skill_names.as_ref()?.get(&id).cloned()
    }

    /// What the combat-skill tag names for `id` in the install table: a
    /// skill's lower-case name ("hand-to-hand"), or for ids 64..=71 a `/check`
    /// difficulty phrase.
    pub(super) fn combat_skill_name(&self, id: u32) -> Option<String> {
        self.skill_names.as_ref()?.name(id as usize)
    }

    /// A status effect's noun form ("stun") from the install table.
    pub(super) fn status_noun(&self, status_id: u16) -> Option<String> {
        self.status_names.as_ref()?.noun(status_id)
    }

    /// A status effect's adjective form ("paralyzed") from the install table.
    pub(super) fn status_adjective(&self, status_id: u16) -> Option<String> {
        self.status_names.as_ref()?.adjective(status_id)
    }

    /// A spell's name as the install prints it, else the built-in name.
    pub(super) fn spell_log_name(&self, spell_id: u16) -> String {
        spell_display_name(self.spell_names.as_ref(), spell_id)
    }

    /// A job ability's name as the install prints it, else the built-in name.
    pub(super) fn ability_log_name(&self, ability_id: u16) -> String {
        ability_display_name(self.ability_names.as_ref(), ability_id)
    }

    pub(super) fn item_log_name(&self, item_id: u16) -> String {
        self.items
            .as_ref()
            .and_then(|t| t.lookup(item_id))
            .map(|i| i.log_name)
            .filter(|n| !n.is_empty())
            .or_else(|| ffxi_vocab::item_names::lookup(item_id).map(str::to_string))
            .unwrap_or_else(|| format!("item #{item_id}"))
    }
}

pub(super) struct MesBasicResolver {
    root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,
    table: Option<Option<MesBasicTables>>,
}

impl MesBasicResolver {
    pub(super) fn new(root: Option<std::sync::Arc<ffxi_dat::DatRoot>>) -> Self {
        Self { root, table: None }
    }

    pub(super) fn table(&mut self) -> Option<&MesBasicTables> {
        let root = self.root.as_ref();
        self.table
            .get_or_insert_with(|| {
                let loaded = root.and_then(|r| MesBasicTables::open(r));
                if loaded.is_none() {
                    tracing::info!(
                        "basic-message DAT (ROM/27/72) unavailable - battle lines fall back to the scraped msg_basic wording"
                    );
                }
                loaded
            })
            .as_ref()
    }

    /// The items battle lines named since the last take.
    pub(super) fn item_lookups(&self) -> Option<&ffxi_dat::autotranslate_names::ItemLookups> {
        Some(&self.table.as_ref()?.as_ref()?.item_lookups)
    }
}

/// The monster form of the own character, whose name its battle lines show in place of the
/// character name.
///
/// The reference names an actor in a line by its monster name (the Naming words, then the species)
/// while the actor holds a monster word, and takes the own actor's word and words from s2c 0x037.
pub(super) struct OwnMonster {
    root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,
    table: Option<Option<ffxi_dat::monipulator::MonipulatorTable>>,
    words: Option<Vec<String>>,
    form: Option<MonsterForm>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MonsterForm {
    species: u16,
    words: [u8; 2],
}

impl OwnMonster {
    /// The bit the server sets on the species in the monster word.
    const WORD_FLAG: u16 = 0x8000;

    pub(super) fn new(root: Option<std::sync::Arc<ffxi_dat::DatRoot>>) -> Self {
        Self {
            root,
            table: None,
            words: None,
            form: None,
        }
    }

    /// Takes the monster word and Naming words of an own s2c 0x037. A zero word ends the form.
    pub(super) fn note_status(&mut self, monster_word: u16, words: [u8; 2]) {
        self.form = (monster_word != 0).then(|| MonsterForm {
            species: monster_word.wrapping_sub(Self::WORD_FLAG),
            words,
        });
    }

    fn line_name(&mut self) -> Option<String> {
        let form = self.form?;
        let root = self.root.as_ref();
        let species = self
            .table
            .get_or_insert_with(|| {
                root.and_then(|r| ffxi_dat::monipulator::MonipulatorTable::open(r))
            })
            .as_ref()?
            .species(form.species)?
            .name;
        let words = self.words.get_or_insert_with(|| {
            root.and_then(|r| ffxi_dat::monipulator::open_name_words(r))
                .unwrap_or_default()
        });
        Some(ffxi_dat::monipulator::monster_name(
            words, form.words, &species,
        ))
    }

    /// Runs `decode` with the names battle lines show: `name_cache`, with the monster name in
    /// place of the own character's while it is in a monster form.
    pub(super) fn with_line_names<R>(
        &mut self,
        self_id: u32,
        name_cache: &mut std::collections::HashMap<u32, String>,
        decode: impl FnOnce(&std::collections::HashMap<u32, String>) -> R,
    ) -> R {
        let Some(monster) = self.line_name() else {
            return decode(name_cache);
        };
        let own = name_cache.insert(self_id, monster);
        let decoded = decode(name_cache);
        match own {
            Some(name) => name_cache.insert(self_id, name),
            None => name_cache.remove(&self_id),
        };
        decoded
    }

    /// Tables already read, for a test without an install.
    #[cfg(test)]
    pub(super) fn with_tables(
        table: ffxi_dat::monipulator::MonipulatorTable,
        words: Vec<String>,
    ) -> Self {
        Self {
            root: None,
            table: Some(Some(table)),
            words: Some(words),
            form: None,
        }
    }
}

pub(super) fn fallback_template(message_num: u16) -> Option<std::borrow::Cow<'static, str>> {
    for &(id, template) in FALLBACK_TEMPLATES {
        if id == message_num {
            return Some(std::borrow::Cow::Borrowed(template));
        }
    }
    ffxi_vocab::msg_basic::lookup(message_num).map(std::borrow::Cow::Borrowed)
}

/// Inviter name from s2c 0x0DC GROUP_SOLICIT_REQ (sName[16] at body offset 8).
pub(super) fn decode_party_invitation(data: &[u8]) -> Option<String> {
    const NAME_OFFSET: usize = 8;
    const NAME_LEN: usize = 16;
    let raw = data.get(NAME_OFFSET..NAME_OFFSET + NAME_LEN)?;
    let end = raw.iter().position(|b| *b == 0).unwrap_or(NAME_LEN);
    let name = std::str::from_utf8(&raw[..end]).ok()?.trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// Whether an s2c 0x0DC invitation asks to form an alliance (Kind 5).
pub(super) fn is_alliance_invitation(data: &[u8]) -> bool {
    const KIND_OFFSET: usize = 7;
    const KIND_ALLIANCE: u8 = 5;
    data.get(KIND_OFFSET) == Some(&KIND_ALLIANCE)
}

/// Log line for an s2c 0x0DC invitation. The Kind byte at body offset 7
/// separates an alliance invitation (5) from a party invitation. The reference
/// logs "<name> invites you to form an alliance with their party." for the
/// first.
pub(super) fn party_invitation_text(data: &[u8], inviter: &str) -> String {
    if is_alliance_invitation(data) {
        format!("{inviter} invites you to form an alliance with their party.")
    } else {
        format!("{inviter} invites you to join a party.")
    }
}

/// Chat-log mode of a party or alliance invitation: the reference logs it in
/// mode 135 (docs/party-trade-nov-retrial-survey-131d-w470a-20261208.json).
pub(super) const PARTY_INVITATION_LOG_MODE: u8 = 135;

/// The invitation line, in [`PARTY_INVITATION_LOG_MODE`].
pub(super) fn party_invitation_line(data: &[u8], inviter: &str) -> ChatLine {
    ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::GameMessage {
            log_mode: Some(PARTY_INVITATION_LOG_MODE),
        },
        sender: "<server>".into(),
        text: party_invitation_text(data, inviter),
        server_ts: 0,
        relation: None,
        result: None,
        battle: None,
    }
}

/// The log mode of the request-removed line. It is unobserved; it follows the
/// search result lines.
const REQUEST_REMOVED_LOG_MODE: u8 = 121;

/// The system line after a View Request option drops requests.
pub(super) fn party_request_removed_line(all: bool) -> ChatLine {
    let mut line = party_request_line("");
    line.channel = ChatChannel::GameMessage {
        log_mode: Some(REQUEST_REMOVED_LOG_MODE),
    };
    line.text = if all {
        "All requests to join have been deleted.".into()
    } else {
        "The request has been deleted.".into()
    };
    line
}

/// The sender line after a party request, in [`PARTY_INVITATION_LOG_MODE`].
/// The line is local: the server sends the sender nothing
/// (docs/party-request-packets-20261220.json).
pub(super) fn party_request_line(leader: &str) -> ChatLine {
    ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::GameMessage {
            log_mode: Some(PARTY_INVITATION_LOG_MODE),
        },
        sender: "<server>".into(),
        text: format!("You have made a request to join {leader}'s party."),
        server_ts: 0,
        relation: None,
        result: None,
        battle: None,
    }
}

/// The message number of an s2c 0x009 body.
pub(super) fn std_message_number(data: &[u8]) -> Option<u16> {
    const MES_NO_OFFSET: usize = 6;
    Some(u16::from_le_bytes(
        data.get(MES_NO_OFFSET..MES_NO_OFFSET + 2)?
            .try_into()
            .ok()?,
    ))
}

/// The text parameters of an s2c 0x009 body. The server writes them as
/// `<key> <value>` pairs after the attribute byte: the sale reply carried
/// "Para0 4148 Para1 2" (docs/shop-transaction-observations.json) and the
/// `/random` reply "string2 Surveyref string3 364". A missing parameter is zero or absent.
#[derive(Debug, Default, PartialEq)]
pub(super) struct StdMessageParams {
    pub(super) numbers: [u32; 4],
    pub(super) strings: [Option<String>; ffxi_dat::sysmes::PARAM_SLOTS],
}

pub(super) fn std_message_text_params(data: &[u8]) -> StdMessageParams {
    const TEXT_OFFSET: usize = 9;
    let raw = data.get(TEXT_OFFSET..).unwrap_or_default();
    let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
    let text = std::str::from_utf8(&raw[..end]).unwrap_or_default();
    let mut params = StdMessageParams::default();
    let mut words = text.split_ascii_whitespace();
    while let (Some(key), Some(value)) = (words.next(), words.next()) {
        let slot = |prefix: &str| key.strip_prefix(prefix)?.parse::<usize>().ok();
        if let Some(slot) = slot("Para") {
            if let (Some(param), Ok(value)) = (params.numbers.get_mut(slot), value.parse()) {
                *param = value;
            }
        } else if let Some(slot) = slot("string") {
            if let Some(param) = params.strings.get_mut(slot) {
                *param = Some(value.to_owned());
            }
        }
    }
    params
}

/// The numeric parameters of an s2c 0x009 body.
#[cfg(test)]
pub(super) fn std_message_params(data: &[u8]) -> [u32; 4] {
    std_message_text_params(data).numbers
}

/// The shop row index and count of an s2c 0x03F purchase reply.
pub(super) fn decode_shop_buy(data: &[u8]) -> Option<(u16, u32)> {
    Some((
        u16::from_le_bytes(data.get(0..2)?.try_into().ok()?),
        u32::from_le_bytes(data.get(4..8)?.try_into().ok()?),
    ))
}

/// Party-related MsgStd texts carried by s2c 0x009
/// (vendor/server/src/map/enums/msg_std.h).
pub(super) fn std_message_party_text(data: &[u8]) -> Option<&'static str> {
    let mes_no = std_message_number(data)?;
    Some(match mes_no {
        11 => "Your invitation was declined.",
        12 => "That person is a party member.",
        21 => "You are not the party leader.",
        23 => "You cannot invite that person at this time.",
        36 => "There are no party members.",
        _ => return None,
    })
}

/// Character id for a `/pcmd add` name: a case-insensitive match among
/// known entity and party names, never the player.
pub(super) fn party_invite_target(
    name: &str,
    name_cache: &std::collections::HashMap<u32, String>,
    self_char_id: Option<u32>,
) -> Option<u32> {
    let wanted = name.trim();
    let mut matches: Vec<u32> = name_cache
        .iter()
        .filter(|(id, known)| Some(**id) != self_char_id && known.eq_ignore_ascii_case(wanted))
        .map(|(id, _)| *id)
        .collect();
    // Player character ids are small; NPC ids carry the zone in high bits.
    matches.sort_unstable();
    matches.first().copied()
}

/// The PC in the zone that a `/pcmd add` name means, as (id, entity index),
/// case aside. The player counts: the reference sent its own invitation.
pub(super) fn party_invite_present(
    name: &str,
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) -> Option<(u32, u16)> {
    let wanted = name.trim();
    kind_cache
        .iter()
        .filter(|(id, cached)| {
            cached.kind == crate::state::EntityKind::Pc
                && name_cache
                    .get(id)
                    .is_some_and(|known| known.eq_ignore_ascii_case(wanted))
        })
        .map(|(id, cached)| (*id, cached.act_index))
        .min()
}

/// The character a search answer holds under exactly `name`, case aside. The
/// server also answers the start of a name, which invites nobody.
pub(super) fn party_invite_search_match(
    name: &str,
    players: &[ffxi_proto::search::SearchPlayer],
) -> Option<u32> {
    players
        .iter()
        .find(|player| player.name.eq_ignore_ascii_case(name))
        .and_then(|player| player.id)
}

// vendor/server/src/map/enums/msg_std.h MsgStd Examine — "<name> examines you.", sent to
// the checked PC via 0x009 (vendor/server/src/map/packets/c2s/0x0dd_equip_inspect.cpp GP_CLI_COMMAND_EQUIP_INSPECT::process).
pub(super) const MSG_STD_EXAMINE: u16 = 89;
pub(super) const EXAMINE_LOG_MODE: u8 = 208;

/// The chat-log message type of the Moogle's line on entering the Layout
/// view, as the reference logged it.
pub(super) const LAYOUT_LINE_LOG_MODE: u8 = 141;

// s2c 0x009 GP_SERV_COMMAND_MESSAGE body: UniqueNo u32 @0, ActIndex u16 @4,
// MesNo u16 @6, Attr u8 @8 (vendor/server/src/map/packets/s2c/0x009_message.h GP_SERV_COMMAND_MESSAGE UniqueNo).
pub(super) fn decode_std_message_examine(
    data: &[u8],
    name_cache: &std::collections::HashMap<u32, String>,
) -> Option<ChatLine> {
    const UNIQUE_NO_OFFSET: usize = 0;
    const MES_NO_OFFSET: usize = 6;
    let unique_no = u32::from_le_bytes(
        data.get(UNIQUE_NO_OFFSET..UNIQUE_NO_OFFSET + 4)?
            .try_into()
            .ok()?,
    );
    let mes_no = u16::from_le_bytes(
        data.get(MES_NO_OFFSET..MES_NO_OFFSET + 2)?
            .try_into()
            .ok()?,
    );
    if mes_no != MSG_STD_EXAMINE {
        return None;
    }
    let name = name_for_id(unique_no, name_cache);
    Some(ChatLine {
        spans: Vec::new(),
        // The installed system entry of this number selects log mode 208,
        // the colour the reference drew the line in.
        channel: ChatChannel::GameMessage {
            log_mode: Some(EXAMINE_LOG_MODE),
        },
        sender: name.clone(),
        text: format!("{name} examines you."),
        server_ts: 0,
        relation: None,
        result: None,
        battle: None,
    })
}

/// Log message type of the seller's browse line, as the reference logged it.
pub(super) const BAZAAR_BROWSE_LOG_MODE: u8 = 121;

/// The seller's line for an s2c 0x108 bazaar-shopping packet: UniqueNo u32 @0,
/// State u32 @4, HideLevel u8 @8, ActIndex u16 @10, sName[16] @12. State 0 is a
/// buyer entering; every other state prints the leaves line. The reference printed
/// the leaves line in mode 121 for states 1, 2, and 3 (implement-846d-w2 golden
/// bazaar-seller-end-line-w2; implement-ac78-w1 tap tap-0x108-leave.json).
pub(super) fn decode_bazaar_shopping_line(data: &[u8]) -> Option<ChatLine> {
    const NAME_OFFSET: usize = 12;
    const NAME_LEN: usize = 16;
    const STATE_ENTER: u32 = 0;
    let state = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?);
    let raw = data.get(NAME_OFFSET..NAME_OFFSET + NAME_LEN)?;
    let end = raw.iter().position(|b| *b == 0).unwrap_or(NAME_LEN);
    let name = std::str::from_utf8(&raw[..end]).ok()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let text = if state == STATE_ENTER {
        format!("{name} begins to browse the merchandise in your bazaar.")
    } else {
        format!("{name} leaves your bazaar.")
    };
    Some(ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::GameMessage {
            log_mode: Some(BAZAAR_BROWSE_LOG_MODE),
        },
        sender: name,
        text,
        server_ts: 0,
        relation: None,
        result: None,
        battle: None,
    })
}

/// The `/check` and `/checkparam` result messages. The first line of a check
/// names the difficulty phrase through the combat-skill tag, so slot 1 is the
/// phrase's table entry, not a number to print.
pub(super) fn is_check_message(message_num: u16) -> bool {
    matches!(message_num, 170..=178 | 712..=715 | 731 | 733)
}

pub(super) fn synth_check_line(
    message_num: u16,
    data1: u32,
    data2: u32,
    cas_name: &str,
    tar_name: &str,
) -> Option<String> {
    match message_num {
        170..=178 => Some(render_check_mob(message_num, data1, data2, tar_name)),

        712 => Some(format!("Main weapon — Accuracy: {data1}, Attack: {data2}.")),
        713 => {
            if data1 == 0 && data2 == 0 {
                Some("Auxiliary weapon: none equipped.".to_string())
            } else {
                Some(format!(
                    "Auxiliary weapon — Accuracy: {data1}, Attack: {data2}."
                ))
            }
        }
        714 => {
            if data1 == 0 && data2 == 0 {
                Some("Ranged weapon: none equipped.".to_string())
            } else {
                Some(format!(
                    "Ranged weapon — Accuracy: {data1}, Attack: {data2}."
                ))
            }
        }
        715 => Some(format!("Evasion: {data1}, Defense: {data2}.")),
        731 => Some(format!("Checking {tar_name}'s item level…")),
        733 => Some(format!("Checking {cas_name}'s parameters on {tar_name}.")),

        _ => None,
    }
}

pub(super) fn render_check_mob(message_num: u16, data1: u32, data2: u32, tar_name: &str) -> String {
    let total: i32 = message_num as i32 - 174;

    let eva_off = if total <= -2 {
        -3
    } else if total >= 2 {
        3
    } else {
        0
    };
    let def_off = total - eva_off;

    let difficulty = match data2.saturating_sub(64) {
        0 => "Too Weak",
        1 => "Incredibly Easy Prey",
        2 => "Easy Prey",
        3 => "Decent Challenge",
        4 => "Even Match",
        5 => "Tough",
        6 => "Very Tough",
        7 => "Incredibly Tough",

        _ => "Unknown",
    };

    let mut line = format!("{tar_name} (Lv. {data1}) — {difficulty}.");
    let def_str = match def_off {
        -1 => Some("high defense"),
        1 => Some("low defense"),
        _ => None,
    };
    let eva_str = match eva_off {
        -3 => Some("high evasion"),
        3 => Some("low evasion"),
        _ => None,
    };
    match (def_str, eva_str) {
        (Some(d), Some(e)) => line.push_str(&format!(" It has {d} and {e}.")),
        (Some(d), None) => line.push_str(&format!(" It has {d}.")),
        (None, Some(e)) => line.push_str(&format!(" It has {e}.")),
        (None, None) => {}
    }
    line
}

// Prefer the installed wording in ROM/27/72.DAT. These templates cover
// messages that MesBasicDat cannot supply.
// Unverified lead: the horizonxi-2023 and retail-2026-09 tables reportedly
// differ at eleven of 1024 entries. Confirm index stability before sharing templates.
//
// The scraped fallback under this one, ffxi_vocab::msg_basic, reads the
// trailing comment on each msg_basic.h enumerator, which fails the client two
// ways. Id 116 (the generic "uses <ability>" line shared by no-numeric buff JAs
// like Boost id39 / Warcry id32; abilities.sql message1=116) has no enumerator
// at all, so lookup(116) is None and the self-JA battle line goes missing. And
// wherever LSB's comment writes a bare ".." instead of a named token, the
// scrape has no way to know which value belongs there - 100/101 are what an
// ability with message1=0 falls back to (charentity.cpp
// CCharEntity::OnAbility), so every plain job ability logged "<player> uses ..".
// vendor/server/src/map/enums/msg_basic.h MsgBasic CounterAbsByShadow.
// The 420-427 Corsair roll family is deliberately absent: those need two
// numbers and a status effect that data1/data2 alone cannot supply.
pub(super) const FALLBACK_TEMPLATES: &[(u16, &str)] = &[
    (
        14,
        "The <player>'s attack is countered by the <target>. <number> of <player>'s shadows absorbs the damage and disappears.",
    ),
    (
        31,
        "<number> of <target>'s shadows absorb the damage and disappears.",
    ),
    (100, "The <player> uses <ability>."),
    (101, "The <player> uses <ability>."),
    (
        102,
        "The <player> uses <ability>. <target> recovers <number> HP.",
    ),
    (
        103,
        "The <player> uses <ability>. <target> recovers <number> HP.",
    ),
    (116, "<player> uses <ability>."),
    (
        136,
        "The <player> uses <ability>. <target> is now under the <player>'s control.",
    ),
    (
        137,
        "The <player> uses <ability>. The <player> fails to charm <target>.",
    ),
    (
        317,
        "The <player> uses <ability>. <target> takes <number> points of damage.",
    ),
    (324, "The <player> uses <ability>, but misses <target>."),
    // 565 (MsgBasic::Obtains) is only ever sent with gil as the argument —
    // vendor/server/src/map/utils/charutils.cpp DistributeGil (party split) and :4763
    // (solo) both push gil into GP_SERV_COMMAND_BATTLE_MESSAGE, and
    // vendor/server/scripts/globals/regimes.lua xi.regime.checkRegime names it FOV_OBTAINS_GIL —
    // so the scraped "<target> obtains <amount>." is rendered with the gil
    // unit. The exact reference wording remains unverified (kuluu-us91).
    (565, "<target> obtains <amount> gil."),
];

// Ids above that intentionally shadow a scraped msg_basic entry: for all but
// 565 the LSB enumerator comment elides tokens as a bare "..", so the scrape
// carries an unusable template (see the WHY atop FALLBACK_TEMPLATES); 565's
// reason is on its entry. Guarded by
// tests::fallback_templates_only_shadow_msg_basic_deliberately.
/// Maps a decoded 0x044 PUP record to its snapshot form.
pub(super) fn automaton_snapshot(
    record: ffxi_proto::automaton::AutomatonRecord,
) -> kuluu_snapshot::SelfAutomaton {
    kuluu_snapshot::SelfAutomaton {
        sub: record.sub,
        opaque_prefix: record.opaque_prefix,
        set: record.set,
        unlocked_heads: record.unlocked_heads,
        unlocked_frames: record.unlocked_frames,
        unlocked_attachments: record.unlocked_attachments,
        name: record.name,
        hp: record.hp,
        mp: record.mp,
        skills: record.skills,
        attributes: record.attributes,
    }
}

#[cfg(test)]
pub(super) const DELIBERATE_SHADOWS: &[u16] =
    &[14, 31, 100, 101, 102, 103, 136, 137, 317, 324, 565];

pub(super) fn subject_is_tar(message_num: u16) -> bool {
    matches!(message_num, 97)
}

// The `<skill>` token is overloaded across msg_basic. These three are the skill-up lines,
// where the id is a *combat* skill (Dagger, Evasion) carried in the message's own data1.
// vendor/server/src/map/enums/msg_basic.h MsgBasic SkillGain.
pub(super) const COMBAT_SKILL_MESSAGES: &[u16] = &[38, 53, 310];

// The one `<skill>` line whose id is an ability, not a weapon skill: only ability_state and
// petskill_state emit it, both with `param = ability id`
// (vendor/server/src/map/ai/states/ability_state.cpp CAbilityState::CAbilityState).
pub(super) const READIES_ABILITY_MESSAGE: u16 = 326;

pub(super) fn skill_name(message_num: u16, data1: u32, action_id: u32) -> String {
    if COMBAT_SKILL_MESSAGES.contains(&message_num) {
        return ffxi_vocab::skill_names::lookup(data1 as u8)
            .map(str::to_string)
            .unwrap_or_else(|| format!("skill #{data1}"));
    }
    if message_num == READIES_ABILITY_MESSAGE {
        return ability_name(action_id);
    }
    ffxi_vocab::tp_move_names::lookup(action_id as u16)
        .map(str::to_string)
        .unwrap_or_else(|| format!("skill #{action_id}"))
}

pub(super) fn ability_display_name(
    install: Option<&std::collections::HashMap<u16, String>>,
    ability_id: u16,
) -> String {
    install
        .and_then(|names| names.get(&ability_id).cloned())
        .unwrap_or_else(|| ability_name(u32::from(ability_id)))
}

/// The ability's name. An id without a name prints empty text, as the
/// reference does (docs/ak76-conflict-text-paired-observations-20261202.json
/// S9b).
pub(super) fn ability_name(action_id: u32) -> String {
    ffxi_vocab::ability_names::lookup(action_id as u16)
        .unwrap_or_default()
        .to_string()
}

pub(super) fn name_for_id(id: u32, name_cache: &std::collections::HashMap<u32, String>) -> String {
    if id == 0 {
        return "<no one>".to_string();
    }
    name_cache
        .get(&id)
        .cloned()
        .unwrap_or_else(|| format!("#{:08X}", id))
}

#[derive(Clone, Copy)]
pub(super) struct CachedEntityKind {
    pub(super) kind: crate::state::EntityKind,
    /// The monster bit of the last CHAR_NPC update that carried a position. A monster that a
    /// player owns keeps it while `kind` is a pet.
    pub(super) monster: bool,
    pub(super) trust: bool,
    /// Entity index of the last update that named this entity.
    pub(super) act_index: u16,
    /// Union of the update flags received since the entity appeared.
    pub(super) spawn_bits: u8,
    /// Whether the entity spawned with status `CUTSCENE_ONLY` and has carried
    /// no other status since. The reference builds no model for such an NPC.
    pub(super) cutscene_only: bool,
    /// Heading byte of the last update that carried a position, or `None`
    /// before the first such update.
    pub(super) heading: Option<u8>,
    /// Whether the last appearance that named a race named a female one.
    pub(super) female: bool,
    /// The General update named the entity without an article ([`decode::PosHead::PROPER_NAME`]).
    pub(super) proper_name: bool,
    /// The General update marked the entity's name as a plural ([`decode::PosHead::PLURAL_NAME`]).
    pub(super) plural_name: bool,
}

impl From<crate::state::EntityKind> for CachedEntityKind {
    fn from(kind: crate::state::EntityKind) -> Self {
        Self {
            kind,
            monster: kind == crate::state::EntityKind::Mob,
            trust: false,
            act_index: 0,
            spawn_bits: 0,
            cutscene_only: false,
            heading: None,
            female: false,
            proper_name: false,
            plural_name: false,
        }
    }
}

pub(super) fn entity_kind(
    id: u32,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) -> Option<crate::state::EntityKind> {
    kind_cache.get(&id).map(|cached| cached.kind)
}

/// Whether the entity's last appearance has a female race. Models without a race are not female.
pub(super) fn is_female(
    id: u32,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) -> bool {
    kind_cache.get(&id).is_some_and(|cached| cached.female)
}

/// Whether the entity's name takes a plural verb.
pub(super) fn is_plural(
    id: u32,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) -> bool {
    kind_cache.get(&id).is_some_and(|cached| cached.plural_name)
}

/// Record the gender of an appearance that names a race.
pub(super) fn note_female(cached: &mut CachedEntityKind, look: &decode::LookData) {
    if let decode::LookData::Equipped { race, .. } = look {
        if let Some(female) = crate::event_dialog::race_is_female(*race) {
            cached.female = female;
        }
    }
}

/// The wyvern is a pet that no summoning spell names, so the spell scrape cannot supply it.
pub(super) const WYVERN_PET_NAME: &str = "Wyvern";

/// Avatar summons from the spell scrape that keep the article. Kuluu had no article exception
/// for them, and no battle line of them has been compared with the reference.
pub(super) const ARTICLED_AVATAR_NAMES: &[&str] = &["Atomos"];

/// Kuluu omits the article for the wyvern and for the avatar summons that
/// `ffxi_vocab::spell_names::SUMMONING_AVATAR_NAMES` scrapes from vendor/server/sql/spell_list.sql.
/// Spawn data does not distinguish them from jug pets, so the formatter checks names.
/// Unverified lead: "The HareFamiliar readies ..." suggests jug pets keep
/// the article. The reference client's full set of exceptions remains unknown.
pub(super) fn pet_name_is_articleless(name: &str) -> bool {
    name == WYVERN_PET_NAME
        || (ffxi_vocab::spell_names::is_avatar_summon(name)
            && !ARTICLED_AVATAR_NAMES.contains(&name))
}

pub(super) fn battle_name_is_articleless(
    id: u32,
    name: &str,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) -> bool {
    match kind_cache.get(&id) {
        Some(cached) => {
            cached.kind == crate::state::EntityKind::Pc
                || cached.proper_name
                || cached.trust
                || (cached.kind == crate::state::EntityKind::Pet && pet_name_is_articleless(name))
        }
        None => is_player_id(id),
    }
}

/// A server id with a zero top byte is a player character, which the reference names without an
/// article whether or not it has an update for it (message setup of the 2026-11-02 FFXiMain).
/// Id zero names nobody.
fn is_player_id(id: u32) -> bool {
    id != 0 && id >> 24 == 0
}

/// Log message type of the reference's "Failed to execute command." line
/// (`docs/aim-observer-reference-observer-w1-paired-observations-20261203.json`).
const COMMAND_FAILED_LOG_MODE: u8 = 121;

/// Whether an s2c 0x05A refuses its own command: /aim from a performer without a usable ranged
/// weapon. The performer and every observer print the refusal and nobody plays a motion.
pub(super) fn refused_emote(m: &decode::MotionMes) -> bool {
    m.mes_num == ffxi_vocab::emote_anim::AIM
        && m.param == ffxi_vocab::emote_anim::AIM_WITHOUT_WEAPON
}

pub(super) fn refused_emote_line(emote_text: &mut EmoteTextResolver) -> Option<ChatLine> {
    Some(ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::GameMessage {
            log_mode: Some(COMMAND_FAILED_LOG_MODE),
        },
        sender: String::new(),
        text: emote_text.command_failed()?,
        server_ts: 0,
        relation: None,
        result: None,
        battle: None,
    })
}

/// What the logged-in character brings to a server emote: itself, as the line names it, and
/// its Blacklist.
pub(super) struct EmoteSelf<'a> {
    pub(super) char_id: u32,
    pub(super) name: &'a str,
    pub(super) heading: u8,
    pub(super) race: Option<u8>,
    pub(super) blacklisted: &'a super::blacklisted_names::BlacklistedNames,
}

/// Compose a third-person chat line for 0x05A MOTIONMES from the emote DialogTable.
/// The reference client's wording for self remains unverified (kuluu-d4u).
/// Fall back to a name alone if the DAT or entry is absent.
pub(super) fn emote_chat_line(
    m: &decode::MotionMes,
    me: &EmoteSelf<'_>,
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    emote_text: &mut EmoteTextResolver,
) -> ChatLine {
    let direction =
        emote_caster_heading(m.cas_unique_no, me.char_id, me.heading, kind_cache).map(compass_word);
    let name_of = |id: u32| -> String {
        if id == me.char_id {
            me.name.to_string()
        } else {
            name_for_id(id, name_cache)
        }
    };
    let cas_name = name_of(m.cas_unique_no);
    // An emote aimed at its own caster reads as untargeted: the reference
    // printed "Surveytwon bows." after a self pick.
    let targeted = m.targeted() && m.tar_unique_no != m.cas_unique_no;
    let tar_name = targeted.then(|| name_of(m.tar_unique_no));
    let caster_female = match me.race.filter(|_| m.cas_unique_no == me.char_id) {
        Some(race) => crate::event_dialog::race_is_female(race) == Some(true),
        None => is_female(m.cas_unique_no, kind_cache),
    };
    // The "[the /]" article: the same rule as battle lines.
    let target_article = targeted
        && !battle_name_is_articleless(
            m.tar_unique_no,
            tar_name.as_deref().unwrap_or_default(),
            kind_cache,
        );
    let text = emote_text
        .table()
        .and_then(|t| {
            t.line(
                m.mes_num,
                targeted,
                &ffxi_dat::dmsg::EmoteLineContext {
                    caster: &cas_name,
                    target: tar_name.as_deref(),
                    target_article,
                    direction,
                    caster_female,
                },
            )
        })
        .unwrap_or_else(|| fallback_emote_text(&cas_name, m.mes_num));
    ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::Emote,
        sender: String::new(),
        text,
        server_ts: 0,
        relation: None,
        result: None,
        battle: None,
    }
}

/// The heading the /point line names: the player's own, or a remote caster's
/// last position update.
pub(super) fn emote_caster_heading(
    caster: u32,
    self_char_id: u32,
    self_heading: u8,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) -> Option<u8> {
    if caster == self_char_id {
        Some(self_heading)
    } else {
        kind_cache.get(&caster).and_then(|c| c.heading)
    }
}

/// The 8-point compass word for a heading byte (0 east, 64 south, 128 west,
/// 192 north), as the reference prints it in the /point line.
pub(super) fn compass_word(heading: u8) -> &'static str {
    const WORDS: [&str; 8] = [
        "east",
        "southeast",
        "south",
        "southwest",
        "west",
        "northwest",
        "north",
        "northeast",
    ];
    WORDS[((usize::from(heading) + 16) / 32) % 8]
}

pub(super) fn fallback_emote_text(cas_name: &str, mes_num: u16) -> String {
    use ffxi_proto::map::emote::{JOB_MESNUM_BASE, JOB_MESNUM_MAX};
    let command = if (JOB_MESNUM_BASE..=JOB_MESNUM_MAX).contains(&mes_num) {
        "jobemote".to_string()
    } else {
        u8::try_from(mes_num)
            .ok()
            .and_then(ffxi_vocab::emote_names::lookup)
            .map(str::to_lowercase)
            .unwrap_or_else(|| format!("emote{mes_num}"))
    };
    format!("{cas_name} uses /{command}.")
}

pub(super) fn replace_named_token(s: &str, tok: &str, name: &str, articleless: bool) -> String {
    if articleless {
        s.replace(&format!("The {tok}"), name)
            .replace(&format!("the {tok}"), name)
            .replace(tok, name)
    } else {
        s.replace(tok, name)
    }
}

pub(super) fn substitute_battle_placeholders(
    raw: &str,
    names: BattleNames<'_>,
    data1: u32,
    data2: u32,
    message_num: u16,
    action_id: Option<u32>,
) -> String {
    let BattleNames {
        cas: cas_name,
        tar: tar_name,
        cas_articleless,
        tar_articleless,
        ..
    } = names;
    let mut s = raw.to_string();

    for tag in ["<user>", "<attacker>", "<caster>", "<entity>"] {
        s = replace_named_token(&s, tag, cas_name, cas_articleless);
    }

    let (player_name, target_name, player_articleless, target_articleless) =
        if subject_is_tar(message_num) {
            (tar_name, cas_name, tar_articleless, cas_articleless)
        } else {
            (cas_name, tar_name, cas_articleless, tar_articleless)
        };
    s = replace_named_token(&s, "<player>", player_name, player_articleless);
    s = replace_named_token(&s, "<target>", target_name, target_articleless);

    s = replace_named_token(&s, "<mob>", target_name, target_articleless);
    let amount = data1.to_string();
    for tag in ["<amount>", "<number>"] {
        s = s.replace(tag, &amount);
    }
    if s.contains("<number2>") {
        s = s.replace("<number2>", &data2.to_string());
    }
    let resolved_action_id = action_id.unwrap_or(data1);
    if s.contains("<skill>") {
        s = s.replace(
            "<skill>",
            &skill_name(message_num, data1, resolved_action_id),
        );
    }

    if s.contains("<spell>") {
        let name = ffxi_vocab::spell_names::lookup(resolved_action_id as u16)
            .map(str::to_string)
            .unwrap_or_else(|| format!("spell #{resolved_action_id}"));
        s = s.replace("<spell>", &name);
    }
    if s.contains("<ability>") {
        s = s.replace("<ability>", &ability_name(resolved_action_id));
    }
    if s.contains("<item>") {
        let name = ffxi_vocab::item_names::lookup(resolved_action_id as u16)
            .map(str::to_string)
            .unwrap_or_else(|| format!("item #{resolved_action_id}"));
        s = s.replace("<item>", &name);
    }
    if s.contains("<job>") {
        let name = ffxi_vocab::job_names::lookup(resolved_action_id as u16)
            .map(str::to_string)
            .unwrap_or_else(|| format!("job #{resolved_action_id}"));
        s = s.replace("<job>", &name);
    }
    if s.contains("<status>") {
        let name = ffxi_vocab::status_names::lookup(data1 as u16)
            .map(str::to_string)
            .unwrap_or_else(|| format!("status #{data1}"));
        s = s.replace("<status>", &name);
    }

    if matches!(message_num, 380 | 381) {
        s = s.replace("<merit>", &merit_name(data1));
        s = s.replace("<level>", &data2.to_string());
    }

    if message_num == 253 {
        s = replace_marker_nth(&s, '#', 0, &data2.to_string());
        s = replace_marker_nth(&s, '#', 0, &data1.to_string());
    } else {
        s = replace_marker_all(&s, '#', &data1.to_string());
    }

    let x_value = if matches!(message_num, 38 | 310) {
        format_decimal_tenths(data2)
    } else {
        data2.to_string()
    };
    s = replace_marker_all(&s, 'X', &x_value);
    s
}

/// The category a merit message names, from the half-id in its first parameter.
fn merit_name_known(half_id: u32) -> Option<String> {
    match half_id {
        0x20 => Some("Max HP".to_owned()),
        0x21 => Some("Max MP".to_owned()),
        0x22 => Some("Maximum Merit Points".to_owned()),
        _ => None,
    }
}

fn merit_name(half_id: u32) -> String {
    match half_id {
        0x20 => "Max HP".to_owned(),
        0x21 => "Max MP".to_owned(),
        0x22 => "Maximum Merit Points".to_owned(),
        other => format!("merit #{other}"),
    }
}

pub(super) fn format_decimal_tenths(tenths: u32) -> String {
    format!("{}.{}", tenths / 10, tenths % 10)
}

pub(super) fn replace_marker_all(src: &str, marker: char, value: &str) -> String {
    let mut out = String::with_capacity(src.len() + value.len());
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == marker && is_token_boundary(&chars, i) {
            out.push_str(value);
        } else {
            out.push(chars[i]);
        }
        i += 1;
    }
    out
}

pub(super) fn replace_marker_nth(src: &str, marker: char, n: usize, value: &str) -> String {
    let mut out = String::with_capacity(src.len() + value.len());
    let chars: Vec<char> = src.chars().collect();
    let mut seen = 0usize;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == marker && is_token_boundary(&chars, i) {
            if seen == n {
                out.push_str(value);
                out.extend(chars[i + 1..].iter());
                return out;
            }
            seen += 1;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub(super) fn is_token_boundary(chars: &[char], i: usize) -> bool {
    let left_ok = i == 0 || !chars[i - 1].is_alphanumeric() && chars[i - 1] != '_';
    let right_ok = i + 1 == chars.len() || !chars[i + 1].is_alphanumeric() && chars[i + 1] != '_';
    left_ok && right_ok
}
