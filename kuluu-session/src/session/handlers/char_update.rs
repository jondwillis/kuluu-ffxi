//! Server-to-client character position and spawn update handlers.

use super::super::*;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[s2c::CHAR_PC, s2c::CHAR_NPC];

/// sendflags_t bit that says the update carries a position and heading
/// (vendor/server/src/map/packets/entity_update.cpp sendflags_t).
const UPDATE_POS: u8 = 0x01;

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
        self_act_index,
        name_cache,
        target_cache,
        kind_cache,
        claim_cache,
        name_miss_dedup,
        self_pos,
        self_pos_seeded,
        npc_name_resolver,
        mog,
        spell_recasts,
        zoneline_spawn_fallback,
        pending_actor_requests,
        actor_sync,
        cutscene,
        ..
    } = ctx;
    let self_char_id = *self_char_id;
    let zoneline_spawn_fallback = *zoneline_spawn_fallback;
    match sub.opcode {
        op @ (s2c::CHAR_PC | s2c::CHAR_NPC) => {
            if let Ok(head) =
                decode::PosHead::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                // The reference drops a 0x00E with SendFlg 0 or an ActIndex
                // outside the static and dynamic ranges before any entity state
                // changes (docs/npc-0x00e-name-selection-research-20261204-w12.json).
                if op == s2c::CHAR_NPC
                    && !decode::PosHead::accepts_char_npc(head.act_index, head.send_flag)
                {
                    return true;
                }
                actor_sync.observe_update(op == s2c::CHAR_NPC, &head, sub.data);
                if op == s2c::CHAR_NPC && decode::PosHead::char_npc_king_flag(sub.data) {
                    note_king_npc(mog, head.act_index, event_tx);
                }
                if decode::PosHead::is_entity_despawn(op, sub.data) {
                    claim_cache.remove(&head.unique_no);
                    kind_cache.remove(&head.unique_no);
                    let _ = event_tx.send(AgentEvent::EntityRemoved { id: head.unique_no });
                    cutscene.server_wrote_name(&head, self_char_id, event_tx);
                    if head.unique_no == self_char_id {
                        spell_recasts.invalidate(std::time::Instant::now());
                    }
                    return true;
                }
                let held = kind_cache.contains_key(&head.unique_no);
                if !held && !may_create(op, sub.data, &head, self_char_id, pending_actor_requests) {
                    return true;
                }
                let kind = update_entity_kind(op, sub.data, &head, kind_cache);

                let trust = (op == s2c::CHAR_NPC && head.send_flag & UPDATE_HP != 0)
                    .then(|| decode::CharFlags::from_pos_head(&head, None).trust);
                cache_entity_kind(kind_cache, op, sub.data, &head, kind, trust);
                if op == s2c::CHAR_PC && head.unique_no == self_char_id {
                    *self_act_index = Some(head.act_index);
                    *self_pos_seeded = true;
                    *self_pos = seed_self_position(
                        &head,
                        *self_pos,
                        zoneline_spawn_fallback,
                        mog.in_myroom,
                        self_char_id,
                    );
                }
                tracing::debug!(
                    target: "entity_heading",
                    opcode = format!("0x{:03x}", sub.opcode),
                    id = head.unique_no,
                    send_flag = format!("0x{:02x}", head.send_flag),
                    dir = head.dir,
                    "entity update heading byte"
                );
                let wire_name = decode::PosHead::try_extract_name(op, sub.data);
                if wire_name.is_none() {
                    record_name_miss(
                        op,
                        head.unique_no,
                        head.act_index,
                        sub.data,
                        name_miss_dedup,
                        event_tx,
                    );
                }

                // Reference name selection (docs/npc-0x00e-name-selection-research-20261204-w12.json):
                // rules A..D come from the packet (try_extract_name above). A
                // static actor without a packet name takes the zone NPC-list
                // record or `NPC` (rule E), and a dynamic actor keeps its
                // previous name (rule F). Every accepted 0x00E re-resolves.
                let name = select_name(
                    op,
                    wire_name,
                    head.act_index,
                    head.unique_no,
                    npc_name_resolver,
                );

                target_cache.insert(head.act_index, head.unique_no);

                if let Some(n) = name.as_ref() {
                    name_cache.insert(head.unique_no, n.clone());
                }

                const UPDATE_STATUS: u8 = 0x02;
                let (claim_id, bt_target_id) = if op == s2c::CHAR_NPC {
                    let carries_status = sub.data.get(6).copied().unwrap_or(0) & UPDATE_STATUS != 0;
                    let claim = if carries_status {
                        claim_cache.insert(head.unique_no, head.bt_target_id);
                        head.bt_target_id
                    } else {
                        claim_cache.get(&head.unique_no).copied().unwrap_or(0)
                    };
                    (claim, claim)
                } else {
                    (0, head.bt_target_id)
                };

                let send_flag = sub.data.get(6).copied().unwrap_or(0);
                let hp_pct = (send_flag & UPDATE_HP != 0).then_some(head.hpp);

                // mob_hp diagnostic: UPDATE_HP on a Mob/Pet is event-driven —
                // the server only sets the bit when HP actually changes, so this
                // logs once per real change. If these lines stop arriving while
                // you hit a mob, the break is upstream of the fold; if they
                // arrive but the bar still does not move, it is downstream.
                // vendor/server/src/map/packets/char_update.cpp
                if hp_pct.is_some() && matches!(kind, EntityKind::Mob | EntityKind::Pet) {
                    tracing::info!(
                        target: "mob_hp",
                        id = head.unique_no,
                        ?kind,
                        send_flag = format!("0x{:02x}", send_flag),
                        hpp = head.hpp,
                        "0x0E UPDATE_HP"
                    );
                }

                let look = update_look(op, sub.data, send_flag);

                if let (Some(look), Some(cached)) = (&look, kind_cache.get_mut(&head.unique_no)) {
                    note_female(cached, look);
                }

                const UPDATE_HP: u8 = 0x04;
                let npc_state = (send_flag & UPDATE_HP != 0)
                    .then(|| match op {
                        s2c::CHAR_NPC => decode::NpcState::decode_char_npc(sub.data),
                        s2c::CHAR_PC => decode::NpcState::decode_char_pc(sub.data),
                        _ => None,
                    })
                    .flatten();
                // The level-up wait reads the target's server status, which the reference
                // copies from this byte.
                if let Some(state) = npc_state {
                    chat_receipts.level_ups_mut().note_status(
                        std::time::Instant::now(),
                        head.unique_no,
                        state.animation,
                    );
                }

                // Flags4.JobMasterFlag is a CHAR_PC-only byte — in a 0x0E that
                // offset sits inside the SubKind/Status word, so it decodes to
                // "not set" for NPCs.
                // vendor/server/src/map/packets/char_update.cpp
                let char_flags = (send_flag & UPDATE_HP != 0).then(|| {
                    decode::CharFlags::from_pos_head(
                        &head,
                        (op == s2c::CHAR_PC)
                            .then(|| decode::PosHead::flags4_job_master(sub.data))
                            .flatten(),
                    )
                });

                let status = match op {
                    s2c::CHAR_NPC => decode::NpcState::decode_char_npc_status(sub.data),
                    _ => Some(0),
                }
                .unwrap_or(0);

                // Special-pose wire probe (RUST_LOG=special=debug): raw status/sub for every update
                // that could drive a transition: sub set while visible, buried ticks (status
                // INVISIBLE), resurface/settle. Answers "what does the server actually send?"
                // vendor/server/src/map/packets/char_update.cpp
                if op == s2c::CHAR_NPC
                    && matches!(kind, EntityKind::Mob | EntityKind::Pet)
                    && special_wire_log_enabled()
                {
                    if let Some(ns) = decode::NpcState::decode_char_npc(sub.data) {
                        // Stripping LSB's spawn flag leaves a nonzero selector exactly when the
                        // sub byte names a routine (sub 5 wraps to ini1, FFXiMain.dll).
                        if ns.status == 3
                            || (ns.animationsub & !decode::NpcState::ANIMATIONSUB_SPAWN_FLAG) != 0
                        {
                            tracing::info!(
                                target: "special",
                                id = head.unique_no,
                                send_flag = format!("0x{:02x}", send_flag),
                                status = ns.status,
                                sub = ns.animationsub,
                                "wire"
                            );
                        }
                    }
                }

                // Ahead of the record, so a new rider is published with its parts.
                if send_flag & UPDATE_HP != 0 {
                    send_general_block_facts(event_tx, op, head.unique_no, sub.data);
                }
                let pos_present = send_flag & UPDATE_POS != 0;
                let writes_name = name.is_some();
                let _ = event_tx.send(AgentEvent::EntityUpserted {
                    entity: Entity {
                        id: head.unique_no,
                        act_index: head.act_index,
                        kind,
                        name,
                        pos: Vec3 {
                            x: head.x,
                            y: head.y,
                            z: head.z,
                        },
                        heading: head.dir,
                        hp_pct,
                        bt_target_id,
                        face_target: head.facetarget(),
                        position_update: pos_present.then_some(kuluu_snapshot::PositionUpdate {
                            counter: head.mov_time(),
                            previous_counter: None,
                            revision: 0,
                            // The reference reads this bit from 0x00E updates only.
                            keeps_server_height: op == s2c::CHAR_NPC && head.keeps_server_height(),
                        }),
                        // UPDATE_HP-gated like its neighbours: entity_update.cpp CEntityUpdatePacket::updateWith
                        // write byte 0x2B only inside `if (updatemask & UPDATE_HP)`, and the
                        // packet buffer is zero-filled, so a POS-only update carries no namevis.
                        name_vis: (send_flag & UPDATE_HP != 0).then_some((head.flags3 >> 24) as u8),
                        claim_id,
                        speed: head.speed,
                        speed_base: head.speed_base,
                        look,
                        npc_state,
                        char_flags,
                        status,
                        // Same General-block gate as npc_state: Flags6 only rides
                        // an update that carries the block, and the field is stale
                        // once it does not.
                        mount_id: (send_flag & UPDATE_HP != 0)
                            .then(|| decode::PosHead::mount_index(sub.data))
                            .flatten(),
                        // The reference reads MonstrosityFlags only inside the General
                        // block, not the Model block
                        // (docs/reference-citation-protocol-decode-contracts.json), though
                        // LSB fills it under `SendFlg.Model`. PC-only: 0x0E has no such
                        // field.
                        monstrosity: (op == s2c::CHAR_PC && send_flag & UPDATE_HP != 0)
                            .then(|| decode::PosHead::monstrosity(sub.data))
                            .flatten(),
                        // Flags4.JobMasterFlag rides every non-despawn 0x0D outside
                        // all SendFlg blocks (char_update.cpp "Fields that are always
                        // checked if this isnt a despawn packet"), so it refreshes even
                        // on pos-only updates — unlike the General words above. PC-only:
                        // in a 0x0E that byte is inside the SubKind/Status word.
                        job_master_display: (op == s2c::CHAR_PC)
                            .then(|| decode::PosHead::flags4_job_master(sub.data))
                            .flatten(),
                        // BallistaInfo rides every non-despawn 0x0D as well.
                        ballista_info: (op == s2c::CHAR_PC)
                            .then(|| decode::PosHead::ballista_info(sub.data))
                            .flatten(),
                        // So does the Costume model id, position-only updates included.
                        costume: (op == s2c::CHAR_PC)
                            .then(|| decode::PosHead::pc_costume_id(sub.data))
                            .flatten(),
                    },
                    pos_present,
                });
                // After the record, so the new name is there when the event's one goes.
                if writes_name {
                    cutscene.server_wrote_name(&head, self_char_id, event_tx);
                }
                send_pc_extras(event_tx, op, sub.data, &head, self_char_id);
            }
        }
        _ => return false,
    }
    true
}

