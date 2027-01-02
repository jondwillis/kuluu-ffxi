//! Server-to-client `entity` packet handlers.

use super::super::*;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[
    s2c::ENTITY_UPDATE1,
    s2c::ENTITY_UPDATE2,
    s2c::ASSIST,
    s2c::MOTIONMES,
    s2c::JUMP,
    s2c::CHAR_STATUS,
    s2c::DEATH_MENU,
    s2c::WPOS,
    s2c::WPOS2,
    s2c::EFFECT,
    s2c::DIG,
    s2c::SCHEDULOR,
    s2c::MAGIC_SCHEDULOR,
    s2c::MAP_SCHEDULOR,
    s2c::ENTITY_VIS,
    s2c::GRAP_LIST,
];

/// The parts of the own s2c 0x037 that only some jobs carry.
fn publish_self_extras(data: &[u8], id: u32, own_monster: &mut OwnMonster, event_tx: &EventSender) {
    if let Some(tokens) = decode::CharStatus::monster_name_tokens(data) {
        if let Some(word) = decode::CharStatus::monster_word(data) {
            own_monster.note_status(word, tokens);
        }
        let _ = event_tx.send(AgentEvent::MonstrosityNameReceived { tokens });
    }
    if let Some(tenths) = decode::CharStatus::model_radius(data) {
        let _ = event_tx.send(AgentEvent::ActorModelRadiusReceived { id, tenths });
    }
    if let Some(indi) = decode::GeoIndi::from_char_status(data) {
        let _ = event_tx.send(AgentEvent::GeoIndiUpdated {
            id,
            element: indi.element,
            size: indi.size,
            active: indi.active,
        });
    }
}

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
        character_name: self_char_name,
        name_cache,
        kind_cache,
        current_zone_id,
        self_pos,
        emote_text_resolver: emote_text,
        mog,
        spell_recasts,
        own_monster,
        self_race,
        self_act_index,
        blacklisted,
        ..
    } = ctx;
    let self_char_id = *self_char_id;
    let self_char_name = self_char_name.as_str();
    match sub.opcode {
        s2c::ENTITY_UPDATE1 => match sub.data.first().copied() {
            Some(decode::EntitySetName::SUB_TYPE) => {
                if let Ok(ent) = decode::EntitySetName::decode(sub.data)
                    .inspect_err(|e| warn_decode_err(sub.opcode, e))
                {
                    let _ = event_tx.send(AgentEvent::EntityMasterSet {
                        act_index: ent.targid,
                        master_act_index: (ent.master_targid != 0).then_some(ent.master_targid),
                    });
                    if let Some(name) = ent.name {
                        let _ = event_tx.send(AgentEvent::EntityPatched {
                            id: Some(ent.id),
                            act_index: Some(ent.targid),
                            name: Some(name),

                            kind: None,
                            hp_pct: None,
                            allegiance: None,
                            ballista_info: None,
                            team_word: None,
                            new_character: None,
                            mentor: None,
                            anonymous: None,
                            away: None,
                            gm_level: None,
                            gm_icon: None,
                            invis: None,
                            job_master_display: None,
                            bazaar: None,
                            linkshell: None,
                        });
                    }
                }
            }
            Some(decode::CharSync::SUB_TYPE) => {
                if let Ok(sync) = decode::CharSync::decode(sub.data)
                    .inspect_err(|e| warn_decode_err(sub.opcode, e))
                {
                    send_sync_marks(event_tx, &sync);
                    // The 2F bit is meaningful only on the SELF sync
                    // (vendor/server/src/map/packets/char_sync.cpp CCharSyncPacket::CCharSyncPacket).
                    if sync.id == self_char_id {
                        if let Some(properties) = sync.chocobo_properties {
                            let _ = event_tx
                                .send(AgentEvent::SelfChocoboPropertiesReceived { properties });
                        }
                        apply_own_mog_house(event_tx, mog, &sync);
                    }
                }
            }
            _ => {}
        },
        s2c::ENTITY_UPDATE2 => {
            // The reference runs one handler for both opcodes and reads the record type.
            if sub.data.first() == Some(&decode::CharSync::SUB_TYPE) {
                if let Ok(sync) = decode::CharSync::decode(sub.data)
                    .inspect_err(|e| warn_decode_err(sub.opcode, e))
                {
                    send_sync_marks(event_tx, &sync);
                }
            } else if let Ok(pet) =
                decode::PetSync::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                send_own_pet(event_tx, &pet);
            }
        }
        s2c::ASSIST => publish_assist(sub.data, sub.opcode, kind_cache, event_tx),
        s2c::MOTIONMES => {
            if let Ok(m) =
                decode::MotionMes::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let me = EmoteSelf {
                    char_id: self_char_id,
                    name: self_char_name,
                    heading: self_pos.heading,
                    race: *self_race,
                    blacklisted,
                };
                publish_motion_message(&m, &me, event_tx, name_cache, kind_cache, emote_text);
            }
        }
        s2c::JUMP => publish_jump(
            sub.data,
            self_char_id,
            *self_act_index,
            kind_cache,
            event_tx,
        ),
        s2c::CHAR_STATUS => {
            if let Ok(cs) =
                decode::CharStatus::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if cs.unique_no == self_char_id {
                    if self_char_id != 0 {
                        if let Some(effects) = cs.self_effects {
                            spell_recasts.effects(cs.unique_no, effects);
                            let _ = event_tx.send(AgentEvent::SelfStatusEffectsReceived {
                                char_id: cs.unique_no,
                                effects,
                            });
                        }
                    }
                    // Self speed lands here, not in CHAR_PC — including bind's 0
                    // (vendor/server/scripts/effects/bind.lua setBaseSpeed(0)).
                    self_pos.speed = cs.speed.min(u16::from(u8::MAX)) as u8;
                    let _ = event_tx.send(AgentEvent::DeathTimerUpdated {
                        seconds_until_homepoint: (cs.hpp == 0)
                            .then(|| cs.seconds_until_homepoint()),
                    });
                    // The server's animation byte carries our fishing macro-state. A fishing
                    // start also brings the hook delay; feed both to the machine.
                    if decode::animation::fishing_phase(cs.server_status) == Some(0) {
                        let _ = event_tx.send(AgentEvent::FishingCast {
                            hook_delay: cs.fishing_timer,
                        });
                    }
                    let _ = event_tx.send(AgentEvent::FishingServerPhase {
                        phase: decode::animation::fishing_phase(cs.server_status),
                    });
                    chat_receipts.level_ups_mut().note_status(
                        std::time::Instant::now(),
                        cs.unique_no,
                        cs.server_status,
                    );
                    let _ = event_tx.send(AgentEvent::SelfFrozenUpdated { frozen: cs.frozen });
                    let _ = event_tx.send(AgentEvent::SelfCharmedUpdated {
                        charmed: cs.charmed,
                    });
                    let _ = event_tx.send(AgentEvent::SelfHideFlagUpdated { hide: cs.hide_flag });
                    let _ = event_tx.send(AgentEvent::SelfCostumeUpdated {
                        model: cs.costume_id,
                    });
                    let _ = event_tx.send(AgentEvent::SelfChocoboIndex {
                        index: cs.chocobo_index,
                    });
                    let _ = event_tx.send(AgentEvent::SelfServerStatus {
                        status: cs.server_status,
                        mount_id: cs.mount_id,
                    });
                    publish_self_extras(sub.data, cs.unique_no, own_monster, event_tx);
                    let _ = event_tx.send(AgentEvent::SelfConflictUpdated {
                        petra_count: None,
                        board: None,
                        gate_breach: Some(cs.gate_breach),
                    });
                    send_self_entity_patch(event_tx, &cs);
                }
            }
        }
        s2c::DEATH_MENU => {
            if let Ok(menu) =
                decode::DeathMenu::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::DeathMenuUpdated { offer: menu.offer });
            }
        }
        s2c::WPOS | s2c::WPOS2 => {
            if let Ok(fm) =
                decode::ForcedMove::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if fm.unique_no == self_char_id && fm.mode.carries_position() {
                    *self_pos = Position {
                        pos: Vec3 {
                            x: fm.x,
                            y: fm.y,
                            z: fm.z,
                        },
                        heading: fm.heading,
                        ..*self_pos
                    };

                    let duration_ms = 1000u32;
                    let _ = event_tx.send(AgentEvent::ForcedMove {
                        mode: fm.raw_mode,
                        target: *self_pos,
                        duration_ms,
                    });
                }
                if fm.unique_no == self_char_id && fm.raw_mode == decode::POS_MODE_DROPS_SUB_AREA {
                    let _ = event_tx.send(AgentEvent::SubAreaDropped);
                }
                if let Some(routine) = fm.mode.pop_routine() {
                    let _ = event_tx.send(AgentEvent::ActorPop {
                        actor_id: fm.unique_no,
                        routine,
                    });
                }
            }
        }
        s2c::SCHEDULOR => {
            if let Ok(p) =
                decode::Schedulor::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::ActorRoutineStart {
                    caster_id: p.unique_no_cast,
                    target_id: p.unique_no_target,
                    key: p.fourcc,
                    zone_id: *current_zone_id,
                    zone_dat: false,
                });
            }
        }
        s2c::MAGIC_SCHEDULOR => {
            if let Ok(p) = decode::MagicSchedulor::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::MagicRoutineStart {
                    caster_id: p.unique_no_cast,
                    target_id: p.unique_no_target,
                    kind: p.kind,
                    file_num: p.file_num,
                });
            }
        }
        s2c::EFFECT => forward_synthesis_effect(sub, event_tx),
        s2c::DIG => forward_chocobo_dig(sub, event_tx),
        s2c::MAP_SCHEDULOR => {
            if let Ok(p) = decode::MapSchedulor::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                // With actors named, the reference validates them as for 0x038 but
                // searches the zone DAT, not the caster's model.
                let _ = if p.is_zone_routine() {
                    event_tx.send(AgentEvent::ZoneRoutineStart {
                        key: p.fourcc,
                        zone_id: *current_zone_id,
                    })
                } else {
                    event_tx.send(AgentEvent::ActorRoutineStart {
                        caster_id: p.unique_no_cast,
                        target_id: p.unique_no_target,
                        key: p.fourcc,
                        zone_id: *current_zone_id,
                        zone_dat: true,
                    })
                };
            }
        }
        s2c::ENTITY_VIS => {
            if let Ok(packet) =
                decode::EntityVis::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if let Some(ids) = packet.replacement_list() {
                    let _ = event_tx.send(AgentEvent::VisibilityListReplaced { ids });
                }
            }
        }
        s2c::GRAP_LIST => match decode::LookData::decode_grap_list(sub.data) {
            Some(look) => {
                if let Some(cached) = kind_cache.get_mut(&self_char_id) {
                    note_female(cached, &look);
                }
                let _ = event_tx.send(AgentEvent::SelfLookUpdated { look });
            }
            // Without this, a wrong body-offset assumption is invisible: self
            // just keeps the launcher seed look with nothing in the log.
            None => warn_decode_err(
                sub.opcode,
                format_args!(
                    "GrapIDTbl at offset {} absent or zeroed in a {}-byte body",
                    decode::LookData::GRAP_LIST_TBL_OFFSET,
                    sub.data.len()
                ),
            ),
        },
        _ => return false,
    }
    true
}

