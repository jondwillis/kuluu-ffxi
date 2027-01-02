//! Agent event reducers for the connection, client facts, entities, positions, the party and social lists.

use super::*;

impl SessionState {
    /// Connection, login stage, zone change and disconnect facts.
    pub(super) fn apply_session_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::Connected {
                account_id,
                char_id,
                character,
                zone_id,
            } => {
                // Snapshot requests repeat Connected for the live self.
                if self.char_id != Some(*char_id) || *char_id == 0 {
                    self.self_vitals_ready = false;
                }
                let same_character = self.char_id == Some(*char_id) && *char_id != 0;
                let replaced_account = *account_id != 0
                    && self
                        .account_id
                        .is_some_and(|previous| previous != 0 && previous != *account_id);
                if !same_character || replaced_account {
                    self.chat_filter_words = None;
                    self.config_word = None;
                    self.own_search_comment = Default::default();
                    self.own_bazaar_message = None;
                    self.quest_log = Default::default();
                    self.mission_log = Default::default();
                    self.clear_learned_receipts();
                    self.received_self_server_status = None;
                }
                if !same_character || replaced_account || self.zone_id.unwrap_or(0) != *zone_id {
                    self.clear_magic_mode_receipts();
                    self.clear_self_effect_receipt();
                    self.clear_spell_recasts();
                }
                // Same-character snapshot notifications use account zero and preserve known ownership.
                self.account_id = if same_character && *account_id == 0 {
                    self.account_id.filter(|id| *id != 0)
                } else {
                    (*account_id != 0).then_some(*account_id)
                };
                self.char_id = Some(*char_id);
                self.character = Some(character.clone());
                self.zone_id = (*zone_id != 0).then_some(*zone_id); // 0: 0x00A not seen yet
                true
            }
            AgentEvent::StageChanged { stage } => {
                let learned_cleared = matches!(
                    stage,
                    Stage::Idle
                        | Stage::Authenticating
                        | Stage::LobbyHandshake
                        | Stage::Disconnected
                ) && self.clear_learned_receipts();
                let clears_status = matches!(
                    stage,
                    Stage::Idle
                        | Stage::Authenticating
                        | Stage::LobbyHandshake
                        | Stage::Disconnected
                ) || (self.stage != *stage
                    && matches!(stage, Stage::MapBootstrap | Stage::Zoning));
                let status_cleared =
                    clears_status && self.received_self_server_status.take().is_some();
                let mode_receipts_cleared = clears_status && self.clear_magic_mode_receipts();
                let recasts_cleared = clears_status && self.clear_spell_recasts();
                let effects_cleared = clears_status
                    && (self.clear_self_effect_receipt() | self.clear_party_status_effects());
                let conquest_cleared = clears_status && self.clear_map_region_data();
                // Bootstrap attributes can precede InZone; repeated stage notifications preserve their readiness.
                let clears_vitals = !matches!(stage, Stage::InZone)
                    && (self.stage != *stage
                        || !matches!(stage, Stage::MapBootstrap | Stage::Zoning));
                // A new map connection resets the link meter; the session
                // publishes its first sample for that connection later.
                let net_stats_cleared = clears_status && self.net_stats != NetStats::default();
                if clears_status {
                    self.net_stats = NetStats::default();
                }
                let changed = self.stage != *stage
                    || self.diagnostics.stage != Some(*stage)
                    || learned_cleared
                    || status_cleared
                    || mode_receipts_cleared
                    || recasts_cleared
                    || effects_cleared
                    || conquest_cleared
                    || net_stats_cleared
                    || (clears_vitals && self.self_vitals_ready);
                if clears_vitals {
                    self.self_vitals_ready = false;
                }
                self.stage = *stage;
                self.diagnostics.stage = Some(*stage);
                changed
            }
            AgentEvent::ZoneChanged {
                to,
                myroom,
                mog_zone_flag,
                ..
            } => {
                self.zone_id = if *to == 0 { None } else { Some(*to) };

                // The reference's type editor is empty after a zone change until
                // the table is sent again
                // (docs/lock-bundle-ak76-paired-observations-w103-20261203.json).
                self.progression.celestite = None;
                self.myroom = *myroom;
                self.event_scene_zone = None;
                self.self_drawn_pos = None;
                self.area_zone = None;
                self.event_scene_sub_area = None;
                self.mog_zone_flag = *mog_zone_flag;
                // Invalidate access conservatively; reference transition behavior remains unverified.
                // Legacy inventory caches retain their existing lifecycle,
                // except temporary items: the server deletes them on a zone
                // change and sends no empty slots for them. This login packet
                // comes before the zone-in item lists, so any it still holds
                // arrive again (docs/items-window-observations.md).
                if let Some(temporary) = self
                    .inventory
                    .containers
                    .get_mut(&ffxi_proto::map::container::LOC_TEMPITEMS)
                {
                    temporary.slots.clear();
                }
                self.storage_access = None;
                self.clear_mog_house_facts();
                self.sub_area = None;
                self.voyage = None;
                self.arrival_entities_awaited = 0;
                self.concierge_listing.clear();
                // The reference empties its Blacklist on module init (0x100e0560);
                // the zone-in s2c 0x041 of a short list carries no reset bit.
                self.blacklist.clear();

                self.logout_countdown = None;
                self.death_homepoint_secs = None;
                self.death_menu_offer = None;

                // Every live id is gone (vendor/server/src/map/packets/s2c/0x008_enterzone.cpp):
                // stamp them all as removals so a delta drained before the
                // repopulating upserts still sees the wipe, and drop pending
                // upserts (they belong to the zone being left). The index dies
                // with the Vec.
                self.pending_entity_removals = self.entities.iter().map(|e| e.id).collect();
                self.pending_entity_upserts.clear();
                self.entity_index.clear();
                self.entities.clear();
                self.party.clear();
                self.clear_party_status_effects();
                self.self_vitals_ready = false;
                self.zone_generation = self.zone_generation.wrapping_add(1);

                self.current_weather = None;
                self.current_weather_transition_minutes = 0;
                self.pending_weather = None;
                self.check_result = None;
                self.check_message = None;
                self.own_bazaar_message = None;
                // The seller is a zone-local entity, so a bazaar cannot survive
                // the warp: LSB resolves the browsed bazaar through
                // `GetEntity(BazaarID.targid)` and drops any request once that
                // lookup fails (0x106_bazaar_buy.cpp GP_CLI_COMMAND_BAZAAR_BUY::process).
                self.bazaar = None;
                // The AH counter is likewise zone-local (sendMenu from the NPC;
                // GP_CLI_COMMAND_AUC::validate gates on the zone's MISC_AH).
                self.auction = AuctionState::default();
                // The delivery session restarts with each map connection
                // (`keepalive_loop` owns a fresh `DeliveryBoxSession`), so an
                // open box, its parcels, and the recipient cannot carry over.
                self.delivery_box = DeliveryBoxState::default();
                self.self_casting = None;
                self.self_server_status = 0;
                (self.self_frozen, self.self_hide_flag) = (false, false);
                self.self_charmed = false;
                self.received_self_server_status = None;
                self.clear_magic_mode_receipts();
                self.clear_self_effect_receipt();
                self.clear_spell_recasts();
                self.clear_map_region_data();
                self.clear_roe();
                // The reference asks for the masks again on each map change.
                self.map_marker_masks = None;
                self.cs_mount_armed = false;
                self.event_status_released = false;
                self.clear_zone_scoped_interactions();

                // Wide-scan is per-zone (server rebuilds it from the new zone's
                // entities); drop stale entries/track on any zone change or
                // home-point warp.
                self.widescan = WidescanList::default();

                // A lot/pass only holds while the player stays in the zone and
                // party; the server replays the pool on zone-in
                // (research/XiPackets/world/server/0x00D2).
                self.treasure_pool.clear();
                self.party_invite = None;
                // Every zone change opens a new map connection, which resets
                // the link meter.
                self.net_stats = NetStats::default();
                true
            }
            AgentEvent::Disconnected { .. } => {
                let cleared =
                    self.clear_zone_scoped_interactions() | self.clear_login_scoped_state();
                let learned_cleared = self.clear_learned_receipts();
                let mode_receipts_cleared = self.clear_magic_mode_receipts();
                let recasts_cleared = self.clear_spell_recasts();
                let effects_cleared =
                    self.clear_self_effect_receipt() | self.clear_party_status_effects();
                let region_cleared = self.clear_region_data();
                let changed = learned_cleared
                    || mode_receipts_cleared
                    || recasts_cleared
                    || effects_cleared
                    || self.myroom.is_some()
                    || self.mog_zone_flag
                    || self.received_self_server_status.is_some()
                    || self.self_vitals_ready
                    || self.stage != Stage::Disconnected
                    || self.diagnostics.stage != Some(Stage::Disconnected)
                    || self.logout_countdown.is_some()
                    || self.voyage.is_some()
                    || self.widescan != WidescanList::default()
                    || self.delivery_box != DeliveryBoxState::default()
                    || self.party_invite.is_some()
                    || self.storage_access.is_some()
                    || self.knows_mog_house()
                    || self.cs_mount_armed
                    || region_cleared
                    || self.synthesis_result.is_some()
                    || self.roe_active_log.is_some()
                    || self.roe != Default::default()
                    || self.quest_log != Default::default()
                    || self.mission_log != Default::default()
                    || self.unity_info != Default::default()
                    || self.progression != Default::default()
                    || self.map_marker_masks.is_some()
                    || self.maze_unlocks.is_some()
                    || !self.maze_tabulae.is_empty()
                    || self.net_stats != NetStats::default();
                self.net_stats = NetStats::default();
                self.clear_roe();
                self.quest_log = Default::default();
                self.mission_log = Default::default();
                self.unity_info = Default::default();
                self.progression = Default::default();
                self.maze_unlocks = None;
                self.maze_tabulae.clear();
                self.map_marker_masks = None;
                self.synthesis_result = None;
                self.cs_mount_armed = false;
                self.event_status_released = false;
                self.received_self_server_status = None;
                self.self_vitals_ready = false;
                self.storage_access = None;
                self.myroom = None;
                self.mog_zone_flag = false;
                self.clear_mog_house_facts();
                self.party_invite = None;
                self.delivery_box = DeliveryBoxState::default();
                self.stage = Stage::Disconnected;
                self.diagnostics.stage = Some(Stage::Disconnected);

                self.logout_countdown = None;
                self.voyage = None;
                self.widescan = WidescanList::default();
                changed || cleared
            }

