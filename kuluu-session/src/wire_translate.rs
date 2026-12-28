use kuluu_snapshot as wire;

use crate::state::{
    process_monotonic_ms, AgentEvent, BlowfishStatus, ChatChannel, ChatLine, Diagnostics,
    DialogState, Entity, EntityKind, PartyMember, Position, ReactorGoalSnapshot, ReconnectInfo,
    SessionState, ShopItem, ShopState, Stage, Vec3,
};

mod cutscene;

pub(crate) use cutscene::cutscene_actor_to_wire;
use cutscene::cutscene_cue_to_wire;

pub fn state_to_snapshot(s: &SessionState) -> wire::SceneSnapshot {
    let self_pos = position_to_wire(s.self_position().unwrap_or_default());
    wire::SceneSnapshot {
        stage: stage_to_wire(s.stage),
        char_name: s.character.clone(),
        zone_id: s.zone_id,
        sub_area: s.sub_area,
        voyage: s.voyage,
        self_pos,
        self_drawn_pos: s.self_drawn_pos.map(position_to_wire),
        entities: s.entities.iter().map(|e| entity_to_wire_in(s, e)).collect(),
        party: s.party.iter().map(party_to_wire).collect(),
        zone_generation: s.zone_generation,
        chat: s.chat.iter().map(chat_to_wire).collect(),
        chat_base_seq: s.chat_dropped,
        diagnostics: diagnostics_to_wire(&s.diagnostics),
        net_stats: net_stats_to_wire(&s.net_stats),
        current_goal: s.current_goal.as_ref().map(goal_to_wire),
        last_reconnect: s.last_reconnect.as_ref().map(reconnect_to_wire),

        producer_monotonic_ms: process_monotonic_ms(),

        self_char_id: s.char_id,
        self_pet_targid: s.self_pet_targid,
        own_pet: s.own_pet.clone(),
        self_conflict: s.self_conflict,
        ballista_gauges: s.ballista_gauges,
        entity_masters: s
            .entity_masters
            .iter()
            .map(|(&act_index, &master_act_index)| wire::EntityMaster {
                act_index,
                master_act_index,
            })
            .collect(),
        geo_indi_auras: s
            .geo_indi
            .values()
            .filter(|aura| s.entities.iter().any(|e| e.id == aura.id))
            .copied()
            .collect(),

        dialog: s.dialog.as_ref().map(dialog_to_wire),

        fish_ranking: s.fish_ranking.clone(),
        chocobet: s.chocobet.clone(),

        shop: s.shop.as_ref().map(shop_to_wire),

        delivery_box: delivery_box_to_wire(&s.delivery_box),
        treasure_pool: s
            .treasure_pool
            .iter()
            .flatten()
            .map(treasure_slot_to_wire)
            .collect(),

        status_icons: s.status_icons.clone(),

        party_invite: s.party_invite.clone(),
        player_trade: s.player_trade.clone(),

        status_icon_expiries: s.status_icon_expiries.clone(),

        ability_recasts: s.ability_recasts.clone(),

        logout_countdown: s.logout_countdown.map(|c| wire::LogoutCountdown {
            seconds_remaining: c.seconds_remaining,
            shutdown: c.shutdown,
        }),

        death_homepoint_secs: s.death_homepoint_secs,

        weather: s.current_weather.map(wire::Weather::from_lsb),
        weather_transition_minutes: s.current_weather_transition_minutes,

        equipped: resolve_equipment(s),
        equipped_refs: s.equipment.map(|reference| {
            reference.map(|reference| wire::EquippedRef {
                container: reference.container,
                container_index: reference.container_index,
            })
        }),

        spells_known: s.spells_known.clone(),
        job_abilities_known: s.job_abilities_known.clone(),
        weaponskills_known: s.weaponskills_known.clone(),
        pet_abilities_known: s.pet_abilities_known.clone(),
        spells_known_received: s.spells_known_received,
        command_data_received: s.command_data_received,
        job_traits_known: s.job_traits_known.clone(),
        mounts_known: s.mounts_known.clone(),
        received_self_server_status: s.received_self_server_status,
        received_self_login_form: s.received_self_login_form,
        self_monster: crate::self_monster::self_monster(&s.monstrosity),
        monster_roster: crate::self_monster::monster_roster(&s.monstrosity),
        room_login: s.room_login,
        mog_house_music: s.mog_house_music,
        received_clistatus_main_job: s.received_clistatus_main_job,
        received_self_status_effects: s.received_self_status_effects,
        party_status_effects: s.party_status_effects.clone(),
        received_clistatus_jobs: s.received_clistatus_jobs,
        ability_recasts_received: s.ability_recasts_received,
        self_chat_sources: s.self_chat_sources.clone(),
        held_linkshell_items: s.held_linkshell_items(),
        self_blue_magic_sources: s.self_blue_magic_sources.clone(),
        self_automaton: s.self_automaton.clone(),
        self_chocobo_index: s.self_chocobo_index,
        received_miscdata_job_operands: s.received_miscdata_job_operands,
        spell_recasts: s.spell_recasts.clone(),
        key_items: s.key_items.clone(),
        key_items_seen: s.key_items_seen.clone(),
        job_levels: s
            .job_info
            .map(|j| j.job_levels.to_vec())
            .unwrap_or_default(),
        main_job: s.job_info.map_or(0, |j| j.mjob_no),
        equip_lock_slots: s.job_info.map_or(0, |j| j.equip_lock_slots),
        mastery_rank: s.job_info.map(|j| j.mastery_rank),
        mentor_rank: s.job_info.map_or(0, |j| j.mentor_rank),
        can_thumbs_up_mentor: s.job_info.map_or(0, |j| j.can_thumbs_up_mentor),
        job_mastery_flags: s.job_info.map_or(0, |j| j.job_mastery_flags),
        job_mastery_levels: s
            .job_info
            .map(|j| j.job_mastery_levels.to_vec())
            .unwrap_or_default(),
        skill_base: s.skill_base.clone(),
        currencies_1: s.currencies_1.clone(),
        currencies_2: s.currencies_2.clone(),
        party_member_list: party_member_list_to_wire(&s.party_member_list),
        party_requests: s.party_requests.clone(),
        linkshell_roster: linkshell_roster_to_wire(&s.linkshell_roster),
        player_search: player_search_to_wire(&s.player_search),
        player_comment: s.player_comment.clone(),
        conquest_world: s.conquest_world.clone(),
        conquest_points: s.conquest_points.clone(),
        campaign: s.campaign.clone(),
        colonization: s.colonization,
        synthesis_result: s.synthesis_result,
        zones_visited: s.zones_visited.clone(),
        roe_active_log: s.roe_active_log.clone(),
        roe_active_log_arrivals: s.roe_active_log_arrivals,
        quest_log: s.quest_log.clone(),
        mission_log: s.mission_log.clone(),
        unity_info: s.unity_info.clone(),
        progression: s.progression.clone(),
        map_marker_masks: s.map_marker_masks,
        maze_unlocks: s.maze_unlocks,
        maze_tabulae: s.maze_tabulae.clone(),
        roe: s.roe.clone(),

        containers: project_containers(s),
        furnishings: project_furnishings(s),
        item_augments: s.item_augments.clone(),
        item_help_lines: s.item_help_lines.clone(),
        item_augment_headers: s.item_augment_headers.clone(),
        item_escutcheons: s.item_escutcheons.clone(),
        inventory_initial_load_complete: s.inventory.all_loaded,
        storage_access: s.storage_access.clone(),
        self_vitals_ready: s.self_vitals_ready
            && s.char_id
                .is_some_and(|id| id != 0 && s.party.iter().any(|member| member.id == id)),

        stats: s.char_stats.map(char_stats_to_wire),
        bazaar: s.bazaar.as_ref().map(bazaar_to_wire),
        auction: auction_to_wire(&s.auction),
        play_time_s: s.play_time.map_or(0, |(seconds, _)| u64::from(seconds)),
        blacklist: s
            .blacklist
            .iter()
            .map(|e| wire::BlacklistEntryView {
                id: e.id,
                name: e.name.clone(),
            })
            .collect(),
        blacklist_reply: s.blacklist_reply,
        concierge_listing: s
            .concierge_listing
            .iter()
            .map(concierge_row_to_wire)
            .collect(),
        objective: s.objective.clone(),
        play_time_synced_unix: s.play_time.map_or(0, |(_, at)| at),

        self_fishing: s.self_fishing.map(|f| wire::SelfFishing {
            phase: f.phase,
            fish_max: f.fish.map(|p| p.stamina).unwrap_or(0),
            fish_hp: f.fish_hp,
            arrow: f.arrow.map(|a| wire::FishingArrow {
                left: a.left,
                golden: a.golden,
            }),
            size: f.size.map(|s| match s {
                crate::state::FishSize::Small => wire::FishSize::Small,
                crate::state::FishSize::Large => wire::FishSize::Large,
            }),
        }),

        self_server_status: s.presented_server_status(),
        self_frozen: s.self_frozen,
        self_charmed: s.self_charmed,
        self_hide_flag: s.self_hide_flag,
        control_lock: s.control_lock,

        self_mount: cutscene::self_mount_to_wire(s),

        event_ko_deferred: s.event_ko_deferred(),

        self_casting: s.self_casting.as_ref().map(|c| wire::SelfCasting {
            name: c.name.clone(),
            elapsed_ms: c.elapsed_ms,
            total_ms: c.total_ms,
            interrupted: c.interrupted,
        }),

        myroom: s.myroom.map(|m| wire::MyRoom {
            model: m.model,
            sub_map: m.sub_map,
        }),

        event_scene_zone: s.event_scene_zone,
        area_zone: s.area_zone,
        event_scene_sub_area: s.event_scene_sub_area,
        event_wind: s.event_wind,
        event_weather: s.event_weather,
        event_actor_flags: event_actor_flags_to_wire(s),
        event_actor_scales: s
            .event_scales
            .iter()
            .map(|(&id, &percent)| wire::EventActorScale { id, percent })
            .collect(),

        mh_2f_unlocked: s.mh_2f_unlocked,
        mh_guest: s.mh_guest,

        emote_jobs: s.emote_jobs,
        emote_chairs: s.emote_chairs,

        chat_filter_words: s.chat_filter_words,
        config_word: s.config_word,
        party_languages: s.party_languages,
        own_search_comment: s.own_search_comment.clone(),
        own_bazaar_message: s.own_bazaar_message.clone(),
        check: s.check_result.as_ref().map(check_to_wire),

        check_message: s.check_message.as_ref().map(|m| wire::CheckMessage {
            name: m.name.clone(),
            message: m.message.clone(),
        }),

        widescan: widescan_to_wire(&s.widescan),

        death_menu_offer: s.death_menu_offer.map(|offer| match offer {
            ffxi_proto::decode::DeathMenuOffer::Raise => wire::DeathMenuOffer::Raise,
            ffxi_proto::decode::DeathMenuOffer::Tractor => wire::DeathMenuOffer::Tractor,
        }),
    }
}

fn widescan_to_wire(w: &crate::state::WidescanList) -> wire::WidescanList {
    wire::WidescanList {
        entries: w
            .entries
            .iter()
            .map(|e| wire::WidescanEntry {
                act_index: e.act_index,
                level: e.level,
                kind: e.kind,
                rel_x: e.rel_x,
                rel_z: e.rel_z,
                name: e.name.clone(),
            })
            .collect(),
        tracked: w.tracked.map(|t| wire::WidescanTracked {
            act_index: t.act_index,
            x: t.x,
            y: t.y,
            z: t.z,
        }),
    }
}

fn bazaar_to_wire(b: &crate::state::BazaarView) -> wire::BazaarView {
    wire::BazaarView {
        seller_id: b.seller_id,
        seller_name: b.seller_name.clone(),
        items: b
            .items
            .iter()
            .map(|it| wire::BazaarEntry {
                index: it.index,
                item_no: it.item_no,
                quantity: it.quantity,
                price: it.price,
                tax_rate: it.tax_rate,
            })
            .collect(),
    }
}

fn history_to_wire(h: &crate::state::AuctionHistory) -> wire::AuctionHistory {
    use crate::state::AuctionHistory as H;
    let view = |h: &crate::state::AhHistoryView| wire::AhHistoryView {
        item_id: h.item_id,
        stack: h.stack,
        open_listings: h.open_listings,
        category: h.category,
        sales: h
            .sales
            .iter()
            .map(|s| wire::AhSaleView {
                price: s.price,
                sell_date: s.sell_date,
                seller: s.seller.clone(),
                buyer: s.buyer.clone(),
            })
            .collect(),
    };
    match h {
        H::Idle => wire::AuctionHistory::Idle,
        H::Pending => wire::AuctionHistory::Pending,
        H::Entries(h) => wire::AuctionHistory::Entries(view(h)),
        H::Empty(h) => wire::AuctionHistory::Empty(view(h)),
        H::Unavailable => wire::AuctionHistory::Unavailable,
    }
}