/// Publishes one s2c 0x058 ASSIST as the retarget it asks for. The reference
/// drops one that names an actor it has not loaded
/// (docs/charts/targeting-server-retarget-same-frame.md).
fn publish_assist(
    data: &[u8],
    opcode: u16,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    event_tx: &EventSender,
) {
    if let Ok(a) = decode::Assist::decode(data).inspect_err(|e| warn_decode_err(opcode, e)) {
        let target_id = a.target();
        if target_id.is_some_and(|id| !kind_cache.contains_key(&id)) {
            return;
        }
        let _ = event_tx.send(AgentEvent::TargetChanged { target_id });
    }
}

/// Publishes one s2c 0x11E JUMP (`GP_SERV_COMMAND_JUMP`, the jumper's entity index).
fn publish_jump(
    data: &[u8],
    self_char_id: u32,
    self_act_index: Option<u16>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    event_tx: &EventSender,
) {
    let [lo, hi, ..] = *data else { return };
    let act_index = u16::from_le_bytes([lo, hi]);
    let actor_id = kind_cache
        .iter()
        .find(|(_, cached)| cached.act_index == act_index)
        .map(|(&id, _)| id)
        .or((Some(act_index) == self_act_index).then_some(self_char_id));
    if let Some(actor_id) = actor_id {
        let _ = event_tx.send(AgentEvent::EntityJumped { actor_id });
    }
}