            // Every error event is Kuluu's own wording, so none reaches the
            // baseline log.
            AgentEvent::Error { message } => {
                tracing::warn!(%message, "client error");
                self.push_chat(ChatLine::plain(
                    ChatChannel::Debug,
                    "<error>",
                    message.clone(),
                ));
                true
            }
            AgentEvent::Reconnected { downtime_ms } => {
                self.self_vitals_ready = false;
                let at_unix_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                self.last_reconnect = Some(ReconnectInfo {
                    downtime_ms: *downtime_ms,
                    at_unix_ms,
                });
                true
            }
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }

    /// Client-side facts: chat, logout countdown, diagnostics, weather and the
    /// events that change no state here.
    pub(super) fn apply_client_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::SelfChatSource { .. }
            | AgentEvent::SelfBlueMagicSource { .. }
            | AgentEvent::BlueMagicContextStarted { .. }
            | AgentEvent::BlueMagicContextEnded { .. }
            | AgentEvent::ZoneLineEntered { .. }
            | AgentEvent::ZoneLineRefused
            | AgentEvent::SubAreaDropped
            | AgentEvent::MapGroupMember { .. }
            | AgentEvent::MogHouseExitRequested
            | AgentEvent::GmTellPrompt { .. }
            | AgentEvent::EquipSetChecked { .. }
            | AgentEvent::RequestRefused { .. } => false,
            AgentEvent::VoyageSynced { voyage } => {
                self.voyage = Some(*voyage);
                true
            }
            AgentEvent::RoomLogin => !std::mem::replace(&mut self.room_login, true),
            AgentEvent::ArrivalEntitiesAwaited { remaining } => {
                std::mem::replace(&mut self.arrival_entities_awaited, *remaining) != *remaining
            }
            AgentEvent::MoogleMenuHeld { held } => {
                std::mem::replace(&mut self.moogle_menu_held, *held) != *held
            }
            AgentEvent::MogHouseMusic => !std::mem::replace(&mut self.mog_house_music, true),
            AgentEvent::ZoneAreaSynced { area_zone } => {
                let changed = self.area_zone != Some(*area_zone);
                self.area_zone = Some(*area_zone);
                changed
            }
            AgentEvent::SubAreaSynced { sub_area } => {
                let changed = self.sub_area != *sub_area;
                self.sub_area = *sub_area;
                changed
            }
            AgentEvent::ChatLine { line } => {
                if self.blacklisted_speaker(line) {
                    return false;
                }
                self.push_chat(line.clone());
                true
            }
            AgentEvent::LogoutCountdown {
                seconds_remaining,
                shutdown,
            } => {
                let next = LogoutCountdown {
                    seconds_remaining: *seconds_remaining,
                    shutdown: *shutdown,
                };
                let changed = self.logout_countdown != Some(next);
                self.logout_countdown = Some(next);
                changed
            }
            AgentEvent::LogoutCountdownCancelled => {
                let changed = self.logout_countdown.is_some();
                self.logout_countdown = None;
                changed
            }
            AgentEvent::Diagnostics { diagnostics } => {
                let changed = self.diagnostics != *diagnostics;
                self.diagnostics = diagnostics.clone();
                changed
            }
            AgentEvent::NetStats { stats } => {
                let changed = self.net_stats != *stats;
                self.net_stats = *stats;
                changed
            }
            AgentEvent::SetFps { max } => {
                let changed = self.target_fps != *max;
                self.target_fps = *max;
                changed
            }
            AgentEvent::ReactorGoalChanged { goal } => {
                let changed = self.current_goal.as_ref() != Some(goal);
                self.current_goal = Some(goal.clone());
                changed
            }
            AgentEvent::StyleLockSet { .. }
            | AgentEvent::LowHp { .. }
            | AgentEvent::PartyMemberLowHp { .. }
            | AgentEvent::EngagedBy { .. }
            | AgentEvent::TellReceived { .. }
            | AgentEvent::PartyCallCue { .. }
            | AgentEvent::SceneSummary { .. }
            | AgentEvent::EntityList { .. }
            | AgentEvent::ActionStarted { .. }
            | AgentEvent::EntityEmoted { .. }
            | AgentEvent::EntityJumped { .. }
            | AgentEvent::ActorNameRewritten { .. }
            | AgentEvent::HumanInControl { .. }
            | AgentEvent::HumanReleased
            | AgentEvent::MusicChanged { .. }
            | AgentEvent::MusicVolumeChanged { .. }
            | AgentEvent::EventSoundVolume { .. }
            | AgentEvent::EventMusicRestart
            | AgentEvent::ItemNamesLookedUp { .. }
            | AgentEvent::LevelUp { .. }
            | AgentEvent::MessageSound { .. }
            | AgentEvent::SkillLevelUp { .. }
            | AgentEvent::EngageRefused { .. }
            | AgentEvent::Knockbacks { .. }
            | AgentEvent::FollowUpSwings { .. }
            | AgentEvent::ActionTargets { .. }
            | AgentEvent::ResultReactions { .. }
            | AgentEvent::AdditionalEffect(_)
            | AgentEvent::CombatPopups { .. }
            | AgentEvent::VanaTimeSynced { .. }
            | AgentEvent::GmAnswerReceived { .. } => false,
            AgentEvent::ChatFilterWordsReceived { words } => {
                self.chat_filter_words.replace(*words) != Some(*words)
            }
            AgentEvent::PartyLanguagesReceived { mask } => {
                self.party_languages.replace(*mask) != Some(*mask)
            }
            AgentEvent::ConfigWordReceived { word } => {
                self.config_word.replace(*word) != Some(*word)
            }
            AgentEvent::SearchCommentUpdated { lines } => {
                if self.own_search_comment != *lines {
                    self.own_search_comment = lines.clone();
                    true
                } else {
                    false
                }
            }
            AgentEvent::DeathTimerUpdated {
                seconds_until_homepoint,
            } => {
                let changed = self.death_homepoint_secs != *seconds_until_homepoint
                    || (seconds_until_homepoint.is_none() && self.death_menu_offer.is_some());
                self.death_homepoint_secs = *seconds_until_homepoint;
                if seconds_until_homepoint.is_none() {
                    self.death_menu_offer = None;
                }
                changed
            }
            AgentEvent::BlacklistListed { list } => {
                if list.reset {
                    self.blacklist.clear();
                }
                self.blacklist.extend(list.entries.iter().cloned());
                self.blacklist
                    .truncate(ffxi_proto::blacklist::LIST_CAPACITY);
                true
            }
            AgentEvent::ConciergeListed { packet } => {
                packet.apply_to(&mut self.concierge_listing);
                true
            }
            AgentEvent::BlacklistRequested { op } => {
                self.blacklist_pending = Some(*op);
                false
            }
            AgentEvent::BlacklistAnswered { result } => {
                use ffxi_proto::blacklist::{BlacklistOp, BlacklistOutcome};
                use kuluu_snapshot::BlacklistReply;
                let pending = self.blacklist_pending.take();
                let reply = match result.outcome {
                    BlacklistOutcome::Added => {
                        self.blacklist.retain(|e| e.name != result.name);
                        self.blacklist.push(ffxi_proto::blacklist::BlacklistEntry {
                            id: result.account_id,
                            name: result.name.clone(),
                        });
                        self.blacklist
                            .truncate(ffxi_proto::blacklist::LIST_CAPACITY);
                        BlacklistReply::Added
                    }
                    BlacklistOutcome::Deleted => {
                        self.blacklist.retain(|e| e.name != result.name);
                        BlacklistReply::Removed
                    }
                    BlacklistOutcome::Failed if pending == Some(BlacklistOp::Delete) => {
                        BlacklistReply::FailedRemove
                    }
                    BlacklistOutcome::Failed => BlacklistReply::FailedAdd,
                };
                let seq = self.blacklist_reply.map_or(1, |(seq, _)| seq + 1);
                self.blacklist_reply = Some((seq, reply));
                true
            }
            AgentEvent::PlayTimeSynced { seconds } => {
                self.play_time = Some((*seconds, kuluu_snapshot::recast_now_unix()));
                true
            }
            AgentEvent::DeathMenuUpdated { offer } => {
                let changed = self.death_menu_offer != *offer;
                self.death_menu_offer = *offer;
                changed
            }
            AgentEvent::ObjectiveUtilityReceived {
                packet,
                countdown_ends_unix_ms,
            } => {
                let before = self.objective.clone();
                apply_objective_utility(&mut self.objective, packet, *countdown_ends_unix_ms);
                self.objective != before
            }
            AgentEvent::WeatherUpdated {
                weather_number,
                transition_minutes,
            } => {
                // The first weather of a zone applies at once, event or not.
                if self.event_active && self.current_weather.is_some() {
                    self.pending_weather = Some((*weather_number, *transition_minutes));
                    return false;
                }
                self.current_weather = Some(*weather_number);
                self.current_weather_transition_minutes = *transition_minutes;
                // A repeat is a change too: in a zone that lacks the weather's directory the
                // reference starts it again
                // (docs/charts/world-render-weather-change.md#drawn-weather-from-s2c-0x057-and-0x00a).
                self.weather_requests = self.weather_requests.wrapping_add(1);
                true
            }
            // A one-shot cue for the renderer; the session mirror keeps no state for it.
            AgentEvent::ZoneRoutineStart { .. }
            | AgentEvent::ActorRoutineStart { .. }
            | AgentEvent::ActorPop { .. }
            | AgentEvent::ChocoboDigStart { .. }
            | AgentEvent::MagicRoutineStart { .. }
            | AgentEvent::SynthesisEffectStart { .. }
            | AgentEvent::JobChangeEffectStart { .. }
            | AgentEvent::MoogleJobMenuOpened => false,
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }

    /// Whether a self CharSync has described the Mog House in this zone.
    fn knows_mog_house(&self) -> bool {
        self.mh_2f_unlocked.is_some() || self.mh_guest.is_some() || self.mh_open.is_some()
    }

    fn clear_mog_house_facts(&mut self) {
        self.mh_2f_unlocked = None;
        self.mh_guest = None;
        self.mh_open = None;
    }

    /// The target of a Talk that nothing has answered yet left view.
    fn release_lost_talk_target(&mut self, id: u32) -> bool {
        let lost = self.control_lock.pending_talk == Some(id);
        if lost {
            self.control_lock = Default::default();
        }
        lost
    }

    /// Entity spawn, removal, pet and name facts.
    pub(super) fn apply_entity_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::EntityUpserted {
                entity,
                pos_present,
            } => {
                let latched_self_look = (self.char_id == Some(entity.id))
                    .then_some(self.self_look)
                    .flatten();
                // The reference rebuilds a prop's model only when the server names another one, so
                // a repeat keeps the furnishing of an event.
                let kept_prop = self
                    .overwritten_server_looks
                    .get(&entity.id)
                    .is_some_and(|look| {
                        matches!(look, ffxi_proto::decode::LookData::Transport { .. })
                            && entity.look == Some(*look)
                    });
                if entity.look.is_some() && !kept_prop {
                    self.overwritten_server_looks.remove(&entity.id);
                }
                let server_look = entity.look.filter(|_| !kept_prop);
                if let Some(idx) = self.entity_index.get(&entity.id).copied() {
                    let existing = &mut self.entities[idx];
                    let preserved_name = entity.name.clone().or_else(|| existing.name.clone());
                    let merged_kind = merge_kind(existing.kind, entity.kind);

                    let preserved_hp_pct = entity.hp_pct.or(existing.hp_pct);

                    let preserved_look = server_look.or(existing.look).or(latched_self_look);
                    let preserved_npc_state = entity.npc_state.or(existing.npc_state);
                    // Flags4.JobMasterFlag refreshes on every non-despawn 0x0D
                    // (char_update.cpp), unlike the General words — fold the
                    // freshest value into the preserved flags so a pos-only tick
                    // still carries it.
                    let base_char_flags = entity.char_flags.or(existing.char_flags);
                    let preserved_char_flags = match (base_char_flags, entity.job_master_display) {
                        (Some(mut flags), Some(job_master)) => {
                            flags.job_master_display = job_master;
                            Some(flags)
                        }
                        // No General update has arrived yet — a spawn carries
                        // one, so this is defensive (char_update.cpp).
                        // Materialize the flags with just the star.
                        (None, Some(true)) => Some(ffxi_proto::decode::CharFlags {
                            job_master_display: true,
                            ..Default::default()
                        }),
                        _ => base_char_flags,
                    };
                    // A General update rebuilds the flag words, which carry neither team
                    // value.
                    let preserved_char_flags = with_team_state(
                        preserved_char_flags,
                        existing.char_flags,
                        entity.ballista_info,
                    );
                    let preserved_mount_id = entity.mount_id.or(existing.mount_id);
                    // General-block-gated at the source, so merge
                    // like mount_id — never off pos_present.
                    let preserved_monstrosity = entity.monstrosity.or(existing.monstrosity);
                    // Every non-despawn 0x0D carries it, so a zero clears it.
                    let preserved_costume = entity.costume.or(existing.costume);
                    // UPDATE_HP-gated at the source (entity_update.cpp CEntityUpdatePacket::updateWith), so
                    // merge like char_flags — never off pos_present.
                    let preserved_name_vis = entity.name_vis.or(existing.name_vis);

                    let (
                        preserved_pos,
                        preserved_heading,
                        preserved_speed,
                        preserved_speed_base,
                        preserved_face_target,
                    ) = if *pos_present {
                        (
                            entity.pos,
                            entity.heading,
                            entity.speed,
                            entity.speed_base,
                            entity.face_target,
                        )
                    } else {
                        (
                            existing.pos,
                            existing.heading,
                            existing.speed,
                            existing.speed_base,
                            existing.face_target,
                        )
                    };
                    let position_update = if *pos_present {
                        entity
                            .position_update
                            .map(|stamp| kuluu_snapshot::PositionUpdate {
                                previous_counter: existing
                                    .position_update
                                    .map(|previous| previous.counter),
                                revision: existing
                                    .position_update
                                    .map_or(1, |previous| previous.revision.wrapping_add(1)),
                                ..stamp
                            })
                    } else {
                        existing.position_update
                    };
                    let merged = Entity {
                        name: preserved_name,
                        kind: merged_kind,
                        hp_pct: preserved_hp_pct,
                        look: preserved_look,
                        npc_state: preserved_npc_state,
                        char_flags: preserved_char_flags,
                        mount_id: preserved_mount_id,
                        monstrosity: preserved_monstrosity,
                        costume: preserved_costume,
                        pos: preserved_pos,
                        heading: preserved_heading,
                        speed: preserved_speed,
                        speed_base: preserved_speed_base,
                        face_target: preserved_face_target,
                        position_update,
                        name_vis: preserved_name_vis,
                        ..entity.clone()
                    };
                    if *existing == merged {
                        false
                    } else {
                        *existing = merged;
                        self.pending_entity_upserts.insert(entity.id);
                        true
                    }
                } else {
                    let mut inserted = entity.clone();
                    inserted.char_flags =
                        with_team_state(inserted.char_flags, None, inserted.ballista_info);
                    inserted.look = inserted.look.or(latched_self_look);
                    inserted.position_update = if *pos_present {
                        inserted
                            .position_update
                            .map(|stamp| kuluu_snapshot::PositionUpdate {
                                previous_counter: None,
                                revision: 1,
                                ..stamp
                            })
                    } else {
                        None
                    };
                    self.entity_index.insert(entity.id, self.entities.len());
                    self.entities.push(inserted);
                    self.pending_entity_upserts.insert(entity.id);
                    self.pending_entity_removals.remove(&entity.id);
                    true
                }
            }
            AgentEvent::EntityRemoved { id } => {
                let talk_target_lost = self.release_lost_talk_target(*id);
                let readiness_changed = self.char_id == Some(*id)
                    && (self.self_vitals_ready
                        || self.received_self_server_status.is_some()
                        || self.received_self_login_form.is_some()
                        || self.received_clistatus_main_job.is_some()
                        || self.received_self_status_effects.is_some()
                        || self.received_clistatus_jobs.is_some()
                        || self.ability_recasts_received
                        || self.received_miscdata_job_operands.is_some()
                        || self.spell_recasts.is_some());
                if self.char_id == Some(*id) {
                    self.self_vitals_ready = false;
                    self.received_self_server_status = None;
                    self.clear_magic_mode_receipts();
                    self.clear_self_effect_receipt();
                    self.clear_spell_recasts();
                }
                let tracking_ended = self.end_widescan_tracking_on_nearby_despawn(*id);
                // The snapshot lists auras of visible characters only, so a removal needs no
                // other change mark.
                self.geo_indi.remove(id);
                self.chocobo_mounts.remove(id);
                self.model_radii.remove(id);
                self.overwritten_server_looks.remove(id);
                if let Some(act_index) = self
                    .entities
                    .iter()
                    .find(|e| e.id == *id)
                    .map(|e| e.act_index)
                {
                    self.forget_pet_ownership_of(act_index);
                }
                let before = self.entities.len();
                self.entities.retain(|e| e.id != *id);
                if self.entities.len() != before {
                    self.entity_index = self
                        .entities
                        .iter()
                        .enumerate()
                        .map(|(i, e)| (e.id, i))
                        .collect();
                    self.pending_entity_upserts.remove(id);
                    self.pending_entity_removals.insert(*id);
                }
                // The viewed bazaar belongs to the seller entity: its despawn
                // (zone-out or distance) ends the wares session with no line.
                let seller_gone = self
                    .bazaar
                    .as_ref()
                    .is_some_and(|view| view.seller_id == *id);
                if seller_gone {
                    self.bazaar = None;
                }
                // An offer ends when its requester leaves view; the next
                // Trade then sends a fresh request.
                let requester_gone = self
                    .player_trade
                    .request_from
                    .is_some_and(|party| party.id == *id);
                if requester_gone {
                    self.player_trade.request_from = None;
                }
                self.entities.len() != before
                    || readiness_changed
                    || tracking_ended
                    || seller_gone
                    || requester_gone
                    || talk_target_lost
            }
            AgentEvent::GeoIndiUpdated {
                id,
                element,
                size,
                active,
            } => {
                if *active {
                    let aura = kuluu_snapshot::GeoIndiAura {
                        id: *id,
                        element: *element,
                        size: *size,
                    };
                    self.geo_indi.insert(*id, aura) != Some(aura)
                } else {
                    self.geo_indi.remove(id).is_some()
                }
            }
            AgentEvent::ActorModelRadiusReceived { id, tenths } => {
                self.model_radii.insert(*id, *tenths) != Some(*tenths)
            }
            AgentEvent::ActorChocoboMountUpdated { id, mount } => match mount {
                Some(mount) => self.chocobo_mounts.insert(*id, *mount) != Some(*mount),
                None => self.chocobo_mounts.remove(id).is_some(),
            },
            AgentEvent::NameExtractionMiss { miss } => {
                self.name_misses.push_back(miss.clone());
                while self.name_misses.len() > NAME_MISSES_CAP {
                    self.name_misses.pop_front();
                }
                true
            }
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }

    /// Entity patches, the self position, forced moves, the target and visibility.
    pub(super) fn apply_position_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::PositionChanged { pos } => {
                let mut changed = false;
                if let Some(char_id) = self.char_id {
                    if let Some(idx) = self.entity_index.get(&char_id).copied() {
                        let ent = &mut self.entities[idx];
                        changed = ent.pos != pos.pos
                            || ent.heading != pos.heading
                            || ent.speed != pos.speed
                            || ent.speed_base != pos.speed_base;
                        if changed {
                            ent.pos = pos.pos;
                            ent.heading = pos.heading;
                            ent.speed = pos.speed;
                            ent.speed_base = pos.speed_base;
                            self.pending_entity_upserts.insert(char_id);
                        }
                    }
                }
                changed
            }
            AgentEvent::SelfDrawnPositionChanged { pos } => {
                let changed = self.self_drawn_pos != *pos;
                if changed {
                    self.self_drawn_pos = *pos;
                    if let Some(char_id) = self.char_id {
                        // The delta carries the self poses with the self record.
                        if self.entity_index.contains_key(&char_id) {
                            self.pending_entity_upserts.insert(char_id);
                        }
                    }
                }
                changed
            }
            AgentEvent::ActorLevelSyncUpdated { id, level_sync } => {
                let Some(&index) = self.entity_index.get(id) else {
                    return false;
                };
                let Some(entity) = self.entities.get_mut(index) else {
                    return false;
                };
                // Self carries no flags until something writes them (it gets no own 0x0D).
                if entity.char_flags.is_some_and(|f| f.level_sync) == *level_sync {
                    return false;
                }
                entity
                    .char_flags
                    .get_or_insert_with(Default::default)
                    .level_sync = *level_sync;
                true
            }
            AgentEvent::EntityPatched {
                id,
                act_index,
                name,
                kind,
                hp_pct,
                allegiance,
                ballista_info,
                team_word,
                new_character,
                mentor,
                anonymous,
                away,
                gm_level,
                gm_icon,
                invis,
                job_master_display,
                bazaar,
                linkshell,
            } => {
                let idx = match (id, act_index) {
                    (Some(wire_id), _) => self.entity_index.get(wire_id).copied(),
                    (None, Some(act)) => self.entities.iter().position(|e| e.act_index == *act),
                    _ => None,
                };
                let existing = idx.and_then(|i| self.entities.get_mut(i));
                let mut changed = false;
                if let Some(existing) = existing {
                    if let Some(n) = name {
                        if existing.name.as_deref() != Some(n.as_str()) {
                            existing.name = Some(n.clone());
                            changed = true;
                        }
                    }
                    if let Some(k) = kind {
                        let merged = merge_kind(existing.kind, *k);
                        if existing.kind != merged {
                            existing.kind = merged;
                            changed = true;
                        }
                    }
                    if let Some(hp) = hp_pct {
                        if existing.hp_pct != Some(*hp) {
                            existing.hp_pct = Some(*hp);
                            changed = true;
                        }
                    }
                    if let Some(a) = allegiance {
                        // Self's entity may still carry no flags at all (it does not
                        // receive its own 0x0D, research/XiPackets/world/server/0x000D),
                        // so materialize rather than skip.
                        if existing.char_flags.as_ref().map(|f| f.allegiance) != Some(*a) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.allegiance = *a;
                            changed = true;
                        }
                    }
                    if let Some(v) = ballista_info {
                        if existing.char_flags.as_ref().map(|f| f.ballista_info) != Some(*v) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.ballista_info = *v;
                            changed = true;
                        }
                    }
                    if let Some(v) = team_word {
                        if existing.char_flags.map_or(0, |f| f.team_word) != *v {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.team_word = *v;
                            changed = true;
                        }
                    }
                    if let Some(n) = new_character {
                        if existing.char_flags.as_ref().map(|f| f.new_character) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.new_character = *n;
                            changed = true;
                        }
                    }
                    if let Some(n) = mentor {
                        if existing.char_flags.as_ref().map(|f| f.mentor) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.mentor = *n;
                            changed = true;
                        }
                    }
                    if let Some(n) = anonymous {
                        if existing.char_flags.as_ref().map(|f| f.anonymous) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.anonymous = *n;
                            changed = true;
                        }
                    }
                    if let Some(n) = away {
                        if existing.char_flags.as_ref().map(|f| f.away) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.away = *n;
                            changed = true;
                        }
                    }
                    if let Some(n) = gm_level {
                        if existing.char_flags.as_ref().map(|f| f.gm_level) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.gm_level = *n;
                            changed = true;
                        }
                    }
                    if let Some(n) = gm_icon {
                        if existing.char_flags.as_ref().map(|f| f.gm_icon) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.gm_icon = *n;
                            changed = true;
                        }
                    }
                    if let Some(n) = invis {
                        if existing.char_flags.as_ref().map(|f| f.invis) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.invis = *n;
                            changed = true;
                        }
                    }
                    if let Some(n) = bazaar {
                        if existing.char_flags.as_ref().map(|f| f.bazaar) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.bazaar = *n;
                            changed = true;
                        }
                    }
                    if let Some(n) = job_master_display {
                        if existing.char_flags.as_ref().map(|f| f.job_master_display) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.job_master_display = *n;
                            changed = true;
                        }
                    }
                    if let Some((worn, color)) = linkshell {
                        let held = existing
                            .char_flags
                            .map_or((false, [0; 3]), |f| (f.linkshell, f.linkshell_color));
                        if held != (*worn, *color) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.linkshell = *worn;
                            flags.linkshell_color = *color;
                            changed = true;
                        }
                    }
                    if changed {
                        self.pending_entity_upserts.insert(existing.id);
                    }
                }
                changed
            }

            AgentEvent::ForcedMove { mode, target, .. } => {
                // A position from the server replaces the one the event draws.
                let mut changed = self.self_drawn_pos.take().is_some();
                // The reset mode also releases the control lock, whether a Talk
                // or an event that ran 0x30 left it set
                // (docs/event-vm-kept-control-lock-implement-d433-w95-20261226.json).
                let released = *mode == ffxi_proto::decode::PosMode::Reset as u8
                    && std::mem::take(&mut self.control_lock) != Default::default();
                if let Some(char_id) = self.char_id {
                    if let Some(idx) = self.entity_index.get(&char_id).copied() {
                        let ent = &mut self.entities[idx];
                        changed |= ent.pos != target.pos || ent.heading != target.heading;
                        if changed {
                            ent.pos = target.pos;
                            ent.heading = target.heading;
                            self.pending_entity_upserts.insert(char_id);
                        }
                    }
                }
                changed || released
            }
            // 0x058 (GP_SERV_COMMAND_ASSIST) is pushed by
            // vendor/server/src/map/ai/controllers/player_controller.cpp
            // CPlayerController::Engage only after its IsValidTarget,
            // distance and MsgBasic::WaitLonger checks pass and
            // CController::Engage returns true. It is therefore the server's
            // accept, and the synchronous one: 0x037 CHAR_STATUS carries the
            // same byte from entities/char_entity.cpp CCharEntity::PostTick
            // behind m_nextUpdateTimer. A refused engage sends neither. The
            // write is gated on our own pending or standing engage goal
            // because battleutils::assistTarget pushes the same packet for
            // /assist. The own weapon draw alone still waits for the 0x037.
            AgentEvent::TargetChanged { target_id } => {
                let engaged = matches!(
                    self.current_goal,
                    Some(
                        ReactorGoalSnapshot::Engaging { .. } | ReactorGoalSnapshot::Engaged { .. }
                    )
                );
                if target_id.is_some() {
                    self.battle_target = *target_id;
                }
                let status = match target_id {
                    Some(_) if engaged => ffxi_proto::decode::animation::ATTACK,
                    Some(_) => return false,
                    None if self.battle_target_stands() => return false,
                    None => ffxi_proto::decode::animation::NONE,
                };
                let changed = self.self_server_status != status;
                self.self_server_status = status;
                changed
            }
            AgentEvent::VisibilityListReplaced { ids } => {
                let previous = self.visibility_list.replace(ids.clone());
                let previous = previous.unwrap_or_default();
                // An entity whose listing flips must reach the next delta.
                for id in ids.iter().chain(&previous) {
                    if ids.contains(id) != previous.contains(id)
                        && self.entity_index.contains_key(id)
                    {
                        self.pending_entity_upserts.insert(*id);
                    }
                }
                previous != *ids
            }
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }

    /// Whether the last named battle target is still a living enemy. A kill
    /// with a second attacker brings two 0x058 together: the next enemy, then
    /// zero for the dead one. The reference fights on through that zero and
    /// leaves combat only on the 0x037 status byte
    /// (docs/pad-combat-reference-20261228.json, `retarget_after_kill`).
    pub(crate) fn battle_target_stands(&self) -> bool {
        self.battle_target.is_some_and(|id| {
            self.entities
                .iter()
                .any(|e| e.id == id && e.kind == EntityKind::Mob && e.hp_pct != Some(0))
        })
    }

    /// Drops what lasts until the login ends. A zone change keeps it.
    fn clear_login_scoped_state(&mut self) -> bool {
        self.party_request_times.clear();
        let cleared = !std::mem::take(&mut self.party_requests).is_empty()
            | self.party_quartermaster.take().is_some()
            | self.chat_filter_words.take().is_some()
            | self.config_word.take().is_some()
            | self.own_bazaar_message.take().is_some()
            | self.own_search_comment.iter().any(|line| !line.is_empty());
        self.own_search_comment = Default::default();
        cleared
    }

    /// The View Request list: one entry per sender, newest last, and no more
    /// than one query can name. A Blacklist name leaves no entry and no line, and
    /// a sender who asks again within [`REQUEST_LINE_QUIET_MS`] leaves no line
    /// (docs/charts/chat-client-side-lines.md#requests-to-join).
    pub(super) fn apply_party_requests(&mut self, event: &AgentEvent, now_ms: u64) -> bool {
        match event {
            AgentEvent::PartyRequestReceived { id, index, name } => {
                if self.blacklist_names(name) {
                    return false;
                }
                let last = self
                    .party_requests
                    .iter()
                    .any(|row| row.id == *id)
                    .then(|| {
                        self.party_request_times
                            .iter()
                            .find(|(listed, _)| listed == id)
                            .map(|(_, at)| *at)
                    })
                    .flatten();
                self.party_requests.retain(|row| row.id != *id);
                if self.party_requests.len() >= ffxi_proto::search::REQUEST_LIST_MAX {
                    self.party_requests.remove(0);
                }
                self.party_requests.push(kuluu_snapshot::PartyRequestRow {
                    id: *id,
                    index: *index,
                    name: name.clone(),
                });
                self.party_request_times.retain(|(listed, _)| {
                    listed != id && self.party_requests.iter().any(|row| row.id == *listed)
                });
                self.party_request_times.push((*id, now_ms));
                if last.is_none_or(|at| now_ms.saturating_sub(at) >= REQUEST_LINE_QUIET_MS) {
                    self.push_party_line(format!(
                        "You have received a request to join your party from {name}."
                    ));
                }
                true
            }
            AgentEvent::PartyRequestStopped { name } => {
                let before = self.party_requests.len();
                self.party_requests.retain(|row| row.name != *name);
                if self.party_requests.len() == before {
                    return false;
                }
                self.push_party_line(format!("{name} has stopped requesting to join your party."));
                true
            }
            AgentEvent::PartyRequestsRemoved { id } => {
                let before = self.party_requests.len();
                match id {
                    Some(id) => self.party_requests.retain(|row| row.id != *id),
                    None => self.party_requests.clear(),
                }
                self.party_requests.len() != before
            }
            _ => false,
        }
    }

    /// A line in the mode of party invitations (docs/party-request-packets-20261220.json).
    fn push_party_line(&mut self, text: String) {
        self.push_chat(ChatLine {
            channel: ChatChannel::GameMessage {
                log_mode: Some(PARTY_REQUEST_LOG_MODE),
            },
            sender: "<server>".into(),
            text,
            ..ChatLine::default()
        });
    }

    /// Merge a GROUP_LIST or GROUP_ATTR row into the member with its id, or
    /// append it.
    fn upsert_party_member(&mut self, member: &PartyMember) -> bool {
        let readiness_changed = !self.self_vitals_ready
            && member.id != 0
            && self.char_id == Some(member.id)
            && matches!(
                self.stage,
                Stage::MapBootstrap | Stage::Zoning | Stage::InZone
            );
        self.self_vitals_ready |= readiness_changed;
        if let Some(existing) = self.party.iter_mut().find(|m| m.id == member.id) {
            let preserved_name = if member.name.is_some() {
                member.name.clone()
            } else {
                existing.name.clone()
            };
            let preserved_leader = if member.name.is_none() {
                existing.is_party_leader
            } else {
                member.is_party_leader
            };
            let preserved_alliance = if member.name.is_none() {
                existing.is_alliance_leader
            } else {
                member.is_alliance_leader
            };
            let preserved_level_sync = if member.name.is_none() {
                existing.is_level_sync
            } else {
                member.is_level_sync
            };
            let preserved_party_no = if member.name.is_none() {
                existing.party_no
            } else {
                member.party_no
            };
            // LSB pushes GROUP_ATTR to every alliance member on each HP
            // change, whatever zone they are in, and never fills its
            // ZoneNo (LSB 73e01519 CCharEntity::PostTick;
            // vendor/server/src/map/packets/s2c/0x0df_group_attr.cpp).
            // Its zero carries no zone, so only GROUP_LIST and
            // GROUP_TBL move a member between zones.
            let preserved_zone_no = if member.name.is_none() && member.zone_no == 0 {
                existing.zone_no
            } else {
                member.zone_no
            };
            let merged = PartyMember {
                name: preserved_name,
                is_party_leader: preserved_leader,
                is_alliance_leader: preserved_alliance,
                party_no: preserved_party_no,
                is_level_sync: preserved_level_sync,
                zone_no: preserved_zone_no,
                ..member.clone()
            };
            if *existing == merged {
                readiness_changed
            } else {
                *existing = merged;
                true
            }
        } else {
            self.party.push(member.clone());
            true
        }
    }

    /// Whether the player is in a party, as the party window titles it. A
    /// GROUP_LIST for a lone player also carries party number 0, so the number
    /// alone does not decide: there must be another member or the leader flag.
    fn own_in_party(&self) -> bool {
        self.party.iter().any(|member| {
            Some(member.id) == self.char_id
                && member.party_no != ffxi_proto::decode::NO_PARTY
                && (member.is_party_leader || self.party.len() > 1)
        })
    }

    /// Applies a party event, then drops the treasure pool if the event ended
    /// the player's own membership. A member who stays keeps the pool; the
    /// server sends no slot clears to the one who leaves.
    pub(super) fn apply_party_event(&mut self, event: &AgentEvent) -> bool {
        let was_in_party = self.own_in_party();
        let mut changed = self.apply_party_roster_event(event);
        if was_in_party && !self.own_in_party() && !self.treasure_pool.is_empty() {
            self.treasure_pool.clear();
            changed = true;
        }
        changed
    }

    /// Party invitations, the party table and party member lists.
    ///
    /// `party` stays in the reference's list order: arrival order, where a member who
    /// leaves closes the gap and one who joins or comes back goes last. A member who only
    /// changes zone keeps the place (`f_100ea020` and `f_100e9bb0`, `FFXiMain.dll`, game
    /// 30261102_0). The readers put the player first.
    fn apply_party_roster_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::PartyInvitation { from, alliance } => {
                let changed = self.party_invite != *from || self.party_invite_alliance != *alliance;
                self.party_invite.clone_from(from);
                self.party_invite_alliance = *alliance;
                changed
            }
            AgentEvent::PartyTableReset { members } => {
                // An authoritative roster containing self answers the invitation.
                let invitation_answered = self.party_invite.is_some()
                    && members.iter().any(|member| {
                        Some(member.unique_no) == self.char_id
                            && member.party_no != ffxi_proto::decode::NO_PARTY
                    });
                if invitation_answered {
                    self.party_invite = None;
                }
                // GROUP_TBL arrived. Two shapes matter:
                //  - solo: LSB answers 0x076 with GROUP_TBL(nullptr) — Kind 0,
                //    no entries. Self is NOT in the table, and self's only
                //    source of stats is GROUP_ATTR (0x061 reply / UPDATE_HP),
                //    so wiping here would leave the frame on 0/0 until the
                //    next HP change. Self stats survive, but membership and
                //    leadership do not.
                //  - party: the table is the authoritative roster. Members it
                //    no longer lists are dropped; members it still lists keep
                //    their stats (the 0x0DD burst that follows refreshes them);
                //    new ids get a skeleton row.
                let self_id = self.char_id;
                let before = self.party.clone();
                self.party.retain(|m| {
                    Some(m.id) == self_id || members.iter().any(|e| e.unique_no == m.id)
                });
                if members.is_empty() {
                    if let Some(own) = self.party.iter_mut().find(|m| Some(m.id) == self_id) {
                        own.party_no = ffxi_proto::decode::NO_PARTY;
                        own.is_party_leader = false;
                        own.is_alliance_leader = false;
                    }
                }
                for entry in members {
                    if let Some(existing) = self.party.iter_mut().find(|m| m.id == entry.unique_no)
                    {
                        existing.act_index = entry.act_index;
                        existing.zone_no = entry.zone_no;
                        existing.is_party_leader = entry.is_party_leader;
                        existing.is_alliance_leader = entry.is_alliance_leader;
                        existing.party_no = entry.party_no;
                    } else {
                        self.party.push(PartyMember {
                            id: entry.unique_no,
                            act_index: entry.act_index,
                            name: None,
                            hp: 0,
                            mp: 0,
                            tp: 0,
                            hp_pct: 0,
                            mp_pct: 0,
                            zone_no: entry.zone_no,
                            main_job: 0,
                            main_job_lv: 0,
                            sub_job: 0,
                            sub_job_lv: 0,
                            is_party_leader: entry.is_party_leader,
                            is_alliance_leader: entry.is_alliance_leader,
                            party_no: entry.party_no,
                            is_level_sync: false,
                            in_mog_house: false,
                        });
                    }
                }
                let effects_before = self.party_status_effects.len();
                let party = &self.party;
                self.party_status_effects
                    .retain(|effects| party.iter().any(|m| m.id == effects.id));
                invitation_answered
                    || before != self.party
                    || effects_before != self.party_status_effects.len()
            }
            AgentEvent::PartyMemberUpdated { member } => {
                // A GROUP_ATTR has no name. Like the reference (`f_100e9e00`), it creates no
                // other member's record, or it would take a place ahead of the table's order.
                let other = self.char_id.is_some_and(|own| own != member.id);
                if member.name.is_none()
                    && other
                    && self.party.iter().all(|listed| listed.id != member.id)
                {
                    return false;
                }
                self.upsert_party_member(member)
            }
            AgentEvent::PartyListReceived { member } => {
                let listed = self.party.iter().any(|m| m.id == member.id);
                let own = self.char_id == Some(member.id);
                if member.name.is_none() || !(listed || own) {
                    return false;
                }
                if !listed {
                    self.party.insert(0, member.clone());
                }
                self.upsert_party_member(member) || !listed
            }
            AgentEvent::PartyMemberAdded { member } => {
                if member.name.is_none() {
                    return false;
                }
                let listed = self.party.iter().any(|m| m.id == member.id);
                if !listed && self.char_id == Some(member.id) {
                    self.party.insert(0, member.clone());
                    self.upsert_party_member(member);
                    return true;
                }
                self.upsert_party_member(member)
            }
            AgentEvent::PartyStatusEffectsUpdated { members } => {
                let changed = self.party_status_effects != *members;
                self.party_status_effects = members.clone();
                changed
            }
            AgentEvent::LinkshellMessage { message } => {
                if message.is_result() || message.is_refusal() {
                    let Some((log_mode, text)) = linkshell_result_line(message) else {
                        return false;
                    };
                    self.push_chat(ChatLine {
                        channel: ChatChannel::GameMessage {
                            log_mode: Some(log_mode),
                        },
                        text: text.into(),
                        ..ChatLine::default()
                    });
                    return true;
                }
                for text in linkshell_message_lines(message) {
                    self.push_chat(ChatLine {
                        channel: ChatChannel::GameMessage {
                            log_mode: Some(linkshell_message_log_mode(message.slot)),
                        },
                        text,
                        ..ChatLine::default()
                    });
                }
                true
            }
            AgentEvent::PartyMemberListRequested => {
                let changed = self.party_member_list != PartyMemberList::Idle;
                self.party_member_list = PartyMemberList::Idle;
                changed
            }
            AgentEvent::PartyGroupId { group_id } => {
                let next = if *group_id == 0 {
                    PartyMemberList::Rows {
                        group_id: 0,
                        members: Vec::new(),
                    }
                } else {
                    PartyMemberList::Pending {
                        group_id: *group_id,
                    }
                };
                let changed = self.party_member_list != next;
                self.party_member_list = next;
                changed
            }
            AgentEvent::PartyMemberListResults { group_id, members } => {
                self.party_member_list = PartyMemberList::Rows {
                    group_id: *group_id,
                    members: members.clone(),
                };
                true
            }
            AgentEvent::PartyMemberListUnavailable { group_id } => {
                self.party_member_list = PartyMemberList::Unavailable {
                    group_id: *group_id,
                };
                true
            }
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }

    /// Trades, linkshell rosters, player search and visited zones.
    pub(super) fn apply_social_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::TradeRequested { id, act_index } => {
                self.player_trade.request_from = Some(kuluu_snapshot::TradeParty {
                    id: *id,
                    act_index: *act_index,
                });
                true
            }
            AgentEvent::TradeResult {
                id,
                act_index,
                kind,
            } => {
                apply_trade_result(&mut self.player_trade, *id, *act_index, *kind);
                true
            }
            AgentEvent::TradeLeft => {
                let trade = &mut self.player_trade;
                *trade = kuluu_snapshot::PlayerTrade {
                    slot_seq: trade.slot_seq,
                    close_seq: trade.close_seq.wrapping_add(1),
                    ..Default::default()
                };
                true
            }
            AgentEvent::TradeSlot {
                mine,
                trade_index,
                item_no,
                count,
                inv_index,
            } => {
                let trade = &mut self.player_trade;
                let side = if *mine {
                    &mut trade.mine
                } else {
                    &mut trade.theirs
                };
                if let Some(slot) = side.get_mut(usize::from(*trade_index)) {
                    *slot = kuluu_snapshot::PlayerTradeSlot {
                        item_no: *item_no,
                        count: *count,
                        inv_index: *inv_index,
                    };
                }
                // LSB clears both sides' Make on any slot change
                // (player_trade.cpp PlayerTradeTransaction::setSlot).
                trade.their_lock = false;
                trade.slot_seq = trade.slot_seq.wrapping_add(1);
                true
            }
            AgentEvent::LinkshellRosterRequested { shell_id, request } => {
                self.linkshell_roster = LinkshellRoster::Pending {
                    shell_id: *shell_id,
                    request: *request,
                };
                true
            }
            AgentEvent::LinkshellRosterResults {
                shell_id,
                request,
                members,
            } => {
                if self.linkshell_roster.pending_request() != Some((*shell_id, *request)) {
                    return false;
                }
                self.linkshell_roster = LinkshellRoster::Rows {
                    shell_id: *shell_id,
                    request: *request,
                    members: members.clone(),
                };
                true
            }
            AgentEvent::LinkshellRosterUnavailable { shell_id, request } => {
                if self.linkshell_roster.pending_request() != Some((*shell_id, *request)) {
                    return false;
                }
                self.linkshell_roster = LinkshellRoster::Unavailable {
                    shell_id: *shell_id,
                    request: *request,
                };
                true
            }
            AgentEvent::ZonesVisitedReceived { bits } => {
                if self.zones_visited == *bits {
                    return false;
                }
                self.zones_visited = bits.clone();
                true
            }
            AgentEvent::PlayerSearchRequested { revision, scope } => {
                self.player_search = PlayerSearch::Pending {
                    revision: *revision,
                    scope: *scope,
                };
                true
            }
            AgentEvent::PlayerSearchResults {
                revision,
                scope,
                total,
                players,
            } => {
                if self.player_search.pending() != Some((*revision, *scope)) {
                    return false;
                }
                self.player_search = PlayerSearch::Rows {
                    revision: *revision,
                    scope: *scope,
                    total: *total,
                    players: players.clone(),
                };
                true
            }
            AgentEvent::PlayerSearchUnavailable { revision, scope } => {
                if self.player_search.pending() != Some((*revision, *scope)) {
                    return false;
                }
                self.player_search = PlayerSearch::Unavailable {
                    revision: *revision,
                    scope: *scope,
                };
                true
            }
            AgentEvent::PlayerCommentReceived { comment } => {
                self.player_comment = comment.clone();
                true
            }
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }

    pub(super) fn set_self_costume(&mut self, model: u16) -> bool {
        if self.self_costume == model {
            return false;
        }
        self.self_costume = model;
        if let Some(char_id) = self.char_id {
            if self.entity_index.contains_key(&char_id) {
                self.pending_entity_upserts.insert(char_id);
            }
        }
        true
    }
}