fn auction_to_wire(a: &crate::state::AuctionState) -> wire::AuctionUi {
    wire::AuctionUi {
        open: a.open,
        open_generation: a.open_generation,
        browse: a.browse.as_ref().map(|b| wire::AhCatalogView {
            category: b.category,
            total: b.total,
            listings: b
                .listings
                .iter()
                .map(|l| wire::AhListingView {
                    item_id: l.item_id,
                    singles_for_sale: l.singles_for_sale,
                    stacks_for_sale: l.stacks_for_sale,
                })
                .collect(),
        }),
        history: history_to_wire(&a.history),
        sales_status: a.sales_status.clone().map(|slot| {
            slot.map(|s| wire::AhSaleStatus {
                stat: s.stat,
                item_no: s.item_no,
                quantity: s.quantity,
                price: s.price,
                market_no: s.market_no,
                timestamp: s.timestamp,
            })
        }),
        fee_quote: a.fee_quote.map(|q| wire::AhFeeQuote {
            fee: q.fee,
            inventory_slot: q.inventory_slot,
            item_no: q.item_no,
            stack: q.stack,
            asking_price: q.asking_price,
        }),
        busy: a.busy.map(|b| match b {
            crate::state::AuctionBusy::Downloading => wire::AuctionBusy::Downloading,
            crate::state::AuctionBusy::PlacingBid => wire::AuctionBusy::PlacingBid,
        }),
    }
}

fn check_to_wire(c: &crate::state::CheckResult) -> wire::CheckResult {
    wire::CheckResult {
        target_id: c.target_id,
        equipped: c.equipped,
        equipped_augment_headers: c.equipped_augment_headers,
        main_job: c.main_job,
        sub_job: c.sub_job,
        main_job_lv: c.main_job_lv,
        sub_job_lv: c.sub_job_lv,
        master_lv: c.master_lv,
        linkshell: c.linkshell.clone(),
        linkshell_icon: c.linkshell_icon,
        ballista: c.ballista,
    }
}

/// The placed furnishings, each mannequin with its s2c 0x026 look.
fn project_furnishings(s: &SessionState) -> Vec<kuluu_snapshot::FurnishingPlacement> {
    s.furnishings
        .iter()
        .map(|placement| {
            let mut placement = *placement;
            if let Some(mannequin) = &mut placement.mannequin {
                if let Some(&(.., words)) =
                    s.mannequin_looks.iter().find(|&&(container, slot, _)| {
                        (container, slot) == (placement.container, placement.slot)
                    })
                {
                    mannequin.look = words;
                }
            }
            placement
        })
        .collect()
}

fn project_containers(s: &SessionState) -> Vec<wire::ContainerView> {
    let mut out: Vec<wire::ContainerView> = s
        .inventory
        .containers
        .iter()
        .map(|(&id, c)| wire::ContainerView {
            id,
            capacity: c.capacity as u16,
            items: c
                .slots
                .iter()
                .map(|slot| wire::InventoryItem {
                    container: id,
                    index: slot.index,
                    item_no: slot.item_no,
                    quantity: slot.quantity,
                    locked: slot.locked,
                    unselectable: slot.unselectable,
                    lock_flg: slot.lock_flg,
                    charges_remaining: slot.charges_remaining,
                    next_use_vana_ts: slot.next_use_vana_ts,
                    use_delay_end_vana_ts: slot.use_delay_end_vana_ts,
                    ready: slot.ready,
                    bazaar_price: slot.price,
                })
                .collect(),
        })
        .collect();
    out.sort_by_key(|c| c.id);
    out
}

fn resolve_equipment(s: &SessionState) -> [Option<u16>; 16] {
    let mut out = [None; 16];
    for (i, slot) in s.equipment.iter().enumerate() {
        let Some(r) = slot else { continue };
        out[i] = s
            .inventory
            .containers
            .get(&r.container)
            .and_then(|c| c.slots.iter().find(|s| s.index == r.container_index))
            .map(|s| s.item_no);
    }
    out
}

fn char_stats_to_wire(c: crate::state::CharStatsRaw) -> wire::CharStats {
    // CLISTATUS sends item level as the amount above 99 (0 = no iLv gear), so retail
    // adds 99 back for display. vendor/server/src/map/utils/charutils.cpp getItemLevelDifference.
    // The wire rule is a server contract; retail's display is unverified.
    const ILVL_BASE: u16 = 99;
    let item_level = if c.ilvl >= 1 {
        ILVL_BASE + c.ilvl as u16
    } else {
        0
    };
    wire::CharStats {
        item_level,
        str_: c.bp_base[0],
        dex: c.bp_base[1],
        vit: c.bp_base[2],
        agi: c.bp_base[3],
        int_: c.bp_base[4],
        mnd: c.bp_base[5],
        chr: c.bp_base[6],
        hp_max: c.hp_max,
        mp_max: c.mp_max,
        attack: c.attack,
        defense: c.defense,
        bonus: c.bonus,
        resist: c.resist,
        exp: c.exp,
        exp_next: c.exp_next,
        su_level: c.su_level,
        nation: c.nation,
        rank: c.rank,
        title_id: c.title_id,
        rank_points: c.rank_points,
        home_point_zone: c.home_point_zone,
        mastery_job: c.mastery_job,
        master_level: c.master_level,
        mastery_flags: c.mastery_flags,
        exemplar_points: c.exemplar_points,
        exemplar_next: c.exemplar_next,
    }
}

pub fn shop_to_wire(s: &ShopState) -> wire::ShopState {
    wire::ShopState {
        offset_index: s.offset_index,
        items: s.items.iter().map(shop_item_to_wire).collect(),
        opened: s.opened,
        list_reset: s.list_reset,
        expected_items: s.expected_items,
        complete: s.complete,
        vendor_id: s.vendor_id,
        pending_sale: s.pending_sale.as_ref().map(|p| wire::ShopSale {
            item_index: p.item_index,
            item_no: p.item_no,
            unit_price: p.unit_price,
            count: p.count,
        }),
        guild: s.guild.as_ref().map(|g| wire::GuildShop {
            stock: g
                .stock
                .iter()
                .map(|w| wire::GuildWare {
                    item_no: w.item_no,
                    count: w.count,
                    max: w.max,
                    price: w.price,
                })
                .collect(),
            complete: g.complete,
            sell: g.sell.iter().map(wire::GuildWare::from).collect(),
            sell_complete: g.sell_complete,
        }),
    }
}

pub fn shop_item_to_wire(i: &ShopItem) -> wire::ShopItem {
    wire::ShopItem {
        price: i.price,
        item_no: i.item_no,
        shop_index: i.shop_index,
        skill: i.skill,
        guild_info: i.guild_info,
    }
}

fn concierge_row_to_wire(
    e: &ffxi_proto::linkshell_concierge::ConciergeEntry,
) -> wire::ConciergeListingRow {
    use ffxi_proto::linkshell_concierge::ConciergeLanguage;
    wire::ConciergeListingRow {
        slot: e.slot,
        group_id: e.group_id,
        name: e.name.clone(),
        color: e.color,
        language: e.language.map(|l| match l {
            ConciergeLanguage::Japanese => wire::ConciergeLanguageView::Japanese,
            ConciergeLanguage::English => wire::ConciergeLanguageView::English,
            ConciergeLanguage::Other => wire::ConciergeLanguageView::Other,
        }),
        members_left: e.members_left,
    }
}

pub fn dialog_to_wire(d: &DialogState) -> wire::DialogState {
    wire::DialogState {
        event_id: d.event_id,
        npc_id: d.npc_id,
        npc_name: d.npc_name.clone(),
        act_index: d.act_index,
        event_num: d.event_num,
        event_para: d.event_para,
        mode: d.mode,
        event_num2: d.event_num2,
        event_para2: d.event_para2,
        strings: d.strings.clone(),
        nums: d.nums.clone(),
        prompt: d.prompt.clone(),
        choices: d.choices.clone(),
        text_entry: d.text_entry,
        text_max_len: d.text_max_len,
        concierge_list: d.concierge_list,
        area_picker: d.area_picker.clone(),
        grid: d.grid.as_ref().map(grid_to_wire),
        cancel_armed: d.cancel_armed,
        speaker_index: d.speaker_index,
        contains_item: d.contains_item,
        auto_advance: d.auto_advance,
        placement: d.placement,
        default_choice: d.default_choice,
        query_serial: d.query_serial,
        item_rows: d.item_rows.clone(),
        item_card: d.item_card,
        maze_view: d.maze_view,
        choice_item_tags: d.choice_item_tags.clone(),
        prompt_item_tag: d.prompt_item_tag,
        choice_colors: d.choice_colors.clone(),
        prompt_colors: d.prompt_colors.clone(),
        map_rows: d
            .map_rows
            .iter()
            .map(|row| {
                row.map(|marker| kuluu_snapshot::EventMapMarker {
                    category: marker.category,
                    id: marker.id,
                })
            })
            .collect(),
    }
}

fn delivery_box_to_wire(d: &crate::state::DeliveryBoxState) -> Option<wire::DeliveryBoxState> {
    let box_no = d.open?;
    Some(wire::DeliveryBoxState {
        box_no: match box_no {
            crate::state::DeliveryBoxNo::Incoming => wire::DeliveryBoxNo::Incoming,
            crate::state::DeliveryBoxNo::Outgoing => wire::DeliveryBoxNo::Outgoing,
        },
        slots: d
            .slots
            .iter()
            .map(|cell| {
                cell.as_ref().map(|item| wire::DeliverySlot {
                    item_no: item.item_no,
                    quantity: item.quantity,
                    counterpart: item.counterpart.clone(),
                    stat: item.stat,
                    sale: item.sale.map(|sale| wire::DeliverySale {
                        item_no: sale.item_no,
                        count: sale.count,
                    }),
                })
            })
            .collect(),
        queued: d.queued,
        recipient: d.recipient.clone(),
        recipient_status: match d.recipient_status {
            crate::state::RecipientStatus::Unset => wire::RecipientStatus::Unset,
            crate::state::RecipientStatus::Pending => wire::RecipientStatus::Pending,
            crate::state::RecipientStatus::Ok { same_account } => {
                wire::RecipientStatus::Ok { same_account }
            }
            crate::state::RecipientStatus::NoSuchChar => wire::RecipientStatus::NoSuchChar,
        },
        recipient_checks: d.recipient_checks,
    })
}

fn grid_to_wire(g: &crate::state::DialogGrid) -> wire::DialogGrid {
    wire::DialogGrid {
        cols: g.cols,
        rows: g.rows,
        cells: g
            .cells
            .iter()
            .map(|c| wire::DialogGridCell {
                choice: c.choice,
                item_no: c.item_no,
                quantity: c.quantity,
                sent: c.sent,
            })
            .collect(),
    }
}