/// Publishes one s2c 0x05A: the emote motion and its chat line, or the refusal line of a
/// refused emote. A listed performer gives neither.
fn publish_motion_message(
    m: &decode::MotionMes,
    me: &EmoteSelf<'_>,
    event_tx: &EventSender,
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    emote_text: &mut EmoteTextResolver,
) {
    if refused_emote(m) {
        if let Some(line) = refused_emote_line(emote_text) {
            let _ = event_tx.send(AgentEvent::ChatLine { line });
        }
        return;
    }
    if name_cache
        .get(&m.cas_unique_no)
        .is_some_and(|name| me.blacklisted.contains(name))
    {
        return;
    }
    let _ = event_tx.send(AgentEvent::EntityEmoted {
        actor_id: m.cas_unique_no,
        actor_index: m.cas_act_index,
        target_id: m.tar_unique_no,
        target_index: m.tar_act_index,
        emote_id: m.mes_num,
        param: m.param,
        mode: m.mode,
        event_actor: None,
        alter_egos: m.faith.map(|(id, _)| id),
    });
    // Bell already arrives as Motion ("No emote text for /bell",
    // 0x05a_motionmes.cpp GP_SERV_COMMAND_MOTIONMES::GP_SERV_COMMAND_MOTIONMES), so mode alone gates the text.
    if m.mode != ffxi_proto::map::emote::mode::MOTION {
        let _ = event_tx.send(AgentEvent::ChatLine {
            line: emote_chat_line(m, me, name_cache, kind_cache, emote_text),
        });
    }
}