/// Applies one s2c 0x075 to the objective state by its flags
/// (docs/objective-utility-0x075-observations-20261201.json `behaviour_rules`).
/// Mode 0 closes the countdown and progress but leaves help, and the fence
/// follows every packet.
fn apply_objective_utility(
    view: &mut kuluu_snapshot::ObjectiveView,
    packet: &ffxi_proto::decode::ObjectiveUtility,
    countdown_ends_unix_ms: u64,
) {
    use ffxi_proto::decode::ObjectiveProgress;
    use kuluu_snapshot::{
        ObjectiveCountdown, ObjectiveFenceView, ObjectiveHelp, ObjectiveProgressView,
        ObjectiveRowView, ObjectiveScoreboardView,
    };
    let active = packet.mode != 0;
    view.countdown = (active && packet.countdown).then_some(ObjectiveCountdown {
        ends_unix_ms: countdown_ends_unix_ms,
        warn_secs: packet.duration_warn,
    });
    let percent = |progress: i32| progress.clamp(0, 100) as u8;
    let fill = |progress: u32, max: u32| match max {
        0 => 0,
        max => (u64::from(progress.min(max)) * 1000 / u64::from(max)) as u16,
    };
    view.progress = match &packet.progress {
        _ if !active || !packet.progress_present => ObjectiveProgressView::None,
        ObjectiveProgress::Rows(rows) => ObjectiveProgressView::Rows(
            rows.iter()
                .filter(|row| !row.name.is_empty())
                .map(|row| ObjectiveRowView {
                    name: row.name.clone(),
                    percent: percent(row.progress),
                    bar: true,
                })
                .collect(),
        ),
        ObjectiveProgress::RowsOptionalBar(rows) => ObjectiveProgressView::Rows(
            rows.iter()
                .filter(|row| !row.name.is_empty())
                .map(|row| ObjectiveRowView {
                    name: row.name.clone(),
                    percent: percent(row.progress),
                    bar: row.progress >= 0,
                })
                .collect(),
        ),
        ObjectiveProgress::Scoreboard(board) => {
            ObjectiveProgressView::Scoreboard(ObjectiveScoreboardView {
                marchland_score: board.marchland_score,
                stronghold_score: board.stronghold_score,
                marchland_fill: fill(board.marchland_progress, board.marchland_max),
                stronghold_fill: fill(board.stronghold_progress, board.stronghold_max),
                stronghold_override: board.stronghold_override != 0,
            })
        }
        ObjectiveProgress::None => ObjectiveProgressView::None,
    };
    if packet.help_present {
        view.help =
            (packet.help_title != 0 && packet.help_description != 0).then_some(ObjectiveHelp {
                title: packet.help_title,
                description: packet.help_description,
            });
    }
    if packet.gate_present {
        view.gate_id = Some(packet.gate_id);
    }
    let fence = packet.fence;
    view.fence = (fence.radius > 0.0).then_some(ObjectiveFenceView {
        x: fence.x,
        z: fence.z,
        radius: fence.radius,
        render_distance: fence.render_distance,
        blue: fence.blue,
    });
}

