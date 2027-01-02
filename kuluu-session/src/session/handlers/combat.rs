//! Server-to-client `combat` packet handlers.

use super::super::*;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[
    s2c::BATTLE_MESSAGE,
    s2c::BATTLE_MESSAGE2,
    s2c::BATTLE2,
    s2c::JOB_INFO,
    s2c::ABIL_RECAST,
    s2c::MAGIC_DATA,
    s2c::MOUNT_DATA,
    s2c::COMMAND_DATA,
];

/// Handles one sub-packet. Returns false when the opcode is not one of [`OPCODES`].
pub(super) fn handle(
    sub: &framing::SubPacket<'_>,
    ctx: &mut MapConnectionContext,
    _autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    chat_receipts: &mut ChatReceiptScope,
) -> bool {
    let MapConnectionContext {
        event_tx,
        self_char_id,
        name_cache,
        kind_cache,
        mes_basic_resolver: mes_basic,
        mog,
        spell_recasts,
        own_monster,
        chain_lines,
        ..
    } = ctx;
    let self_char_id = *self_char_id;
    match sub.opcode {
        op @ (s2c::BATTLE_MESSAGE | s2c::BATTLE_MESSAGE2) => {
            let is_029 = op == s2c::BATTLE_MESSAGE;
            let mut lines = own_monster.with_line_names(self_char_id, name_cache, |names| {
                decode_battle_message(
                    sub.data,
                    names,
                    kind_cache,
                    is_029,
                    mes_basic.table(),
                    self_char_id,
                    chat_receipts.party(),
                )
            });
            if let (Some((_, message_num)), Some(target)) = (
                battle_message_number(sub.data),
                battle_message_target(sub.data),
            ) {
                chat_receipts
                    .defeat_tags_mut()
                    .tag_message(&mut lines, message_num, target);
            }
            let mut events: Vec<AgentEvent> = lines
                .into_iter()
                .map(|line| AgentEvent::ChatLine { line })
                .collect();
            events.extend(battle_message_audio_event(sub.data, is_029));
            match battle_message_number(sub.data) {
                Some((target_id, message_num))
                    if level_up_hold::HELD_MESSAGES.contains(&message_num) =>
                {
                    chat_receipts.level_ups_mut().hold(
                        std::time::Instant::now(),
                        target_id,
                        kind_cache.contains_key(&target_id),
                        events,
                    )
                }
                _ => {
                    for event in events {
                        let _ = event_tx.send(event);
                    }
                }
            }
            if is_029 {
                emit_engage_refusal_event(sub.data, self_char_id, event_tx);
            }
        }
        s2c::BATTLE2 => {
            if combat_log_enabled() {
                battle2_debug_dump(sub.data);
            }
            if let Some((actor_id, swings)) = decode_battle2_result_reactions(sub.data) {
                let _ = event_tx.send(AgentEvent::ResultReactions { actor_id, swings });
            }
            if let Some((actor_id, targets)) = decode_battle2_targets(sub.data) {
                let _ = event_tx.send(AgentEvent::ActionTargets { actor_id, targets });
            }
            let header = decode_battle2_header(sub.data);
            let category = header.as_ref().map(|h| h.action_kind);
            if let Some(h) = header {
                tracing::debug!(target: "combat", header = ?h, "BATTLE2");
                let _ = event_tx.send(AgentEvent::ActionStarted {
                    actor_id: h.actor_id,
                    action_id: h.action_id,
                    action_kind: h.action_kind,
                    target_id: h.primary_target_id,
                    result: h.first_result,
                    animation: h.animation,
                    first_value: h.first_value,
                    first_resolution: h.first_resolution,
                    outcome: h.first_outcome,
                });
                spell_recasts.finish(
                    h.actor_id,
                    h.action_kind,
                    h.action_id,
                    h.info,
                    std::time::Instant::now(),
                );
            }
            let mut lines = own_monster.with_line_names(self_char_id, name_cache, |names| {
                decode_battle2_action(
                    sub.data,
                    names,
                    kind_cache,
                    mes_basic.table(),
                    self_char_id,
                    chat_receipts.party(),
                )
            });
            // Asked in packet order: a target that leaves after this packet still shows.
            lines.retain(|line| {
                line.battle
                    .is_none_or(|meta| shows_target(category, meta.target_id, kind_cache))
            });
            chat_receipts.defeat_tags_mut().note_action(&lines);
            let now = std::time::Instant::now();
            for line in lines
                .into_iter()
                .filter_map(|line| chain_lines.hold(line, now))
            {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
            if let Some((actor_id, target_id, swings)) = decode_battle2_follow_up_swings(sub.data) {
                let _ = event_tx.send(AgentEvent::FollowUpSwings {
                    actor_id,
                    target_id,
                    swings,
                });
            }
            if let Some((actor_id, hits)) = decode_battle2_knockbacks(sub.data) {
                let _ = event_tx.send(AgentEvent::Knockbacks { actor_id, hits });
            }
            if let Some(effect) = decode_battle2_additional_effect(sub.data) {
                let _ = event_tx.send(AgentEvent::AdditionalEffect(effect));
            }
            if let Some((actor_id, action_kind, mut results)) =
                combat_popups::decode_battle2_popups(sub.data)
            {
                results.retain(|r| shows_target(category, r.battle.target_id, kind_cache));
                if !results.is_empty() {
                    let _ = event_tx.send(AgentEvent::CombatPopups {
                        actor_id,
                        action_kind,
                        results,
                    });
                }
            }
        }
        s2c::JOB_INFO => {
            if let Ok(ji) =
                decode::JobInfo::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let info = crate::state::JobInfoState::from(ji);
                mog.job_info = Some(info);
                let _ = event_tx.send(AgentEvent::JobInfoUpdated { info });
            }
        }
        s2c::ABIL_RECAST => {
            let recasts = decode_abil_recast(sub.data);
            let _ = event_tx.send(AgentEvent::AbilityRecastsUpdated {
                recasts,
                charge_adjustments: decode_abil_charge_adjustments(sub.data),
            });
            if self_char_id != 0 && decode::AbilRecast::is_complete_source(sub.data) {
                let _ = event_tx.send(AgentEvent::SelfAbilityRecastsReceived {
                    char_id: self_char_id,
                });
            }
        }
        // Wide-scan (tracking): the server frames a list with 0x0F6 ListStart, a
        // run of 0x0F4 entries, then 0x0F6 ListEnd; 0x0F5 streams the tracked
        // entity's position (vendor/server/src/map/packets/s2c/0x0f4..0x0f6*).
        s2c::MAGIC_DATA => {
            if let Ok(m) =
                decode::MagicData::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::SpellsKnownUpdated { ids: m.known_ids() });
            }
        }
        s2c::MOUNT_DATA => {
            if let Ok(mounts) =
                decode::MountData::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::MountsKnownUpdated {
                    ids: mounts.known_ids(),
                });
            }
        }
        s2c::COMMAND_DATA => {
            if let Ok(c) = decode::CommandData::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::CommandDataUpdated {
                    weapon_skills: decode::collect_set_bits(c.weapon_skills),
                    job_abilities: decode::collect_set_bits(c.job_abilities),
                    pet_abilities: decode::collect_set_bits(c.pet_abilities),
                    traits: Some(decode::collect_set_bits(c.traits)),
                });
            }
        }
        _ => return false,
    }
    true
}

/// Whether an action of `category` shows a line and a number for `target_id`. The finishes that
/// need every target ([`ffxi_proto::melee::finish_needs_every_target`]) show none for a target
/// the server has not spawned, or has removed.
fn shows_target(
    category: Option<u8>,
    target_id: u32,
    known: &std::collections::HashMap<u32, CachedEntityKind>,
) -> bool {
    !category.is_some_and(ffxi_proto::melee::finish_needs_every_target)
        || known.contains_key(&target_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_finish_that_needs_every_target_hides_an_absent_one() {
        use ffxi_proto::melee::{CATEGORY_MAGIC_FINISH, CATEGORY_SKILL_FINISH};
        const HELD: u32 = 7;
        const ABSENT: u32 = 8;
        let known = std::collections::HashMap::from([(
            HELD,
            CachedEntityKind::from(crate::state::EntityKind::Mob),
        )]);
        assert!(shows_target(Some(CATEGORY_SKILL_FINISH), HELD, &known));
        assert!(!shows_target(Some(CATEGORY_SKILL_FINISH), ABSENT, &known));
        assert!(shows_target(Some(CATEGORY_MAGIC_FINISH), ABSENT, &known));
        assert!(shows_target(None, ABSENT, &known));
    }
}
