//! Server-to-client zone-in login packet handler.

use super::super::*;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[s2c::LOGIN];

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
        self_act_index,
        name_cache,
        target_cache,
        kind_cache,
        current_zone_id,
        current_zone_sub_no,
        zone_songs,
        deferred_zone_lines,
        self_pos,
        self_pos_seeded,
        npc_name_resolver,
        treasure_pool: pool,
        was_in_mog_house,
        mog,
        shop_session: shop,
        spell_recasts,
        zoneline_spawn_fallback,
        blue_magic_receipts,
        vana_clock,
        cutscene,
        ..
    } = ctx;
    let self_char_id = *self_char_id;
    let self_char_name = self_char_name.as_str();
    let zoneline_spawn_fallback = *zoneline_spawn_fallback;
    match sub.opcode {
        s2c::LOGIN => {
            let decoded = decode::ServerLogin::decode(sub.data);
            if let Err(ref e) = decoded {
                tracing::warn!(
                    error = %e,
                    body_len = sub.data.len(),
                    "0x00A LOGIN decode failed — self_pos will stay at default until CHAR_PC"
                );
            }
            if let Ok(login) = decoded {
                tracing::info!(zone_id = login.zone_no, "0x00A LOGIN decoded");
                chat_receipts.party_mut().clear();
                // Presence for an event's participant load is per zone.
                kind_cache.clear();
                // Login carries the self name; message lines resolve names by id.
                name_cache.insert(login.unique_no, self_char_name.to_string());
                *current_zone_id = login.zone_no;
                *current_zone_sub_no = login.zone_sub_no;
                npc_name_resolver.set_zone_sub_no(login.zone_no, login.zone_sub_no);
                mog.house_open = false;
                let head = login.pos_head;

                // Discard the previous zone's vendor and stock together.
                // Unverified lead (research/XIClient GC_ZONE::gcShop):
                // does retail tie shop lifetime to the zone?
                shop.close(event_tx);
                shop.last_talk_target = 0;

                // `myroom` is the decoded interior model, so the Feretory
                // MYROOM alias and the MYROOM_NONE sentinel leave it `None`
                // and the area line names the zone; `in_myroom` keeps the
                // forced-origin spawn rule for those logins.
                mog.in_myroom = login.myroom.is_some_and(|m| {
                    m.login_state == decode::ServerLoginMyroom::LOGIN_STATE_MYROOM
                });
                mog.myroom = login.myroom.and_then(|m| {
                    m.myroom_model().map(|model| crate::state::MyRoomInfo {
                        model,
                        sub_map: m.sub_map_number,
                        exit_bit: m.exit_bit,
                    })
                });
                mog.mog_zone_flag = login.myroom.is_some_and(|m| m.mog_zone_flag != 0);
                mog.mh_2f_unlocked = None;
                mog.mh_guest = None;
                mog.zone_in_event = login.zone_in_event;
                mog.zone_in_king_npcs.clear();
                mog.zone_in_triggers.clear();
                if let Some(m) = login.myroom {
                    match m.login_state {
                        decode::ServerLoginMyroom::LOGIN_STATE_MYROOM => {
                            note_mog_transition(true, was_in_mog_house, event_tx);
                        }
                        decode::ServerLoginMyroom::LOGIN_STATE_GAME => {
                            note_mog_transition(false, was_in_mog_house, event_tx);
                        }
                        _ => {}
                    }
                }

                // The pool is per-zone: the server replays it after zone-in, so
                // the slot -> item mapping 0x0D3 depends on has to start empty
                // or a stale slot would name the wrong item.
                pool.clear();

                let _ = event_tx.send(AgentEvent::ZoneChanged {
                    from: None,
                    to: login.zone_no,
                    myroom: mog.myroom,
                    mog_zone_flag: mog.mog_zone_flag,
                });
                if mog.in_myroom {
                    let _ = event_tx.send(AgentEvent::RoomLogin);
                }
                publish_deferred(deferred_zone_lines, event_tx, mog, login.zone_no);
                // After ZoneChanged, which ends the viewer's event mode.
                open_zone_in_scene(mog.zone_in_event, self_char_id, cutscene, event_tx);

                if login.unique_no == self_char_id {
                    chat_receipts.login(self_char_id, login.zone_no, event_tx);
                    blue_magic_receipts.login(self_char_id, login.zone_no, sub.data, event_tx);
                } else {
                    blue_magic_receipts.retire(event_tx);
                }
                spell_recasts.login(login.unique_no, login.zone_no, std::time::Instant::now());
                send_self_login_form(
                    event_tx,
                    login.unique_no,
                    self_char_id,
                    login.self_login_form,
                );

                if let Some(v) = login.voyage {
                    let _ = event_tx.send(AgentEvent::VoyageSynced {
                        voyage: kuluu_snapshot::Voyage {
                            start: v.start,
                            duration: v.duration,
                            reverse: v.reverse,
                            route: v.route,
                        },
                    });
                }

                // After ZoneChanged, which clears it: the renderer's sub-area
                // latch seeds from this so a character who logged out inside a
                // shop comes back inside the interior, not inside its shell.
                let _ = event_tx.send(AgentEvent::SubAreaSynced {
                    sub_area: login.sub_area,
                });

                // After ZoneChanged, which clears it. LSB sends the zone itself in
                // MapNumber, so only another area needs the override.
                if login.area_zone() != login.zone_no {
                    let _ = event_tx.send(AgentEvent::ZoneAreaSynced {
                        area_zone: login.area_zone(),
                    });
                }

                if let Some(room) = mog.myroom {
                    let _ = event_tx.send(AgentEvent::EntityUpserted {
                        entity: mh_door_entity(room.model),
                        pos_present: true,
                    });
                }

                if let Some(game_time) = login.game_time {
                    vana_clock.sync(game_time, std::time::Instant::now());
                    let _ = event_tx.send(AgentEvent::VanaTimeSynced { game_time });
                }

                // 0x037 CHAR_STATUS is only re-sent on a status *change*, so a
                // character who zoned in still KO'd would carry no homepoint
                // timer until then. Emitted after ZoneChanged, which clears it.
                // vendor/server/src/map/packets/char_status.cpp
                if let Some(secs) = login.seconds_until_homepoint() {
                    tracing::info!(seconds_until_homepoint = secs, "0x00A LOGIN zoned in KO'd");
                    let _ = event_tx.send(AgentEvent::DeathTimerUpdated {
                        seconds_until_homepoint: Some(secs),
                    });
                }

                if let Some(seconds) = login.play_time {
                    let _ = event_tx.send(AgentEvent::PlayTimeSynced { seconds });
                }

                // 0x057 WEATHER is only broadcast on a weather *change*
                // (vendor/server/src/map/zone.cpp CZone::SetWeather is its sole construction
                // site), so without this a zoning character renders the default
                // sky until the next change lands. Emitted after ZoneChanged,
                // which clears current_weather.
                if let Some(w) = login.weather {
                    tracing::info!(
                        weather_number = w.weather_number,
                        weather_time = w.weather_time,
                        previous_weather_number = w.previous_weather_number,
                        has_previous = w.has_previous(),
                        offset_time = w.offset_time,
                        "0x00A LOGIN carries zone-in weather"
                    );
                    let _ = event_tx.send(AgentEvent::WeatherUpdated {
                        weather_number: w.weather_number,
                        transition_minutes: 0,
                    });
                }

                if let Some(music) = login.music_num {
                    zone_songs.enter_zone(&music);
                    for (slot, track_id) in music.iter().enumerate() {
                        tracing::info!(slot, track_id, "LOGIN MusicNum");
                        let _ = event_tx.send(AgentEvent::MusicChanged {
                            slot: slot as u8,
                            track_id: *track_id,
                        });
                    }
                }
                if login.unique_no != self_char_id {
                    tracing::warn!(
                        login_unique_no = login.unique_no,
                        self_char_id,
                        zone_no = login.zone_no,
                        pos = format!("({:.1},{:.1},{:.1})", head.x, head.y, head.z),
                        "0x00A LOGIN unique_no != self_char_id — self_pos seed skipped (will spawn at origin until CHAR_PC for self lands)"
                    );
                }
                if login.unique_no == self_char_id {
                    *self_act_index = Some(login.act_index);
                    npc_name_resolver.seed_zone(login.zone_no, target_cache, name_cache);

                    kind_cache.insert(
                        login.unique_no,
                        CachedEntityKind {
                            act_index: login.act_index,
                            ..CachedEntityKind::from(EntityKind::Pc)
                        },
                    );

                    let raw_pos = Vec3 {
                        x: head.x,
                        y: head.y,
                        z: head.z,
                    };
                    let seed_pos = spawn_seed_pos(raw_pos, zoneline_spawn_fallback, mog.in_myroom);
                    *self_pos = Position {
                        pos: seed_pos,
                        heading: head.dir,
                        speed: head.speed,
                        speed_base: head.speed_base,
                    };

                    *self_pos_seeded = true;

                    tracing::info!(
                        unique_no = login.unique_no,
                        self_char_id,
                        zone_no = login.zone_no,
                        pos = format!("({:.1},{:.1},{:.1})", seed_pos.x, seed_pos.y, seed_pos.z),
                        raw_pos = format!("({:.1},{:.1},{:.1})", raw_pos.x, raw_pos.y, raw_pos.z),
                        fallback_applied = seed_pos != raw_pos,
                        heading = head.dir,
                        "self_pos seeded from 0x00A LOGIN"
                    );

                    let _ = event_tx.send(AgentEvent::EntityUpserted {
                        entity: Entity {
                            id: head.unique_no,
                            act_index: head.act_index,
                            kind: EntityKind::Pc,

                            name: Some(self_char_name.to_string()),
                            pos: seed_pos,
                            heading: head.dir,
                            hp_pct: Some(head.hpp),
                            bt_target_id: head.bt_target_id,
                            face_target: head.facetarget(),
                            position_update: None,
                            // 0x00A's PosHead leaves flags3 zeroed — upstream never
                            // writes namevis in the login packet (only entity_update.cpp
                            // does, under UPDATE_HP). The first General-block 0x00E sets it.
                            name_vis: None,
                            claim_id: 0,
                            speed: head.speed,
                            speed_base: head.speed_base,

                            look: login.look,
                            npc_state: None,
                            char_flags: self_login_flags(&login),
                            status: 0,
                            mount_id: None,
                            monstrosity: None,
                            costume: None,
                            job_master_display: None,
                            ballista_info: None,
                        },
                        pos_present: true,
                    });

                    let _ = event_tx.send(AgentEvent::PositionChanged { pos: *self_pos });
                }
            }
        }
        _ => return false,
    }
    true
}