/// Chat-log mode of the slot 1 linkshell message lines (reference capture, pin 4cb22de).
const LINKSHELL_MESSAGE_LOG_MODE: u8 = 205;
/// Chat-log mode of the slot 2 linkshell message lines (reference capture, g1 trial).
const LINKSHELL_MESSAGE_LOG_MODE_2: u8 = 217;

/// The chat-log mode that carries a linkshell message from equipped slot `slot`.
fn linkshell_message_log_mode(slot: u8) -> u8 {
    if slot == 2 {
        LINKSHELL_MESSAGE_LOG_MODE_2
    } else {
        LINKSHELL_MESSAGE_LOG_MODE
    }
}

/// Chat-log mode of the errors table.
const ERROR_LOG_MODE: u8 = 123;

/// The chat-log mode and text of an answer without a message: who may write the
/// message, or the refusal (docs/charts/chat-client-side-lines.md#linkshell-message-answers).
fn linkshell_result_line(
    message: &ffxi_proto::decode::LinkshellMessage,
) -> Option<(u8, &'static str)> {
    use ffxi_proto::decode::LinkshellMessage;
    if message.status == LinkshellMessage::STATUS_DENIED
        && message.op_type != LinkshellMessage::OP_REQUEST
    {
        return Some((
            ERROR_LOG_MODE,
            "You are not authorized to perform that action.",
        ));
    }
    if message.status != 0 {
        return Some((ERROR_LOG_MODE, "An error occurred."));
    }
    let text = match message.write_level {
        0 => "Only the linkshell holder may edit the linkshell group's welcome message.",
        1 => "Only linkshell or pearlsack holders may edit the linkshell group's welcome message.",
        2 => "All members may edit the linkshell group's welcome message.",
        _ => return None,
    };
    Some((LINKSHELL_MESSAGE_LOG_MODE, text))
}

