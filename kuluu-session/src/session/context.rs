//! State of one map connection, shared by the zone-in drain, the keepalive loop and the packet
//! handlers.

use super::*;

/// Everything the s2c handlers read or write during one map connection.
///
/// `run_map_session` builds it when the connection opens. The zone-in drain and the keepalive
/// loop then borrow it in turn. A zone change or a disconnect ends the connection and drops the
/// whole context, so no cache outlives one zone.
pub(super) struct MapConnectionContext {
    pub(super) event_tx: EventSender,
    pub(super) self_char_id: u32,
    pub(super) character_name: String,
    /// Where the zone-in drain stands. The keepalive loop continues from these.
    pub(super) server_last_seq: u16,
    pub(super) total_subs: usize,
    pub(super) enterzone_seen: bool,
    pub(super) flood_zone_messages: Vec<(u16, Vec<u8>)>,
    pub(super) config_flags: u32,
    pub(super) self_race: Option<u8>,
    pub(super) pending_event_end: Vec<(u32, u16, u16)>,
    /// Shells reported equipped by s2c 0x0E0 whose message the client has not
    /// requested yet, as (inventory index, equipped as No.2). The drain appends
    /// their c2s 0x0E1 to the GAMEOK datagram; the keepalive loop sends them
    /// after the datagram that reported them.
    pub(super) pending_linkshell_requests: Vec<(u8, bool)>,
    pub(super) cutscene: crate::event_dialog::CutsceneScope,
    pub(super) self_act_index: Option<u16>,
    pub(super) name_cache: std::collections::HashMap<u32, String>,
    pub(super) target_cache: std::collections::HashMap<u16, u32>,
    pub(super) kind_cache: std::collections::HashMap<u32, CachedEntityKind>,
    pub(super) claim_cache: std::collections::HashMap<u32, u32>,
    pub(super) name_miss_dedup:
        std::collections::HashMap<(u32, crate::state::NameMissKind), std::time::Instant>,
    pub(super) current_zone_id: u16,
    /// `ZoneSubNo` of the last 0x00A zone-in.
    pub(super) current_zone_sub_no: Option<u16>,
    /// The zone-entry chat lines held when InZone was claimed before the
    /// 0x00A LOGIN zone id arrived; the login handler emits them.
    pub(super) deferred_zone_lines: Option<DeferredZoneLines>,
    pub(super) self_pos: Position,
    pub(super) self_pos_seeded: bool,
    pub(super) npc_name_resolver: NpcNameResolver,
    pub(super) emote_text_resolver: EmoteTextResolver,
    pub(super) sysmes_resolver: treasure::SysMesResolver,
    pub(super) mes_basic_resolver: MesBasicResolver,
    pub(super) treasure_pool: treasure::TreasurePool,
    pub(super) was_in_mog_house: bool,
    pub(super) mog: SelfMogState,
    pub(super) shop_session: ShopSession,
    pub(super) spell_recasts: ReceivedSpellRecasts,
    /// The spawn point used when the zone line gives none. The drain sets it from the
    /// bootstrap fallback and the keepalive loop clears it.
    pub(super) zoneline_spawn_fallback: Option<Vec3>,
    pub(super) blue_magic_receipts: BlueMagicReceiptScope,
    pub(super) vana_clock: ServerVanaClock,
    /// The Casting Time readout the host's gauge publishes; each event VM reads it.
    pub(super) casting_time: ffxi_event::CastingTimeReadout,
    /// The work store the character's events share across zone changes.
    pub(super) event_work: ffxi_event::EventWork,
    /// The proposer `/vote` names; dropped with the context.
    pub(super) party_poll: super::party_poll::PartyPollState,
    /// Party-table records that still wait for a name.
    pub(super) party_names: super::party_names::PartyNames,
}

#[cfg(test)]
impl MapConnectionContext {
    /// A context for a handler test: empty caches and no pending state.
    pub(super) fn for_test(event_tx: EventSender, self_char_id: u32) -> Self {
        Self {
            self_char_id,
            character_name: "Tester".to_string(),
            server_last_seq: 0,
            total_subs: 0,
            enterzone_seen: false,
            flood_zone_messages: Vec::new(),
            config_flags: 0,
            self_race: None,
            pending_event_end: Vec::new(),
            pending_linkshell_requests: Vec::new(),
            cutscene: Default::default(),
            self_act_index: None,
            name_cache: Default::default(),
            target_cache: Default::default(),
            kind_cache: Default::default(),
            claim_cache: Default::default(),
            name_miss_dedup: Default::default(),
            current_zone_id: 0,
            current_zone_sub_no: None,
            deferred_zone_lines: None,
            self_pos: Position::default(),
            self_pos_seeded: false,
            npc_name_resolver: NpcNameResolver::new(None),
            emote_text_resolver: EmoteTextResolver::new(None),
            sysmes_resolver: treasure::SysMesResolver::new(None),
            mes_basic_resolver: MesBasicResolver::new(None),
            treasure_pool: Default::default(),
            was_in_mog_house: false,
            mog: Default::default(),
            shop_session: Default::default(),
            spell_recasts: ReceivedSpellRecasts::new(
                self_char_id,
                SpellMetadata::Missing,
                event_tx.clone(),
            ),
            zoneline_spawn_fallback: None,
            blue_magic_receipts: BlueMagicReceiptScope::new(false),
            vana_clock: Default::default(),
            casting_time: Default::default(),
            event_work: Default::default(),
            party_poll: Default::default(),
            party_names: Default::default(),
            event_tx,
        }
    }
}
