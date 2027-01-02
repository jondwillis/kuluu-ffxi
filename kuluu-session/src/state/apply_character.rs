//! Agent event reducers for the character, self status, inventory, bazaars, checks, events and field activities.

use super::*;

/// The reference holds a Wide Scan entry only for an ActIndex below this
/// (docs/charts/map-wide-scan-unnamed-entry.md).
const WIDESCAN_INDEX_SLOTS: u16 = 0x900;

/// The look of furnishing prop `entity` drawn as `model`, or `None` for an entity that is no prop.
/// A ship that rides a route keeps its hull here: no installed event changes one.
fn furnishing_look(entity: &Entity, model: u16) -> Option<ffxi_proto::decode::LookData> {
    let mut look = entity.look?;
    let ffxi_proto::decode::LookData::Transport { size, model_id, .. } = &mut look else {
        return None;
    };
    let animation = entity.npc_state?.animation;
    if *size != ffxi_vocab::transport::MODEL_SHIP
        || animation != ffxi_dat::vehicle::STATIC_MODEL_ANIMATION
    {
        return None;
    }
    *model_id = Some(u32::from(model));
    Some(look)
}

impl SessionState {
    fn apply_mission_log(&mut self, update: MissionLogUpdate) -> bool {
        let mut next = self.mission_log.clone();
        match update {
            MissionLogUpdate::Current(current) => next.current = Some(current),
            MissionLogUpdate::Nations(bits) => next.nations = Some(bits),
            MissionLogUpdate::AhtUrhganWings(bits) => next.aht_urhgan_wings = Some(bits),
            MissionLogUpdate::Campaign { high, bits } => {
                next.campaign[usize::from(high)] = Some(bits)
            }
        }
        let changed = next != self.mission_log;
        self.mission_log = next;
        changed
    }

    /// The timers and charge adjustments of one s2c 0x119 replace the last.
    fn apply_ability_recasts(
        &mut self,
        recasts: &[(u16, u32)],
        adjustments: &[(u16, i16)],
    ) -> bool {
        let changed =
            self.ability_recasts != recasts || self.ability_charge_adjustments != adjustments;
        self.ability_recasts = recasts.to_vec();
        self.ability_charge_adjustments = adjustments.to_vec();
        changed
    }

    fn apply_alter_ego(&mut self, points: &ffxi_proto::alter_ego::AlterEgoPoints) -> bool {
        let next = Some(kuluu_snapshot::AlterEgoValues {
            points: points.points,
            upgrades: points.upgrades,
            costs: points.costs,
        });
        let changed = self.progression.alter_ego != next;
        self.progression.alter_ego = next;
        changed
    }

    fn apply_celestite(&mut self, table: &ffxi_proto::trust_ascension::CelestiteTable) -> bool {
        let next = Some(kuluu_snapshot::CelestiteValues {
            owned: table.owned,
            kind: table.kind,
            equipped: table.equipped,
        });
        let changed = self.progression.celestite != next;
        self.progression.celestite = next;
        changed
    }

    fn apply_job_point_levels(
        &mut self,
        entries: &[ffxi_proto::progression::JobPointEntry],
    ) -> bool {
        let mut changed = false;
        for entry in entries {
            let next = kuluu_snapshot::JobPointLevel {
                id: entry.id,
                next_cost: entry.next_cost,
                level: entry.level,
            };
            changed |= self.progression.set_job_point_level(next);
        }
        changed
    }