/// Chat-log mode of the lines about requests to join.
const PARTY_REQUEST_LOG_MODE: u8 = 135;
/// A sender who asks again sooner than this leaves no second line.
const REQUEST_LINE_QUIET_MS: u64 = 180_000;

/// The two linkshell message lines: the header with the equipped slot, shell
/// name and poster, then the message, two spaces in, with its post time.
fn linkshell_message_lines(message: &ffxi_proto::decode::LinkshellMessage) -> [String; 2] {
    let stamp = linkshell_post_stamp(message.posted_unix, &chrono::Local);
    [
        format!(
            "[{}]< {}: {} >",
            message.slot,
            message.shell.as_deref().unwrap_or_default(),
            message.poster
        ),
        format!("  {}{}", message.message, stamp),
    ]
}

/// " (date)" for a post time, on the clock that `zone` kept at that time: the original takes
/// daylight time from the post's own date. The recompiled reference applies today's offset to
/// every date, because its host layer reports no daylight-time dates.
fn linkshell_post_stamp(posted_unix: u32, zone: &impl chrono::TimeZone) -> String {
    chrono::DateTime::from_timestamp(i64::from(posted_unix), 0).map_or_else(String::new, |t| {
        let shown = t.with_timezone(zone).naive_local();
        format!(" ({})", crate::event_dialog::earth_time_string(&shown))
    })
}