pub fn event_to_viewer_event(ev: AgentEvent) -> Option<wire::ViewerEvent> {
    match ev {
        AgentEvent::ZoneChanged { from, to, .. } => {
            Some(wire::ViewerEvent::ZoneChanged { from, to })
        }
        AgentEvent::EntityRemoved { id } => Some(wire::ViewerEvent::EntityRemoved { id }),
        AgentEvent::Disconnected { reason } => Some(wire::ViewerEvent::Disconnected { reason }),
        AgentEvent::LowHp { pct } => Some(wire::ViewerEvent::LowHp { pct }),
        AgentEvent::EngagedBy { entity_id } => Some(wire::ViewerEvent::EngagedBy { entity_id }),
        AgentEvent::TargetChanged { target_id } => {
            Some(wire::ViewerEvent::TargetChanged { target_id })
        }
        AgentEvent::StyleLockSet { on } => Some(wire::ViewerEvent::StyleLockSet { on }),
        AgentEvent::TellReceived { from, text } => {
            Some(wire::ViewerEvent::TellReceived { from, text })
        }
        AgentEvent::PartyInvitation {
            from: Some(_),
            alliance: false,
        } => Some(wire::ViewerEvent::PartyInvitationCue),
        AgentEvent::PartyCallCue {
            variant,
            kind,
            sender,
        } => Some(wire::ViewerEvent::PartyCallCue {
            variant,
            kind,
            sender,
        }),
        AgentEvent::Reconnected { downtime_ms } => {
            Some(wire::ViewerEvent::Reconnected { downtime_ms })
        }
        AgentEvent::MusicChanged { slot, track_id } => {
            Some(wire::ViewerEvent::MusicChanged { slot, track_id })
        }
        AgentEvent::MusicVolumeChanged {
            slot,
            volume,
            fade_frames,
        } => Some(wire::ViewerEvent::MusicVolumeChanged {
            slot,
            volume,
            fade_frames,
        }),
        AgentEvent::EventMusicRestart => Some(wire::ViewerEvent::EventMusicRestart),
        AgentEvent::EventSoundVolume {
            mask,
            permille,
            fade_frames,
        } => Some(wire::ViewerEvent::EventSoundVolume {
            mask,
            permille,
            fade_frames,
        }),
        AgentEvent::LevelUp { player_id } => Some(wire::ViewerEvent::LevelUp { player_id }),
        AgentEvent::MessageSound { se_id } => Some(wire::ViewerEvent::MessageSound { se_id }),
        AgentEvent::EventActorPlaced {
            id,
            position,
            heading,
        } => Some(wire::ViewerEvent::EventActorPlaced {
            id,
            pos: vec3_to_wire(position),
            heading,
        }),
        AgentEvent::SkillLevelUp { skill_id, level } => {
            Some(wire::ViewerEvent::SkillLevelUp { skill_id, level })
        }
        AgentEvent::ForcedMove { mode, target, .. } => Some(wire::ViewerEvent::SelfRepositioned {
            pos: position_to_wire(target).pos,
            heading: target.heading,
            reseat_camera: ffxi_proto::decode::PosMode::raw_reseats_camera(mode),
        }),
        AgentEvent::ZoneLineEntered { line_id } => {
            Some(wire::ViewerEvent::ZoneLineEntered { line_id })
        }
        AgentEvent::ZoneLineRefused => Some(wire::ViewerEvent::ZoneLineRefused),
        AgentEvent::MapGroupMember { id, zone, pos } => Some(wire::ViewerEvent::MapGroupMember {
            id,
            zone,
            pos: vec3_to_wire(pos),
        }),
        AgentEvent::MogHouseExitRequested => Some(wire::ViewerEvent::MogHouseExitRequested),
        AgentEvent::GmTellPrompt { prompt } => Some(wire::ViewerEvent::GmTellPrompt(prompt)),
        AgentEvent::Knockbacks { actor_id, hits } => Some(wire::ViewerEvent::Knockbacks {
            actor_id,
            hits: hits.iter().map(|h| (h.target_id, h.level)).collect(),
        }),
        AgentEvent::CombatPopups {
            actor_id,
            action_kind,
            results,
        } => Some(wire::ViewerEvent::CombatPopups {
            actor_id,
            action_kind,
            results,
        }),
        AgentEvent::FollowUpSwings {
            actor_id,
            target_id,
            swings,
        } => Some(wire::ViewerEvent::FollowUpSwings {
            actor_id,
            target_id,
            swings,
        }),
        AgentEvent::ActionTargets { actor_id, targets } => {
            Some(wire::ViewerEvent::ActionTargets { actor_id, targets })
        }
        AgentEvent::ResultReactions { actor_id, swings } => {
            Some(wire::ViewerEvent::ResultReactions { actor_id, swings })
        }
        AgentEvent::AdditionalEffect(effect) => Some(wire::ViewerEvent::AdditionalEffect {
            actor_id: effect.actor_id,
            target_id: effect.target_id,
            kind: effect.kind,
        }),
        AgentEvent::ActionStarted {
            actor_id,
            action_id,
            action_kind,
            target_id,
            result,
            animation,
            outcome,
            first_value,
            first_resolution,
        } => Some(wire::ViewerEvent::ActionStarted {
            actor_id,
            action_id,
            action_kind,
            target_id,
            // The swing pair stays raw: the snapshot's `result` is basic-attack-only, and the
            // typed resolution rides in `outcome`.
            // ffxi-proto/src/melee.rs
            result: result.map(|r| (r.resolution.to_wire(), r.animation.to_wire())),
            animation,
            outcome: outcome.map(ffxi_proto::melee::ResultOutcome::to_wire),
            first_value,
            first_resolution,
        }),
        AgentEvent::EntityEmoted {
            actor_id,
            target_id,
            emote_id,
            param,
            mode,
            event_actor,
            ..
        } => Some(wire::ViewerEvent::EntityEmoted {
            actor_id,
            target_id,
            emote_id,
            param,
            mode,
            event_actor: event_actor.map(cutscene_actor_to_wire),
        }),
        AgentEvent::EntityJumped { actor_id } => Some(wire::ViewerEvent::EntityJumped { actor_id }),
        AgentEvent::ZoneRoutineStart { key, zone_id } => {
            Some(wire::ViewerEvent::ZoneRoutineStarted { key, zone_id })
        }
        AgentEvent::ActorRoutineStart {
            caster_id,
            target_id,
            key,
            zone_id,
            zone_dat,
        } => Some(wire::ViewerEvent::ActorRoutineStarted {
            actor_id: caster_id,
            target_id,
            key,
            zone_id,
            zone_dat,
        }),
        AgentEvent::ActorPop { actor_id, routine } => {
            Some(wire::ViewerEvent::ActorPopped { actor_id, routine })
        }
        AgentEvent::ChocoboDigStart { actor_id } => {
            Some(wire::ViewerEvent::ChocoboDigStarted { actor_id })
        }
        AgentEvent::MagicRoutineStart {
            caster_id,
            target_id,
            kind,
            file_num,
        } => Some(wire::ViewerEvent::ActorMagicCast {
            actor_id: caster_id,
            target_id,
            kind,
            file_num,
        }),
        AgentEvent::SynthesisEffectStart {
            actor_id,
            effect,
            kind,
            timer,
        } => Some(wire::ViewerEvent::SynthesisEffectStarted {
            actor_id,
            effect,
            kind,
            timer,
        }),
        AgentEvent::MoogleJobMenuOpened => Some(wire::ViewerEvent::MoogleJobMenuOpened),
        AgentEvent::JobChangeEffectStart { player_id } => {
            Some(wire::ViewerEvent::JobChangeEffectStarted { player_id })
        }
        AgentEvent::VanaTimeSynced { game_time } => {
            Some(wire::ViewerEvent::VanaTimeSynced { game_time })
        }
        AgentEvent::AuctionMenuOpened => Some(wire::ViewerEvent::AuctionMenuOpened),
        AgentEvent::AuctionBidResult {
            ok,
            item_no,
            price,
            quantity,
            ..
        } => Some(wire::ViewerEvent::AuctionBidResult {
            ok,
            item_no,
            price,
            quantity,
        }),
        AgentEvent::AuctionSellResult { ok, .. } => {
            Some(wire::ViewerEvent::AuctionSellResult { ok })
        }
        AgentEvent::AuctionSellQuote {
            quote: None,
            result,
        } => Some(wire::ViewerEvent::AuctionSellRefused { result }),
        AgentEvent::AuctionCancelResult { slot, ok, .. } => {
            Some(wire::ViewerEvent::AuctionCancelResult { slot, ok })
        }
        AgentEvent::CutsceneStarted { event_id } => {
            Some(wire::ViewerEvent::CutsceneStarted { event_id })
        }
        AgentEvent::CutsceneCue { cue } => Some(wire::ViewerEvent::Cutscene {
            cue: cutscene_cue_to_wire(cue),
        }),
        AgentEvent::CutsceneEnded => Some(wire::ViewerEvent::CutsceneEnded),
        AgentEvent::MapOpen {
            map_id,
            submap,
            tutorial,
        } => Some(match submap {
            Some(submap) => wire::ViewerEvent::MapOpenOnSubmap {
                map_id,
                submap,
                tutorial,
            },
            None => wire::ViewerEvent::MapOpen { map_id, tutorial },
        }),
        AgentEvent::MapMarkerPlaced {
            map_id,
            slot,
            x_milli,
            y_milli,
            label,
        } => Some(match slot {
            Some(slot) => wire::ViewerEvent::MapMarkerInSlot {
                map_id,
                slot,
                x_milli,
                y_milli,
                label,
            },
            None => wire::ViewerEvent::MapMarkerPlaced {
                map_id,
                x_milli,
                y_milli,
                label,
            },
        }),
        AgentEvent::MapClosed => Some(wire::ViewerEvent::MapClosed),
        AgentEvent::MapMarkerRemoved { map_id, slot } => {
            Some(wire::ViewerEvent::MapMarkerRemoved { map_id, slot })
        }
        AgentEvent::MapPageLoaded { map_id } => Some(wire::ViewerEvent::MapPageLoaded { map_id }),
        AgentEvent::MapViewSet(view) => Some(wire::ViewerEvent::MapViewSet(view)),
        AgentEvent::EventTimerSet { units } => Some(wire::ViewerEvent::EventTimerSet { units }),
        AgentEvent::EventQueryConfirmSet(mode) => {
            Some(wire::ViewerEvent::EventQueryConfirmSet(mode))
        }

        _ => None,
    }
}

pub fn stage_to_wire(s: Stage) -> wire::Stage {
    match s {
        Stage::Idle => wire::Stage::Idle,
        Stage::Authenticating => wire::Stage::Authenticating,
        Stage::LobbyHandshake => wire::Stage::LobbyHandshake,
        Stage::MapBootstrap => wire::Stage::MapBootstrap,
        Stage::Zoning => wire::Stage::Zoning,
        Stage::InZone => wire::Stage::InZone,
        Stage::Disconnected => wire::Stage::Disconnected,
    }
}

pub fn position_to_wire(p: Position) -> wire::Position {
    wire::Position {
        pos: vec3_to_wire(p.pos),
        heading: p.heading,
        speed: p.speed,
        speed_base: p.speed_base,
    }
}

pub fn look_to_wire(l: ffxi_proto::decode::LookData) -> wire::EntityLook {
    use ffxi_proto::decode::{DoorId, LookData};
    match l {
        LookData::Standard { modelid } => wire::EntityLook::Standard { modelid },
        LookData::Appearance { modelid } => wire::EntityLook::Appearance { modelid },
        LookData::InitializedAppearance { modelid } => {
            wire::EntityLook::InitializedAppearance { modelid }
        }
        LookData::Equipped {
            face,
            race,
            head,
            body,
            hands,
            legs,
            feet,
            main,
            sub,
            ranged,
        } => wire::EntityLook::Equipped {
            face,
            race,
            head,
            body,
            hands,
            legs,
            feet,
            main,
            sub,
            ranged,
        },
        LookData::Door { size, door_id } => wire::EntityLook::Door {
            size,
            door_id: door_id.map(DoorId::bytes),
        },
        LookData::Transport {
            size,
            model_id,
            animation_start,
            travel_secs,
        } => wire::EntityLook::Transport {
            size,
            model_id,
            animation_start,
            travel_secs,
        },
    }
}

pub fn vec3_to_wire(v: Vec3) -> wire::Vec3 {
    wire::Vec3 {
        x: v.x,
        y: v.y,
        z: v.z,
    }
}

/// The mount an entity is riding. The status byte alone decides chocobo or
/// mount: FFXiMain.dll 30261102_0 tests status 5 for the chocobo (VA 0x10095680)
/// and 0x55 for any other mount (VA 0x100956A0), and never reads the mount index
/// to choose between them. The index only names which mount, and it keeps its
/// last value after a dismount.
pub fn mount_to_wire(animation: u8, mount_id: u8) -> Option<wire::Mount> {
    use ffxi_proto::decode::animation::{CHOCOBO, MOUNT};
    match animation {
        CHOCOBO => Some(wire::Mount::Chocobo {
            // The colour lives in CustomProperties, which 0x037 has no room for
            // and which only a Personal Chocobo ever sets; a rented one is yellow.
            colour: wire::ChocoboColour::default(),
        }),
        MOUNT => Some(wire::Mount::Other { mount_id }),
        _ => None,
    }
}

/// The mount of a rider whose chocobo words name a personal chocobo's parts.
pub(crate) fn personal_chocobo_mount(
    words: ffxi_proto::decode::ChocoboWords,
) -> Option<wire::Mount> {
    words
        .personal_parts()
        .map(|parts| wire::Mount::PersonalChocobo {
            race: parts.race,
            models: parts.models,
        })
}

/// Puts `parts` on a rider the status byte has on a chocobo.
fn with_personal_parts(
    mount: Option<wire::Mount>,
    parts: Option<wire::Mount>,
) -> Option<wire::Mount> {
    match (mount, parts) {
        (Some(wire::Mount::Chocobo { .. }), Some(parts)) => Some(parts),
        (mount, _) => mount,
    }
}

/// The mount an event status write puts an NPC on. A status 5 write without
/// part words gives the yellow chocobo with its default parts.
pub(crate) fn event_mount_to_wire(status: u8, mount_id: Option<u16>) -> Option<wire::Mount> {
    const YELLOW_RACE: u8 = 32;
    let mount_id = mount_id.unwrap_or(0).min(u16::from(u8::MAX)) as u8;
    match mount_to_wire(status, mount_id)? {
        wire::Mount::Chocobo { .. } => Some(wire::Mount::EventChocobo {
            race: YELLOW_RACE,
            models: [0; 5],
        }),
        mount => Some(mount),
    }
}

/// The wire spelling of a Costume model id: 0 is no costume.
fn costume_to_wire(model: u16) -> Option<u16> {
    (model != 0).then_some(model)
}