/// Patches the team word of the actor a type-2 record names.
fn send_team_word(event_tx: &EventSender, sync: &decode::CharSync) {
    if let Some(team_word) = sync.team_word {
        send_actor_team_word(event_tx, sync.id, team_word);
    }
}

/// Stores and publishes what the own type-2 record says of the Mog House.
fn apply_own_mog_house(event_tx: &EventSender, mog: &mut SelfMogState, sync: &decode::CharSync) {
    if let Some(unlocked) = sync.mh_2f_unlocked {
        mog.mh_2f_unlocked = Some(unlocked);
        let _ = event_tx.send(AgentEvent::MogHouse2fUnlockUpdated { unlocked });
    }
    if let Some(guest) = sync.mog_house_guest {
        mog.mh_guest = Some(guest);
        let _ = event_tx.send(AgentEvent::MogHouseGuestUpdated { guest });
    }
    if let Some(open) = sync.mog_house_open {
        mog.house_open = open;
        let _ = event_tx.send(AgentEvent::MogHouseOpenUpdated { open });
    }
}

/// Publishes the marks a type-2 record carries for the actor it names.
fn send_sync_marks(event_tx: &EventSender, sync: &decode::CharSync) {
    send_team_word(event_tx, sync);
    send_level_sync(event_tx, sync);
}

/// Publishes the Level Sync icon bit of the actor a type-2 record names.
fn send_level_sync(event_tx: &EventSender, sync: &decode::CharSync) {
    if let Some(level_sync) = sync.level_sync {
        let _ = event_tx.send(AgentEvent::ActorLevelSyncUpdated {
            id: sync.id,
            level_sync,
        });
    }
}

/// Patches the own entity from s2c 0x037. Self gets no own 0x0D: the server
/// skips its own char update (zone_entities.cpp), so this packet is the only
/// channel for the own plate, allegiance colour and invisible flag.
fn send_self_entity_patch(event_tx: &EventSender, cs: &decode::CharStatus) {
    let _ = event_tx.send(AgentEvent::EntityPatched {
        id: Some(cs.unique_no),
        act_index: None,
        name: None,
        kind: None,
        hp_pct: None,
        allegiance: Some(cs.allegiance),
        ballista_info: Some(cs.ballista_info),
        team_word: None,
        new_character: Some(cs.new_character),
        mentor: Some(cs.mentor),
        anonymous: Some(cs.anonymous),
        away: Some(cs.away),
        gm_level: Some(cs.gm_level),
        gm_icon: Some(cs.gm_icon),
        invis: Some(cs.invis),
        job_master_display: Some(cs.job_master_display),
        bazaar: Some(cs.bazaar),
        linkshell: Some((cs.linkshell, cs.linkshell_color)),
    });
}

/// Patches the team word of one actor.
pub(super) fn send_actor_team_word(event_tx: &EventSender, id: u32, team_word: u32) {
    let _ = event_tx.send(AgentEvent::EntityPatched {
        id: Some(id),
        act_index: None,
        name: None,
        kind: None,
        hp_pct: None,
        allegiance: None,
        ballista_info: None,
        team_word: Some(team_word),
        new_character: None,
        mentor: None,
        anonymous: None,
        away: None,
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: None,
        bazaar: None,
        linkshell: None,
    });
}