/// Carries BallistaInfo and the team word over a rebuild of the flag words.
fn with_team_state(
    flags: Option<ffxi_proto::decode::CharFlags>,
    previous: Option<ffxi_proto::decode::CharFlags>,
    ballista_info: Option<u8>,
) -> Option<ffxi_proto::decode::CharFlags> {
    let mut flags = flags.or_else(|| ballista_info.map(|_| Default::default()))?;
    let previous = previous.unwrap_or_default();
    flags.ballista_info = ballista_info.unwrap_or(previous.ballista_info);
    flags.team_word = previous.team_word;
    flags.level_sync = previous.level_sync;
    Some(flags)
}

#[cfg(test)]
mod linkshell_stamp_tests {
    use super::linkshell_post_stamp;
    use chrono::{Datelike, FixedOffset, LocalResult, NaiveDate, NaiveDateTime, TimeZone};

    /// Eight hours behind UTC, and seven from April to October.
    #[derive(Clone)]
    struct SummerTime;

    fn offset_in(month: u32) -> FixedOffset {
        let hours = if (4..=10).contains(&month) { 7 } else { 8 };
        FixedOffset::west_opt(hours * 3600).unwrap()
    }

    impl TimeZone for SummerTime {
        type Offset = FixedOffset;

        fn from_offset(_: &FixedOffset) -> Self {
            Self
        }

        fn offset_from_local_date(&self, local: &NaiveDate) -> LocalResult<FixedOffset> {
            LocalResult::Single(offset_in(local.month()))
        }

        fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> LocalResult<FixedOffset> {
            LocalResult::Single(offset_in(local.month()))
        }

        fn offset_from_utc_date(&self, utc: &NaiveDate) -> FixedOffset {
            offset_in(utc.month())
        }

        fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
            offset_in(utc.month())
        }
    }

    #[test]
    fn each_date_takes_the_offset_of_its_own_day_and_may_has_no_period() {
        // 12:00 UTC on the 15th of January, May and July 2026.
        for (posted, want) in [
            (1_768_478_400, " (2026, Jan. 15 4:00:00)"),
            (1_778_846_400, " (2026, May 15 5:00:00)"),
            (1_784_116_800, " (2026, Jul. 15 5:00:00)"),
        ] {
            assert_eq!(linkshell_post_stamp(posted, &SummerTime), want);
        }
    }
}