    /// Character stats, skills, records, known lists and Mog House facts.
    pub(super) fn apply_character_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::CharStatsUpdated { stats } => {
                let changed = self.char_stats != Some(*stats);
                self.char_stats = Some(*stats);
                changed
            }
            AgentEvent::SkillsUpdated { skill_base } => {
                let changed = self.skill_base != *skill_base;
                self.skill_base.clone_from(skill_base);
                changed
            }
            AgentEvent::SynthesisResultReceived {
                result,
                grade,
                count,
                item_no,
                crystal,
                materials,
            } => {
                self.synthesis_receipt = self.synthesis_receipt.wrapping_add(1);
                self.synthesis_result = Some(kuluu_snapshot::SynthesisResult {
                    result: *result,
                    grade: *grade,
                    count: *count,
                    item_no: *item_no,
                    crystal: *crystal,
                    materials: *materials,
                    receipt: self.synthesis_receipt,
                });
                true
            }
            AgentEvent::ConquestUpdated { data } => self.apply_conquest(data),
            AgentEvent::CampaignInfluenceReceived { .. } => self.apply_campaign_part(event),
            AgentEvent::ColonizationReceived { data } => {
                self.colonization.replace(*data) != Some(*data)
            }
            AgentEvent::UnityEvaluationReceived { evaluation } => {
                let info = &mut self.unity_info;
                let next = (
                    Some(evaluation.unity_points),
                    Some(evaluation.partial_personal),
                    Some(evaluation.personal),
                );
                let changed = (info.unity_points, info.partial_personal, info.personal) != next;
                (info.unity_points, info.partial_personal, info.personal) = next;
                changed
            }
            AgentEvent::UnityRankingReceived { record } => {
                use ffxi_proto::unity_info as unity;
                let slot = match record.key {
                    unity::KEY_MEMBERS_PREVIOUS => &mut self.unity_info.members[0],
                    unity::KEY_MEMBERS_CURRENT => &mut self.unity_info.members[1],
                    unity::KEY_POINTS_PREVIOUS => &mut self.unity_info.points[0],
                    unity::KEY_POINTS_CURRENT => &mut self.unity_info.points[1],
                    _ => return false,
                };
                let changed = *slot != Some(record.words);
                *slot = Some(record.words);
                changed
            }
            AgentEvent::MazeUnlocksReceived(unlocks) => {
                let changed = self.maze_unlocks != Some(*unlocks);
                self.maze_unlocks = Some(*unlocks);
                changed
            }
            AgentEvent::MapMarkerMasksReceived { words } => {
                let next = Some(kuluu_snapshot::MapMarkerMasks { words: *words });
                let changed = self.map_marker_masks != next;
                self.map_marker_masks = next;
                changed
            }
            AgentEvent::MeritBalancesReceived { merit } => {
                let next = Some(kuluu_snapshot::MeritValues {
                    limit_points: merit.limit_points,
                    merit_points: merit.merit_points,
                    max_merit_points: merit.max_merit_points,
                    limit_mode: merit.limit_mode,
                    exp_capped: merit.exp_capped,
                    can_use_merit: merit.can_use_merit,
                    blue_magic_points: merit.blue_magic_points,
                });
                let changed = self.progression.merit != next;
                self.progression.merit = next;
                changed
            }
            AgentEvent::AlterEgoPointsReceived { points } => self.apply_alter_ego(points),
            AgentEvent::CelestiteTableReceived { table } => self.apply_celestite(table),
            AgentEvent::MeritLevelsReceived { entries } => {
                let mut changed = false;
                for entry in entries {
                    let next = kuluu_snapshot::MeritLevel {
                        id: entry.id,
                        next_cost: entry.next_cost,
                        level: entry.level,
                    };
                    changed |= self.progression.set_merit_level(next);
                }
                changed
            }
            AgentEvent::JobPointLevelsReceived { entries } => self.apply_job_point_levels(entries),
            AgentEvent::JobPointBalancesReceived { points } => {
                let next = Some(kuluu_snapshot::JobPointValues {
                    access: points.access,
                    jobs: points
                        .jobs
                        .iter()
                        .map(|job| kuluu_snapshot::JobPointBalance {
                            capacity_points: job.capacity_points,
                            job_points: job.job_points,
                            spent: job.spent,
                        })
                        .collect(),
                });
                let changed = self.progression.job_points != next;
                self.progression.job_points = next;
                changed
            }
            AgentEvent::RoeActiveLogReceived { log } => {
                self.roe_active_log = Some(log.clone());
                self.roe_active_log_arrivals = self.roe_active_log_arrivals.wrapping_add(1);
                self.refresh_roe_ready();
                true
            }
            AgentEvent::MissionLogReceived(update) => self.apply_mission_log(*update),
            AgentEvent::QuestLogReceived {
                completed,
                area,
                bits,
            } => {
                let areas = if *completed {
                    &mut self.quest_log.completed
                } else {
                    &mut self.quest_log.current
                };
                let Some(slot) = areas.get_mut(usize::from(*area)) else {
                    return false;
                };
                let changed = *slot != Some(*bits);
                *slot = Some(*bits);
                changed
            }
            AgentEvent::RoeCurrenciesReceived { currencies } => {
                let changed = self.roe.currencies != Some(*currencies);
                self.roe.currencies = Some(*currencies);
                self.refresh_roe_ready();
                changed
            }
            AgentEvent::RoeCompletedPageReceived { page, bits } => {
                self.apply_roe_completed_page(*page, bits)
            }
            AgentEvent::CurrenciesUpdated { page, body } => {
                let slot = if *page == 2 {
                    &mut self.currencies_2
                } else {
                    &mut self.currencies_1
                };
                let changed = slot != body;
                slot.clone_from(body);
                changed
            }
            AgentEvent::SelfLookUpdated { look } => {
                let mut changed = self.self_look != Some(*look);
                self.self_look = Some(*look);
                if let Some(char_id) = self.char_id {
                    if let Some(idx) = self.entity_index.get(&char_id).copied() {
                        let ent = &mut self.entities[idx];
                        changed |= ent.look != Some(*look);
                        if changed && ent.look != Some(*look) {
                            ent.look = Some(*look);
                            self.pending_entity_upserts.insert(char_id);
                        }
                    }
                }
                changed
            }
            AgentEvent::MountsKnownUpdated { ids } => {
                if !self.char_id.is_some_and(|id| id != 0)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = self.mounts_known.as_ref() != Some(ids);
                self.mounts_known = Some(ids.clone());
                changed
            }
            AgentEvent::SpellsKnownUpdated { ids } => {
                let changed = !self.spells_known_received || self.spells_known != *ids;
                self.spells_known = ids.clone();
                self.spells_known_received = true;
                changed
            }
            AgentEvent::CommandDataUpdated {
                weapon_skills,
                job_abilities,
                pet_abilities,
                traits,
            } => {
                let changed = self.command_data_received != traits.is_some()
                    || self.job_traits_known != *traits
                    || self.weaponskills_known != *weapon_skills
                    || self.job_abilities_known != *job_abilities
                    || self.pet_abilities_known != *pet_abilities;
                self.weaponskills_known = weapon_skills.clone();
                self.job_abilities_known = job_abilities.clone();
                self.pet_abilities_known = pet_abilities.clone();
                self.command_data_received = traits.is_some();
                self.job_traits_known = traits.clone();
                changed
            }
            AgentEvent::KeyItemsUpdated {
                table_index,
                ids,
                seen_ids,
            } => {
                let base = *table_index as usize * KEY_ITEMS_PER_TABLE;
                let table_range = base..base + KEY_ITEMS_PER_TABLE;
                let replace_table = |list: &mut Vec<u16>, incoming: &[u16]| {
                    let before = list.clone();
                    list.retain(|id| !table_range.contains(&(*id as usize)));
                    list.extend(incoming.iter().copied());
                    list.sort_unstable();
                    list.dedup();
                    *list != before
                };
                let owned_changed = replace_table(&mut self.key_items, ids);
                let seen_changed = replace_table(&mut self.key_items_seen, seen_ids);
                owned_changed || seen_changed
            }
            AgentEvent::StatusTimerSlotsReceived { slots } => {
                self.status_timer_slots.clone_from(slots);
                self.refresh_status_icons()
            }
            AgentEvent::StatusIconsUpdated { .. } => false,
            AgentEvent::AbilityRecastsUpdated {
                recasts,
                charge_adjustments,
            } => self.apply_ability_recasts(recasts, charge_adjustments),
            AgentEvent::JobInfoUpdated { info } => {
                let mut changed = self.job_info != Some(*info);
                self.job_info = Some(*info);
                if info.mjob_no != ffxi_proto::automaton::PUP_JOB {
                    changed |= self.self_automaton.take().is_some();
                }
                if info.mjob_no != ffxi_proto::monstrosity::MONSTROSITY_JOB {
                    changed |= self.monstrosity.clear();
                }
                changed
            }
            AgentEvent::MonstrosityRecordReceived { record } => {
                self.monstrosity.apply_record(*record)
            }
            AgentEvent::MonstrosityNameReceived { tokens } => {
                self.monstrosity.apply_name_tokens(*tokens)
            }
            AgentEvent::MonstrosityPartyNameReceived { name } => {
                self.monstrosity.apply_party_name(*name)
            }
            AgentEvent::MonstrosityMiscReceived { misc } => {
                self.monstrosity.apply_misc((**misc).clone())
            }
            AgentEvent::SelfAutomatonUpdated { automaton } => {
                let changed = self.self_automaton.as_ref() != Some(&**automaton);
                self.self_automaton = Some((**automaton).clone());
                changed
            }
            AgentEvent::MogHouse2fUnlockUpdated { unlocked } => {
                self.mh_2f_unlocked.replace(*unlocked) != Some(*unlocked)
            }
            AgentEvent::MogHouseGuestUpdated { guest } => {
                self.mh_guest.replace(*guest) != Some(*guest)
            }
            AgentEvent::MogHouseOpenUpdated { open } => self.mh_open.replace(*open) != Some(*open),
            AgentEvent::StorageAccessUpdated { facts } => {
                let changed = self.storage_access.as_ref() != Some(facts);
                self.storage_access = Some(facts.clone());
                changed
            }
            AgentEvent::EmoteListUpdated {
                job_bits,
                chair_bits,
            } => {
                let changed =
                    self.emote_jobs != Some(*job_bits) || self.emote_chairs != Some(*chair_bits);
                self.emote_jobs = Some(*job_bits);
                self.emote_chairs = Some(*chair_bits);
                changed
            }
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }

    /// Self status receipts, spell recasts, mount state and the cast bar.
    pub(super) fn apply_self_status_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::SpellRecastsUpdated { update } => {
                let version = (update.epoch, update.revision);
                if update.actor_id == 0
                    || self.char_id != Some(update.actor_id)
                    || version <= self.spell_recast_version
                {
                    return false;
                }
                if let Some(projection) = &update.projection {
                    if projection.actor_id != update.actor_id
                        || projection.epoch != update.epoch
                        || projection.revision != update.revision
                        || self.zone_id != Some(projection.zone_id)
                        || !matches!(
                            self.stage,
                            Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                        )
                    {
                        return false;
                    }
                }
                self.spell_recast_version = version;
                let changed = self.spell_recasts != update.projection;
                self.spell_recasts = update.projection.clone();
                changed
            }
            AgentEvent::SelfStatusEffectsReceived { char_id, effects } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = self.received_self_status_effects != Some(*effects);
                self.received_self_status_effects = Some(*effects);
                self.refresh_status_icons() || changed
            }
            AgentEvent::SelfLoginFormReceived { char_id, form_word } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = self.received_self_login_form != Some(*form_word);
                self.received_self_login_form = Some(*form_word);
                changed
            }
            AgentEvent::SelfCliStatusJobsReceived { char_id, jobs } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = self.received_clistatus_jobs != Some(*jobs)
                    || self.received_clistatus_main_job != Some(jobs.main_job);
                self.received_clistatus_jobs = Some(*jobs);
                self.received_clistatus_main_job = Some(jobs.main_job);
                changed
            }
            AgentEvent::SelfAbilityRecastsReceived { char_id } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = !self.ability_recasts_received;
                self.ability_recasts_received = true;
                changed
            }
            AgentEvent::SelfJobSupplementReceived { char_id, operands } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = self.received_miscdata_job_operands != Some(*operands);
                self.received_miscdata_job_operands = Some(*operands);
                changed
            }
            AgentEvent::SelfCliStatusMainJobReceived { char_id, main_job } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let contradicts_tuple = self
                    .received_clistatus_jobs
                    .is_some_and(|jobs| jobs.main_job != *main_job);
                // Retain matching legacy updates without inventing levels; invalidate contradictory tuples atomically.
                if contradicts_tuple {
                    self.received_clistatus_jobs = None;
                }
                let changed =
                    contradicts_tuple || self.received_clistatus_main_job != Some(*main_job);
                self.received_clistatus_main_job = Some(*main_job);
                changed
            }
            AgentEvent::SelfConflictUpdated {
                petra_count,
                board,
                gate_breach,
            } => {
                let before = self.self_conflict;
                self.self_conflict.petra_count = petra_count.unwrap_or(before.petra_count);
                self.self_conflict.board = board.unwrap_or(before.board);
                self.self_conflict.gate_breach = gate_breach.unwrap_or(before.gate_breach);
                before != self.self_conflict
            }
            AgentEvent::BallistaGaugesReceived { gauges } => {
                // A second reply within one zone visit has not been observed; static
                // research says the reference drops it
                // (docs/map-markers-0x072-draw-gate-static-research-survey-67d9-w18-20261205.json).
                if self.ballista_gauges.is_some() {
                    return false;
                }
                self.ballista_gauges = Some(*gauges);
                true
            }
            AgentEvent::SelfFrozenUpdated { frozen } => {
                if self.self_frozen == *frozen {
                    return false;
                }
                self.self_frozen = *frozen;
                true
            }
            AgentEvent::SelfCharmedUpdated { charmed } => {
                std::mem::replace(&mut self.self_charmed, *charmed) != *charmed
            }
            AgentEvent::SelfHideFlagUpdated { hide } => {
                std::mem::replace(&mut self.self_hide_flag, *hide) != *hide
            }
            AgentEvent::SelfCostumeUpdated { model } => self.set_self_costume(*model),
            AgentEvent::SelfChocoboIndex { index } => {
                if *index != 0 {
                    self.self_ridden_chocobo_index = *index;
                }
                std::mem::replace(&mut self.self_chocobo_index, *index) != *index
            }
            AgentEvent::SelfChocoboPropertiesReceived { properties } => {
                *properties != [0; 2]
                    && std::mem::replace(&mut self.self_chocobo_properties, *properties)
                        != *properties
            }
            AgentEvent::SelfServerStatus { status, mount_id } => {
                let scoped = self.char_id.is_some_and(|id| id != 0)
                    && matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    );
                let receipt_changed = scoped && self.received_self_server_status != Some(*status);
                if scoped {
                    self.received_self_server_status = Some(*status);
                }
                if self.event_status_released {
                    if *status == ffxi_proto::decode::animation::EVENT {
                        return receipt_changed;
                    }
                    self.event_status_released = false;
                }
                if self.cs_mount_armed && !ffxi_proto::decode::animation::is_mounted(*status) {
                    return receipt_changed;
                }
                self.cs_mount_armed = false;
                let changed = receipt_changed
                    || self.self_server_status != *status
                    || self.self_mount_id != *mount_id;
                self.self_server_status = *status;
                self.self_mount_id = *mount_id;
                changed
            }
            AgentEvent::CsMountArmed { status, mount_id } => {
                let changed = self.self_server_status != *status || self.self_mount_id != *mount_id;
                self.self_server_status = *status;
                self.self_mount_id = *mount_id;
                self.cs_mount_armed = ffxi_proto::decode::animation::is_mounted(*status);
                // A new write replaces the parts of the one before it.
                let parted = self.cs_chocobo_parts.take().is_some();
                changed || parted
            }
            AgentEvent::CsChocoboParts { race, models } => {
                let parts = Some(kuluu_snapshot::Mount::EventChocobo {
                    race: *race,
                    models: *models,
                });
                std::mem::replace(&mut self.cs_chocobo_parts, parts) != parts
            }
            AgentEvent::SelfCastStarted { name, total_ms } => {
                self.self_casting = Some(SelfCasting {
                    name: name.clone(),
                    elapsed_ms: 0,
                    total_ms: *total_ms,
                    interrupted: false,
                });
                true
            }
            AgentEvent::SelfCastProgress { elapsed_ms } => {
                let mut changed = false;
                if let Some(c) = self.self_casting.as_mut() {
                    changed = c.elapsed_ms != *elapsed_ms;
                    c.elapsed_ms = *elapsed_ms;
                }
                changed
            }
            AgentEvent::SelfCastEnded { interrupted } => {
                let changed = self.self_casting.is_some();
                if *interrupted {
                    if let Some(c) = self.self_casting.as_mut() {
                        c.interrupted = true;
                    }
                }
                self.self_casting = None;
                changed
            }
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }

    /// Inventory, delivery box, equipment, treasure pool and shop facts.
    pub(super) fn apply_inventory_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::InventoryReady => {
                let changed = !self.inventory.all_loaded;
                self.inventory.all_loaded = true;
                changed
            }
            AgentEvent::InventoryUpdated { container, update } => {
                self.apply_furnishing_update(*container, update);
                self.apply_maze_tabula_update(*container, update);
                self.apply_equipment_detail_update(*container, update);
                let entry = self.inventory.containers.entry(*container).or_default();
                match update {
                    InventoryUpdate::Capacities { capacities } => {
                        // Zeros apply too: 0 is LSB's "container disabled"
                        // sentinel (e.g. an expired Mog Locker lease across a
                        // zone change) — sticky grants would keep offering a
                        // bag the server rejects (s2c/0x01c_item_max.cpp GP_SERV_COMMAND_ITEM_MAX::GP_SERV_COMMAND_ITEM_MAX).
                        for (id, cap) in capacities.iter().enumerate() {
                            self.inventory
                                .containers
                                .entry(id as u8)
                                .or_default()
                                .capacity = (*cap).min(u8::MAX as u16) as u8;
                        }
                    }
                    InventoryUpdate::SlotChanged { slot } => {
                        if slot.quantity == 0 {
                            entry.slots.retain(|s| s.index != slot.index);
                        } else if let Some(existing) =
                            entry.slots.iter_mut().find(|s| s.index == slot.index)
                        {
                            // ITEM_LIST carries no extdata, and LSB's zone-in
                            // flood sends one for every equipped item right
                            // after the ITEM_ATTR that stamped its charges and
                            // equip delay (vendor/server/src/map/utils/charutils.cpp
                            // SendInventory); a same-id update without charge
                            // info keeps the timers it cannot restate.
                            let keep_charges = slot.charges_remaining.is_none()
                                && existing.item_no == slot.item_no;
                            let kept = keep_charges.then_some((
                                existing.charges_remaining,
                                existing.next_use_vana_ts,
                                existing.use_delay_end_vana_ts,
                                existing.ready,
                            ));
                            *existing = slot.clone();
                            if let Some((charges, next_use, delay_end, ready)) = kept {
                                existing.charges_remaining = charges;
                                existing.next_use_vana_ts = next_use;
                                existing.use_delay_end_vana_ts = delay_end;
                                existing.ready = ready;
                            }
                        } else {
                            // Keep slot order: the Items (Manual) and Trade
                            // lists show the bag by ascending slot index.
                            let at = entry.slots.partition_point(|s| s.index < slot.index);
                            entry.slots.insert(at, slot.clone());
                        }
                    }
                    InventoryUpdate::QuantityChanged {
                        index,
                        quantity,
                        locked,
                        lock_flg,
                    } => {
                        if *quantity == 0 {
                            entry.slots.retain(|s| s.index != *index);
                        } else if let Some(existing) =
                            entry.slots.iter_mut().find(|s| s.index == *index)
                        {
                            existing.quantity = *quantity;
                            existing.locked = *locked;
                            existing.lock_flg = *lock_flg;
                        }
                    }
                    InventoryUpdate::FurnishingChanged { .. }
                    | InventoryUpdate::EquipmentDetailChanged { .. }
                    | InventoryUpdate::MazeTabulaChanged { .. }
                    | InventoryUpdate::MannequinLook { .. } => {}
                }
                true
            }
            AgentEvent::DeliveryBoxUpdated { box_no, update } => {
                let dbox = &mut self.delivery_box;
                match update {
                    DeliveryBoxUpdate::Opened => {
                        *dbox = DeliveryBoxState {
                            open: Some(*box_no),
                            slots: vec![None; ffxi_proto::map::pbx::SLOT_COUNT],
                            queued: 0,
                            recipient: None,
                            recipient_status: RecipientStatus::Unset,
                            recipient_checks: 0,
                            audible_refusals: 0,
                        };
                    }
                    DeliveryBoxUpdate::Closed => {
                        *dbox = DeliveryBoxState::default();
                    }
                    DeliveryBoxUpdate::SlotChanged { slot, item } => {
                        if dbox.slots.len() < ffxi_proto::map::pbx::SLOT_COUNT {
                            dbox.slots.resize(ffxi_proto::map::pbx::SLOT_COUNT, None);
                        }
                        if let Some(cell) = dbox.slots.get_mut(*slot as usize) {
                            use ffxi_proto::map::pbx::stat;
                            let cancelled = *box_no == DeliveryBoxNo::Outgoing
                                && matches!(
                                    parcel_stat(cell),
                                    Some(stat::SENT | stat::CANCEL_PENDING)
                                )
                                && parcel_stat(item) == Some(stat::CANCELED);
                            *cell = item.clone();
                            // A sent parcel is cancelled from the reference's
                            // cancel delivery mode, which holds no confirmed
                            // recipient.
                            if cancelled {
                                dbox.recipient = None;
                                dbox.recipient_status = RecipientStatus::Unset;
                            }
                        }
                    }
                    DeliveryBoxUpdate::PendingCount { count } => {
                        dbox.queued = *count;
                    }
                    DeliveryBoxUpdate::RecipientPending { name } => {
                        dbox.recipient = Some(name.clone());
                        dbox.recipient_status = RecipientStatus::Pending;
                    }
                    DeliveryBoxUpdate::RecipientCheck { ok, same_account } => {
                        dbox.recipient_checks = dbox.recipient_checks.wrapping_add(1);
                        if *ok {
                            dbox.recipient_status = RecipientStatus::Ok {
                                same_account: *same_account,
                            };
                        } else {
                            dbox.recipient = None;
                            dbox.recipient_status = RecipientStatus::NoSuchChar;
                        }
                    }
                    DeliveryBoxUpdate::Failed { command, .. } => {
                        let window = dbox.open.unwrap_or(*box_no);
                        if !crate::delivery_box::refusal_is_audible(window, *command) {
                            return false;
                        }
                        dbox.audible_refusals = dbox.audible_refusals.wrapping_add(1);
                    }
                }
                true
            }
            AgentEvent::EquipUpdated {
                slot,
                container,
                container_index,
            } => {
                let mut changed = false;
                if let Some(cell) = self.equipment.get_mut(*slot as usize) {
                    // The server reports an empty/unequipped slot as inventory
                    // index 0 (charutils.cpp UnequipItem queueEquipChange(LOC_INVENTORY,
                    // 0, ...)). Index 0 is reserved (Gil in LOC_INVENTORY) and is
                    // never a real equipped item, so treat it as cleared — else
                    // resolve_equipment joins it to Gil.
                    let next = (*container_index != 0).then_some(EquippedRef {
                        container: *container,
                        container_index: *container_index,
                    });
                    changed = *cell != next;
                    *cell = next;
                }
                changed
            }
            AgentEvent::EquipCleared => {
                let changed = self.equipment.iter().any(|c| c.is_some());
                self.equipment = [None; EQUIPMENT_SLOTS];
                changed
            }
            AgentEvent::ShopUpdated { shop } => {
                let changed = self.shop.as_ref() != Some(shop);
                self.shop = Some(shop.clone());
                changed
            }
            AgentEvent::ShopClosed => {
                let changed = self.shop.is_some();
                self.shop = None;
                changed
            }
            AgentEvent::ShopSellAppraisal { .. } => false,
            AgentEvent::TreasurePoolUpdated { slot } => {
                self.treasure_pool
                    .resize(ffxi_proto::decode::TREASURE_POOL_SIZE, None);
                match self.treasure_pool.get_mut(slot.slot as usize) {
                    Some(dest) => {
                        let changed = dest.as_ref() != Some(slot.as_ref());
                        *dest = Some((**slot).clone());
                        changed
                    }
                    None => false,
                }
            }
            AgentEvent::TreasurePoolCleared { slot } => {
                match self.treasure_pool.get_mut(*slot as usize) {
                    Some(dest) => dest.take().is_some(),
                    None => false,
                }
            }
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }

    fn apply_conquest(&mut self, data: &kuluu_snapshot::ConquestData) -> bool {
        self.conquest_receipt = self.conquest_receipt.wrapping_add(1);
        let receipt = self.conquest_receipt;
        self.conquest_world = Some(kuluu_snapshot::ConquestWorld {
            ranks: data.ranks,
            controls: data.controls,
            influence: data.influence,
            current_shares: data.current_shares,
            tally_days: data.tally_days,
            receipt,
            besieged: data.besieged,
        });
        self.conquest_points = Some(kuluu_snapshot::ConquestPoints {
            value: data.points,
            receipt,
        });
        true
    }

    /// Drops the Region Info data, and says whether there was any.
    pub(super) fn clear_region_data(&mut self) -> bool {
        self.conquest_world.take().is_some()
            | self.conquest_points.take().is_some()
            | self.campaign.take().is_some()
            | self.colonization.take().is_some()
    }

    /// Drops the Region Info data a map change ends, and says whether there was any: Conquest,
    /// and the Campaign area records. The Campaign counts and refresh number stay, so a view
    /// that waits for a new table still sees it advance.
    pub(super) fn clear_map_region_data(&mut self) -> bool {
        let areas = self.campaign.as_mut().is_some_and(|campaign| {
            let held = campaign.zones.iter().any(Option::is_some);
            campaign.zones = Default::default();
            held
        });
        areas | self.conquest_world.take().is_some() | self.conquest_points.take().is_some()
    }

    /// Writes one part of the Campaign block over the stored one.
    fn apply_campaign_part(&mut self, event: &AgentEvent) -> bool {
        let AgentEvent::CampaignInfluenceReceived {
            zone_offset,
            completes_table,
            allied_notes,
            controlled,
            nations,
            zones,
        } = event
        else {
            return false;
        };
        let mut next = self.campaign.clone().unwrap_or_default();
        next.allied_notes = *allied_notes;
        next.controlled = *controlled;
        next.nations = *nations;
        let start = usize::from(*zone_offset).min(next.zones.len());
        for (cell, zone) in next.zones[start..].iter_mut().zip(zones) {
            *cell = Some(*zone);
        }
        next.refresh = next.refresh.wrapping_add(u64::from(*completes_table));
        let changed = self.campaign.as_ref() != Some(&next);
        self.campaign = Some(next);
        changed
    }

    /// Bazaar listings and /check results.
    pub(super) fn apply_bazaar_check_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::CheckEquipReceived {
                target_id,
                act_index,
                items,
                augment_headers,
            } => {
                let r = self.check_result_mut(*target_id, *act_index);
                let mut changed = false;
                let headers = augment_headers.iter().copied();
                for (&(slot, item_no), augment_header) in
                    items.iter().zip(headers.chain(std::iter::repeat([0; 2])))
                {
                    if let Some(cell) = r.equipped.get_mut(slot as usize) {
                        changed |= *cell != Some(item_no);
                        *cell = Some(item_no);
                    }
                    if let Some(header) = r.equipped_augment_headers.get_mut(slot as usize) {
                        changed |= *header != augment_header;
                        *header = augment_header;
                    }
                }
                changed
            }
            AgentEvent::CheckGeneralReceived {
                target_id,
                act_index,
                main_job,
                sub_job,
                main_job_lv,
                sub_job_lv,
                master_lv,
                linkshell,
                linkshell_icon,
                ballista,
            } => {
                let r = self.check_result_mut(*target_id, *act_index);
                let next = (*main_job, *sub_job, *main_job_lv, *sub_job_lv, *master_lv);
                let mut changed = (
                    r.main_job,
                    r.sub_job,
                    r.main_job_lv,
                    r.sub_job_lv,
                    r.master_lv,
                ) != next;
                (
                    r.main_job,
                    r.sub_job,
                    r.main_job_lv,
                    r.sub_job_lv,
                    r.master_lv,
                ) = next;
                changed |= r.linkshell != *linkshell;
                r.linkshell.clone_from(linkshell);
                changed |= r.linkshell_icon != *linkshell_icon;
                r.linkshell_icon = *linkshell_icon;
                changed |= r.ballista != *ballista;
                r.ballista = *ballista;
                changed
            }
            AgentEvent::CheckMessageReceived { name, message, own } => {
                let next = CheckMessage {
                    name: name.clone(),
                    message: message.clone(),
                };
                let mut changed = self.check_message.as_ref() != Some(&next);
                self.check_message = Some(next);
                if *own && self.own_bazaar_message.as_ref() != Some(message) {
                    self.own_bazaar_message = Some(message.clone());
                    changed = true;
                }
                changed
            }
            AgentEvent::CheckCleared => {
                let changed = self.check_result.is_some() || self.check_message.is_some();
                self.check_result = None;
                self.check_message = None;
                changed
            }
            AgentEvent::BazaarOpened {
                seller_id,
                seller_index,
                seller_name,
            } => {
                self.bazaar = Some(BazaarView {
                    seller_id: *seller_id,
                    seller_index: *seller_index,
                    seller_name: seller_name.clone(),
                    items: Vec::new(),
                });
                true
            }
            AgentEvent::BazaarItemReceived {
                index,
                item_no,
                quantity,
                price,
                tax_rate,
            } => {
                let Some(view) = self.bazaar.as_mut() else {
                    return false;
                };
                let before = view.items.clone();
                view.items.retain(|it| it.index != *index);
                if *price != 0 && *quantity != 0 {
                    view.items.push(BazaarItem {
                        index: *index,
                        item_no: *item_no,
                        quantity: *quantity,
                        price: *price,
                        tax_rate: *tax_rate,
                    });
                    view.items.sort_unstable_by_key(|it| it.index);
                }
                view.items != before
            }
            AgentEvent::BazaarClosed { server } => {
                // Reference (paired survey-8409-e case B and survey-131d-w352):
                // a server close while the buyer browses prints the
                // closed-midway line in mode 121. Our own exit prints nothing.
                if *server {
                    if let Some(view) = self.bazaar.as_ref() {
                        let seller = view.seller_name.clone();
                        self.push_chat(ChatLine {
                            spans: Vec::new(),
                            channel: ChatChannel::GameMessage {
                                log_mode: Some(121),
                            },
                            sender: "<bazaar>".into(),
                            text: format!(
                                "{seller}'s bazaar was closed midway through your transaction."
                            ),
                            server_ts: 0,
                            relation: None,
                            result: None,
                            battle: None,
                        });
                    }
                }
                let changed = self.bazaar.is_some();
                self.bazaar = None;
                changed
            }
            AgentEvent::BazaarBuyResult { ok, seller } => {
                // Reference observation (pinned reference 4cb22de,
                // f_101de260): a purchase prints notice entry 40 with the
                // seller's name in mode 121, a refusal error entry 124 in
                // mode 123.
                let (log_mode, text) = if *ok {
                    (121, format!("You made a purchase from {seller}'s bazaar."))
                } else {
                    (123, "You were unable to make that purchase.".to_string())
                };
                self.push_chat(ChatLine {
                    spans: Vec::new(),
                    channel: ChatChannel::GameMessage {
                        log_mode: Some(log_mode),
                    },
                    sender: "<bazaar>".into(),
                    text,
                    server_ts: 0,
                    relation: None,
                    result: None,
                    battle: None,
                });
                true
            }
            AgentEvent::BazaarSoldToOther {
                buyer,
                index,
                quantity,
            } => {
                // Reference system message 93 (paired w350/w352 and the w1
                // re-trial): one unit prints the article and singular log
                // name, several print the count and plural log name, and an
                // empty seller slot prints 'X bought .'. The sale empties the
                // row at zero; when no rows remain the reference closes the
                // list with the closed-midway line BEFORE the sale line.
                let item_no = self
                    .bazaar
                    .as_ref()
                    .and_then(|v| v.items.iter().find(|it| it.index == *index))
                    .map(|it| it.item_no);
                let text = match item_no {
                    Some(id) if *quantity <= 1 => {
                        let name = self
                            .item_wording
                            .item_log_name(id)
                            .or_else(|| ffxi_vocab::item_names::lookup(id).map(str::to_string));
                        match name {
                            Some(name) => {
                                let article = self.item_wording.item_log_article(id).unwrap_or("a");
                                format!("{buyer} bought {article} {name}.")
                            }
                            None => format!("{buyer} bought ."),
                        }
                    }
                    Some(id) => {
                        let name = self
                            .item_wording
                            .item_log_plural_name(id)
                            .or_else(|| self.item_wording.item_log_name(id))
                            .or_else(|| ffxi_vocab::item_names::lookup(id).map(str::to_string));
                        match name {
                            Some(name) => format!("{buyer} bought {quantity} {name}."),
                            None => format!("{buyer} bought ."),
                        }
                    }
                    None => format!("{buyer} bought ."),
                };
                if let Some(view) = self.bazaar.as_mut() {
                    let had_rows = !view.items.is_empty();
                    if let Some(row) = view.items.iter_mut().find(|it| it.index == *index) {
                        row.quantity = row.quantity.saturating_sub(*quantity);
                    }
                    view.items.retain(|it| it.quantity != 0);
                    if had_rows && view.items.is_empty() {
                        let seller = view.seller_name.clone();
                        self.push_chat(ChatLine {
                            spans: Vec::new(),
                            channel: ChatChannel::GameMessage {
                                log_mode: Some(121),
                            },
                            sender: "<bazaar>".into(),
                            text: format!(
                                "{seller}'s bazaar was closed midway through your transaction."
                            ),
                            server_ts: 0,
                            relation: None,
                            result: None,
                            battle: None,
                        });
                        self.bazaar = None;
                    }
                }
                self.push_chat(ChatLine {
                    spans: Vec::new(),
                    channel: ChatChannel::GameMessage {
                        log_mode: Some(138),
                    },
                    sender: "<bazaar>".into(),
                    text,
                    server_ts: 0,
                    relation: None,
                    result: None,
                    battle: None,
                });
                true
            }
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }

    /// The server's zone-in sub-area serves one zone-in: an event's map load or return
    /// leaves none. Returns whether the value changed.
    fn spend_zone_in_sub_area(&mut self) -> bool {
        let none = self.sub_area.map(|_| ffxi_proto::map::submap::NO_SUB_AREA);
        std::mem::replace(&mut self.sub_area, none) != none
    }

    /// Replaces the look of entity `id` past the event end, and keeps the server's look.
    fn overwrite_look(
        &mut self,
        id: u32,
        look_of: impl FnOnce(&Entity) -> Option<ffxi_proto::decode::LookData>,
    ) -> bool {
        let Some(&index) = self.entity_index.get(&id) else {
            return false;
        };
        let entity = &mut self.entities[index];
        let look = look_of(entity);
        if look.is_none() || entity.look == look {
            return false;
        }
        if let Some(server_look) = entity.look {
            self.overwritten_server_looks
                .entry(id)
                .or_insert(server_look);
        }
        entity.look = look;
        true
    }

    /// Writes one word of the look `actor` has into its event look. An NPC model draws no
    /// equipment words, so the write changes nothing there.
    fn set_event_look_word(
        &mut self,
        actor: CutsceneActor,
        word: ffxi_proto::decode::LookWord,
        value: u16,
    ) -> bool {
        let Some(id) = self.event_actor_id(actor) else {
            return false;
        };
        let current = self.event_looks.get(&id).copied().or_else(|| {
            let &index = self.entity_index.get(&id)?;
            self.entities[index].look
        });
        let Some(look) = current.and_then(|look| look.with_word(word, value)) else {
            return false;
        };
        if current == Some(look) {
            return false;
        }
        if self.char_id == Some(id) {
            self.self_preview_held = false;
        }
        self.event_looks.insert(id, look);
        true
    }

    /// An event and the server's entity update write the same untargetable bit, so the later
    /// write holds.
    fn apply_event_actor_flag(
        &mut self,
        target: CutsceneActor,
        flag: kuluu_snapshot::EventActorFlag,
        set: bool,
    ) -> bool {
        let Some(id) = self.event_actor_id(target) else {
            return false;
        };
        if flag == kuluu_snapshot::EventActorFlag::TargetRefused {
            let index = self.entity_index.get(&id).copied();
            return index
                .and_then(|index| self.entities.get_mut(index))
                .is_some_and(|entity| {
                    let flags = entity.char_flags.get_or_insert_default();
                    std::mem::replace(&mut flags.untargetable, set) != set
                });
        }
        let flags =
            self.event_actor_flags
                .entry(id)
                .or_insert_with(|| kuluu_snapshot::EventActorFlags {
                    id,
                    ..Default::default()
                });
        let before = *flags;
        flags.assign(flag, set);
        *flags != before
    }

    /// Event, cutscene actor and event dialog facts.
    pub(super) fn apply_event_scene_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::EventStart { .. } => std::mem::take(&mut self.event_status_released),
            AgentEvent::EventStatusReleased => {
                let changed = !self.event_status_released
                    || self.self_server_status != ffxi_proto::decode::animation::NONE;
                self.event_status_released = true;
                self.self_server_status = ffxi_proto::decode::animation::NONE;
                changed
            }
            AgentEvent::CutsceneStarted { .. } => {
                if !self.event_active {
                    self.event_active = true;
                    self.event_ko_deferrable = !self.self_knocked_out();
                }
                self.control_lock.pending_talk.take().is_some()
            }
            AgentEvent::TalkSent { target_id } => {
                let lock = kuluu_snapshot::ControlLock {
                    locked: true,
                    pending_talk: Some(*target_id),
                };
                std::mem::replace(&mut self.control_lock, lock) != lock
            }
            AgentEvent::ControlReleased => {
                std::mem::take(&mut self.control_lock) != Default::default()
            }
            AgentEvent::KeyRotated { .. }
            | AgentEvent::MapOpen { .. }
            | AgentEvent::MapMarkerPlaced { .. }
            | AgentEvent::MapMarkerRemoved { .. }
            | AgentEvent::MapPageLoaded { .. }
            | AgentEvent::MapViewSet(_)
            | AgentEvent::EventTimerSet { .. }
            | AgentEvent::EventQueryConfirmSet(_)
            | AgentEvent::MapClosed => false,
            AgentEvent::EventTextRollChanged { roll } => {
                std::mem::replace(&mut self.event_text_roll, *roll) != *roll
            }
            AgentEvent::EventActorPlaced {
                id,
                position,
                heading,
            } => {
                let Some(&index) = self.entity_index.get(id) else {
                    return false;
                };
                let entity = &mut self.entities[index];
                entity.pos = *position;
                entity.heading = *heading;
                true
            }
            AgentEvent::EventActorModel { id, modelid } => self.overwrite_look(*id, |_| {
                Some(ffxi_proto::decode::LookData::Standard { modelid: *modelid })
            }),
            AgentEvent::EventActorFurnishing { id, model } => {
                self.overwrite_look(*id, |entity| furnishing_look(entity, *model))
            }
            AgentEvent::CutsceneCue { cue } => match cue {
                CutsceneCue::PlayerControl { locked } => {
                    std::mem::replace(&mut self.control_lock.locked, *locked) != *locked
                }
                CutsceneCue::PresentationKeep => {
                    self.control_lock_kept = true;
                    false
                }
                CutsceneCue::SceneMapLoad { map } => {
                    let spent = self.spend_zone_in_sub_area();
                    let sub_area = self.event_scene_sub_area.take().is_some();
                    self.event_scene_zone.replace(*map) != Some(*map) || sub_area || spent
                }
                CutsceneCue::SceneMapRestore => {
                    let spent = self.spend_zone_in_sub_area();
                    let sub_area = self.event_scene_sub_area.take().is_some();
                    self.event_scene_zone.take().is_some() || sub_area || spent
                }
                CutsceneCue::SceneSubArea { sub_area } => {
                    self.event_scene_sub_area.replace(*sub_area) != Some(*sub_area)
                }
                CutsceneCue::WindOverride { base, width } => {
                    let wind = kuluu_snapshot::EventWind {
                        base: *base,
                        width: *width,
                    };
                    self.event_wind.replace(wind) != Some(wind)
                }
                CutsceneCue::WeatherOverride {
                    weather,
                    fade_seconds,
                } => {
                    let weather = kuluu_snapshot::EventWeather {
                        weather: *weather,
                        fade_seconds: *fade_seconds,
                    };
                    self.event_weather.replace(weather) != Some(weather)
                }
                CutsceneCue::WeatherRestore => self.event_weather.take().is_some(),
                CutsceneCue::ActorFlag { target, flag, set } => {
                    self.apply_event_actor_flag(*target, *flag, *set)
                }
                // A later 0x00E that carries an animation replaces this value.
                CutsceneCue::DoorStatusKept { actor, status } => {
                    let Some(&index) = self
                        .event_actor_id(*actor)
                        .and_then(|id| self.entity_index.get(&id))
                    else {
                        return false;
                    };
                    let entity = &mut self.entities[index];
                    if !matches!(entity.look, Some(ffxi_proto::decode::LookData::Door { .. })) {
                        return false;
                    }
                    let state = entity.npc_state.get_or_insert_with(Default::default);
                    std::mem::replace(&mut state.animation, *status) != *status
                }
                _ => false,
            },
            AgentEvent::EventActorLook { actor, look } => {
                let Some(id) = self.event_actor_id(*actor) else {
                    return false;
                };
                if self.char_id == Some(id) {
                    self.self_preview_held = false;
                }
                self.event_looks.insert(id, *look) != Some(*look)
            }
            AgentEvent::EventActorLookWord { actor, word, value } => {
                self.set_event_look_word(*actor, *word, *value)
            }
            AgentEvent::EventActorMount { id, mount } => {
                // Every event status write reaches this arm. One that dismounts
                // an actor on foot changes nothing.
                if mount.is_none()
                    && !self.event_mounts.contains_key(id)
                    && !self.server_mounted(*id)
                {
                    return false;
                }
                self.event_mounts.insert(*id, *mount) != Some(*mount)
            }
            AgentEvent::EventActorScale { actor, percent } => {
                let Some(id) = self.event_actor_id(*actor) else {
                    return false;
                };
                if self.char_id == Some(id) {
                    self.self_preview_held = false;
                }
                self.event_scales.insert(id, *percent) != Some(*percent)
            }
            AgentEvent::CutsceneEnded => {
                let ko_released = self.event_ko_deferred() && self.self_knocked_out();
                self.event_active = false;
                let lock_before = self.control_lock;
                if !std::mem::take(&mut self.control_lock_kept) {
                    self.control_lock.locked = false;
                }
                self.control_lock.pending_talk = None;
                let weather_released = self.apply_pending_weather();
                let changed = ko_released
                    || lock_before != self.control_lock
                    || weather_released
                    || self.cs_mount_armed
                    || (self.event_scene_zone.is_none() && self.event_scene_sub_area.is_some())
                    || self.event_wind.is_some()
                    || self.event_weather.is_some()
                    || self.fish_ranking.is_some()
                    || self.chocobet.is_some();
                self.fish_ranking = None;
                self.chocobet = None;
                // The end of the event closes an open text roll.
                let changed = self.event_text_roll.take().is_some() || changed;
                self.cs_mount_armed = false;
                self.event_wind = None;
                self.event_weather = None;
                // A scene map stays, with its interior, until a script loads another map or
                // the zone changes (docs/charts/npc-event-scene-map-at-end.md).
                if self.event_scene_zone.is_none() {
                    self.event_scene_sub_area = None;
                }
                let mut released = false;
                for flags in self.event_actor_flags.values_mut() {
                    let before = *flags;
                    flags.end_event();
                    released |= *flags != before;
                }
                self.end_event_actor_overrides() || changed || released
            }
            AgentEvent::EventDialog { dialog } => {
                let changed = self.dialog.as_ref() != Some(dialog);
                self.dialog = Some(dialog.clone());
                changed
            }
            AgentEvent::ChocobetWindow { window } => {
                let changed = self.chocobet != *window;
                self.chocobet = window.clone();
                changed
            }
            AgentEvent::ChocobetRefresh {
                refresh_ends_unix_ms,
            } => {
                let Some(view) = self.chocobet.as_mut() else {
                    return false;
                };
                let changed = view.refresh_ends_unix_ms != *refresh_ends_unix_ms;
                view.refresh_ends_unix_ms = *refresh_ends_unix_ms;
                changed
            }
            AgentEvent::ChocobetToteboard { race, odds } => {
                let Some(view) = self
                    .chocobet
                    .as_mut()
                    .filter(|view| view.kind == kuluu_snapshot::ChocobetKind::Toteboard)
                else {
                    return false;
                };
                let changed = view.race.as_ref() != Some(race) || view.odds != *odds;
                view.race = Some(race.clone());
                view.odds.clone_from(odds);
                changed
            }
            AgentEvent::ChocobetList { list } => {
                let Some(view) = self
                    .chocobet
                    .as_mut()
                    .filter(|view| view.kind == kuluu_snapshot::ChocobetKind::Racecard)
                else {
                    return false;
                };
                apply_chocobet_list(&mut view.entrants, list)
            }
            AgentEvent::FishRankingView { view } => {
                let changed = self.fish_ranking != *view;
                self.fish_ranking = view.clone();
                changed
            }
            AgentEvent::EventCancelPolicyChanged {
                event_id,
                npc_id,
                act_index,
                event_para,
                cancel_armed,
            } => {
                let Some(dialog) = self.dialog.as_mut() else {
                    return false;
                };
                if (
                    dialog.event_id,
                    dialog.npc_id,
                    dialog.act_index,
                    dialog.event_para,
                ) != (*event_id, *npc_id, *act_index, *event_para)
                {
                    return false;
                }
                let changed = dialog.cancel_armed != *cancel_armed;
                dialog.cancel_armed = *cancel_armed;
                changed
            }
            AgentEvent::DialogDismissed => {
                let changed = self.dialog.is_some();
                self.dialog = None;
                changed
            }
            AgentEvent::EventEnded => {
                self.event_status_released = false;
                // The shop is deliberately untouched: it is not event-scoped
                // (a vendor runs `showText` + `sendMenu`, not `startEvent` —
                // vendor/server/scripts/globals/shop.lua), and the server even
                // refuses SHOP_BUY while InEvent. `ShopClosed` owns its close.
                let changed =
                    self.dialog.is_some() | self.fish_ranking.is_some() | self.chocobet.is_some();
                self.dialog = None;
                self.fish_ranking = None;
                self.chocobet = None;
                changed
            }
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }

    /// Fishing, widescan and auction house facts.
    pub(super) fn apply_activity_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            // Machine inputs (consumed by the reactor, not the rendered projection).
            AgentEvent::FishingCast { .. }
            | AgentEvent::FishHooked { .. }
            | AgentEvent::FishingServerPhase { .. }
            | AgentEvent::FishingEnded => false,
            // Only labels a cast already in flight. The hook message is a plain
            // zone-dialog line whose index another message in the same zone
            // could collide with, so it must never be what *starts* the HUD —
            // the server's FISHING_START phase does that first.
            AgentEvent::FishHookedSize { size } => match self.self_fishing.as_mut() {
                Some(f) => {
                    let changed = f.size != Some(*size);
                    f.size = Some(*size);
                    changed
                }
                None => false,
            },
            AgentEvent::FishingFightStarted { params } => {
                let f = self.self_fishing.get_or_insert(SelfFishing::starting(1));
                let changed = f.fish != Some(*params) || f.fish_hp != params.stamina;
                f.fish = Some(*params);
                f.fish_hp = params.stamina;
                changed
            }
            AgentEvent::FishingPhaseChanged { phase } => match phase {
                Some(p) => {
                    let changed = self.self_fishing.map(|f| f.phase) != Some(*p);
                    self.self_fishing
                        .get_or_insert(SelfFishing::starting(*p))
                        .phase = *p;
                    changed
                }
                None => {
                    let changed = self.self_fishing.is_some();
                    self.self_fishing = None;
                    changed
                }
            },
            AgentEvent::FishingProgress { fish_hp, arrow } => {
                let mut changed = false;
                if let Some(f) = self.self_fishing.as_mut() {
                    changed = f.fish_hp != *fish_hp || f.arrow != *arrow;
                    f.fish_hp = *fish_hp;
                    f.arrow = *arrow;
                }
                changed
            }
            AgentEvent::WidescanListStart => {
                let changed = !self.widescan.entries.is_empty() || !self.widescan.building;
                self.widescan.entries.clear();
                self.widescan.building = true;
                changed
            }
            AgentEvent::WidescanEntryReceived { entry } => {
                if !self.widescan.building || entry.act_index >= WIDESCAN_INDEX_SLOTS {
                    return false;
                }
                let entries = &mut self.widescan.entries;
                match entries.binary_search_by_key(&entry.act_index, |e| e.act_index) {
                    Ok(at) => entries[at] = entry.clone(),
                    Err(at) => entries.insert(at, entry.clone()),
                }
                true
            }
            AgentEvent::WidescanListEnd => {
                let changed = self.widescan.building;
                self.widescan.building = false;
                changed
            }
            AgentEvent::WidescanTrackUpdated { tracked } => {
                if self.widescan_track_stopped {
                    return false;
                }
                let changed = self.widescan.tracked != *tracked;
                self.widescan.tracked = *tracked;
                changed
            }
            AgentEvent::WidescanTrackStopped => {
                let changed = self.widescan.tracked.is_some();
                self.widescan.tracked = None;
                self.widescan_track_stopped = true;
                changed
            }
            AgentEvent::WidescanTrackRequested => {
                self.widescan_track_stopped = false;
                false
            }
            AgentEvent::AuctionMenuOpened => {
                self.auction.open = true;
                self.auction.open_generation = self.auction.open_generation.wrapping_add(1);
                self.auction.busy = None;
                self.auction.bid_unanswered = false;
                true
            }
            AgentEvent::AuctionOpStarted { op } => {
                let bid = *op == crate::state::AuctionBusy::PlacingBid;
                let changed =
                    self.auction.busy != Some(*op) || (bid && !self.auction.bid_unanswered);
                self.auction.busy = Some(*op);
                self.auction.bid_unanswered |= bid;
                changed
            }
            AgentEvent::AuctionBidAnswered => std::mem::take(&mut self.auction.bid_unanswered),
            AgentEvent::AuctionBrowseResults {
                category,
                total,
                listings,
            } => {
                self.auction.browse = Some(AhCatalogView {
                    category: *category,
                    total: *total,
                    listings: listings.clone(),
                });
                self.auction.busy = None;
                true
            }
            AgentEvent::AuctionHistoryResults { history } => {
                self.auction.history = AuctionHistory::from_answer(history.clone());
                self.auction.busy = None;
                true
            }
            AgentEvent::AuctionHistoryPending => {
                let changed = self.auction.history != AuctionHistory::Pending;
                self.auction.history = AuctionHistory::Pending;
                changed
            }
            AgentEvent::AuctionHistoryUnavailable => {
                self.auction.history = AuctionHistory::Unavailable;
                self.auction.busy = None;
                true
            }
            AgentEvent::AuctionSearchFailed => {
                let changed = self.auction.busy.is_some();
                self.auction.busy = None;
                changed
            }
            AgentEvent::AuctionSellQuote { quote, .. } => {
                let changed = self.auction.fee_quote != *quote;
                self.auction.fee_quote = *quote;
                changed
            }
            AgentEvent::AuctionSellRequested => self.auction.fee_quote.take().is_some(),
            // A LotIn result spends the quote whether or not the listing
            // succeeded; a retry needs a fresh AskCommit (kuluu-next-uiy).
            AgentEvent::AuctionSellResult { .. } => self.auction.fee_quote.take().is_some(),
            AgentEvent::AuctionBidResult { .. } => {
                let changed = self.auction.busy.is_some();
                self.auction.busy = None;
                changed
            }
            AgentEvent::AuctionSalesStatusReset { result } => {
                if *result != ffxi_proto::decode::AUCTION_RESULT_OPEN {
                    return false;
                }
                let changed = self.auction.sales_status.iter().any(Option::is_some);
                self.auction.sales_status = Default::default();
                changed
            }
            AgentEvent::AuctionSalesSlot { slot, sale } => {
                let Some(cell) = self.auction.sales_status.get_mut(*slot as usize) else {
                    return false;
                };
                let changed = cell != sale;
                *cell = sale.clone();
                changed
            }
            AgentEvent::AuctionCancelResult { .. } => false,
            _ => unreachable!("apply_base_event routes no other event here"),
        }
    }
}