/// The event flag bits, plus the server look of each actor an event look replaces.
fn event_actor_flags_to_wire(s: &SessionState) -> Vec<wire::EventActorFlags> {
    let mut flags = s.event_actor_flags.clone();
    for &id in s
        .event_looks
        .keys()
        .chain(s.overwritten_server_looks.keys())
    {
        let entity_look = || s.entities.get(*s.entity_index.get(&id)?)?.look;
        let server_look = s
            .overwritten_server_looks
            .get(&id)
            .copied()
            .or_else(entity_look);
        flags
            .entry(id)
            .or_insert_with(|| wire::EventActorFlags {
                id,
                ..Default::default()
            })
            .server_look = server_look.map(look_to_wire);
    }
    flags.into_values().collect()
}

/// [`entity_to_wire`] plus the facts the session holds outside the entity record.
pub fn entity_to_wire_in(s: &SessionState, e: &Entity) -> wire::Entity {
    let mut wire = entity_to_wire(e);
    if let Some(&look) = s.event_looks.get(&e.id) {
        wire.look = Some(look_to_wire(look));
    }
    wire.mount = with_personal_parts(wire.mount, s.chocobo_mounts.get(&e.id).copied());
    if let Some(&mount) = s.event_mounts.get(&e.id) {
        wire.mount = mount;
    }
    if s.char_id == Some(e.id) {
        wire.costume = costume_to_wire(s.self_costume);
        // The own character gets no 0x00D General block, so its monster
        // marker comes from the record behind the snapshot's `self_monster`.
        // The server sends that record for any job.
        wire.monstrosity |= kuluu_snapshot::shows_monster_plate(s.received_clistatus_main_job)
            && crate::self_monster::self_monster(&s.monstrosity).is_some();
    }
    wire.char_flags.visibility_listed = s
        .visibility_list
        .as_ref()
        .is_some_and(|ids| ids.contains(&e.id));
    // The server reports the own seek state only in the config word, not in
    // a self entity update. Autogroup does not change the own nameplate.
    if s.char_id == Some(e.id) {
        if let Some(word) = s.config_word {
            wire.char_flags.lfg = word & crate::state::ConfigFlag::Seek.bits() != 0;
        }
    }
    wire
}

pub fn entity_to_wire(e: &Entity) -> wire::Entity {
    wire::Entity {
        id: e.id,
        act_index: e.act_index,
        kind: kind_to_wire(e.kind),
        name: e.name.clone(),
        pos: vec3_to_wire(e.pos),
        heading: e.heading,
        hp_pct: e.hp_pct,
        bt_target_id: e.bt_target_id,
        face_target: e.face_target,
        position_update: e.position_update,
        name_vis: e.name_vis,
        claim_id: e.claim_id,
        speed: e.speed,
        speed_base: e.speed_base,
        look: e.look.map(look_to_wire),
        animation: e.npc_state.map(|s| s.animation).unwrap_or_default(),
        animationsub: e.npc_state.map(|s| s.animationsub).unwrap_or_default(),
        mount: mount_to_wire(
            e.npc_state.map(|s| s.animation).unwrap_or_default(),
            e.mount_id.unwrap_or_default(),
        ),
        status: e.status,
        char_flags: e.char_flags.map(char_flags_to_wire).unwrap_or_default(),
        // Preserved across non-General updates in state.rs, so this is always the
        // last General-block value; default to not-a-monstrosity before it arrives.
        monstrosity: e.monstrosity.is_some_and(|plate| plate.is_monstrosity()),
        monster_name: e.monstrosity.and_then(|plate| {
            Some(wire::MonsterPartyName {
                species: plate.species()?,
                words: plate.name_words,
            })
        }),
        costume: costume_to_wire(e.costume.unwrap_or(0)),
    }
}

pub fn char_flags_to_wire(f: ffxi_proto::decode::CharFlags) -> wire::CharFlags {
    wire::CharFlags {
        monster: f.monster,
        lfg: f.lfg,
        anonymous: f.anonymous,
        yell: f.yell,
        away: f.away,
        play_online: f.play_online,
        linkshell: f.linkshell,
        linkdead: f.linkdead,
        gm_level: f.gm_level,
        bazaar: f.bazaar,
        graph_size: f.graph_size,
        npc_motion: f.npc_motion,
        motion_variant_two: f.motion_variant_two,
        linkshell_color: f.linkshell_color,
        no_ground_shadow: f.no_ground_shadow,
        charm: f.charm,
        gm_icon: f.gm_icon,
        auto_party: f.auto_party,
        // Set from the session's visibility list by `entity_to_wire_in`.
        visibility_listed: false,
        trust: f.trust,
        lfg_master: f.lfg_master,
        pet: f.pet,
        allegiance: f.allegiance,
        ballista_info: f.ballista_info,
        team_word: f.team_word,
        level_sync: f.level_sync,
        new_character: f.new_character,
        mentor: f.mentor,
        job_master_display: f.job_master_display,
        invis: f.invis,
        untargetable: f.untargetable,
        special_spawn: f.special_spawn,
        no_turn_routine: f.no_turn_routine,
        npc_away_sub: f.npc_away_sub,
    }
}

pub fn kind_to_wire(k: EntityKind) -> wire::EntityKind {
    match k {
        EntityKind::Pc => wire::EntityKind::Pc,
        EntityKind::Npc => wire::EntityKind::Npc,
        EntityKind::Mob => wire::EntityKind::Mob,
        EntityKind::Pet => wire::EntityKind::Pet,
        EntityKind::Other => wire::EntityKind::Other,
    }
}

pub fn chat_to_wire(c: &ChatLine) -> wire::ChatLine {
    wire::ChatLine {
        spans: c
            .spans
            .iter()
            .map(|s| wire::ChatSpan {
                text: s.text.clone(),
                kind: span_kind_to_wire(s.kind),
            })
            .collect(),
        channel: channel_to_wire(c.channel),
        sender: c.sender.clone(),
        text: c.text.clone(),
        server_ts: c.server_ts,

        local_seq: 0,
        stamp: String::new(),
        relation: c.relation,
        result: c.result,
        battle: c.battle,
    }
}

fn treasure_slot_to_wire(s: &crate::state::TreasurePoolSlot) -> wire::TreasurePoolSlot {
    use crate::state::TreasureEntry as E;
    wire::TreasurePoolSlot {
        slot: s.slot,
        item_id: s.item_id,
        item_name: s.item_name.clone(),
        count: s.count,
        dropper: s.dropper.clone(),
        own_entry: match s.own_entry {
            E::None => wire::TreasureEntry::None,
            E::Passed => wire::TreasureEntry::Passed,
            E::Lotted => wire::TreasureEntry::Lotted,
        },
        own_lot: s.own_lot,
        winner: s.winner.clone(),
        winner_lot: s.winner_lot,
        decisions: s
            .decisions
            .iter()
            .map(|d| wire::TreasureDecision {
                name: d.name.clone(),
                lot: d.lot,
            })
            .collect(),
    }
}

fn span_kind_to_wire(k: crate::state::ChatSpanKind) -> wire::ChatSpanKind {
    use crate::state::ChatSpanKind as K;
    match k {
        K::Text => wire::ChatSpanKind::Text,
        K::Item => wire::ChatSpanKind::Item,
        K::KeyItem => wire::ChatSpanKind::KeyItem,
        K::Highlight => wire::ChatSpanKind::Highlight,
        K::PlayerName => wire::ChatSpanKind::PlayerName,
        K::Objective => wire::ChatSpanKind::Objective,
    }
}

pub fn channel_to_wire(c: ChatChannel) -> wire::ChatChannel {
    match c {
        ChatChannel::Say => wire::ChatChannel::Say,
        ChatChannel::Shout => wire::ChatChannel::Shout,
        ChatChannel::Tell => wire::ChatChannel::Tell,
        ChatChannel::Party => wire::ChatChannel::Party,
        ChatChannel::Linkshell => wire::ChatChannel::Linkshell,
        ChatChannel::Linkshell2 => wire::ChatChannel::Linkshell2,
        ChatChannel::AssistJ => wire::ChatChannel::AssistJ,
        ChatChannel::AssistE => wire::ChatChannel::AssistE,
        ChatChannel::Yell => wire::ChatChannel::Yell,
        ChatChannel::Unity => wire::ChatChannel::Unity,
        ChatChannel::System => wire::ChatChannel::System,
        ChatChannel::Other => wire::ChatChannel::Other,
        ChatChannel::Battle => wire::ChatChannel::Battle,
        ChatChannel::Debug => wire::ChatChannel::Debug,
        ChatChannel::Emote => wire::ChatChannel::Emote,
        ChatChannel::ServerMessage => wire::ChatChannel::ServerMessage,
        ChatChannel::Area => wire::ChatChannel::Area,
        ChatChannel::GameMessage { log_mode } => wire::ChatChannel::GameMessage { log_mode },
    }
}

pub fn party_member_list_to_wire(
    list: &crate::state::PartyMemberList,
) -> wire::PartyMemberListView {
    use crate::state::PartyMemberList;
    use ffxi_proto::search::player_flag;
    use wire::PartyMemberListState as State;
    let (state, rows) = match list {
        PartyMemberList::Idle => (State::Idle, Vec::new()),
        PartyMemberList::Pending { .. } => (State::Pending, Vec::new()),
        PartyMemberList::Unavailable { .. } => (State::Unavailable, Vec::new()),
        PartyMemberList::Rows { members, .. } => (
            State::Rows,
            members
                .iter()
                .map(|m| wire::PartyMemberListRow {
                    name: m.name.clone(),
                    leader: m.has_flag(player_flag::PARTY_LEADER),
                    anonymous: m.has_flag(player_flag::ANONYMOUS),
                    jobs: m.jobs.map(|j| (j.main, j.sub)),
                    levels: m.levels.map(|l| (l.main, l.sub)),
                    race: m.race,
                    nation: m.nation,
                    rank: m.rank,
                    id: m.id,
                    comment: m.comment(),
                })
                .collect(),
        ),
    };
    wire::PartyMemberListView { state, rows }
}

pub fn player_search_to_wire(search: &crate::state::PlayerSearch) -> wire::PlayerSearchView {
    use crate::state::PlayerSearch;
    use ffxi_proto::search::player_flag;
    use wire::PlayerSearchState as State;
    let (state, revision, scope, total, players) = match search {
        PlayerSearch::Idle => (State::Idle, 0, Default::default(), 0, &[][..]),
        PlayerSearch::Pending { revision, scope } => {
            (State::Pending, *revision, *scope, 0, &[][..])
        }
        PlayerSearch::Unavailable { revision, scope } => {
            (State::Unavailable, *revision, *scope, 0, &[][..])
        }
        PlayerSearch::Rows {
            revision,
            scope,
            total,
            players,
        } => (State::Rows, *revision, *scope, *total, &players[..]),
    };
    wire::PlayerSearchView {
        state,
        revision,
        scope,
        total,
        rows: players
            .iter()
            .map(|p| wire::PlayerSearchRow {
                name: p.name.clone(),
                zone: p.zone,
                anonymous: p.has_flag(player_flag::ANONYMOUS),
                jobs: p.jobs.map(|j| (j.main, j.sub)),
                levels: p.levels.map(|l| (l.main, l.sub)),
                race: p.race,
                nation: p.nation,
                nation_rank: p.rank,
                seeking: p.has_flag(player_flag::SEEKING_PARTY),
                auto_party: p.has_flag(player_flag::AUTO_PARTY),
                mentor: p.has_flag(player_flag::MENTOR),
                away: p.has_flag(player_flag::AWAY),
                languages: p.languages,
                id: p.id,
                comment: p.comment(),
            })
            .collect(),
    }
}

pub fn linkshell_roster_to_wire(list: &crate::state::LinkshellRoster) -> wire::LinkshellRosterView {
    use crate::state::LinkshellRoster;
    use ffxi_proto::search::player_flag;
    use wire::LinkshellRosterState as State;
    let (state, shell_id, request, rows) = match list {
        LinkshellRoster::Idle => (State::Idle, 0, 0, Vec::new()),
        LinkshellRoster::Pending { shell_id, request } => {
            (State::Pending, *shell_id, *request, Vec::new())
        }
        LinkshellRoster::Unavailable { shell_id, request } => {
            (State::Unavailable, *shell_id, *request, Vec::new())
        }
        LinkshellRoster::Rows {
            shell_id,
            request,
            members,
        } => (
            State::Rows,
            *shell_id,
            *request,
            members
                .iter()
                .map(|m| wire::LinkshellRosterRow {
                    id: m.id,
                    name: m.name.clone(),
                    zone: m.zone,
                    anonymous: m.has_flag(player_flag::ANONYMOUS),
                    jobs: m.jobs.map(|j| (j.main, j.sub)),
                    levels: m.levels.map(|l| (l.main, l.sub)),
                    race: m.race,
                    nation: m.nation,
                    nation_rank: m.rank,
                    linkshell_rank: m.linkshell_rank(*shell_id),
                    in_party: m.has_flag(player_flag::IN_PARTY),
                    party_leader: m.has_flag(player_flag::PARTY_LEADER),
                })
                .collect(),
        ),
    };
    wire::LinkshellRosterView {
        state,
        shell_id,
        request,
        rows,
    }
}