/// The flags s2c 0x00A gives the own character, when it carries any.
fn self_login_flags(login: &decode::ServerLogin) -> Option<decode::CharFlags> {
    let graph_size = login.graph_size();
    let no_ground_shadow = login.pos_head.no_ground_shadow();
    (graph_size.is_some() || no_ground_shadow).then(|| decode::CharFlags {
        graph_size: graph_size.unwrap_or_default(),
        no_ground_shadow,
        ..Default::default()
    })
}

/// Publish the login form word for the self character when the packet carries one.
fn send_self_login_form(
    event_tx: &crate::event_bus::EventSender,
    unique_no: u32,
    self_char_id: u32,
    self_login_form: Option<u16>,
) {
    if unique_no != 0 && unique_no == self_char_id {
        if let Some(form_word) = self_login_form {
            let _ = event_tx.send(AgentEvent::SelfLoginFormReceived {
                char_id: unique_no,
                form_word,
            });
        }
    }
}

/// Opens the event mode of a 0x00A zone-in event with the zone itself. The script starts only
/// after c2s 0x011, and a viewer that has loaded the zone before then reveals it unless it
/// already knows an event is coming.
fn open_zone_in_scene(
    event: Option<decode::ZoneInEvent>,
    self_char_id: u32,
    cutscene: &mut crate::event_dialog::CutsceneScope,
    event_tx: &EventSender,
) {
    let Some(ev) = event else {
        return;
    };
    tracing::info!(
        event_id = ev.event_para,
        event_zone = ev.event_num,
        event_mode = ev.event_mode,
        "0x00A LOGIN carries a zone-in cutscene"
    );
    cutscene.set_server_mode(ev.event_mode, event_tx);
    cutscene.start_zone_in(
        crate::event_dialog::agent_event_id(self_char_id, ev.event_para),
        ev.hides_hud(),
        event_tx,
    );
}