/// Card rows fill from two packet modes, each writing its own fields.
fn apply_chocobet_list(
    rows: &mut Vec<kuluu_snapshot::ChocobetEntrant>,
    update: &kuluu_snapshot::ChocobetListUpdate,
) -> bool {
    use kuluu_snapshot::ChocobetListUpdate as Update;
    let before = rows.clone();
    let grow = |rows: &mut Vec<kuluu_snapshot::ChocobetEntrant>, len: usize| {
        if rows.len() < len {
            rows.resize_with(len, Default::default);
        }
    };
    match update {
        Update::Race => rows.clear(),
        Update::Stats { start, entrants } => {
            grow(rows, start + entrants.len());
            for (row, entrant) in rows.iter_mut().skip(*start).zip(entrants) {
                let name = std::mem::take(&mut row.name);
                *row = entrant.clone();
                row.name = name;
            }
        }
        Update::Names { start, names } => {
            grow(rows, start + names.len());
            for (row, name) in rows.iter_mut().skip(*start).zip(names) {
                row.name.clone_from(name);
            }
        }
    }
    *rows != before
}

fn parcel_stat(cell: &Option<DeliveryItem>) -> Option<u32> {
    cell.as_ref().map(|parcel| parcel.stat)
}

#[cfg(test)]
mod delivery_tests {
    use super::*;
    use ffxi_proto::map::pbx::stat;