pub fn party_to_wire(m: &PartyMember) -> wire::PartyMember {
    wire::PartyMember {
        id: m.id,
        act_index: m.act_index,
        name: m.name.clone(),
        hp: m.hp,
        mp: m.mp,
        tp: m.tp,
        hp_pct: m.hp_pct,
        mp_pct: m.mp_pct,
        zone_no: m.zone_no,
        main_job: m.main_job,
        main_job_lv: m.main_job_lv,
        sub_job: m.sub_job,
        sub_job_lv: m.sub_job_lv,
        is_party_leader: m.is_party_leader,
        is_alliance_leader: m.is_alliance_leader,
        party_no: m.party_no,
        in_mog_house: m.in_mog_house,
        is_level_sync: m.is_level_sync,
    }
}

pub fn net_stats_to_wire(n: &crate::state::NetStats) -> wire::NetStats {
    wire::NetStats {
        send_bps: n.send_bps,
        recv_bps: n.recv_bps,
        send_health: n.send_health,
        recv_health: n.recv_health,
    }
}

#[cfg(test)]
mod net_stats_tests {
    use super::*;

    #[test]
    fn no_sample_and_measured_zero_stay_distinct_in_the_snapshot() {
        let state = crate::state::SessionState::default();
        let snap = state_to_snapshot(&state);
        let value = serde_json::to_value(snap.net_stats).unwrap();
        assert!(value["send_health"].is_null());
        assert!(value["recv_health"].is_null());

        let mut state = crate::state::SessionState::default();
        state.net_stats = crate::state::NetStats {
            send_bps: 0,
            recv_bps: 0,
            send_health: Some(0),
            recv_health: Some(0),
        };
        let value = serde_json::to_value(state_to_snapshot(&state).net_stats).unwrap();
        assert_eq!(value["send_health"], 0);
        assert_eq!(value["recv_health"], 0);
    }
}

pub fn diagnostics_to_wire(d: &Diagnostics) -> wire::Diagnostics {
    wire::Diagnostics {
        stage: d.stage.map(stage_to_wire),
        blowfish_status: d.blowfish_status.map(blowfish_to_wire),
        sync_in: d.sync_in,
        sync_out: d.sync_out,
        last_server_packet_age_ms: d.last_server_packet_age_ms,
        map_server_addr: d.map_server_addr.clone(),
    }
}

pub fn blowfish_to_wire(b: BlowfishStatus) -> wire::BlowfishStatus {
    match b {
        BlowfishStatus::Waiting => wire::BlowfishStatus::Waiting,
        BlowfishStatus::Sent => wire::BlowfishStatus::Sent,
        BlowfishStatus::Accepted => wire::BlowfishStatus::Accepted,
        BlowfishStatus::PendingZone => wire::BlowfishStatus::PendingZone,
    }
}

pub fn goal_to_wire(g: &ReactorGoalSnapshot) -> wire::ReactorGoal {
    match *g {
        ReactorGoalSnapshot::Idle => wire::ReactorGoal::Idle,
        ReactorGoalSnapshot::Following {
            target_id,
            distance,
        } => wire::ReactorGoal::Following {
            target_id,
            distance,
        },
        ReactorGoalSnapshot::Engaged {
            target_id,
            attack_issued,
        } => wire::ReactorGoal::Engaged {
            target_id,
            attack_issued,
        },
        ReactorGoalSnapshot::Engaging {
            target_id,
            attack_issued,
        } => wire::ReactorGoal::Engaging {
            target_id,
            attack_issued,
        },
        ReactorGoalSnapshot::Pathing {
            x,
            y,
            z,
            waypoints_remaining,
        } => wire::ReactorGoal::Pathing {
            x,
            y,
            z,
            waypoints_remaining,
        },
        ReactorGoalSnapshot::Banking {
            threshold,
            mog_house_zoneline,
        } => wire::ReactorGoal::Banking {
            threshold,
            mog_house_zoneline,
        },
    }
}