/// Whether an update may create an entity the session does not hold. A refused NPC update queues
/// an actor request for its index. A refused player update asks for nothing
/// (docs/charts/world-render-remote-player-appear.md#remote-player-appear).
fn may_create(
    op: u16,
    body: &[u8],
    head: &decode::PosHead,
    self_char_id: u32,
    pending_actor_requests: &mut std::collections::BTreeSet<u16>,
) -> bool {
    if op == s2c::CHAR_PC {
        // The own character is held from the zone-in LOGIN, and its self update also seeds the
        // position when it arrives first.
        return head.unique_no == self_char_id || decode::PosHead::creates_char_pc(head.send_flag);
    }
    let creates = decode::PosHead::creates_char_npc(body);
    if !creates {
        pending_actor_requests.insert(head.act_index);
    }
    creates
}

/// The look an update carries. An equipped NPC look is gated on the look block by its decoder;
/// the single-model kinds are gated here.
fn update_look(op: u16, body: &[u8], send_flag: u8) -> Option<decode::LookData> {
    if op == s2c::CHAR_PC {
        return decode::LookData::decode_char_pc(body);
    }
    decode::LookData::decode_char_npc(body).filter(|look| {
        !matches!(
            look,
            decode::LookData::Standard { .. }
                | decode::LookData::Appearance { .. }
                | decode::LookData::InitializedAppearance { .. }
        ) || decode::PosHead::marks_char_npc_look(send_flag)
    })
}