/// Publishes one 0x068 PetSync: the own pet state, and the pet entity's kind
/// and HP while the entity is in the scene. The entity keeps the name it has:
/// the reference does not take one from this packet
/// (docs/pet-and-wide-scan-name-observation-20261226.json).
fn send_own_pet(event_tx: &EventSender, pet: &decode::PetSync) {
    let targid = (pet.pet_targid != 0).then_some(pet.pet_targid);
    let _ = event_tx.send(AgentEvent::OwnPetSynced {
        targid,
        pet: targid.map(|act_index| kuluu_snapshot::PetState {
            act_index,
            name: pet.name.clone(),
            hp_pct: pet.hp_pct,
            mp_pct: pet.mp_pct,
            tp: pet.tp,
        }),
    });
    if pet.pet_targid != 0 {
        let _ = event_tx.send(AgentEvent::EntityPatched {
            id: None,
            act_index: Some(pet.pet_targid),
            name: None,
            kind: Some(EntityKind::Pet),
            hp_pct: Some(pet.hp_pct),
            allegiance: None,
            ballista_info: None,
            team_word: None,
            new_character: None,
            mentor: None,
            anonymous: None,
            away: None,
            gm_level: None,
            gm_icon: None,
            invis: None,
            job_master_display: None,
            bazaar: None,
            linkshell: None,
        });
    }
}

fn forward_chocobo_dig(sub: &framing::SubPacket<'_>, event_tx: &EventSender) {
    if let Ok(p) = decode::Dig::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e)) {
        let _ = event_tx.send(AgentEvent::ChocoboDigStart {
            actor_id: p.unique_no_target,
        });
    }
}

/// Forwards a crafter's element effect (s2c 0x030) to the viewer.
fn forward_synthesis_effect(sub: &framing::SubPacket<'_>, event_tx: &EventSender) {
    let Ok(p) =
        decode::SynthesisEffect::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
    else {
        return;
    };
    let _ = event_tx.send(AgentEvent::SynthesisEffectStart {
        actor_id: p.unique_no,
        effect: p.effect,
        kind: p.kind,
        timer: p.timer,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_emote_event_names_the_alter_egos_of_its_packet() {
        let mut faith = [(0u32, 0u16); 5];
        faith[0] = (0x0100_0F50, 0x0450);
        let m = ffxi_proto::decode::MotionMes {
            cas_unique_no: 1,
            tar_unique_no: 0,
            cas_act_index: 1,
            tar_act_index: 0,
            mes_num: 8,
            param: 0,
            mode: ffxi_proto::map::emote::mode::MOTION,
            faith,
        };
        let (tx, mut rx) = EventSender::channel(4);
        publish_motion_message(
            &m,
            &EmoteSelf {
                char_id: 1,
                name: "Player",
                heading: 0,
                race: None,
                blacklisted: &Default::default(),
            },
            &tx,
            &Default::default(),
            &Default::default(),
            &mut EmoteTextResolver::new(None),
        );
        let Ok(AgentEvent::EntityEmoted { alter_egos, .. }) = rx.try_recv() else {
            panic!("no emote event");
        };
        assert_eq!(alter_egos, [0x0100_0F50, 0, 0, 0, 0]);
    }

    #[test]
    fn a_listed_performer_gives_no_motion_and_no_line() {
        const PERFORMER: u32 = 2;
        let mut blacklisted = super::super::super::blacklisted_names::BlacklistedNames::default();
        blacklisted.apply_result(&ffxi_proto::blacklist::BlacklistResult {
            account_id: 1,
            name: "Listed".into(),
            outcome: ffxi_proto::blacklist::BlacklistOutcome::Added,
        });
        let m = ffxi_proto::decode::MotionMes {
            cas_unique_no: PERFORMER,
            tar_unique_no: 0,
            cas_act_index: 2,
            tar_act_index: 0,
            mes_num: 8,
            param: 0,
            mode: ffxi_proto::map::emote::mode::ALL,
            faith: [(0, 0); 5],
        };
        let publish = |name: &str| {
            let (tx, mut rx) = EventSender::channel(4);
            publish_motion_message(
                &m,
                &EmoteSelf {
                    char_id: 1,
                    name: "Player",
                    heading: 0,
                    race: None,
                    blacklisted: &blacklisted,
                },
                &tx,
                &std::collections::HashMap::from([(PERFORMER, name.to_string())]),
                &Default::default(),
                &mut EmoteTextResolver::new(None),
            );
            std::iter::from_fn(|| rx.try_recv().ok()).count()
        };
        assert_eq!(publish("listed"), 0);
        assert_eq!(publish("Other"), 2, "the motion and the line");
    }
}