pub fn reconnect_to_wire(r: &ReconnectInfo) -> wire::ReconnectInfo {
    wire::ReconnectInfo {
        downtime_ms: r.downtime_ms,
        at_unix_ms: r.at_unix_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_map_wire_preserves_authored_and_unknown_fields() {
        let open = serde_json::json!({"map_id": 234, "tutorial": true});
        let marker = serde_json::json!({"map_id": 234, "x_milli": -40211, "y_milli": -8110, "label": "Arva"});
        for (agent_type, old_type, new_type, payload, key, value) in [
            ("map_open", "MapOpen", "MapOpenOnSubmap", open, "submap", -1),
            (
                "map_marker_placed",
                "MapMarkerPlaced",
                "MapMarkerInSlot",
                marker,
                "slot",
                7,
            ),
        ] {
            for present in [false, true] {
                let mut fields = payload.clone();
                if present {
                    fields[key] = value.into();
                }
                let viewer_type = if present { new_type } else { old_type };
                let expected = serde_json::json!({(viewer_type): fields});
                let decoded: wire::ViewerEvent = serde_json::from_value(expected.clone()).unwrap();
                assert_eq!(serde_json::to_value(decoded).unwrap(), expected);

                fields["type"] = agent_type.into();
                let agent: AgentEvent = serde_json::from_value(fields).unwrap();
                let viewer = event_to_viewer_event(agent).unwrap();
                assert_eq!(serde_json::to_value(viewer).unwrap(), expected);
            }
        }
    }

    #[test]
    fn a_forced_move_reaches_the_viewer_as_a_self_reposition() {
        let target = Position {
            pos: Vec3 {
                x: 10.19,
                y: -117.2,
                z: 0.0,
            },
            heading: 64,
            ..Position::default()
        };
        let target_heading = target.heading;
        let event = event_to_viewer_event(AgentEvent::ForcedMove {
            mode: 0,
            target,
            duration_ms: 1000,
        });
        assert!(matches!(
            event,
            Some(wire::ViewerEvent::SelfRepositioned { pos, heading, reseat_camera: true })
                if pos.x == 10.19 && pos.y == -117.2 && heading == target_heading
        ));
    }

    #[test]
    fn an_actor_pop_reaches_the_viewer() {
        assert!(matches!(
            event_to_viewer_event(AgentEvent::ActorPop {
                actor_id: 7,
                routine: *b"pop1",
            }),
            Some(wire::ViewerEvent::ActorPopped { actor_id: 7, routine }) if &routine == b"pop1"
        ));
    }

    #[test]
    fn a_mog_house_exit_request_reaches_the_viewer() {
        assert!(matches!(
            event_to_viewer_event(AgentEvent::MogHouseExitRequested),
            Some(wire::ViewerEvent::MogHouseExitRequested)
        ));
    }

    #[test]
    fn self_vitals_projection_distinguishes_unknown_zero_and_current_values() {
        let mut state = SessionState {
            char_id: Some(42),
            stage: Stage::InZone,
            ..Default::default()
        };
        let mut member = PartyMember {
            id: 42,
            act_index: 1,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 230,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: ffxi_proto::decode::NO_PARTY,
            is_level_sync: false,
            in_mog_house: false,
        };
        state.party.push(member.clone());
        let unknown = state_to_snapshot(&state);
        assert!(!unknown.self_vitals_ready);
        assert_eq!(
            (
                unknown.party[0].hp,
                unknown.party[0].mp,
                unknown.party[0].tp
            ),
            (0, 0, 0)
        );
        assert!(state.apply_event(&AgentEvent::PartyMemberUpdated {
            member: member.clone()
        }));
        let zero = state_to_snapshot(&state);
        assert!(zero.self_vitals_ready);
        assert_eq!(zero.party, unknown.party);
        member.hp = 25;
        member.mp = 12;
        member.tp = 390;
        member.hp_pct = 73;
        member.mp_pct = 40;
        state.apply_event(&AgentEvent::PartyMemberUpdated { member });
        let current = state_to_snapshot(&state);
        assert!(current.self_vitals_ready);
        let own = &current.party[0];
        assert_eq!(
            (own.hp, own.mp, own.tp, own.hp_pct, own.mp_pct),
            (25, 12, 390, 73, 40)
        );
        state.apply_event(&AgentEvent::Disconnected {
            reason: "test".into(),
        });
        let disconnected = state_to_snapshot(&state);
        assert!(!disconnected.self_vitals_ready);
        assert_eq!(disconnected.party, current.party);
        state.apply_event(&AgentEvent::ZoneChanged {
            from: Some(230),
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        });
        let zoned = state_to_snapshot(&state);
        assert!(!zoned.self_vitals_ready);
        assert!(zoned.party.is_empty());
    }

    #[test]
    fn self_vitals_projection_requires_a_present_nonzero_self_row() {
        let mut state = SessionState {
            self_vitals_ready: true,
            ..Default::default()
        };
        assert!(!state_to_snapshot(&state).self_vitals_ready);
        state.char_id = Some(0);
        assert!(!state_to_snapshot(&state).self_vitals_ready);
        state.char_id = Some(42);
        assert!(!state_to_snapshot(&state).self_vitals_ready);
    }

    #[test]
    fn mount_is_read_from_the_animation_byte_not_the_stale_mount_index() {
        use ffxi_proto::decode::animation;

        // The index stays set after a dismount, so it alone would keep a
        // phantom mount under the player forever.
        assert_eq!(mount_to_wire(animation::NONE, 34), None);
        assert_eq!(mount_to_wire(animation::ATTACK, 17), None);

        // The chocobo status draws the chocobo whatever the index says.
        for index in [0, 2, 34] {
            assert!(matches!(
                mount_to_wire(animation::CHOCOBO, index),
                Some(wire::Mount::Chocobo { .. })
            ));
        }
        // The mount status never falls back to a chocobo, even on index 0 or 34:
        // a remote Raptor rider whose index reads 0 still rides a mount model.
        for index in [0, 2, 17, 34] {
            assert_eq!(
                mount_to_wire(animation::MOUNT, index),
                Some(wire::Mount::Other { mount_id: index })
            );
        }
    }

    #[test]
    fn a_personal_chocobo_wears_its_parts_only_while_the_status_says_chocobo() {
        use ffxi_proto::decode::animation;

        let parts = personal_chocobo_mount(ffxi_proto::decode::ChocoboWords {
            index: 2,
            properties: [1 << 9 | 1, 0],
        });
        assert_eq!(
            parts,
            Some(wire::Mount::PersonalChocobo {
                race: 33,
                models: [1, 7, 0, 0, 0],
            })
        );
        let chocobo = mount_to_wire(animation::CHOCOBO, 0);
        assert_eq!(with_personal_parts(chocobo, parts), parts);
        assert_eq!(with_personal_parts(chocobo, None), chocobo);
        assert_eq!(with_personal_parts(None, parts), None);
        let other = mount_to_wire(animation::MOUNT, 2);
        assert_eq!(with_personal_parts(other, parts), other);
    }

    #[test]
    fn snapshot_self_entity_carries_look() {
        const SELF_CHAR_ID: u32 = 7;
        let look = ffxi_proto::decode::LookData::Equipped {
            face: 3,
            race: 3,
            head: 0x011,
            body: 0x022,
            hands: 0x033,
            legs: 0x044,
            feet: 0x055,
            main: 0x066,
            sub: 0x077,
            ranged: 0x088,
        };

        let mut s = SessionState::default();
        s.apply_event(&AgentEvent::Connected {
            account_id: 42,
            char_id: SELF_CHAR_ID,
            character: "Tester".into(),
            zone_id: 100,
        });
        s.apply_event(&AgentEvent::EntityUpserted {
            entity: Entity {
                id: SELF_CHAR_ID,
                act_index: SELF_CHAR_ID as u16,
                kind: EntityKind::Pc,
                name: Some("Tester".into()),
                pos: Vec3::default(),
                heading: 0,
                hp_pct: Some(100),
                bt_target_id: 0,
                face_target: 0,
                position_update: None,
                name_vis: None,
                claim_id: 0,
                speed: 0,
                speed_base: 0,
                look: None,
                npc_state: None,
                char_flags: None,
                status: 0,
                mount_id: None,
                monstrosity: None,
                costume: None,
                job_master_display: None,
                ballista_info: None,
            },
            pos_present: true,
        });
        s.apply_event(&AgentEvent::SelfLookUpdated { look });

        let snap = state_to_snapshot(&s);
        let self_entity = snap
            .entities
            .iter()
            .find(|e| Some(e.id) == snap.self_char_id)
            .expect("self entity present in snapshot");
        assert_eq!(self_entity.look, Some(look_to_wire(look)));
    }

    #[test]
    fn action_started_carries_target_id() {
        for target_id in [Some(0xBEEFu32), None] {
            let mapped = event_to_viewer_event(AgentEvent::ActionStarted {
                actor_id: 0xCAFE,
                action_id: 220,
                action_kind: 4,
                target_id,
                result: None,
                animation: None,
                outcome: None,
                first_value: None,
                first_resolution: None,
            });
            assert!(matches!(
                mapped,
                Some(wire::ViewerEvent::ActionStarted { target_id: t, .. }) if t == target_id
            ));
        }
    }

    #[test]
    fn action_started_keeps_absent_result_absent() {
        let hit_right = ffxi_proto::melee::MeleeResult {
            resolution: ffxi_proto::melee::ActionResolution::Hit,
            animation: ffxi_proto::melee::AttackAnimation::RightAttack,
            info: ffxi_proto::melee::ActionInfo::CRITICAL_HIT,
            hit_distortion: ffxi_proto::melee::HitDistortion::Heavy,
            knockback: ffxi_proto::melee::KnockbackLevel::Level2,
        };
        let crit = ffxi_proto::melee::ResultOutcome::from_wire(2, 3, 2);
        for result in [None, Some(hit_right)] {
            let mapped = event_to_viewer_event(AgentEvent::ActionStarted {
                actor_id: 0xCAFE,
                action_id: 0,
                action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                target_id: Some(0xBEEF),
                result,
                animation: None,
                outcome: Some(crit),
                first_value: None,
                first_resolution: None,
            });
            assert!(matches!(
                mapped,
                Some(wire::ViewerEvent::ActionStarted {
                    result: r,
                    outcome: Some((2, 3, 2)),
                    ..
                }) if r
                    == result.map(|m| (m.resolution.to_wire(), m.animation.to_wire()))
            ));
        }
    }

    /// Every populated container crosses the wire (sorted by id, real
    /// capacities), not just the main bag — the Mog House storage UI reads them.
    /// Status > Job Levels reads JOB_INFO levels and the main job
    /// (kuluu-next-vgn); a session without JOB_INFO projects none.
    #[test]
    fn job_levels_project_from_job_info() {
        let mut s = SessionState::default();
        assert!(state_to_snapshot(&s).job_levels.is_empty());
        let mut job_levels = [0u8; ffxi_proto::decode::JobInfo::MAX_JOBTYPE];
        job_levels[1] = 2;
        job_levels[2] = 1;
        s.job_info = Some(crate::state::JobInfoState {
            mjob_no: 1,
            sjob_no: 0,
            unlocked: 0,
            sub_job_unlocked: false,
            job_levels,
            equip_lock_slots: 0x0020,
            mastery_rank: 0,
            can_thumbs_up_mentor: 0,
            mentor_rank: 0,
            job_mastery_flags: 0,
            job_mastery_levels: [0; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
        });
        let snap = state_to_snapshot(&s);
        assert_eq!(
            (snap.main_job, snap.job_levels[1], snap.job_levels[2]),
            (1, 2, 1)
        );
        assert_eq!(snap.job_levels.len(), job_levels.len());
        assert_eq!(snap.equip_lock_slots, 0x0020);
    }

    #[test]
    fn containers_project_sorted_with_capacities() {
        use crate::state::{ContainerInfo, ItemSlot};
        let mut s = SessionState::default();
        for (id, capacity, items) in [(4u8, 30u8, 1usize), (0, 30, 2), (1, 60, 0)] {
            let slots = (0..items)
                .map(|i| ItemSlot {
                    index: i as u8 + 1,
                    item_no: 4509,
                    quantity: 3,
                    locked: false,
                    unselectable: false,
                    lock_flg: 0,
                    price: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: (id == 0 && i == 0).then_some(12_345),
                    ready: (id == 0 && i == 0).then_some(false),
                })
                .collect();
            s.inventory
                .containers
                .insert(id, ContainerInfo { capacity, slots });
        }
        // Known zero-capacity containers remain distinguishable from missing containers.
        s.inventory.containers.insert(
            9,
            ContainerInfo {
                capacity: 0,
                slots: Vec::new(),
            },
        );

        let out = project_containers(&s);
        assert_eq!(
            out.iter().map(|c| c.id).collect::<Vec<_>>(),
            vec![0, 1, 4, 9],
            "known containers remain sorted, including zero-capacity entries"
        );
        assert_eq!(out[1].capacity, 60);
        assert_eq!(out[0].items.len(), 2);
        assert_eq!(out[0].items[0].use_delay_end_vana_ts, Some(12_345));
        assert_eq!(out[0].items[0].ready, Some(false));
        assert_eq!(out[2].items[0].container, 4, "items tag their source bag");
        assert_eq!(out[3].capacity, 0);
        assert!(out[3].items.is_empty());
        assert!(!out.iter().any(|container| container.id == 8));
    }

    #[test]
    fn inventory_projection_distinguishes_partial_complete_zero_and_missing() {
        use crate::state::{AgentEvent, ContainerInfo, ItemSlot};
        let mut state = SessionState::default();
        let missing = state_to_snapshot(&state);
        assert!(!missing.inventory_initial_load_complete);
        assert!(missing.container(1).is_none());
        state.inventory.containers.insert(
            1,
            ContainerInfo {
                capacity: 50,
                slots: Vec::new(),
            },
        );
        state
            .inventory
            .containers
            .insert(9, ContainerInfo::default());
        let partial = state_to_snapshot(&state);
        assert!(!partial.inventory_initial_load_complete);
        assert_eq!(partial.container(1).unwrap().capacity, 50);
        assert!(partial.container(1).unwrap().items.is_empty());
        assert_eq!(partial.container(9).unwrap().capacity, 0);
        assert!(partial.container(9).unwrap().items.is_empty());
        assert!(partial.container(8).is_none());
        state.apply_event(&AgentEvent::InventoryReady);
        let complete = state_to_snapshot(&state);
        assert!(complete.inventory_initial_load_complete);
        assert_eq!(partial.containers, complete.containers);
        state
            .inventory
            .containers
            .get_mut(&1)
            .unwrap()
            .slots
            .push(ItemSlot {
                index: 3,
                item_no: 536,
                quantity: 2,
                locked: false,
                unselectable: false,
                lock_flg: 0,
                price: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
            });
        let populated = state_to_snapshot(&state);
        assert!(populated.inventory_initial_load_complete);
        let item = &populated.container(1).unwrap().items[0];
        assert_eq!(
            (item.container, item.index, item.item_no, item.quantity),
            (1, 3, 536, 2)
        );
        assert!(populated.container(8).is_none());
    }

    #[test]
    fn inventory_projection_preserves_existing_zone_and_disconnect_cache() {
        use crate::state::{AgentEvent, ContainerInfo};
        let mut state = SessionState::default();
        state.inventory.containers.insert(
            1,
            ContainerInfo {
                capacity: 50,
                slots: Vec::new(),
            },
        );
        state.apply_event(&AgentEvent::InventoryReady);
        let before = state_to_snapshot(&state);
        state.apply_event(&AgentEvent::ZoneChanged {
            from: Some(230),
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        });
        let zoned = state_to_snapshot(&state);
        assert_eq!(zoned.zone_generation, before.zone_generation + 1);
        assert!(zoned.inventory_initial_load_complete);
        assert_eq!(zoned.containers, before.containers);
        state.apply_event(&AgentEvent::Disconnected {
            reason: "projection test".into(),
        });
        let disconnected = state_to_snapshot(&state);
        assert_eq!(disconnected.stage, wire::Stage::Disconnected);
        assert!(disconnected.inventory_initial_load_complete);
        assert_eq!(disconnected.containers, before.containers);
    }

    #[test]
    fn storage_access_is_acquired_separately_and_invalidated_without_erasing_inventory_cache() {
        use crate::state::{AgentEvent, InventoryUpdate};
        let mut state = SessionState::default();
        let initial = state_to_snapshot(&state);
        assert!(initial.storage_access.is_none());
        assert!(initial.mh_2f_unlocked.is_none());
        state.apply_event(&AgentEvent::InventoryReady);
        assert!(state_to_snapshot(&state).storage_access.is_none());
        let facts = wire::StorageAccessFacts {
            legacy_display_capacities: vec![30, 50, 0, 0, 30, 29],
            satchel_selectable: true,
            locker_access: false,
        };
        state.apply_event(&AgentEvent::InventoryUpdated {
            container: 0,
            update: InventoryUpdate::Capacities {
                capacities: vec![30, 50, 0, 0, 0, 0],
            },
        });
        assert!(state.apply_event(&AgentEvent::StorageAccessUpdated {
            facts: facts.clone()
        }));
        assert!(!state.apply_event(&AgentEvent::StorageAccessUpdated {
            facts: facts.clone()
        }));
        state.apply_event(&AgentEvent::MogHouse2fUnlockUpdated { unlocked: false });
        assert!(initial.mh_guest.is_none());
        assert!(state.apply_event(&AgentEvent::MogHouseGuestUpdated { guest: true }));
        assert!(!state.apply_event(&AgentEvent::MogHouseGuestUpdated { guest: true }));
        let acquired = state_to_snapshot(&state);
        assert_eq!(acquired.storage_access, Some(facts.clone()));
        assert_eq!(acquired.mh_2f_unlocked, Some(false));
        assert_eq!(acquired.mh_guest, Some(true));
        assert_eq!(acquired.container(4).unwrap().capacity, 0);
        state.apply_event(&AgentEvent::ZoneChanged {
            from: Some(230),
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        });
        let zoned = state_to_snapshot(&state);
        assert!(zoned.storage_access.is_none());
        assert!(zoned.mh_2f_unlocked.is_none());
        assert!(zoned.mh_guest.is_none());
        assert!(zoned.inventory_initial_load_complete);
        assert_eq!(zoned.containers, acquired.containers);
        state.apply_event(&AgentEvent::StorageAccessUpdated {
            facts: facts.clone(),
        });
        state.apply_event(&AgentEvent::MogHouse2fUnlockUpdated { unlocked: true });
        state.apply_event(&AgentEvent::MogHouseGuestUpdated { guest: false });
        assert_eq!(state_to_snapshot(&state).storage_access, Some(facts));
        state.apply_event(&AgentEvent::Disconnected {
            reason: "storage acquisition test".into(),
        });
        let disconnected = state_to_snapshot(&state);
        assert!(disconnected.storage_access.is_none());
        assert!(disconnected.mh_2f_unlocked.is_none());
        assert!(disconnected.mh_guest.is_none());
        assert!(disconnected.inventory_initial_load_complete);
        assert_eq!(disconnected.containers, acquired.containers);
        assert!(!state.apply_event(&AgentEvent::Disconnected {
            reason: "repeat".into()
        }));
    }

    #[test]
    fn goal_to_wire_covers_all_variants() {
        let cases = vec![
            (
                ReactorGoalSnapshot::Idle,
                matches_idle as fn(&wire::ReactorGoal) -> bool,
            ),
            (
                ReactorGoalSnapshot::Following {
                    target_id: 0x42,
                    distance: 3.0,
                },
                matches_following,
            ),
            (
                ReactorGoalSnapshot::Engaged {
                    target_id: 0x99,
                    attack_issued: true,
                },
                matches_engaged,
            ),
            (
                ReactorGoalSnapshot::Engaging {
                    target_id: 0x99,
                    attack_issued: false,
                },
                matches_engaging,
            ),
            (
                ReactorGoalSnapshot::Pathing {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                    waypoints_remaining: 4,
                },
                matches_pathing,
            ),
            (
                ReactorGoalSnapshot::Banking {
                    threshold: 60,
                    mog_house_zoneline: 0xDEAD,
                },
                matches_banking,
            ),
        ];
        for (g, check) in cases {
            let w = goal_to_wire(&g);
            assert!(check(&w), "wire form of {g:?} failed shape-check ({w:?})");
        }
    }

    fn matches_idle(w: &wire::ReactorGoal) -> bool {
        matches!(w, wire::ReactorGoal::Idle)
    }
    fn matches_following(w: &wire::ReactorGoal) -> bool {
        matches!(w, wire::ReactorGoal::Following { target_id: 0x42, distance } if (distance - 3.0).abs() < f32::EPSILON)
    }
    fn matches_engaged(w: &wire::ReactorGoal) -> bool {
        matches!(
            w,
            wire::ReactorGoal::Engaged {
                target_id: 0x99,
                attack_issued: true
            }
        )
    }
    fn matches_engaging(w: &wire::ReactorGoal) -> bool {
        matches!(
            w,
            wire::ReactorGoal::Engaging {
                target_id: 0x99,
                attack_issued: false
            }
        )
    }
    fn matches_pathing(w: &wire::ReactorGoal) -> bool {
        match w {
            wire::ReactorGoal::Pathing {
                x,
                y,
                z,
                waypoints_remaining,
            } => {
                (*x - 1.0).abs() < f32::EPSILON
                    && (*y - 2.0).abs() < f32::EPSILON
                    && (*z - 3.0).abs() < f32::EPSILON
                    && *waypoints_remaining == 4
            }
            _ => false,
        }
    }
    fn matches_banking(w: &wire::ReactorGoal) -> bool {
        matches!(
            w,
            wire::ReactorGoal::Banking {
                threshold: 60,
                mog_house_zoneline: 0xDEAD
            }
        )
    }

    #[test]
    fn reconnect_to_wire_passes_through() {
        let r = ReconnectInfo {
            downtime_ms: 1234,
            at_unix_ms: 1_700_000_001_000,
        };
        let w = reconnect_to_wire(&r);
        assert_eq!(w.downtime_ms, 1234);
        assert_eq!(w.at_unix_ms, 1_700_000_001_000);
    }

    #[test]
    fn state_to_snapshot_populates_v2_fields() {
        let s = SessionState {
            character: Some("Sylvie".into()),
            zone_id: Some(230),
            current_goal: Some(ReactorGoalSnapshot::Engaged {
                target_id: 0xCAFE,
                attack_issued: true,
            }),
            last_reconnect: Some(ReconnectInfo {
                downtime_ms: 800,
                at_unix_ms: 1_700_000_002_000,
            }),
            ..Default::default()
        };

        let snap = state_to_snapshot(&s);
        assert_eq!(snap.char_name.as_deref(), Some("Sylvie"));
        assert_eq!(snap.zone_id, Some(230));

        match snap.current_goal {
            Some(wire::ReactorGoal::Engaged {
                target_id,
                attack_issued,
            }) => {
                assert_eq!(target_id, 0xCAFE);
                assert!(attack_issued);
            }
            other => panic!("goal: {other:?}"),
        }

        let rc = snap.last_reconnect.expect("last_reconnect");
        assert_eq!(rc.downtime_ms, 800);
        assert_eq!(rc.at_unix_ms, 1_700_000_002_000);

        let snap2 = state_to_snapshot(&s);
        assert!(
            snap2.producer_monotonic_ms >= snap.producer_monotonic_ms,
            "producer_monotonic_ms must be monotonic across snapshots; \
             got {} then {}",
            snap.producer_monotonic_ms,
            snap2.producer_monotonic_ms,
        );
    }

    #[test]
    fn state_to_snapshot_v2_fields_default_empty() {
        let s = SessionState::default();
        let snap = state_to_snapshot(&s);
        assert!(snap.current_goal.is_none());
        assert!(snap.last_reconnect.is_none());

        let snap2 = state_to_snapshot(&s);
        assert!(
            snap2.producer_monotonic_ms >= snap.producer_monotonic_ms,
            "monotonic violation: {} then {}",
            snap.producer_monotonic_ms,
            snap2.producer_monotonic_ms,
        );
    }

    #[test]
    fn check_result_crosses_the_wire_boundary() {
        let mut s = SessionState::default();
        assert!(state_to_snapshot(&s).check.is_none());

        s.apply_event(&AgentEvent::CheckEquipReceived {
            target_id: 0xCAFE,
            act_index: 0x123,
            items: vec![(0, 17440), (15, 13465)],
            augment_headers: vec![],
        });
        s.apply_event(&AgentEvent::CheckGeneralReceived {
            target_id: 0xCAFE,
            act_index: 0x123,
            main_job: 1,
            sub_job: 13,
            main_job_lv: 75,
            sub_job_lv: 37,
            master_lv: 0,
            linkshell: "Kuluu".into(),
            linkshell_icon: Some(kuluu_snapshot::CheckLinkshellIcon {
                item_id: 513,
                rgb: [147; 3],
            }),
            ballista: None,
        });
        let snap = state_to_snapshot(&s);
        let c = snap.check.expect("check result on the wire");
        assert_eq!(c.target_id, 0xCAFE);
        assert_eq!(c.equipped[0], Some(17440));
        assert_eq!(c.equipped[15], Some(13465));
        assert_eq!(c.equipped[1], None);
        assert_eq!((c.main_job, c.main_job_lv), (1, 75));
        assert_eq!((c.sub_job, c.sub_job_lv), (13, 37));
        assert_eq!(c.linkshell, "Kuluu");
        let icon = c.linkshell_icon.unwrap();
        assert_eq!((icon.item_id, icon.rgb), (513, [147; 3]));
    }

    #[test]
    fn check_message_and_bazaar_cross_the_wire_boundary() {
        let mut s = SessionState::default();
        let snap = state_to_snapshot(&s);
        assert!(snap.check_message.is_none());
        assert!(snap.bazaar.is_none());

        s.apply_event(&AgentEvent::CheckMessageReceived {
            name: "Aliya".into(),
            message: "Sneak oil 2k".into(),
            own: false,
        });
        s.apply_event(&AgentEvent::BazaarOpened {
            seller_id: 0xCAFE,
            seller_index: 0x123,
            seller_name: "Aliya".into(),
        });
        s.apply_event(&AgentEvent::BazaarItemReceived {
            index: 3,
            item_no: 4096,
            quantity: 5,
            price: 1000,
            tax_rate: 500,
        });

        let snap = state_to_snapshot(&s);
        let m = snap.check_message.expect("inspect message on the wire");
        assert_eq!(
            (m.name.as_str(), m.message.as_str()),
            ("Aliya", "Sneak oil 2k")
        );

        let b = snap.bazaar.expect("bazaar on the wire");
        assert_eq!(b.seller_id, 0xCAFE);
        assert_eq!(b.seller_name, "Aliya");
        assert_eq!(b.items.len(), 1);
        let row = b.items[0];
        assert_eq!(
            (row.index, row.item_no, row.quantity, row.price),
            (3, 4096, 5, 1000)
        );
        // 5% zone tax, applied by the consumer rather than stored pre-taxed.
        assert_eq!(row.total_price(2), 2100);
    }

    #[test]
    fn auction_sales_slot_counts_agree() {
        assert_eq!(wire::AH_SALES_SLOT_COUNT, crate::state::AUCTION_SLOTS);
    }

    #[test]
    fn auction_state_crosses_the_wire_boundary() {
        use crate::state::{
            AhCatalogView, AhFeeQuote, AhHistoryView, AhListingView, AhSaleStatus, AhSaleView,
            AuctionBusy, AuctionHistory, AuctionState, AUCTION_SLOTS,
        };

        let mut s = SessionState::default();
        assert_eq!(state_to_snapshot(&s).auction, wire::AuctionUi::default());

        let mut sales_status: [Option<AhSaleStatus>; AUCTION_SLOTS] = Default::default();
        sales_status[6] = Some(AhSaleStatus {
            stat: 1,
            item_no: 4570,
            quantity: 12,
            price: 1_180,
            market_no: 4,
            timestamp: 1_700_000_100,
        });
        s.auction = AuctionState {
            open: true,
            open_generation: 3,
            browse: Some(AhCatalogView {
                category: 7,
                total: 2,
                listings: vec![
                    AhListingView {
                        item_id: 4570,
                        singles_for_sale: 14,
                        stacks_for_sale: Some(3),
                    },
                    AhListingView {
                        item_id: 17440,
                        singles_for_sale: 0,
                        stacks_for_sale: None,
                    },
                ],
            }),
            history: AuctionHistory::Entries(AhHistoryView {
                item_id: 4570,
                stack: true,
                open_listings: 3,
                category: 7,
                sales: vec![AhSaleView {
                    price: 1_180,
                    sell_date: 1_700_000_000,
                    seller: "Aliya".into(),
                    buyer: "Sylvie".into(),
                }],
            }),
            sales_status,
            fee_quote: Some(AhFeeQuote {
                fee: 9,
                inventory_slot: 5,
                item_no: 4570,
                stack: true,
                asking_price: 1_180,
            }),
            busy: Some(AuctionBusy::PlacingBid),
        };

        let a = state_to_snapshot(&s).auction;
        assert!(a.open);
        assert_eq!(a.busy, Some(wire::AuctionBusy::PlacingBid));

        let b = a.browse.expect("catalog on the wire");
        assert_eq!((b.category, b.total), (7, 2));
        assert_eq!(b.listings.len(), 2);
        assert_eq!(
            (
                b.listings[0].item_id,
                b.listings[0].singles_for_sale,
                b.listings[0].stacks_for_sale
            ),
            (4570, 14, Some(3))
        );
        assert_eq!(
            b.listings[1].stacks_for_sale, None,
            "unstackable stays None"
        );

        let wire::AuctionHistory::Entries(h) = a.history else {
            panic!("history on the wire")
        };
        assert_eq!(
            (h.item_id, h.stack, h.open_listings, h.category),
            (4570, true, 3, 7)
        );
        assert_eq!(h.sales.len(), 1);
        assert_eq!(
            (
                h.sales[0].price,
                h.sales[0].seller.as_str(),
                h.sales[0].buyer.as_str()
            ),
            (1_180, "Aliya", "Sylvie")
        );

        assert!(a.sales_status[..6].iter().all(Option::is_none));
        let slot = a.sales_status[6].expect("sales slot on the wire");
        assert_eq!(
            (
                slot.stat,
                slot.item_no,
                slot.quantity,
                slot.price,
                slot.timestamp
            ),
            (1, 4570, 12, 1_180, 1_700_000_100)
        );

        let q = a.fee_quote.expect("fee quote on the wire");
        assert_eq!(
            (q.fee, q.inventory_slot, q.item_no, q.stack, q.asking_price),
            (9, 5, 4570, true, 1_180)
        );
    }

    #[test]
    fn myroom_crosses_the_wire_boundary() {
        let mut s = SessionState::default();
        assert!(state_to_snapshot(&s).myroom.is_none());

        s.myroom = Some(crate::state::MyRoomInfo {
            model: 615,
            sub_map: 2,
            exit_bit: 1,
        });
        let snap = state_to_snapshot(&s);
        // exit_bit stays session-side: the exit menu is DialogState-driven.
        assert_eq!(
            snap.myroom,
            Some(wire::MyRoom {
                model: 615,
                sub_map: 2
            })
        );
    }

    #[test]
    fn resolve_equipment_joins_equipment_against_inventory() {
        use crate::state::{ContainerInfo, EquippedRef, ItemSlot};
        let mut s = SessionState::default();

        let mut inv0 = ContainerInfo::default();
        inv0.slots.push(ItemSlot {
            index: 3,
            item_no: 16448,
            quantity: 1,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            price: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
        });
        s.inventory.containers.insert(0, inv0);

        s.equipment[0] = Some(EquippedRef {
            container: 0,
            container_index: 3,
        });

        s.equipment[4] = Some(EquippedRef {
            container: 0,
            container_index: 99,
        });

        let snap = state_to_snapshot(&s);
        assert_eq!(snap.equipped[0], Some(16448), "main slot resolves");
        assert_eq!(snap.equipped[4], None, "dangling ref → None");
        assert_eq!(snap.equipped[5], None, "empty slot → None");

        assert_eq!(
            snap.equipped_refs[0],
            Some(wire::EquippedRef {
                container: 0,
                container_index: 3
            })
        );
        assert_eq!(
            snap.equipped_refs[4],
            Some(wire::EquippedRef {
                container: 0,
                container_index: 99
            })
        );
        let mut same_item = s.inventory.containers[&0].slots[0].clone();
        same_item.index = 1;
        s.inventory.containers.insert(
            8,
            ContainerInfo {
                slots: vec![same_item],
                ..Default::default()
            },
        );
        s.equipment[0] = Some(EquippedRef {
            container: 8,
            container_index: 1,
        });
        let swapped = state_to_snapshot(&s);
        assert_eq!(swapped.equipped[0], snap.equipped[0]);
        assert_eq!(
            swapped.equipped_refs[0],
            Some(wire::EquippedRef {
                container: 8,
                container_index: 1
            })
        );

        assert_eq!(snap.equipped.len(), 16);
    }

    #[test]
    fn equip_cleared_resets_all_slots() {
        use crate::state::EquippedRef;
        let mut s = SessionState::default();

        for cell in s.equipment.iter_mut() {
            *cell = Some(EquippedRef {
                container: 0,
                container_index: 0,
            });
        }
        s.apply_event(&AgentEvent::EquipCleared);
        assert!(s.equipment.iter().all(|c| c.is_none()));
        assert_eq!(state_to_snapshot(&s).equipped_refs, [None; 16]);
    }

    /// Bytecode for one `LOADEVENTSCHEDULER2` (0x45) carrying the screen
    /// fade-out tag, followed by EXECEND. The file operand has to be a reference
    /// (bit 0x8000) because `getworkofs` reads a bare small literal out of the
    /// work array, not as an immediate.
    fn fade_out_block(event_id: u16) -> ffxi_dat::event_dat::EventBlock {
        const OP_LOADEVENTSCHEDULER2: u8 = 0x45;
        const REFERENCE_FLAG: u16 = 0x8000;
        /// 30704 + 200 == `ffxi_event::SCHEDULER_FADE_DAT_ID`, the pair every
        /// authored fade call site resolves to.
        const FADE_WORK_OPERAND: u32 = 200;

        let width = ffxi_event::opcode_meta::OPCODE_META[OP_LOADEVENTSCHEDULER2 as usize].size;
        let mut code = vec![0u8; width as usize];
        code[0] = OP_LOADEVENTSCHEDULER2;
        code[1..3].copy_from_slice(&REFERENCE_FLAG.to_le_bytes());
        code[3..7].copy_from_slice(&ffxi_event::ActorLookup::EVENT_ENTITY.0.to_le_bytes());
        code[7..11].copy_from_slice(&ffxi_event::ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
        code[11..15].copy_from_slice(&ffxi_event::SCHEDULER_TAG_FADE_OUT);
        code.push(0x21);

        ffxi_dat::event_dat::EventBlock {
            actor: 0,
            event_ids: vec![event_id],
            event_offsets: vec![0],
            references: vec![FADE_WORK_OPERAND],
            event_data: code,
        }
    }

    /// A one-entry dialog DAT: the VM needs a string table to run, but a
    /// choreography-only script never reads it.
    fn empty_strings() -> ffxi_dat::dmsg::StringDat {
        const TEXT_XOR: u8 = 0x80;
        const OFFSET_XOR: u32 = 0x8080_8080;
        const MAGIC_BASE: u32 = 0x1000_0000;
        let entry: &[u8] = b" ";
        let table_size = 4u32;
        let mut buf = Vec::new();
        buf.extend_from_slice(&(MAGIC_BASE + table_size + entry.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(table_size ^ OFFSET_XOR).to_le_bytes());
        buf.extend(entry.iter().map(|b| b ^ TEXT_XOR));
        ffxi_dat::dmsg::StringDat::parse(&buf).expect("synthetic dialog DAT parses")
    }

    /// The full channel: a cue the VM emits reaches the renderer as a
    /// `ViewerEvent`, with the FourCC the emitter exported still matching what
    /// a consumer would match on. Re-typing `b"fdo0"` here would defeat the
    /// point — the guard is that both sides name `SCHEDULER_TAG_FADE_OUT`.
    #[test]
    fn a_fade_cue_from_the_vm_arrives_as_a_viewer_event() {
        use crate::event_dialog::{resolve_cue, CutsceneScope, EventSessionExit};

        const EVENT_ID: u16 = 599;
        const NPC_ID: u32 = 0x010E_602F;

        let block = fade_out_block(EVENT_ID);
        let strings = empty_strings();
        let mut runner = ffxi_event::DialogRunner::start(&block, EVENT_ID, 0, Vec::new())
            .expect("block authors the event");
        let step = runner.advance(None, &strings);
        assert!(
            matches!(step, ffxi_event::DialogStep::Ended { .. }),
            "the initial fade requests completion before selected dispatch: {step:?}"
        );

        let (tx, mut rx) = crate::event_bus::EventSender::channel(32);
        let mut scope = CutsceneScope::default();
        scope.start(crate::event_dialog::agent_event_id(NPC_ID, EVENT_ID), &tx);
        for cue in runner.take_cues() {
            scope.push(resolve_cue(cue, NPC_ID, 0, 0), &tx);
        }
        scope.end(EventSessionExit::ScriptEnded, &tx);

        let mut viewer = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            viewer.extend(event_to_viewer_event(ev));
        }

        assert!(
            matches!(
                viewer.first(),
                Some(wire::ViewerEvent::CutsceneStarted { .. })
            ),
            "the session start opens the channel: {viewer:?}"
        );
        assert!(
            matches!(viewer.last(), Some(wire::ViewerEvent::CutsceneEnded)),
            "and the session end closes it: {viewer:?}"
        );
        let fade = viewer.iter().find(|ev| {
            matches!(
                ev,
                wire::ViewerEvent::Cutscene {
                    cue: wire::CutsceneCue::Scheduler { .. }
                }
            )
        });
        let Some(wire::ViewerEvent::Cutscene { cue }) = fade else {
            panic!("no scheduler cue crossed the wire: {viewer:?}");
        };
        assert_eq!(
            *cue,
            wire::CutsceneCue::Scheduler {
                dat_id: ffxi_event::SCHEDULER_FADE_DAT_ID,
                actor: wire::CutsceneActor::Entity { server_id: NPC_ID },
                partner: wire::CutsceneActor::LocalPlayer,
                // The emitter's const, never a re-typed b"fdo0": that identity
                // is the whole contract this test pins.
                tag: ffxi_event::SCHEDULER_TAG_FADE_OUT,
                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
            }
        );
    }
    #[test]
    fn learned_receipts_project_unknown_empty_positive_and_lifecycle_without_fabrication() {
        let mut state = SessionState::default();
        let snapshot = state_to_snapshot(&state);
        assert!(!snapshot.spells_known_received && !snapshot.command_data_received);
        assert_eq!(snapshot.job_traits_known, None);
        state.apply_event(&AgentEvent::Connected {
            account_id: 2,
            char_id: 42,
            character: "Self".into(),
            zone_id: 100,
        });
        state.apply_event(&AgentEvent::StageChanged {
            stage: Stage::InZone,
        });
        state.apply_event(&AgentEvent::SpellsKnownUpdated { ids: vec![] });
        state.apply_event(&AgentEvent::CommandDataUpdated {
            weapon_skills: vec![],
            job_abilities: vec![],
            pet_abilities: vec![],
            traits: Some(vec![]),
        });
        let empty = state_to_snapshot(&state);
        assert!(empty.spells_known_received && empty.command_data_received);
        assert_eq!(empty.job_traits_known, Some(vec![]));
        state.apply_event(&AgentEvent::SpellsKnownUpdated { ids: vec![1] });
        state.apply_event(&AgentEvent::CommandDataUpdated {
            weapon_skills: vec![32],
            job_abilities: vec![16],
            pet_abilities: vec![3],
            traits: Some(vec![7]),
        });
        state.apply_event(&AgentEvent::ZoneChanged {
            from: Some(100),
            to: 101,
            myroom: None,
            mog_zone_flag: false,
        });
        let zoned = state_to_snapshot(&state);
        assert!(zoned.spells_known_received && zoned.command_data_received);
        assert_eq!(zoned.job_traits_known, Some(vec![7]));
        assert_eq!(zoned.spells_known, [1]);
        assert_eq!(zoned.weaponskills_known, [32]);
        assert_eq!(zoned.job_abilities_known, [16]);
        assert_eq!(zoned.pet_abilities_known, [3]);
        state.apply_event(&AgentEvent::Disconnected {
            reason: "test".into(),
        });
        let disconnected = state_to_snapshot(&state);
        assert!(!disconnected.spells_known_received && !disconnected.command_data_received);
        assert_eq!(disconnected.job_traits_known, None);
        assert_eq!(disconnected.weaponskills_known, [32]);
        state.apply_event(&AgentEvent::CommandDataUpdated {
            weapon_skills: vec![16],
            job_abilities: vec![],
            pet_abilities: vec![],
            traits: None,
        });
        let legacy = state_to_snapshot(&state);
        assert!(!legacy.command_data_received);
        assert_eq!(legacy.job_traits_known, None);
        assert_eq!(legacy.weaponskills_known, [16]);
    }

    #[test]
    fn genuine_status_receipt_is_projected_without_display_inference() {
        for receipt in [None, Some(0), Some(1)] {
            let state = crate::state::SessionState {
                self_server_status: 5,
                received_self_server_status: receipt,
                ..Default::default()
            };
            let snapshot = state_to_snapshot(&state);
            assert_eq!(snapshot.received_self_server_status, receipt);
            assert_eq!(snapshot.self_server_status, 5);
        }
    }

    #[test]
    fn mount_catalog_projection_preserves_unknown_empty_and_acquired_ids() {
        for mounts in [None, Some(vec![]), Some(vec![0, 7, 63])] {
            let mut state = crate::state::SessionState {
                char_id: Some(7),
                stage: crate::state::Stage::InZone,
                mounts_known: mounts.clone(),
                self_mount_id: 2,
                ..Default::default()
            };
            assert_eq!(state_to_snapshot(&state).mounts_known, mounts);
            state.apply_event(&crate::state::AgentEvent::ZoneChanged {
                from: Some(100),
                to: 101,
                myroom: None,
                mog_zone_flag: false,
            });
            assert_eq!(state_to_snapshot(&state).mounts_known, mounts);
            state.apply_event(&crate::state::AgentEvent::Disconnected {
                reason: "fixture".into(),
            });
            assert_eq!(state_to_snapshot(&state).mounts_known, None);
        }
    }

    #[test]
    fn magic_mode_receipts_project_independently_from_legacy_main_job() {
        for (form, job) in [
            (None, None),
            (Some(0), None),
            (None, Some(0)),
            (Some(31), Some(23)),
            (Some(u16::MAX), Some(u8::MAX)),
        ] {
            let state = crate::state::SessionState {
                received_self_login_form: form,
                received_clistatus_main_job: job,
                ..Default::default()
            };
            let snapshot = state_to_snapshot(&state);
            assert_eq!(
                (
                    snapshot.received_self_login_form,
                    snapshot.received_clistatus_main_job
                ),
                (form, job)
            );
            assert_eq!(snapshot.main_job, 0);
        }
    }
    #[test]
    fn genuine_effect_slots_project_without_substituting_status_icons() {
        let mut effects = [None; 32];
        effects[0] = Some(0);
        effects[31] = Some(1023);
        for receipt in [None, Some([None; 32]), Some(effects)] {
            let state = crate::state::SessionState {
                received_self_status_effects: receipt,
                status_icons: vec![47, 229],
                ..Default::default()
            };
            assert_eq!(
                state_to_snapshot(&state).received_self_status_effects,
                receipt
            );
        }
    }
    #[test]
    fn admission_receipts_project_independently_from_legacy_sources() {
        let jobs = kuluu_snapshot::CliStatusJobContext {
            main_job: 255,
            main_level: 254,
            sub_job: 253,
            sub_level: 252,
        };
        for present in [false, true] {
            let state = crate::state::SessionState {
                received_clistatus_jobs: present.then_some(jobs),
                ability_recasts_received: present,
                received_miscdata_job_operands: present.then_some([65535; 24]),
                job_info: Some(crate::state::JobInfoState {
                    mjob_no: 1,
                    sjob_no: 0,
                    unlocked: 0,
                    sub_job_unlocked: false,
                    job_levels: [0; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
                    equip_lock_slots: 0,
                    mastery_rank: 0,
                    can_thumbs_up_mentor: 0,
                    mentor_rank: 0,
                    job_mastery_flags: 0,
                    job_mastery_levels: [0; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
                }),
                ability_recasts: vec![(1, 99)],
                ..Default::default()
            };
            let snapshot = state_to_snapshot(&state);
            assert_eq!(
                snapshot.received_clistatus_jobs,
                state.received_clistatus_jobs
            );
            assert_eq!(snapshot.ability_recasts_received, present);
            assert_eq!(
                snapshot.received_miscdata_job_operands,
                state.received_miscdata_job_operands
            );
            assert_eq!(snapshot.main_job, 1);
        }
    }

    #[test]
    fn the_config_word_sets_the_own_seek_marker_only() {
        const SELF: u32 = 0x1111;
        const PEER: u32 = 0x2222;
        let entity = |id: u32, act_index: u16| Entity {
            id,
            act_index,
            kind: EntityKind::Pc,
            name: Some("Tester".into()),
            pos: Vec3::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            npc_state: None,
            char_flags: None,
            status: 0,
            mount_id: None,
            monstrosity: None,
            costume: None,
            job_master_display: None,
            ballista_info: None,
        };
        let mut s = SessionState::default();
        s.apply_event(&AgentEvent::Connected {
            account_id: 1,
            char_id: SELF,
            character: "Tester".into(),
            zone_id: 100,
        });
        s.apply_event(&AgentEvent::EntityUpserted {
            entity: entity(SELF, 1),
            pos_present: true,
        });
        s.apply_event(&AgentEvent::EntityUpserted {
            entity: entity(PEER, 2),
            pos_present: true,
        });
        s.apply_event(&AgentEvent::ConfigWordReceived { word: 0x0800_8001 });
        let snap = state_to_snapshot(&s);
        let own = snap.entities.iter().find(|e| e.id == SELF).unwrap();
        let peer = snap.entities.iter().find(|e| e.id == PEER).unwrap();
        assert!(own.char_flags.lfg);
        assert!(!own.char_flags.auto_party);
        assert!(!peer.char_flags.lfg);

        s.apply_event(&AgentEvent::ConfigWordReceived { word: 0x0000_8000 });
        let snap = state_to_snapshot(&s);
        let own = snap.entities.iter().find(|e| e.id == SELF).unwrap();
        assert!(!own.char_flags.lfg, "autogroup alone does not show seek");
        assert!(!own.char_flags.auto_party);
    }
}