/// Publishes what a General block carries beside the entity record itself.
fn send_general_block_facts(
    event_tx: &crate::event_bus::EventSender,
    op: u16,
    id: u32,
    body: &[u8],
) {
    let radius = if op == s2c::CHAR_PC {
        send_chocobo_mount(event_tx, id, body);
        decode::PosHead::pc_model_radius(body)
    } else {
        decode::PosHead::npc_model_radius(body)
    };
    if let Some(tenths) = radius {
        let _ = event_tx.send(AgentEvent::ActorModelRadiusReceived { id, tenths });
    }
}

/// Publishes the personal chocobo parts of a CHAR_PC General block. A block with no chocobo
/// index says nothing, so a dismounting rider's chocobo leaves with the parts it had.
fn send_chocobo_mount(event_tx: &crate::event_bus::EventSender, id: u32, body: &[u8]) {
    let Some(words) = decode::PosHead::pc_chocobo_words(body).filter(|words| words.index != 0)
    else {
        return;
    };
    let _ = event_tx.send(AgentEvent::ActorChocoboMountUpdated {
        id,
        mount: crate::wire_translate::personal_chocobo_mount(words),
    });
}

/// Publishes what a CHAR_PC update carries beside the entity record itself.
fn send_pc_extras(
    event_tx: &crate::event_bus::EventSender,
    op: u16,
    body: &[u8],
    head: &decode::PosHead,
    self_char_id: u32,
) {
    if op != s2c::CHAR_PC {
        return;
    }
    let general = body.get(6).copied().unwrap_or(0) & UPDATE_HP != 0;
    // The reference reads the aura byte only inside the General block.
    if let Some(indi) = general
        .then(|| decode::GeoIndi::from_char_pc(body))
        .flatten()
    {
        let _ = event_tx.send(AgentEvent::GeoIndiUpdated {
            id: head.unique_no,
            element: indi.element,
            size: indi.size,
            active: indi.active,
        });
    }
    // The server sends no 0x0D for the own character; the reference still applies the Gate
    // Breach bit of one (docs/ballista-brenner-match-research-20261202.md section 2.3).
    if general && head.unique_no == self_char_id {
        let _ = event_tx.send(AgentEvent::SelfConflictUpdated {
            petra_count: None,
            board: None,
            gate_breach: Some(head.gate_breach()),
        });
    }
    if let Some(pet) = decode::PosHead::pc_pet_index(body) {
        let _ = event_tx.send(AgentEvent::EntityPetSet {
            owner_act_index: head.act_index,
            pet_act_index: (pet != 0).then_some(pet),
        });
    }
}