    fn parcel(stat: u32) -> Option<DeliveryItem> {
        Some(DeliveryItem {
            item_no: 4096,
            quantity: 1,
            counterpart: Some("Atti".into()),
            stat,
            sale: None,
        })
    }

    fn box_with_recipient() -> SessionState {
        let mut state = SessionState::default();
        for update in [
            DeliveryBoxUpdate::Opened,
            DeliveryBoxUpdate::RecipientPending {
                name: "Atti".into(),
            },
            DeliveryBoxUpdate::RecipientCheck {
                ok: true,
                same_account: false,
            },
        ] {
            state.apply_event(&AgentEvent::DeliveryBoxUpdated {
                box_no: DeliveryBoxNo::Outgoing,
                update,
            });
        }
        state
    }

    fn set_slot(state: &mut SessionState, item: Option<DeliveryItem>) {
        state.apply_event(&AgentEvent::DeliveryBoxUpdated {
            box_no: DeliveryBoxNo::Outgoing,
            update: DeliveryBoxUpdate::SlotChanged { slot: 0, item },
        });
    }

    #[test]
    fn cancelling_a_sent_parcel_drops_the_confirmed_recipient() {
        let mut state = box_with_recipient();
        set_slot(&mut state, parcel(stat::STAGED));
        set_slot(&mut state, parcel(stat::SENT));
        assert!(state.delivery_box.recipient.is_some());
        set_slot(&mut state, parcel(stat::CANCELED));
        assert_eq!(state.delivery_box.recipient, None);
        assert_eq!(state.delivery_box.recipient_status, RecipientStatus::Unset);
    }

    #[test]
    fn a_refused_send_and_a_staged_take_back_keep_the_recipient() {
        let mut state = box_with_recipient();
        set_slot(&mut state, parcel(stat::STAGED));
        set_slot(&mut state, parcel(stat::CANCELED));
        set_slot(&mut state, None);
        set_slot(&mut state, parcel(stat::STAGED));
        set_slot(&mut state, None);
        assert_eq!(state.delivery_box.recipient.as_deref(), Some("Atti"));
    }
}