/// A wire name stays verbatim: the reference draws the synthetic
/// 'Synth_Soldier' with its underscore. Only a zone-table name goes through
/// the display conversion
/// (docs/entity-wire-name-underscore-observation-20261222.json).
fn select_name(
    op: u16,
    wire_name: Option<String>,
    act_index: u16,
    unique_no: u32,
    npc_name_resolver: &mut NpcNameResolver,
) -> Option<String> {
    if op != s2c::CHAR_NPC {
        return wire_name;
    }
    match wire_name {
        Some(wire) => Some(wire),
        None if act_index < decode::PosHead::STATIC_ACT_INDEX_END => Some(entity_display_name(
            &npc_name_resolver.static_name(unique_no),
        )),
        None => None,
    }
}

/// Whether this update gives an NPC the status `CUTSCENE_ONLY`.
fn spawned_cutscene_only(op: u16, body: &[u8]) -> bool {
    op == s2c::CHAR_NPC
        && decode::NpcState::decode_char_npc_status(body)
            == Some(kuluu_snapshot::status_type::CUTSCENE_ONLY)
}

/// LSB byte 0x20: STATUS_TYPE enum, read by the client as Flags1.MonsterFlag (bit 0). Always
/// written, so it is present even on position-only ticks.
const MONSTER_FLAG_OFFSET: usize = 0x1C;

/// The entity's monster bit after a CHAR_NPC update. The reference writes the bit from position
/// updates only, so another update keeps the one the entity had
/// (docs/nameplate-rules-paired-implement-084c-w700-20261226.json).
fn monster_bit(data: &[u8], head: &decode::PosHead, cached: Option<&CachedEntityKind>) -> bool {
    match cached {
        Some(cached) if head.send_flag & UPDATE_POS == 0 => cached.monster,
        _ => data.get(MONSTER_FLAG_OFFSET).copied().unwrap_or(0) & MONSTER_FLAG != 0,
    }
}

/// Classifies the entity a CHAR_PC or CHAR_NPC update describes.
fn update_entity_kind(
    op: u16,
    data: &[u8],
    head: &decode::PosHead,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) -> EntityKind {
    if op == s2c::CHAR_PC {
        EntityKind::Pc
    } else {
        const LOOK_SIZE_OFFSET: usize = 0x2C;
        let look_size = data
            .get(LOOK_SIZE_OFFSET..LOOK_SIZE_OFFSET + 2)
            .map(|s| u16::from_le_bytes([s[0], s[1]]));
        let owned_by_pc = head.send_flag & UPDATE_HP != 0
            && (data.get(PET_OWNER_FLAGS_OFFSET).copied().unwrap_or(0) & PET_OWNED_BY_PC) != 0;
        let monster_flag = monster_bit(data, head, kind_cache.get(&head.unique_no));
        // Position-only packets omit the ownership flag; only a General update can revoke it.
        let owned_by_pc = owned_by_pc
            || (head.send_flag & UPDATE_HP == 0
                && kind_cache
                    .get(&head.unique_no)
                    .is_some_and(|cached| cached.kind == EntityKind::Pet));
        let kind = classify_char_npc(look_size, owned_by_pc, monster_flag);
        if matches!(look_size, Some(0) | Some(5) | Some(6)) {
            tracing::debug!(
                target: "entity_classify",
                id = head.unique_no,
                monster_flag,
                status = data.get(MONSTER_FLAG_OFFSET).copied().unwrap_or(0),
                ?kind,
                "CHAR_NPC standard-model classify"
            );
        }
        kind
    }
}

/// Record what an entity update says about the entity's kind, trust flag,
/// index, update flags, and heading.
fn cache_entity_kind(
    kind_cache: &mut std::collections::HashMap<u32, CachedEntityKind>,
    op: u16,
    data: &[u8],
    head: &decode::PosHead,
    kind: EntityKind,
    trust: Option<bool>,
) {
    let proper_name = (op == s2c::CHAR_NPC && head.send_flag & UPDATE_HP != 0)
        .then_some(head.flags2 & decode::PosHead::PROPER_NAME != 0);
    let plural_name = (head.send_flag & UPDATE_HP != 0)
        .then_some(head.flags2 & decode::PosHead::PLURAL_NAME != 0);
    let monster = op == s2c::CHAR_NPC && monster_bit(data, head, kind_cache.get(&head.unique_no));
    kind_cache
        .entry(head.unique_no)
        .and_modify(|existing| {
            if !matches!(kind, EntityKind::Other) {
                existing.kind = kind;
            }
            existing.monster = monster;
            if op == s2c::CHAR_PC {
                existing.trust = false;
            } else if let Some(trust) = trust {
                existing.trust = trust;
            }
            if let Some(proper_name) = proper_name {
                existing.proper_name = proper_name;
            }
            if let Some(plural_name) = plural_name {
                existing.plural_name = plural_name;
            }
            existing.act_index = head.act_index;
            existing.heading = positioned_heading(head, existing.heading);
            existing.spawn_bits |= head.send_flag;
            existing.cutscene_only &= spawned_cutscene_only(op, data);
        })
        .or_insert(CachedEntityKind {
            kind,
            monster,
            proper_name: proper_name.unwrap_or(false),
            plural_name: plural_name.unwrap_or(false),
            trust: trust.unwrap_or(false),
            act_index: head.act_index,
            heading: positioned_heading(head, None),
            spawn_bits: head.send_flag,
            cutscene_only: spawned_cutscene_only(op, data),
            female: false,
        });
}

/// The heading a position update carries, or `kept` when it has no position.
fn positioned_heading(head: &decode::PosHead, kept: Option<u8>) -> Option<u8> {
    if head.send_flag & UPDATE_POS != 0 {
        Some(head.dir)
    } else {
        kept
    }
}

/// Seeds the own position from the first CHAR_PC update for the own character.
fn seed_self_position(
    head: &decode::PosHead,
    current: Position,
    zoneline_spawn_fallback: Option<Vec3>,
    in_myroom: bool,
    self_char_id: u32,
) -> Position {
    let raw_pos = Vec3 {
        x: head.x,
        y: head.y,
        z: head.z,
    };
    let seed_pos = spawn_seed_pos(raw_pos, zoneline_spawn_fallback, in_myroom);
    tracing::info!(
        unique_no = head.unique_no,
        self_char_id,
        send_flag = format!("0x{:02x}", head.send_flag),
        fallback_applied = seed_pos != raw_pos,
        pos = format!("({:.1},{:.1},{:.1})", seed_pos.x, seed_pos.y, seed_pos.z),
        heading = head.dir,
        "self_pos seeded from CHAR_PC for self"
    );
    Position {
        pos: seed_pos,
        heading: head.dir,
        ..current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(send_flag: u8, dir: u8) -> decode::PosHead {
        decode::PosHead {
            unique_no: 20,
            act_index: 0x400,
            send_flag,
            dir,
            x: 0.0,
            z: 0.0,
            y: 0.0,
            flags0: 0,
            speed: 0,
            speed_base: 0,
            hpp: 0,
            server_status: 0,
            flags1: 0,
            flags2: 0,
            flags3: 0,
            bt_target_id: 0,
        }
    }

    /// An event's 0xB5 name stays until a server update writes the name again: any accepted
    /// update of a static actor does, but a player needs a name block.
    #[test]
    fn a_name_bearing_update_ends_an_event_rename() {
        const PC: u32 = 0x0100_0046;
        const NPC: u32 = 0x0100_0045;
        const NAME_START: usize = 0x56;
        let (tx, mut rx) = crate::event_bus::EventSender::channel(64);
        let mut ctx = MapConnectionContext::for_test(tx.clone(), 1);
        let names = ffxi_dat::autotranslate_names::InstalledNames::default();
        let mut feed = |ctx: &mut MapConnectionContext,
                        opcode: u16,
                        id: u32,
                        index: u16,
                        send_flag: u8,
                        name: &[u8]| {
            let mut body = [0u8; 96];
            body[..4].copy_from_slice(&id.to_le_bytes());
            body[4..6].copy_from_slice(&index.to_le_bytes());
            body[6] = send_flag;
            body[NAME_START..NAME_START + name.len()].copy_from_slice(name);
            handle(
                &framing::SubPacket {
                    opcode,
                    sequence: 0,
                    data: &body,
                },
                ctx,
                &names,
                &mut ChatReceiptScope::new(false),
            );
            std::iter::from_fn(|| rx.try_recv().ok())
                .filter_map(|event| match event {
                    AgentEvent::ActorNameRewritten { id } => Some(id),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let rename = |ctx: &mut MapConnectionContext, server_id: u32| {
            ctx.cutscene.push(
                crate::event_dialog::ResolvedCue::Scene(crate::state::CutsceneCue::EntityName {
                    actor: crate::state::CutsceneActor::Entity { server_id },
                    name: *b"Sajj'aka\0\0\0\0\0\0\0\0",
                }),
                &tx,
            );
        };

        feed(&mut ctx, s2c::CHAR_PC, PC, 0x400, 0x1F, b"Friend");
        feed(&mut ctx, s2c::CHAR_NPC, NPC, 0x45, 0x0F, b"");
        rename(&mut ctx, PC);
        rename(&mut ctx, NPC);

        assert!(feed(&mut ctx, s2c::CHAR_PC, PC, 0x400, UPDATE_POS, b"").is_empty());
        assert_eq!(
            feed(&mut ctx, s2c::CHAR_PC, PC, 0x400, 0x09, b"Friend"),
            [PC]
        );
        assert!(feed(&mut ctx, s2c::CHAR_PC, PC, 0x400, 0x09, b"Friend").is_empty());
        assert_eq!(
            feed(&mut ctx, s2c::CHAR_NPC, NPC, 0x45, UPDATE_POS, b""),
            [NPC]
        );
    }

    /// A partial update for an actor the table does not hold publishes nothing and queues one
    /// actor request for its index, however often it repeats.
    #[test]
    fn a_partial_update_for_an_unknown_actor_requests_it_instead_of_creating_it() {
        const ID: u32 = 0x0100_0045;
        const INDEX: u16 = 0x45;
        let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
        let mut ctx = MapConnectionContext::for_test(tx, 1);
        let names = ffxi_dat::autotranslate_names::InstalledNames::default();
        let mut feed = |ctx: &mut MapConnectionContext, send_flag: u8| {
            let mut body = [0u8; 48];
            body[..4].copy_from_slice(&ID.to_le_bytes());
            body[4..6].copy_from_slice(&INDEX.to_le_bytes());
            body[6] = send_flag;
            handle(
                &framing::SubPacket {
                    opcode: s2c::CHAR_NPC,
                    sequence: 0,
                    data: &body,
                },
                ctx,
                &names,
                &mut ChatReceiptScope::new(false),
            );
            std::iter::from_fn(|| rx.try_recv().ok())
                .filter(|event| matches!(event, AgentEvent::EntityUpserted { .. }))
                .count()
        };

        assert_eq!(feed(&mut ctx, 0x01), 0);
        assert_eq!(feed(&mut ctx, 0x01), 0);
        assert_eq!(
            ctx.pending_actor_requests
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [INDEX]
        );

        ctx.pending_actor_requests.clear();
        assert_eq!(feed(&mut ctx, 0x0F), 1);
        assert_eq!(feed(&mut ctx, 0x01), 1);
        assert_eq!(feed(&mut ctx, 0x20), 0);
        assert_eq!(feed(&mut ctx, 0x01), 0);
        assert!(ctx.pending_actor_requests.contains(&INDEX));
    }

    /// The handler hands each accepted update to the request for incomplete actors.
    #[test]
    fn a_partial_npc_update_also_asks_for_the_actor_again() {
        let (tx, _rx) = crate::event_bus::EventSender::channel(16);
        let mut ctx = MapConnectionContext::for_test(tx, 1);
        let mut body = [0u8; 48];
        body[..4].copy_from_slice(&0x0100_0045_u32.to_le_bytes());
        body[4] = 0x45;
        body[6] = 0x01;
        handle(
            &framing::SubPacket {
                opcode: s2c::CHAR_NPC,
                sequence: 0,
                data: &body,
            },
            &mut ctx,
            &ffxi_dat::autotranslate_names::InstalledNames::default(),
            &mut ChatReceiptScope::new(false),
        );
        let request = ctx.actor_sync.take().expect("a request");
        assert_eq!((request.index, request.new_blocks), (0x45, 0x01));
        assert_eq!(ctx.actor_sync.take(), None);
    }

    /// Only a packet with all five blocks creates another player, both at first and after a
    /// despawn; a held player takes partial updates, and the own character needs no full one.
    #[test]
    fn a_partial_update_creates_no_player_that_is_not_held() {
        const ID: u32 = 0x0100_0046;
        const SELF_ID: u32 = 1;
        const FULL: u8 = 0x1F;
        const DESPAWN: u8 = 0x20;
        let (tx, mut rx) = crate::event_bus::EventSender::channel(64);
        let mut ctx = MapConnectionContext::for_test(tx, SELF_ID);
        let names = ffxi_dat::autotranslate_names::InstalledNames::default();
        let mut feed = |ctx: &mut MapConnectionContext, id: u32, send_flag: u8| {
            let mut body = [0u8; 96];
            body[..4].copy_from_slice(&id.to_le_bytes());
            body[4..6].copy_from_slice(&0x400u16.to_le_bytes());
            body[6] = send_flag;
            handle(
                &framing::SubPacket {
                    opcode: s2c::CHAR_PC,
                    sequence: 0,
                    data: &body,
                },
                ctx,
                &names,
                &mut ChatReceiptScope::new(false),
            );
            std::iter::from_fn(|| rx.try_recv().ok())
                .filter(|event| matches!(event, AgentEvent::EntityUpserted { .. }))
                .count()
        };

        for missing_one in [0x1E, 0x1D, 0x1B, 0x17, 0x0F] {
            assert_eq!(feed(&mut ctx, ID, missing_one), 0, "{missing_one:#04x}");
        }
        assert!(ctx.pending_actor_requests.is_empty());
        assert_eq!(feed(&mut ctx, ID, FULL), 1);
        assert_eq!(feed(&mut ctx, ID, UPDATE_POS), 1);
        assert_eq!(feed(&mut ctx, ID, DESPAWN), 0);
        assert_eq!(feed(&mut ctx, ID, UPDATE_POS), 0);
        assert_eq!(feed(&mut ctx, ID, FULL), 1);
        assert_eq!(feed(&mut ctx, SELF_ID, UPDATE_POS), 1);
    }

    /// A first update with no position caches no heading. Only a positioned
    /// update sets it, and a later unpositioned update keeps it.
    #[test]
    fn cached_heading_comes_only_from_a_positioned_update() {
        let mut kinds = std::collections::HashMap::new();
        let mut apply = |head: decode::PosHead| {
            cache_entity_kind(&mut kinds, s2c::CHAR_PC, &[], &head, EntityKind::Pc, None);
            kinds[&head.unique_no].heading
        };
        assert_eq!(apply(update(UPDATE_HP, 96)), None);
        assert_eq!(apply(update(UPDATE_POS, 192)), Some(192));
        assert_eq!(apply(update(UPDATE_HP, 32)), Some(192));
    }
}
